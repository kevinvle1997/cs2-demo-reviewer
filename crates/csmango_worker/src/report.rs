use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use csmango_engine::{DriverBuild, LogEvent, Problem, UnixMillis, write_log_line};

use crate::parse::{Rejection, Summary};
use crate::{Console, sentence_for};

pub(crate) fn write_summary(
    console: &mut Console<'_>,
    path: &Path,
    summary: &Summary,
) -> io::Result<()> {
    let out = &mut console.out;
    let timings = summary.timings;
    let total_ms = timings.read_ms + timings.header_ms + timings.outline_ms;
    writeln!(out, "{}", file_name(path))?;
    writeln!(out, "  Map         {}", summary.header.map)?;
    writeln!(out, "  Game build  {}", summary.header.game_build.0)?;
    writeln!(out, "  Rounds      {}", summary.outline.rounds)?;
    writeln!(out, "  Players     {}", summary.outline.players.len())?;
    for player in &summary.outline.players {
        writeln!(out, "    {}  {}", player.steam_id.0, player.name)?;
    }
    writeln!(
        out,
        "  Timings     read {} ms, header {} ms, rounds and players {} ms, total {total_ms} ms",
        timings.read_ms, timings.header_ms, timings.outline_ms
    )?;
    write_log_line(console.err, now(), &summarized(summary))
}

fn summarized(summary: &Summary) -> LogEvent {
    LogEvent::DemoSummarized {
        demo_bytes: summary.demo_bytes,
        read_ms: summary.timings.read_ms,
        header_ms: summary.timings.header_ms,
        outline_ms: summary.timings.outline_ms,
        rounds: summary.outline.rounds,
        players: u8::try_from(summary.outline.players.len()).unwrap_or(u8::MAX),
    }
}

pub(crate) fn write_rejection(
    console: &mut Console<'_>,
    path: &Path,
    rejection: &Rejection,
) -> io::Result<()> {
    let err = &mut console.err;
    writeln!(
        err,
        "{}: {}",
        file_name(path),
        sentence_for(&rejection.problem)
    )?;
    write_said(*err, rejection.said.as_deref())?;
    let rejected = LogEvent::DemoRejected {
        demo_bytes: rejection.demo_bytes,
        problem: rejection.problem.clone(),
    };
    write_log_line(console.err, now(), &rejected)
}

pub(crate) fn write_said(err: &mut dyn Write, said: Option<&str>) -> io::Result<()> {
    match said {
        Some(said) => writeln!(err, "  diagnostics: {said}"),
        None => Ok(()),
    }
}

pub(crate) fn write_problem(err: &mut dyn Write, problem: &Problem) -> io::Result<()> {
    writeln!(err, "{}", sentence_for(problem))
}

pub(crate) fn write_driver_build(out: &mut dyn Write, build: &DriverBuild) -> io::Result<()> {
    writeln!(
        out,
        "Demo driver {}, demoparser2 at {}",
        build.driver_version, build.parser_commit
    )
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn now() -> UnixMillis {
    unix_millis(SystemTime::now())
}

pub(crate) fn unix_millis(time: SystemTime) -> UnixMillis {
    let since_1970 = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    UnixMillis(u64::try_from(since_1970.as_millis()).unwrap_or(u64::MAX))
}
