//! Demos given to a second CsMango while one is open: the second cannot
//! hold the library, so it leaves them in a folder the open one looks in.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::{StoreMessage, StoreRequest};
use crate::panics::JOB_THREADS;

/// In the data folder, beside the lock both apps take.
const HANDED_FOLDER: &str = "handed";

/// How long the second app waits for its window to ask for its demos:
/// the window asks as it opens, right after the store thread starts.
const WAIT_FOR_THE_WINDOW: Duration = Duration::from_millis(500);

/// How often the open app looks for handed demos: soon enough that the
/// user sees the demo arrive while the second window still says so.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Leaves the demos the second app's window asked to import for the open
/// app, and says how many there were.
pub(super) fn hand_over(data_folder: &Path, asked: &Receiver<StoreMessage>) -> usize {
    let demos = demos_asked(asked);
    if demos.is_empty() || write_handed(data_folder, &demos).is_err() {
        return 0;
    }
    demos.len()
}

fn demos_asked(asked: &Receiver<StoreMessage>) -> Vec<PathBuf> {
    let mut demos = Vec::new();
    loop {
        match asked.recv_timeout(WAIT_FOR_THE_WINDOW) {
            Ok(StoreMessage::Request(StoreRequest::ImportDemos(asked), _)) => demos.extend(asked),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return demos,
        }
    }
}

/// Written whole under another name and renamed, so the open app never
/// reads half a list.
fn write_handed(data_folder: &Path, demos: &[PathBuf]) -> std::io::Result<()> {
    let folder = data_folder.join(HANDED_FOLDER);
    std::fs::create_dir_all(&folder)?;
    let name = format!("{}", std::process::id());
    let arriving = folder.join(format!("{name}.new"));
    let lines: Vec<String> = demos
        .iter()
        .map(|demo| demo.display().to_string())
        .collect();
    std::fs::write(&arriving, lines.join("\n"))?;
    std::fs::rename(&arriving, folder.join(format!("{name}.txt")))
}

/// The demos left for this app, taken out of the folder.
pub(super) fn take_handed(data_folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(data_folder.join(HANDED_FOLDER)) else {
        return Vec::new();
    };
    let lists = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|ending| ending == "txt"));
    let mut demos = Vec::new();
    for list in lists {
        let Ok(text) = std::fs::read_to_string(&list) else {
            continue;
        };
        // A list that cannot be removed would be imported at every look.
        if std::fs::remove_file(&list).is_ok() {
            demos.extend(
                text.lines()
                    .filter(|line| !line.is_empty())
                    .map(PathBuf::from),
            );
        }
    }
    demos
}

pub(super) fn look_for_handed_demos(work: Sender<StoreMessage>, data_folder: PathBuf) {
    let look = move || {
        loop {
            let demos = take_handed(&data_folder);
            if !demos.is_empty() {
                let asked = StoreRequest::ImportDemos(demos);
                if work
                    .send(StoreMessage::Request(asked, Instant::now()))
                    .is_err()
                {
                    return;
                }
            }
            thread::sleep(LOOK_EVERY);
        }
    };
    thread::Builder::new()
        .name(format!("{JOB_THREADS}handed"))
        .spawn(look)
        .expect("the PC can start one more thread");
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc::channel;
    use std::time::Instant;

    use super::{StoreMessage, StoreRequest, hand_over, take_handed};

    #[test]
    fn demos_a_second_app_was_given_are_taken_once_by_the_open_one() {
        let data = std::env::temp_dir().join(format!("csmango-handed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let (window, asked) = channel();
        let demo = PathBuf::from("Downloads/faceit match.dem");
        let ask = StoreRequest::ImportDemos(vec![demo.clone()]);
        window
            .send(StoreMessage::Request(ask, Instant::now()))
            .expect("the window asks");
        assert_eq!(hand_over(&data, &asked), 1, "the one demo is handed over");
        assert_eq!(take_handed(&data), [demo], "the open app takes it");
        assert!(take_handed(&data).is_empty(), "and only once");
    }
}
