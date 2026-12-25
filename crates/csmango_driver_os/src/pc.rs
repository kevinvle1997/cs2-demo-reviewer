//! What the recorder asks of the PC, through one door: every program it
//! runs, every file it reads, writes or moves, and every wait. On the
//! user's PC the door is `ThisPc`. A run can be written down as it goes
//! (`transcript::Noting`) and a test can answer from such a writing
//! (`transcript::Replayed`), so the run's code meets a real PC's answers
//! where there is no Steam, HLAE or CS2.

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use crate::job::ends_with_the_app;
use crate::worker::without_a_console_window;

/// How many folders below the one asked for its files are listed. A take's
/// clip lies no deeper under the take's folder.
const LISTED_DEPTH: u8 = 3;
const NOT_ASKED_SO: &str = "the PC is not asked this way";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    Said,
    LinesOf,
    SizeOf,
    FilesUnder,
    Write,
    MakeFolder,
    Rename,
    Remove,
    Start,
    Started,
    Wait,
    Waited,
    Ffmpeg,
}

/// One thing asked of the PC, in words: a transcript holds them as they
/// are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ask {
    pub(crate) call: Call,
    pub(crate) with: Vec<String>,
}

impl Ask {
    fn of<Word: Into<String>>(call: Call, with: impl IntoIterator<Item = Word>) -> Self {
        Self {
            call,
            with: with.into_iter().map(Into::into).collect(),
        }
    }
}

/// The PC's words, or the words of why it could not.
pub(crate) type Answer = Result<Vec<String>, String>;

pub(crate) struct FfmpegRun {
    pub(crate) success: bool,
    /// What it wrote to its error output, which is where FFmpeg talks.
    pub(crate) said: String,
}

/// What became of the program a run started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Started {
    Running,
    Ended(Option<i32>),
    Unknown,
}

/// The arguments and the variables a program is started with.
pub(crate) type Launch<'a> = (&'a [OsString], &'a [(&'static str, OsString)]);

pub(crate) fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn first(answer: Answer) -> Option<String> {
    answer.ok()?.into_iter().next()
}

const NOTHING: [&str; 0] = [];

pub(crate) trait Pc {
    fn ask(&self, ask: &Ask) -> Answer;

    /// A folder the run has learned. A transcript writes `name` in its
    /// place, so that it holds no path of the user's.
    fn names(&self, _name: &str, _folder: &Path) {}

    /// What a program prints. `None` when it cannot be started.
    fn said(&self, program: &str, arguments: &[&str]) -> Option<String> {
        let with = std::iter::once(program).chain(arguments.iter().copied());
        first(self.ask(&Ask::of(Call::Said, with)))
    }

    /// The lines of a text file that hold a word, and no others: a run
    /// reads its few lines out of files that say more about the user's PC
    /// than a transcript should.
    fn lines_of(&self, file: &Path, holding: &str) -> Option<String> {
        first(self.ask(&Ask::of(Call::LinesOf, [text(file), holding.to_owned()])))
    }

    /// `None` for what is not a file.
    fn size_of(&self, file: &Path) -> Option<u64> {
        first(self.ask(&Ask::of(Call::SizeOf, [text(file)])))?
            .parse()
            .ok()
    }

    fn files_under(&self, folder: &Path) -> Vec<(PathBuf, u64)> {
        let listed = self.ask(&Ask::of(Call::FilesUnder, [text(folder)]));
        let file = |[file, bytes]: &[String; 2]| Some((PathBuf::from(file), bytes.parse().ok()?));
        let listed = listed.unwrap_or_default();
        listed.as_chunks().0.iter().filter_map(file).collect()
    }

    /// Writes a file, and makes the folder it is in.
    fn write(&self, file: &Path, words: &str) -> Result<(), String> {
        let ask = Ask::of(Call::Write, [text(file), words.to_owned()]);
        self.ask(&ask).map(drop)
    }

    fn make_folder(&self, folder: &Path) -> Result<(), String> {
        self.ask(&Ask::of(Call::MakeFolder, [text(folder)]))
            .map(drop)
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), String> {
        self.ask(&Ask::of(Call::Rename, [text(from), text(to)]))
            .map(drop)
    }

    /// Removes a file, or a folder and all in it. One that is not there
    /// is removed already.
    fn remove(&self, place: &Path) {
        let _ = self.ask(&Ask::of(Call::Remove, [text(place)]));
    }

    /// Starts a program and does not wait for it.
    fn start(&self, program: &Path, (arguments, variables): Launch<'_>) -> Result<(), String> {
        let variable =
            |(name, value): &(&str, OsString)| format!("{name}={}", text(value.as_ref()));
        let command = arguments.iter().map(|word| text(word.as_ref()));
        // An empty word parts the variables from the command.
        let with = variables
            .iter()
            .map(variable)
            .chain([String::new(), text(program)]);
        self.ask(&Ask::of(Call::Start, with.chain(command)))
            .map(drop)
    }

    fn started(&self) -> Started {
        match self.ask(&Ask::of(Call::Started, NOTHING)) {
            Ok(code) => code
                .first()
                .map_or(Started::Running, |code| Started::Ended(code.parse().ok())),
            Err(_) => Started::Unknown,
        }
    }

    fn wait(&self, how_long: Duration) {
        let _ = self.ask(&Ask::of(Call::Wait, [how_long.as_millis().to_string()]));
    }

    /// How long this PC has been open to the run. `None` from one that
    /// has stopped answering.
    fn waited(&self) -> Option<Duration> {
        let millis = first(self.ask(&Ask::of(Call::Waited, NOTHING)))?;
        Some(Duration::from_millis(millis.parse().ok()?))
    }

    /// Runs FFmpeg to its end, or stops it at the limit.
    fn ffmpeg(
        &self,
        (program, arguments): (&Path, &[String]),
        limit: Duration,
    ) -> Result<FfmpegRun, String> {
        let with = [limit.as_millis().to_string(), text(program)];
        let answer = self.ask(&Ask::of(
            Call::Ffmpeg,
            with.into_iter().chain(arguments.iter().cloned()),
        ))?;
        match answer.as_slice() {
            [success, said] => Ok(FfmpegRun {
                success: success == "true",
                said: said.clone(),
            }),
            _ => Err(NOT_ASKED_SO.to_owned()),
        }
    }
}

/// The PC the app runs on.
pub(crate) struct ThisPc {
    opened: Instant,
    /// The program a run started, kept so that its end can be asked for.
    started: RefCell<Option<Child>>,
}

impl ThisPc {
    pub(crate) fn open() -> Self {
        Self {
            opened: Instant::now(),
            started: RefCell::new(None),
        }
    }

    fn start(&self, with: &[String]) -> Answer {
        let mut parts = with.splitn(2, String::is_empty);
        let (Some(variables), Some([program, arguments @ ..])) = (parts.next(), parts.next())
        else {
            return Err(NOT_ASKED_SO.to_owned());
        };
        let mut command = Command::new(program);
        command.args(arguments);
        command.envs(
            variables
                .iter()
                .filter_map(|variable| variable.split_once('=')),
        );
        let child = command.spawn().map_err(words)?;
        self.started.replace(Some(child));
        Ok(Vec::new())
    }

    fn started(&self) -> Answer {
        let mut started = self.started.borrow_mut();
        let child = started.as_mut().ok_or("nothing was started")?;
        let ended = child.try_wait().map_err(words)?;
        // A program that was stopped from outside ends with no code.
        let code = |ended: ExitStatus| {
            ended
                .code()
                .map_or_else(String::new, |code| code.to_string())
        };
        Ok(ended.map(code).into_iter().collect())
    }
}

impl Pc for ThisPc {
    fn ask(&self, ask: &Ask) -> Answer {
        match (ask.call, ask.with.as_slice()) {
            (Call::Said, [program, arguments @ ..]) => said(program, arguments),
            (Call::LinesOf, [file, holding]) => lines_of(Path::new(file), holding),
            (Call::SizeOf, [file]) => size_of(Path::new(file)),
            (Call::FilesUnder, [folder]) => {
                Ok(listed(files_under(Path::new(folder), LISTED_DEPTH)))
            }
            (Call::Write, [file, text]) => write(Path::new(file), text),
            (Call::MakeFolder, [folder]) => fs::create_dir_all(folder).map(none).map_err(words),
            (Call::Rename, [from, to]) => fs::rename(from, to).map(none).map_err(words),
            (Call::Remove, [place]) => Ok(remove(Path::new(place))),
            (Call::Start, with) => self.start(with),
            (Call::Started, []) => self.started(),
            (Call::Wait, [millis]) => wait(millis),
            (Call::Waited, []) => Ok(one(self.opened.elapsed().as_millis().to_string())),
            (Call::Ffmpeg, [limit, program, arguments @ ..]) => ffmpeg(limit, (program, arguments)),
            _ => Err(NOT_ASKED_SO.to_owned()),
        }
    }
}

fn words(error: std::io::Error) -> String {
    error.to_string()
}

fn one(word: String) -> Vec<String> {
    vec![word]
}

fn none((): ()) -> Vec<String> {
    Vec::new()
}

fn said(program: &str, arguments: &[String]) -> Answer {
    let mut command = Command::new(program);
    command.args(arguments);
    without_a_console_window(&mut command);
    let output = command.output().map_err(words)?;
    Ok(one(String::from_utf8_lossy(&output.stdout).into_owned()))
}

fn lines_of(file: &Path, holding: &str) -> Answer {
    let text = fs::read_to_string(file).map_err(words)?;
    let lines: Vec<&str> = text.lines().filter(|line| line.contains(holding)).collect();
    Ok(one(lines.join("\n")))
}

fn size_of(file: &Path) -> Answer {
    let found = fs::metadata(file).map_err(words)?;
    if !found.is_file() {
        return Err("not a file".to_owned());
    }
    Ok(one(found.len().to_string()))
}

fn files_under(folder: &Path, depth: u8) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let Ok(found) = entry.metadata() else {
            continue;
        };
        let deeper = depth.checked_sub(1).filter(|_| found.is_dir());
        if found.is_file() {
            files.push((entry.path(), found.len()));
        } else if let Some(deeper) = deeper {
            files.extend(files_under(&entry.path(), deeper));
        }
    }
    files.sort();
    files
}

fn listed(files: Vec<(PathBuf, u64)>) -> Vec<String> {
    let both = |(file, bytes): (PathBuf, u64)| [text(&file), bytes.to_string()];
    files.into_iter().flat_map(both).collect()
}

fn write(file: &Path, text: &str) -> Answer {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(words)?;
    }
    fs::write(file, text).map(none).map_err(words)
}

fn remove(place: &Path) -> Vec<String> {
    let _ = if place.is_dir() {
        fs::remove_dir_all(place)
    } else {
        fs::remove_file(place)
    };
    Vec::new()
}

fn wait(millis: &str) -> Answer {
    let millis = millis.parse().map_err(|_| NOT_ASKED_SO.to_owned())?;
    thread::sleep(Duration::from_millis(millis));
    Ok(Vec::new())
}

fn ffmpeg(limit: &str, (program, arguments): (&str, &[String])) -> Answer {
    let limit = limit.parse().map_err(|_| NOT_ASKED_SO.to_owned())?;
    let mut command = Command::new(program);
    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    without_a_console_window(&mut command);
    let mut child = command.spawn().map_err(words)?;
    ends_with_the_app(&child);
    let said = said_within(&mut child, Duration::from_millis(limit))?;
    let ended = child.wait().map_err(words)?;
    Ok(vec![ended.success().to_string(), said])
}

/// What a program writes to its error output until it closes it, which it
/// does as it ends. One that has not by the limit is stopped: a clip is
/// seconds long, and an FFmpeg that hangs on one would hold every later
/// recording back.
fn said_within(child: &mut Child, limit: Duration) -> Result<String, String> {
    let output = child.stderr.take();
    let (send, said) = channel();
    thread::spawn(move || {
        let mut written = Vec::new();
        if let Some(mut output) = output {
            let _ = output.read_to_end(&mut written);
        }
        let _ = send.send(String::from_utf8_lossy(&written).into_owned());
    });
    said.recv_timeout(limit).map_err(|_| {
        let _ = child.kill();
        let _ = child.wait();
        format!("no end within {} s", limit.as_secs())
    })
}
