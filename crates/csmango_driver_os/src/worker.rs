use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use csmango_engine::{DriverError, Reason, RunningWorker, WorkerDriver, WorkerEvent};

/// Runs the worker program at `program`, one process per start.
pub fn open_worker_driver(program: &Path) -> Box<dyn WorkerDriver> {
    Box::new(WorkerProgram {
        program: program.to_owned(),
    })
}

struct WorkerProgram {
    program: PathBuf,
}

impl WorkerDriver for WorkerProgram {
    fn start(&self, arguments: &[OsString]) -> Result<Box<dyn RunningWorker>, DriverError> {
        let mut command = Command::new(&self.program);
        // Only its lines are read. What it logs is not kept yet. Its input
        // is a pipe nothing is written to: the worker watches it close.
        command
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        without_a_console_window(&mut command);
        let mut child = command.spawn().map_err(|error| not_started(self, &error))?;
        let said = child.stdout.take().expect("the worker's output is piped");
        let (send, lines) = channel();
        // The thread ends when the worker closes its output, which a worker
        // that exits or is killed always does.
        thread::spawn(move || pass_lines_on(said, &send));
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

/// On Windows a console program started by a window program opens a console
/// window of its own unless it is told not to.
#[cfg(windows)]
pub(crate) fn without_a_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    /// `CREATE_NO_WINDOW` from the Windows process creation flags.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn without_a_console_window(_command: &mut Command) {}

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

struct WorkerProcess {
    child: Child,
    lines: Receiver<String>,
    /// The worker's input. It closes when this process ends, even one
    /// that ends without running `drop`, and the worker stops when it does.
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
        // Killing a worker that has already ended fails, which is fine.
        let _ = self.child.kill();
    }
}

impl Drop for WorkerProcess {
    /// A worker never outlives whoever started it.
    fn drop(&mut self) {
        self.held_open = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
