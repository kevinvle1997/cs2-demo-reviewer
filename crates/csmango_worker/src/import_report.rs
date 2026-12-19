use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use csmango_engine::{Bytes, ImportOutcome, ImportReport, LogEvent, write_log_line};

use crate::Console;
use crate::import::{ImportSummary, ReadBack};
use crate::report::{file_name, now};

pub(crate) fn write_import(
    console: &mut Console<'_>,
    path: &Path,
    summary: &ImportSummary,
) -> io::Result<()> {
    let out = &mut console.out;
    writeln!(out, "{}", file_name(path))?;
    writeln!(out, "  Match       {}", summary.imported.match_id.hex())?;
    match &summary.imported.outcome {
        ImportOutcome::AlreadyCurrent => write_already_current(console, summary),
        ImportOutcome::Stored(report) => write_stored(console, summary, report),
    }
}

/// The log line alone, for an import whose summary nobody reads.
pub(crate) fn write_log(err: &mut dyn Write, summary: &ImportSummary) -> io::Result<()> {
    let event = match &summary.imported.outcome {
        ImportOutcome::AlreadyCurrent => LogEvent::DemoAlreadyImported {
            demo_bytes: summary.demo_bytes,
        },
        ImportOutcome::Stored(report) => imported(summary.demo_bytes, summary.read_ms, report),
    };
    write_log_line(err, now(), &event)
}

fn write_already_current(console: &mut Console<'_>, summary: &ImportSummary) -> io::Result<()> {
    writeln!(
        console.out,
        "  Already in the library, decoded by this build. Nothing was done."
    )?;
    let skipped = LogEvent::DemoAlreadyImported {
        demo_bytes: summary.demo_bytes,
    };
    write_log_line(console.err, now(), &skipped)
}

fn write_stored(
    console: &mut Console<'_>,
    summary: &ImportSummary,
    report: &ImportReport,
) -> io::Result<()> {
    let out = &mut console.out;
    let demo = Bytes(summary.demo_bytes);
    writeln!(out, "  Map         {}", report.map)?;
    writeln!(out, "  Game build  {}", report.game_build.0)?;
    writeln!(
        out,
        "  Stored      {} rounds, {} players, {} kills, {} tick rows, {} flags",
        report.rounds, report.players, report.kills, report.tick_rows, report.findings
    )?;
    writeln!(
        out,
        "  Demo        {}, kept as {} ({}){}",
        megabytes(demo),
        megabytes(report.demo.size),
        share(report.demo.size, demo),
        if report.demo.already_stored {
            ", which the library already held"
        } else {
            ""
        }
    )?;
    writeln!(
        out,
        "  Tables      {} ({} of the demo)",
        megabytes(report.bundle),
        share(report.bundle, demo)
    )?;
    write_timings(*out, summary, report)?;
    write_log_line(
        console.err,
        now(),
        &imported(summary.demo_bytes, summary.read_ms, report),
    )
}

fn write_timings(
    out: &mut dyn Write,
    summary: &ImportSummary,
    report: &ImportReport,
) -> io::Result<()> {
    let times = report.times;
    let total = Duration::from_millis(u64::from(summary.read_ms))
        + times.store
        + times.decode
        + times.analyze
        + times.write
        + times.check;
    writeln!(
        out,
        "  Timings     read {} ms, store {} ms, decode {} ms, rules {} ms, write {} ms, check {} ms, total {} ms",
        summary.read_ms,
        millis(times.store),
        millis(times.decode),
        millis(times.analyze),
        millis(times.write),
        millis(times.check),
        millis(total)
    )?;
    let Some(ReadBack {
        first_round,
        whole_match,
    }) = summary.read_back
    else {
        return Ok(());
    };
    writeln!(
        out,
        "  Read back   round 1 in {:.1} ms, the whole match in {:.1} ms",
        first_round.as_secs_f64() * 1000.0,
        whole_match.as_secs_f64() * 1000.0
    )
}

/// `read_ms` is how long reading the demo file took.
pub(crate) fn imported(demo_bytes: u64, read_ms: u32, report: &ImportReport) -> LogEvent {
    LogEvent::DemoImported {
        demo_bytes,
        stored_bytes: report.demo.size.0,
        bundle_bytes: report.bundle.0,
        demo_was_stored: report.demo.already_stored,
        rounds: report.rounds,
        players: report.players,
        kills: report.kills,
        read_ms,
        store_ms: millis(report.times.store),
        decode_ms: millis(report.times.decode),
        analyze_ms: millis(report.times.analyze),
        findings: report.findings,
        write_ms: millis(report.times.write),
        check_ms: millis(report.times.check),
    }
}

pub(crate) fn millis(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}

/// To one decimal place, which is as much as a size on disk says.
fn megabytes(size: Bytes) -> String {
    format!("{:.1} MB", size.0 as f64 / Bytes::MEGABYTE as f64)
}

fn share(part: Bytes, whole: Bytes) -> String {
    if whole.0 == 0 {
        return "0%".to_owned();
    }
    format!("{:.1}%", part.0 as f64 * 100.0 / whole.0 as f64)
}
