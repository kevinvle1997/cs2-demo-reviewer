//! An import as the app follows it: one worker line per stage, then one
//! that says how the demo ended. Sentences and log lines still go to `err`.

use std::cell::RefCell;
use std::io::{self, Write};
use std::path::Path;

use csmango_engine::{Problem, WorkerLine, worker_line_text};

use crate::Console;
use crate::import::{Opened, import};
use crate::import_report;
use crate::report;

/// Whether the demo is in the library now. Its last line is already written.
pub(crate) fn import_one(
    path: &Path,
    opened: &Opened,
    console: &mut Console<'_>,
) -> io::Result<bool> {
    // The engine reports a stage through a plain function, so the first
    // failure to write a line is kept here and returned after the import.
    let written = RefCell::new((&mut *console.out, Ok(())));
    let outcome = import(path, opened, &|stage| {
        let (out, result) = &mut *written.borrow_mut();
        if result.is_ok() {
            *result = write_line(*out, &WorkerLine::Stage { stage });
        }
    });
    written.into_inner().1?;
    match outcome {
        Ok(summary) => {
            let match_id = summary.imported.match_id;
            import_report::write_log(console.err, &summary)?;
            write_line(console.out, &WorkerLine::Imported { match_id })?;
            Ok(true)
        }
        Err(rejection) => {
            report::write_rejection(console, path, &rejection)?;
            write_failed(console.out, &rejection.problem)?;
            Ok(false)
        }
    }
}

pub(crate) fn write_failed(out: &mut dyn Write, problem: &Problem) -> io::Result<()> {
    let problem = problem.clone();
    write_line(out, &WorkerLine::Failed { problem })
}

/// Each line is flushed as it is written: the app is waiting on the other
/// end of a pipe, and a line held back looks like a worker that hangs.
pub(crate) fn write_line(out: &mut dyn Write, line: &WorkerLine) -> io::Result<()> {
    writeln!(out, "{}", worker_line_text(line))?;
    out.flush()
}
