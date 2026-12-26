use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use csmango_engine::{DriverError, Reason, RunningWorker, WorkerDriver, WorkerEvent};

use crate::failures::write_failure_down;
use crate::job::ends_with_the_app;

/// How a log line the worker writes begins: `write_log_line` puts the time
/// first. Anything else it prints, such as a panic's text, may hold a path
/// and never reaches the log.
const LOG_LINE_START: &str = "{\"at_ms\":";

/// How much of what one run prints besides log lines is kept. A report of
/// a demo it could not read is a few lines; a parser that prints without
/// end must not fill the memory or the disk.
const OTHER_WORDS_KEPT: usize = 64 * 1024;

/// Where what the worker prints to its error output is kept.
#[derive(Clone, Debug)]
pub struct KeptOutput {
    /// The app's log file: the worker's own log lines are added to it as
    /// they come, so an import's timings sit beside the app's.
    pub log: PathBuf,
    /// The failures file, for everything else it prints.
    pub failures: PathBuf,
}

pub fn open_worker_driver(program: &Path, kept: Option<&KeptOutput>) -> Box<dyn WorkerDriver> {
    Box::new(WorkerProgram {
        program: program.to_owned(),
        kept: kept.cloned(),
    })
}

struct WorkerProgram {
    program: PathBuf,
    kept: Option<KeptOutput>,
}

impl WorkerDriver for WorkerProgram {
    fn start(&self, arguments: &[OsString]) -> Result<Box<dyn RunningWorker>, DriverError> {
        let mut command = Command::new(&self.program);
        // Its input is a pipe nothing is written to: the worker watches it
        // close.
        let logged = if self.kept.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        };
        command
            .args(arguments)
            // A worker that panics then prints the calls that led there, not only where it ended.
            .env("RUST_BACKTRACE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(logged);
        in_the_background(&mut command);
        let mut child = command.spawn().map_err(|error| not_started(self, &error))?;
        ends_with_the_app(&child);
        let said = child.stdout.take().expect("the worker's output is piped");
        let (send, lines) = channel();
        thread::spawn(move || pass_lines_on(said, &send));
        if let (Some(kept), Some(logged)) = (self.kept.clone(), child.stderr.take()) {
            let run = run_named(&self.program, arguments);
            thread::spawn(move || keep_what_it_logs(logged, &kept, &run));
        }
        Ok(Box::new(WorkerProcess {
            held_open: child.stdin.take(),
            child,
            lines,
        }))
    }
}

fn not_started(worker: &WorkerProgram, error: &std::io::Error) -> DriverError {
    DriverError {
        reason: Reason::WorkerNotStarted(format!("starting {}: {error}", worker.program.display())),
    }
}

#[cfg(windows)]
pub(crate) fn without_a_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn without_a_console_window(_command: &mut Command) {}

/// How much a helper program may be niced on Linux and macOS: behind the
/// window, well short of the lowest priority, which would starve it on a
/// busy PC.
#[cfg(unix)]
const HELPER_NICENESS: i32 = 10;

/// A worker parses on several cores at once, while the user may be using
/// the window or playing CS2. At normal priority it took cores from both:
/// with one import running, a frame came up to 3.7 ms late, and with four,
/// up to 47 ms. Behind them it gets every core they leave, and imports take
/// as long as before. Below normal and not idle, background mode or
/// efficiency mode, which also lower disk and memory priority or move the
/// work to slow cores. The FFmpeg that reads the next clip ahead starts the
/// same way, behind the one that reads the clip on screen.
#[cfg(windows)]
pub(crate) fn in_the_background(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
    command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
}

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "nice has no safe wrapper in std; it runs in the child before the helper starts"
)]
pub(crate) fn in_the_background(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: the closure runs in the forked child before exec, where only
    // async-signal-safe calls are allowed; nice(2) is one, and the closure
    // touches no memory of the parent. A helper that cannot be niced runs
    // at normal priority, as before.
    unsafe {
        command.pre_exec(|| {
            let _niced = libc::nice(HELPER_NICENESS);
            Ok(())
        });
    }
}

fn pass_lines_on(said: ChildStdout, send: &Sender<String>) {
    for line in BufReader::new(said).lines() {
        let Ok(line) = line else {
            return;
        };
        let nobody_listens = send.send(line).is_err();
        if nobody_listens {
            return;
        }
    }
}

/// The program and what it was asked, as the failures file names a run.
fn run_named(program: &Path, arguments: &[OsString]) -> String {
    let name = program.file_name().unwrap_or(program.as_os_str());
    let words = std::iter::once(name).chain(arguments.iter().map(OsString::as_os_str));
    let words: Vec<_> = words.map(|word| word.to_string_lossy()).collect();
    words.join(" ")
}

fn keep_what_it_logs(logged: impl Read, kept: &KeptOutput, run: &str) {
    let mut other_words = String::new();
    for line in BufReader::new(logged).lines() {
        // Text that is not UTF-8 ends the reading, and what came before it
        // is still kept.
        let Ok(line) = line else {
            break;
        };
        if line.starts_with(LOG_LINE_START) {
            keep_log_line(&line, &kept.log);
        } else if other_words.len() < OTHER_WORDS_KEPT {
            other_words.push_str(&line);
            other_words.push('\n');
        }
    }
    if !other_words.trim().is_empty() {
        write_failure_down(&kept.failures, run, &other_words);
    }
}

fn keep_log_line(line: &str, log: &Path) {
    // A line that cannot be kept has nowhere to be reported, and the
    // import works the same without it.
    let _unkept = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .and_then(|mut file| file.write_all(format!("{line}\n").as_bytes()));
}

struct WorkerProcess {
    child: Child,
    lines: Receiver<String>,
    held_open: Option<ChildStdin>,
}

impl RunningWorker for WorkerProcess {
    fn next_event(&mut self, wait: Duration) -> WorkerEvent {
        match self.lines.recv_timeout(wait) {
            Ok(line) => WorkerEvent::Line(line),
            Err(RecvTimeoutError::Timeout) => WorkerEvent::Quiet,
            Err(RecvTimeoutError::Disconnected) => {
                // Its output is closed, so it has ended or is ending. A
                // failed wait changes nothing the caller could act on.
                let _ = self.child.wait();
                WorkerEvent::Exited
            }
        }
    }

    fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

impl Drop for WorkerProcess {
    fn drop(&mut self) {
        self.held_open = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
