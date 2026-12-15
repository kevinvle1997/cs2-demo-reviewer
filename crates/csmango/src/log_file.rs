use std::fs::{self, OpenOptions};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use csmango_engine::{LogEvent, UnixMillis, write_log_line};

const LOG_FOLDER: &str = "logs";
const LOG_FILE: &str = "csmango.log";

/// Appends one line to the app's log. It blocks on the disk, so callers run
/// it off the UI thread.
pub(crate) fn append_log(data_folder: &Path, event: &LogEvent) {
    let folder = data_folder.join(LOG_FOLDER);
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

fn now() -> UnixMillis {
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    UnixMillis(u64::try_from(since_1970.as_millis()).unwrap_or(u64::MAX))
}
