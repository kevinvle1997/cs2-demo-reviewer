use std::io::{self, Write};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use strum::EnumIter;

use crate::frames::Redraw;
use crate::problem::Problem;
use crate::timings::{Timed, TimesSummary};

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
        /// Rules that panicked, whose flags the match is missing. What each
        /// said is in the failures file.
        rules_failed: u8,
        write_ms: u32,
        check_ms: u32,
    },
    DemoAlreadyImported {
        demo_bytes: u64,
    },
    MatchAnalyzedAgain {
        findings: u32,
        rules_failed: u8,
        read_ms: u32,
        analyze_ms: u32,
        write_ms: u32,
        check_ms: u32,
    },
    MatchAlreadyCurrent,
    CatchUpEnded {
        ran_ms: u32,
        problem: Option<Problem>,
    },
    /// A catch-up ended well and its match is as far behind as before:
    /// the worker and the app do not agree on what today's is. The match
    /// is left until the app starts again.
    CatchUpChangedNothing,
    ImportJobEnded {
        ran_ms: u32,
        problem: Option<Problem>,
    },
    RadarImagesFetched {
        images: u16,
        took_ms: u32,
        problem: Option<Problem>,
    },
    /// A look at the user's recent FACEIT matches.
    FaceitLooked {
        matches: u16,
        not_imported: u16,
        took_ms: u32,
        problem: Option<Problem>,
    },
    MatchOpened {
        rounds: u16,
        players: u8,
        read_micros: u32,
    },
    FramesMeasured {
        frames: u32,
        refresh_micros: u32,
        cost_p50_micros: u32,
        cost_p99_micros: u32,
        redraw: Redraw,
    },
    AppStarted {
        version: &'static str,
        build: &'static str,
        system: &'static str,
    },
    WindowShown {
        first_frame_ms: u32,
        refresh_micros: u32,
        scale_percent: u16,
        width_px: u32,
        height_px: u32,
    },
    TimesMeasured {
        what: Timed,
        of: &'static str,
        period_s: u32,
        count: u32,
        total_ms: u32,
        p50_micros: u32,
        p90_micros: u32,
        p99_micros: u32,
        max_micros: u32,
    },
    WindowHung {
        trigger: Hang,
        at_startup: bool,
        during_use: bool,
        stall_micros: u32,
        active_micros: u32,
        waited_micros: u32,
        busy_percent: u8,
        causes: Vec<HangCause>,
    },
    ProgramMeasured {
        period_s: u32,
        active_s: u32,
        memory_mb: u64,
        cpu_ms: u32,
        late_frames: u32,
    },
    ReportWritten {
        lines_read: u32,
        lines_unread: u32,
    },
    /// The panic's own text may hold a path, so it is written to the
    /// failures file and this line only says where and when to look.
    Panicked {
        thread: &'static str,
        line: u32,
    },
    ProblemSaid {
        problem: Problem,
    },
    /// The store thread ended, and with it everything the window can ask.
    StoreStopped {
        problem: Problem,
    },
    ClipsRecorded {
        planned: u16,
        recorded: u16,
        missing: u16,
        ran_ms: u32,
        problem: Option<Problem>,
    },
    /// The one rewrite of the judgments from places in a list to ticks.
    JudgmentsNamed {
        named: u32,
        left: u32,
    },
    /// Stored demos that had no record beside them were given one.
    DemoRecordsKept {
        kept: u32,
    },
    /// Every page of the index read once, beside the store. A problem when
    /// SQLite found one damaged, or the check could not read through.
    IndexChecked {
        ran_ms: u32,
        problem: Option<Problem>,
    },
    /// One look for new Premier and Competitive matches. A problem that
    /// ended the look early, or kept part of it from being done.
    PremierLooked {
        listed: u16,
        codes_walked: u16,
        downloaded: u16,
        waiting: u16,
        settled: u16,
        ran_ms: u32,
        problem: Option<Problem>,
    },
}

/// Why GPUI's hang monitor counted a stretch of window-thread work as a hang.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hang {
    /// One piece of work held the window thread past the hang limit.
    #[default]
    Blocked,
    /// A frame's work ran past one refresh, and some of it past the limit.
    LateFrame,
    /// No frame was drawn, and one piece of work ran past the limit.
    BlockingWork,
}

/// One piece of work a hang was made of, longest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct HangCause {
    pub kind: HangCauseKind,
    /// The view's type, the action, the input, or the source file a task was
    /// spawned in: all names the program wrote.
    pub name: &'static str,
    pub line: u32,
    pub micros: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HangCauseKind {
    #[default]
    Task,
    Action,
    Input,
    Draw,
    View,
    Present,
    /// Many short tasks GPUI folds into one entry.
    SmallTasks,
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
        LogEvent::CatchUpChangedNothing => Outcome::Failed,
        LogEvent::CatchUpEnded { problem, .. } => outcome_of(problem.as_ref()),
        LogEvent::ImportJobEnded { problem, .. } => outcome_of(problem.as_ref()),
        LogEvent::RadarImagesFetched { problem, .. } => outcome_of(problem.as_ref()),
        LogEvent::FaceitLooked { problem, .. } => outcome_of(problem.as_ref()),
        LogEvent::MatchOpened { .. } => Outcome::Noted,
        LogEvent::FramesMeasured { .. } => Outcome::Noted,
        LogEvent::AppStarted { .. } => Outcome::Noted,
        LogEvent::WindowShown { .. } => Outcome::Noted,
        LogEvent::TimesMeasured { .. } => Outcome::Noted,
        LogEvent::WindowHung { .. } => Outcome::Noted,
        LogEvent::ProgramMeasured { .. } => Outcome::Noted,
        LogEvent::ReportWritten { .. } => Outcome::Noted,
        LogEvent::Panicked { .. } => Outcome::Failed,
        LogEvent::ProblemSaid { .. } => Outcome::Failed,
        LogEvent::StoreStopped { .. } => Outcome::Failed,
        LogEvent::ClipsRecorded { problem, .. } => outcome_of(problem.as_ref()),
        LogEvent::JudgmentsNamed { .. } => Outcome::Noted,
        LogEvent::DemoRecordsKept { .. } => Outcome::Noted,
        LogEvent::IndexChecked { problem, .. } => outcome_of(problem.as_ref()),
        LogEvent::PremierLooked { problem, .. } => outcome_of(problem.as_ref()),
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
        LogEvent::CatchUpChangedNothing => Level::Warn,
        LogEvent::CatchUpEnded { problem, .. } => level_of(problem.as_ref()),
        LogEvent::ImportJobEnded { problem, .. } => level_of(problem.as_ref()),
        LogEvent::RadarImagesFetched { problem, .. } => level_of(problem.as_ref()),
        LogEvent::FaceitLooked { problem, .. } => level_of(problem.as_ref()),
        LogEvent::MatchOpened { .. } => Level::Info,
        LogEvent::FramesMeasured { .. } => Level::Info,
        LogEvent::AppStarted { .. } => Level::Info,
        LogEvent::WindowShown { .. } => Level::Info,
        LogEvent::TimesMeasured { .. } => Level::Info,
        LogEvent::WindowHung { .. } => Level::Warn,
        LogEvent::ProgramMeasured { .. } => Level::Info,
        LogEvent::ReportWritten { .. } => Level::Info,
        LogEvent::Panicked { .. } => Level::Error,
        LogEvent::ProblemSaid { .. } => Level::Warn,
        LogEvent::StoreStopped { .. } => Level::Error,
        LogEvent::ClipsRecorded { problem, .. } => level_of(problem.as_ref()),
        LogEvent::JudgmentsNamed { .. } => Level::Info,
        LogEvent::DemoRecordsKept { .. } => Level::Info,
        LogEvent::IndexChecked { problem, .. } => level_of(problem.as_ref()),
        LogEvent::PremierLooked { problem, .. } => level_of(problem.as_ref()),
    }
}

/// Work that went on in spite of a problem failed, and says so.
fn outcome_of(problem: Option<&Problem>) -> Outcome {
    match problem {
        Some(_) => Outcome::Failed,
        None => Outcome::Noted,
    }
}

fn level_of(problem: Option<&Problem>) -> Level {
    match problem {
        Some(_) => Level::Warn,
        None => Level::Info,
    }
}

/// One kind's times over a period of `period`, as its log line.
pub fn times_measured(summary: &TimesSummary, period: Duration) -> LogEvent {
    LogEvent::TimesMeasured {
        what: summary.what,
        of: summary.of,
        period_s: whole(period.as_secs()),
        count: summary.count,
        total_ms: whole(summary.total.as_millis()),
        p50_micros: micros(summary.p50),
        p90_micros: micros(summary.p90),
        p99_micros: micros(summary.p99),
        max_micros: micros(summary.max),
    }
}

pub fn micros(duration: Duration) -> u32 {
    whole(duration.as_micros())
}

fn whole(count: impl TryInto<u32>) -> u32 {
    count.try_into().unwrap_or(u32::MAX)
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

pub fn write_log_line(out: &mut dyn Write, at: UnixMillis, event: &LogEvent) -> io::Result<()> {
    let line = LogLine {
        at_ms: at,
        level: level(event),
        outcome: outcome(event),
        event,
    };
    let mut json = serde_json::to_string(&line).expect("a LogEvent holds only numbers and enums");
    // One write a line: the app's threads and the worker's relay add to
    // one file, and two writes a line could interleave.
    json.push('\n');
    out.write_all(json.as_bytes())
}
