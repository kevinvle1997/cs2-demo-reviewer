use std::cell::RefCell;
use std::io::{self, Write};
use std::time::Instant;

use csmango_engine::{
    Analysis, CatchUpOutcome, Failed, ImportDrivers, ImportFilter, LogEvent, MatchId, Problem,
    WorkerLine, catch_up_match, write_log_line,
};

use crate::import::Opened;
use crate::import_report::{counted, imported, millis};
use crate::lines::{write_failed, write_line};
use crate::report::{now, write_said};
use crate::{Console, sentence_for};

pub(crate) struct CatchUpRun<'a> {
    pub(crate) opened: &'a Opened,
    pub(crate) lines: bool,
}

struct CaughtUp<'a> {
    match_id: MatchId,
    outcome: &'a CatchUpOutcome,
}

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
    match caught_up_with_stages(match_id, run, console.out)? {
        Ok(outcome) => {
            let caught_up = CaughtUp {
                match_id,
                outcome: &outcome,
            };
            write_outcome(console, &caught_up, lines)?;
            Ok(true)
        }
        Err(failed) => {
            writeln!(console.err, "{item}: {}", sentence_for(&failed.problem))?;
            write_said(console.err, failed.said.as_deref())?;
            if lines {
                write_failed(console.out, &failed.problem)?;
            }
            Ok(false)
        }
    }
}

fn caught_up_with_stages(
    match_id: MatchId,
    run: &CatchUpRun<'_>,
    out: &mut dyn Write,
) -> io::Result<Result<CatchUpOutcome, Failed>> {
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
        // A match already stored is caught up whatever is skipped now.
        filter: ImportFilter::default(),
        record: None,
    };
    let caught_up = catch_up_match(match_id, &drivers);
    written.into_inner().1?;
    Ok(caught_up)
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
        let caught_up = WorkerLine::Imported {
            match_id,
            already_there: false,
        };
        return write_line(console.out, &caught_up);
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
        rules_failed: counted(&analysis.rules_failed),
        read_ms: millis(analysis.read),
        analyze_ms: millis(analysis.analyze),
        write_ms: millis(analysis.write),
        check_ms: millis(analysis.check),
    }
}
