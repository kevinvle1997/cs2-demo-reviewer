use std::io::{self, Write};

use serde::{Deserialize, Serialize};
use strum::EnumIter;

use crate::frames::Redraw;
use crate::problem::Problem;

/// Every line the app or the worker can log. A field is a number, a bool or
/// one of our enums, never free text, so nothing the user owns (a path, a
/// player name, a Steam ID) can reach a log.
#[derive(Clone, Debug, PartialEq, Serialize, EnumIter)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum LogEvent {
    MachineRead {
        threads: u16,
        memory_total_mb: u64,
        memory_free_mb: u64,
        disk_free_mb: u64,
        workers_in_use: u16,
        workers_idle: u16,
    },
    DemoSummarized {
        demo_bytes: u64,
        read_ms: u32,
        header_ms: u32,
        outline_ms: u32,
        rounds: u16,
        players: u8,
    },
    DemoRejected {
        demo_bytes: u64,
        problem: Problem,
    },
    DemoImported {
        demo_bytes: u64,
        stored_bytes: u64,
        bundle_bytes: u64,
        demo_was_stored: bool,
        rounds: u16,
        players: u8,
        kills: u32,
        read_ms: u32,
        store_ms: u32,
        decode_ms: u32,
        analyze_ms: u32,
        findings: u32,
        write_ms: u32,
        check_ms: u32,
    },
    DemoAlreadyImported {
        demo_bytes: u64,
    },
    /// A stored match's rules ran again over its stored tables.
    MatchAnalyzedAgain {
        findings: u32,
        read_ms: u32,
        analyze_ms: u32,
        write_ms: u32,
        check_ms: u32,
    },
    /// A stored match asked to catch up already held what this build stores.
    MatchAlreadyCurrent,
    /// The app's catch-up of one stored match ended. `problem` is `None`
    /// when the match is current now.
    CatchUpEnded {
        ran_ms: u32,
        problem: Option<Problem>,
    },
    /// An import job ended in the app. `problem` is `None` when the match
    /// is in the library.
    ImportJobEnded {
        ran_ms: u32,
        problem: Option<Problem>,
    },
    /// The radar images were asked for over the network.
    RadarImagesFetched {
        images: u16,
        took_ms: u32,
        problem: Option<Problem>,
    },
    MatchOpened {
        rounds: u16,
        players: u8,
        /// Reading the match and its first round from the library.
        read_micros: u32,
    },
    FramesMeasured {
        frames: u32,
        refresh_micros: u32,
        cost_p50_micros: u32,
        cost_p99_micros: u32,
        redraw: Redraw,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Noted,
    Skipped,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Info,
    Warn,
    Error,
}

pub fn outcome(event: &LogEvent) -> Outcome {
    match event {
        LogEvent::MachineRead { .. } => Outcome::Noted,
        LogEvent::DemoSummarized { .. } => Outcome::Noted,
        LogEvent::DemoRejected { .. } => Outcome::Failed,
        LogEvent::DemoImported { .. } => Outcome::Noted,
        LogEvent::DemoAlreadyImported { .. } => Outcome::Skipped,
        LogEvent::MatchAnalyzedAgain { .. } => Outcome::Noted,
        LogEvent::MatchAlreadyCurrent => Outcome::Skipped,
        LogEvent::CatchUpEnded { problem, .. } => match problem {
            Some(_) => Outcome::Failed,
            None => Outcome::Noted,
        },
        LogEvent::ImportJobEnded { problem, .. } => match problem {
            Some(_) => Outcome::Failed,
            None => Outcome::Noted,
        },
        LogEvent::RadarImagesFetched { problem, .. } => match problem {
            Some(_) => Outcome::Failed,
            None => Outcome::Noted,
        },
        LogEvent::MatchOpened { .. } => Outcome::Noted,
        LogEvent::FramesMeasured { .. } => Outcome::Noted,
    }
}

pub fn level(event: &LogEvent) -> Level {
    match event {
        LogEvent::MachineRead { .. } => Level::Info,
        LogEvent::DemoSummarized { .. } => Level::Info,
        LogEvent::DemoRejected { .. } => Level::Warn,
        LogEvent::DemoImported { .. } => Level::Info,
        LogEvent::DemoAlreadyImported { .. } => Level::Info,
        LogEvent::MatchAnalyzedAgain { .. } => Level::Info,
        LogEvent::MatchAlreadyCurrent => Level::Info,
        LogEvent::CatchUpEnded { problem, .. } => match problem {
            Some(_) => Level::Warn,
            None => Level::Info,
        },
        LogEvent::ImportJobEnded { problem, .. } => match problem {
            Some(_) => Level::Warn,
            None => Level::Info,
        },
        LogEvent::RadarImagesFetched { problem, .. } => match problem {
            Some(_) => Level::Warn,
            None => Level::Info,
        },
        LogEvent::MatchOpened { .. } => Level::Info,
        LogEvent::FramesMeasured { .. } => Level::Info,
    }
}

/// Milliseconds since 1970. The shells read the clock; the engine has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnixMillis(pub u64);

#[derive(Serialize)]
struct LogLine<'a> {
    at_ms: UnixMillis,
    level: Level,
    outcome: Outcome,
    #[serde(flatten)]
    event: &'a LogEvent,
}

/// The one door: every log line is written here, as one line of JSON.
pub fn write_log_line(out: &mut dyn Write, at: UnixMillis, event: &LogEvent) -> io::Result<()> {
    let line = LogLine {
        at_ms: at,
        level: level(event),
        outcome: outcome(event),
        event,
    };
    let json = serde_json::to_string(&line).expect("a LogEvent holds only numbers and enums");
    writeln!(out, "{json}")
}
