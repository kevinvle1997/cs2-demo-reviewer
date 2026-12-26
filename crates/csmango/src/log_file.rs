use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use csmango_engine::{LogEvent, UnixMillis, write_log_line};

const LOG_FOLDER: &str = "logs";
const LOG_FILE: &str = "csmango.log";
const OLD_LOG_FILE: &str = "csmango.old.log";
const FAILURES_FILE: &str = "failures.txt";

/// Past this the log starts over and the old one is kept beside it, so the
/// two never hold more than twice this. A day of use logs well under a
/// megabyte; this keeps weeks of it for the performance report.
const LOG_FILE_LIMIT: u64 = 8 * 1024 * 1024;

pub(crate) fn log_file_of(data_folder: &Path) -> PathBuf {
    data_folder.join(LOG_FOLDER).join(LOG_FILE)
}

/// Where a failure's own words go: see `write_failure_down`.
pub(crate) fn failures_file_of(data_folder: &Path) -> PathBuf {
    data_folder.join(LOG_FOLDER).join(FAILURES_FILE)
}

/// Where the recorder writes down what each run asked of the PC.
pub(crate) fn log_folder_of(data_folder: &Path) -> PathBuf {
    data_folder.join(LOG_FOLDER)
}

pub(crate) fn append_log(data_folder: &Path, event: &LogEvent) {
    let folder = data_folder.join(LOG_FOLDER);
    start_over_when_full(&folder);
    // A log line that cannot be written has nowhere to be reported, and the
    // app works the same without it.
    let _unwritten = fs::create_dir_all(&folder)
        .and_then(|()| {
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(folder.join(LOG_FILE))
        })
        .and_then(|mut file| write_log_line(&mut file, now(), event));
}

fn start_over_when_full(folder: &Path) {
    let log = folder.join(LOG_FILE);
    let full = fs::metadata(&log).is_ok_and(|facts| facts.len() > LOG_FILE_LIMIT);
    if full {
        // A log that cannot be moved keeps growing, which only costs disk.
        let _unmoved = fs::rename(&log, folder.join(OLD_LOG_FILE));
    }
}

/// The old log and the current one, oldest line first.
pub(crate) fn read_log(data_folder: &Path) -> String {
    let folder = data_folder.join(LOG_FOLDER);
    let old = fs::read_to_string(folder.join(OLD_LOG_FILE)).unwrap_or_default();
    let current = fs::read_to_string(folder.join(LOG_FILE)).unwrap_or_default();
    old + &current
}

pub(crate) fn now() -> UnixMillis {
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    UnixMillis(u64::try_from(since_1970.as_millis()).unwrap_or(u64::MAX))
}
