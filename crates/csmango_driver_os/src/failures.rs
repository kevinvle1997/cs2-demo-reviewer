use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const OLD_FILE: &str = "failures.old.txt";

/// Past this the file starts over and the old one is kept beside it. A
/// panic with its backtrace is a few kilobytes, so this holds hundreds.
const FILE_LIMIT: u64 = 1024 * 1024;

/// Adds a failure's own words to the plain text file kept beside the log,
/// under a line that says when they were written and who by. A panic's text
/// and what the demo reader prints about a demo may name a file or a
/// player, so they are kept here and never in the log.
///
/// A panic hook calls this: it must not panic itself.
pub fn write_failure_down(file: &Path, from: &str, words: &str) {
    start_over_when_full(file);
    let at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let piece = format!("== at_ms={at_ms} {from} ==\n{}\n\n", words.trim_end());
    // Words that cannot be written have nowhere to be reported.
    let _unwritten = file
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| OpenOptions::new().create(true).append(true).open(file))
        .and_then(|mut out| out.write_all(piece.as_bytes()));
}

fn start_over_when_full(file: &Path) {
    let full = fs::metadata(file).is_ok_and(|facts| facts.len() > FILE_LIMIT);
    if full {
        // A file that cannot be moved keeps growing, which only costs disk.
        let _unmoved = fs::rename(file, file.with_file_name(OLD_FILE));
    }
}
