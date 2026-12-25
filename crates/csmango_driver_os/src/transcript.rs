//! Writing a recorder's run down, and answering a run from one written
//! down. What a transcript holds and how it is spelled is the engine's
//! (`RunTranscript`); here are the two PCs that make and use one, and the
//! files they are kept in.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use csmango_engine::{PlayerFact, RunAnswer, RunHead, RunLine, RunNames, RunTranscript};

use crate::hlae_script::player_lines;
use crate::pc::{Answer, Ask, Call, Pc, text};

/// How many runs stay written down, and as many tries that ended before
/// the game was started. A try is a few lines. A run is a few dozen
/// kilobytes, and a few hundred with every clip filled.
const TRANSCRIPTS_KEPT: usize = 5;
const RUN_START: &str = "recorder-run-";
const TRY_START: &str = "recorder-try-";
const TRANSCRIPT_ENDING: &str = ".jsonl";

fn line_of(ask: &Ask, answer: Answer) -> RunLine {
    RunLine {
        call: format!("{:?}", ask.call),
        with: ask.with.clone(),
        answer: match answer {
            Ok(words) => RunAnswer::Answer(words),
            Err(why) => RunAnswer::Failed(why),
        },
    }
}

fn answer_of(line: RunLine) -> Answer {
    match line.answer {
        RunAnswer::Answer(words) => Ok(words),
        RunAnswer::Failed(why) => Err(why),
    }
}

const NOT_ITS_JOB: &str = "line 1: the run was given another job, other places or another limit than the transcript holds";

/// A line as a message shows it where it parts from another: its call,
/// and the first line of its words that the other does not have there.
/// A script file is one word of many lines.
fn shown(line: Option<&RunLine>, other: Option<&RunLine>) -> String {
    let parts = |line: Option<&RunLine>| -> Vec<String> {
        let words = line.map(|line| line.with.as_slice()).unwrap_or_default();
        let lines = words.iter().flat_map(|word| word.split('\n'));
        lines.map(|part| part.replace('\\', "/")).collect()
    };
    let Some(line) = line else {
        return "nothing more".to_owned();
    };
    let (mine, theirs) = (parts(Some(line)), parts(other));
    let parted = (0..mine.len()).find(|&at| mine.get(at) != theirs.get(at));
    let part = parted.and_then(|at| mine.get(at)).or(mine.first());
    format!("{} {:?}", line.call, part.map_or("", String::as_str))
}

/// Where a run written down again is not the transcript it was replayed
/// from: the first line they part at, which is where the run's code has
/// stopped doing what it did when the transcript was made.
pub(crate) fn difference(written: &RunTranscript, replayed: &RunTranscript) -> Option<String> {
    let line = written.first_difference(replayed)?;
    let Some(at) = line.checked_sub(2) else {
        return Some(NOT_ITS_JOB.to_owned());
    };
    let (mine, theirs) = (written.lines.get(at), replayed.lines.get(at));
    let (asked, held) = (shown(mine, theirs), shown(theirs, mine));
    Some(format!(
        "line {line}: the run asked {asked} where the transcript holds {held}"
    ))
}

/// A PC whose every ask and answer is kept, to be written down at the
/// run's end.
pub(crate) struct Noting<P> {
    pc: P,
    asked: RefCell<Vec<RunLine>>,
    folders: RefCell<Vec<(String, String)>>,
}

impl<P: Pc> Noting<P> {
    pub(crate) fn over(pc: P) -> Self {
        Self {
            pc,
            asked: RefCell::new(Vec::new()),
            folders: RefCell::new(Vec::new()),
        }
    }

    /// The run so far, under `head`, with every folder and player it
    /// learned written by name.
    pub(crate) fn written(&self, head: RunHead, players: &[PlayerFact]) -> RunTranscript {
        let names = RunNames::of(self.folders.borrow().clone(), player_lines(players));
        let lines = self.asked.borrow().clone().into_iter();
        RunTranscript {
            head: head.named(&names),
            lines: lines.map(|line| line.named(&names)).collect(),
        }
    }
}

impl<P: Pc> Pc for Noting<P> {
    fn ask(&self, ask: &Ask) -> Answer {
        let answer = self.pc.ask(ask);
        self.asked.borrow_mut().push(line_of(ask, answer.clone()));
        answer
    }

    fn names(&self, name: &str, folder: &Path) {
        let named = (name.to_owned(), text(folder));
        self.folders.borrow_mut().push(named);
    }
}

/// A PC that answers from a transcript, line by line. Only the kind of
/// each ask is looked at here: a folder can get its name after a run
/// has asked for it, so the words are compared once the run has ended
/// and is written down again (`difference`). A run that asks another
/// kind of thing than the next line gets no more answers.
pub(crate) struct Replayed {
    left: RefCell<VecDeque<RunLine>>,
}

impl Replayed {
    pub(crate) fn of(lines: &[RunLine]) -> Self {
        Self {
            left: RefCell::new(lines.iter().cloned().collect()),
        }
    }
}

impl Pc for Replayed {
    fn ask(&self, ask: &Ask) -> Answer {
        let mut left = self.left.borrow_mut();
        let call = format!("{:?}", ask.call);
        match left.pop_front().filter(|next| next.call == call) {
            Some(next) => answer_of(next),
            None => {
                left.clear();
                Err("the transcript does not hold this".to_owned())
            }
        }
    }
}

/// Writes a run down beside the log and removes all but the newest few
/// of its kind: a try that ended before the game was started must not
/// push a whole run out. A run that cannot be written down is still a
/// run: nothing is said.
pub(crate) fn keep(folder: &Path, transcript: &RunTranscript) {
    let start_call = format!("{:?}", Call::Start);
    let whole = transcript.lines.iter().any(|line| line.call == start_call);
    let start = if whole { RUN_START } else { TRY_START };
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let millis = now.map_or(0, |since| since.as_millis());
    let _ = fs::create_dir_all(folder);
    let file = folder.join(format!("{start}{millis}{TRANSCRIPT_ENDING}"));
    let _ = fs::write(file, transcript.text());
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let is_one = |file: &PathBuf| {
        let name = file.file_name().and_then(OsStr::to_str);
        name.is_some_and(|name| name.starts_with(start) && name.ends_with(TRANSCRIPT_ENDING))
    };
    let mut kept: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    kept.retain(is_one);
    // The name holds the time, so by name is oldest first.
    kept.sort();
    let older = kept.len().saturating_sub(TRANSCRIPTS_KEPT);
    for file in kept.iter().take(older) {
        let _ = fs::remove_file(file);
    }
}
