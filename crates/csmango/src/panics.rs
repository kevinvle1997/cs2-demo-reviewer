use std::backtrace::Backtrace;
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::thread;

use csmango_driver_os::{open_machine_driver, write_failure_down};
use csmango_engine::LogEvent;

use crate::build_identity::APP_VERSION;
use crate::log_file::{append_log, failures_file_of};

pub(crate) const STORE_THREAD: &str = "store";
/// How the name of every thread the store starts for long work begins.
pub(crate) const JOB_THREADS: &str = "job ";
const WINDOW_THREAD: &str = "main";

/// A release build has no console, so a panic's text went nowhere. From
/// here on it is written to the failures file, with one line in the log
/// that says when to look there. The hook that was there before still
/// runs, and prints for a build that has a console.
///
/// Called first in `main`: a panic before this is lost.
pub(crate) fn write_panics_down() {
    let data_folder = open_machine_driver().and_then(|machine| machine.data_folder());
    if let Ok(data_folder) = data_folder {
        write_panics_down_in(data_folder);
    }
}

fn write_panics_down_in(data_folder: PathBuf) {
    let printed = panic::take_hook();
    panic::set_hook(Box::new(move |panic| {
        write_down(panic, &data_folder);
        printed(panic);
    }));
}

/// Runs inside the panic hook, so nothing here may panic: a second panic
/// ends the program before the first is written.
fn write_down(panic: &PanicHookInfo<'_>, data_folder: &Path) {
    let thread = thread::current();
    let name = thread.name().unwrap_or("unnamed");
    let from = format!("{name} thread, build {APP_VERSION}");
    let words = format!("{panic}\n{}", how_it_got_there());
    write_failure_down(&failures_file_of(data_folder), &from, &words);
    let panicked = LogEvent::Panicked {
        thread: kind_of_thread(name),
        line: panic.location().map_or(0, panic::Location::line),
    };
    append_log(data_folder, &panicked);
}

/// The calls that led to the panic. A build whose symbols are not beside
/// it names none of them, and a list of unknowns is left out.
fn how_it_got_there() -> String {
    let trace = Backtrace::force_capture().to_string();
    if trace.contains("csmango") {
        trace
    } else {
        "No backtrace: this build's symbols are not beside it.".to_owned()
    }
}

fn kind_of_thread(name: &str) -> &'static str {
    if name == WINDOW_THREAD {
        "window"
    } else if name == STORE_THREAD {
        "store"
    } else if name.starts_with(JOB_THREADS) {
        "job"
    } else {
        "other"
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::{JOB_THREADS, write_panics_down_in};
    use crate::log_file::{failures_file_of, read_log};

    #[test]
    fn a_panic_is_written_down_in_its_own_words_with_one_line_in_the_log() {
        let data_folder =
            std::env::temp_dir().join(format!("csmango-panics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data_folder);
        write_panics_down_in(data_folder.clone());
        let panicking = thread::Builder::new()
            .name(format!("{JOB_THREADS}test"))
            .spawn(|| panic!("the words of this test's panic"))
            .expect("the PC can start one more thread");
        assert!(panicking.join().is_err(), "the thread panicked");
        let words = std::fs::read_to_string(failures_file_of(&data_folder))
            .expect("the failures file was written");
        assert!(
            words.contains("job test thread, build "),
            "the words are under a line that names the thread and the build, got: {words}"
        );
        assert!(
            words.contains("panics.rs") && words.contains("the words of this test's panic"),
            "where it panicked and what it said are kept, got: {words}"
        );
        assert!(
            words.contains("csmango::panics::"),
            "and so are the calls that led to it, by name, got: {words}"
        );
        let log = read_log(&data_folder);
        assert!(
            log.contains("\"event\":\"panicked\",\"thread\":\"job\""),
            "the log says a job thread panicked, got: {log}"
        );
        assert!(
            !log.contains("the words of this test's panic"),
            "the panic's own words stay out of the log, got: {log}"
        );
    }
}
