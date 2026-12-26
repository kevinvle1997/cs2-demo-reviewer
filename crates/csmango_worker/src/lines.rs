use std::cell::RefCell;
use std::io::{self, Write};
use std::path::Path;

use csmango_engine::{ImportOutcome, Problem, WorkerLine, worker_line_text};

use crate::Console;
use crate::import::{Opened, import};
use crate::import_report;
use crate::report;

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
            let already_there = summary.imported.outcome == ImportOutcome::AlreadyCurrent;
            import_report::write_log(console.err, &summary)?;
            let imported = WorkerLine::Imported {
                match_id,
                already_there,
            };
            write_line(console.out, &imported)?;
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

pub(crate) fn write_line(out: &mut dyn Write, line: &WorkerLine) -> io::Result<()> {
    writeln!(out, "{}", worker_line_text(line))?;
    out.flush()
}
