use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use csmango_engine::{LogEvent, perf_report, perf_report_file_name, write_perf_report};

use crate::log_file::{append_log, now, read_log};

pub(crate) const REPORTS_FOLDER: &str = "reports";

/// Always the newest report, so whoever reads them knows where to start.
const LATEST_REPORT: &str = "latest.md";

const REPORT_PREFIX: &str = "perf-";

/// About two months of daily use; the oldest go first.
const REPORTS_KEPT: usize = 60;

/// Writes a report of everything logged since the last one. `None` when
/// nothing was.
pub(crate) fn write_report(data_folder: &Path) -> io::Result<Option<PathBuf>> {
    let report = perf_report(&read_log(data_folder));
    if report.is_empty() {
        return Ok(None);
    }
    let mut text = String::new();
    write_perf_report(&mut text, &report).expect("writing to a String cannot fail");
    let folder = data_folder.join(REPORTS_FOLDER);
    fs::create_dir_all(&folder)?;
    let file = folder.join(perf_report_file_name(now()));
    fs::write(&file, &text)?;
    fs::write(folder.join(LATEST_REPORT), &text)?;
    append_log(
        data_folder,
        &LogEvent::ReportWritten {
            lines_read: report.lines_read(),
            lines_unread: report.lines_unread(),
        },
    );
    forget_old_reports(&folder);
    Ok(Some(file))
}

fn forget_old_reports(folder: &Path) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut reports: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(REPORT_PREFIX))
        })
        .collect();
    // The names sort by when they were written.
    reports.sort();
    let too_many = reports.len().saturating_sub(REPORTS_KEPT);
    for old in &reports[..too_many] {
        // One left over is tried again after the next report.
        let _kept = fs::remove_file(old);
    }
}
