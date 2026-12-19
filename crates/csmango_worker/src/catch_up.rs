//! Catching stored matches up: as sentences for a person, or as worker
//! lines for the app, the same lines an import prints.

use std::cell::RefCell;
use std::io::{self, Write};
use std::time::Instant;

use csmango_engine::{
    Analysis, CatchUpOutcome, ImportDrivers, LogEvent, MatchId, Problem, WorkerLine,
    catch_up_match, write_log_line,
};

use crate::import::Opened;
use crate::import_report::{imported, millis};
use crate::lines::{write_failed, write_line};
use crate::report::{now, write_diagnostics};
use crate::{Console, sentence_for};

/// One catch-up command line's drivers, and whether it prints worker lines.
pub(crate) struct CatchUpRun<'a> {
    pub(crate) opened: &'a Opened,
    pub(crate) lines: bool,
}

/// One match caught up, and how.
struct CaughtUp<'a> {
    match_id: MatchId,
    outcome: &'a CatchUpOutcome,
}

/// Whether the match is current now. What it did is already written.
pub(crate) fn catch_up_one(
    item: &str,
    run: &CatchUpRun<'_>,
    console: &mut Console<'_>,
) -> io::Result<bool> {
    let lines = run.lines;
    let Some(match_id) = MatchId::from_hex(item) else {
        writeln!(console.err, "{item}: not a match ID")?;
        if lines {
            write_failed(console.out, &Problem::StoredMatchDamaged)?;
        }
        return Ok(false);
    };
    let Attempt {
        caught_up,
        diagnostics,
    } = caught_up_with_stages(match_id, run, console.out)?;
    match caught_up {
        Ok(outcome) => {
            let caught_up = CaughtUp {
                match_id,
                outcome: &outcome,
            };
            write_outcome(console, &caught_up, lines)?;
            Ok(true)
        }
        Err(problem) => {
            writeln!(console.err, "{item}: {}", sentence_for(&problem))?;
            write_diagnostics(console.err, &diagnostics)?;
            if lines {
                write_failed(console.out, &problem)?;
            }
            Ok(false)
        }
    }
}

/// Catches the match up. With worker lines on, each stage is written as
/// it starts; the first failure to write one is returned after the run.
fn caught_up_with_stages(
    match_id: MatchId,
    run: &CatchUpRun<'_>,
    out: &mut dyn Write,
) -> io::Result<Attempt> {
    let mut diagnostics = Vec::new();
    let CatchUpRun { opened, lines } = *run;
    let written = RefCell::new((out, Ok(())));
    let started = Instant::now();
    let drivers = ImportDrivers {
        demo: opened.demo.as_ref(),
        store: opened.store(),
        now: &|| started.elapsed(),
        stage: &|stage| {
            let (out, result) = &mut *written.borrow_mut();
            if lines && result.is_ok() {
                *result = write_line(*out, &WorkerLine::Stage { stage });
            }
        },
        tuning: &opened.tuning,
    };
    let caught_up = catch_up_match(match_id, &drivers, &mut diagnostics);
    written.into_inner().1?;
    Ok(Attempt {
        caught_up,
        diagnostics,
    })
}

/// How a catch-up went, with what the system said along the way.
struct Attempt {
    caught_up: Result<CatchUpOutcome, Problem>,
    diagnostics: Vec<String>,
}

fn write_outcome(
    console: &mut Console<'_>,
    caught_up: &CaughtUp<'_>,
    lines: bool,
) -> io::Result<()> {
    let CaughtUp { match_id, outcome } = *caught_up;
    let event = match outcome {
        CatchUpOutcome::AlreadyCurrent => LogEvent::MatchAlreadyCurrent,
        CatchUpOutcome::Analyzed(analysis) => analyzed_again(analysis),
        CatchUpOutcome::Decoded { demo_bytes, report } => imported(*demo_bytes, 0, report),
    };
    write_log_line(console.err, now(), &event)?;
    if lines {
        return write_line(console.out, &WorkerLine::Imported { match_id });
    }
    writeln!(console.out, "{}", match_id.hex())?;
    writeln!(console.out, "  {}", outcome_sentence(outcome))
}

fn outcome_sentence(outcome: &CatchUpOutcome) -> String {
    match outcome {
        CatchUpOutcome::AlreadyCurrent => {
            "Already current for this build and these thresholds. Nothing was done.".to_owned()
        }
        CatchUpOutcome::Analyzed(analysis) => format!(
            "Rules ran again over the stored tables: {} flags. Read {} ms, rules {} ms, write {} ms, check {} ms.",
            analysis.findings,
            millis(analysis.read),
            millis(analysis.analyze),
            millis(analysis.write),
            millis(analysis.check)
        ),
        CatchUpOutcome::Decoded { report, .. } => format!(
            "Decoded again from the stored demo: {} rounds, {} flags. Decode {} ms, rules {} ms.",
            report.rounds,
            report.findings,
            millis(report.times.decode),
            millis(report.times.analyze)
        ),
    }
}

fn analyzed_again(analysis: &Analysis) -> LogEvent {
    LogEvent::MatchAnalyzedAgain {
        findings: analysis.findings,
        read_ms: millis(analysis.read),
        analyze_ms: millis(analysis.analyze),
        write_ms: millis(analysis.write),
        check_ms: millis(analysis.check),
    }
}
