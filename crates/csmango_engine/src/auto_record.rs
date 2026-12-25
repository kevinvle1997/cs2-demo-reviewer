use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::recording::ClipOutcome;
use crate::types::MatchId;
use crate::words::matches_text;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipQueue {
    pub matches: Vec<MatchId>,
}

impl ClipQueue {
    pub fn add(&mut self, match_id: MatchId) {
        if !self.matches.contains(&match_id) {
            self.matches.push(match_id);
        }
    }

    pub fn remove(&mut self, match_id: MatchId) {
        self.matches.retain(|waiting| *waiting != match_id);
    }

    pub fn next(&self) -> Option<MatchId> {
        self.matches.first().copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoRecordFacts {
    pub on: bool,
    pub set_up: bool,
    pub me_known: bool,
    pub waiting: usize,
    pub recording: bool,
    /// The last run made no clip, and the next would go the same way until
    /// the user records by hand or sets recording up again.
    pub paused: bool,
    pub game_running: bool,
    /// How long since the last key press or mouse move. `None` where the
    /// system does not say, which never counts as idle.
    pub idle: Option<Duration>,
    pub idle_needed: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoRecord {
    Start,
    Nothing,
    Off,
    NotSetUp,
    NeedsMe,
    Recording,
    GameOpen,
    NotIdle,
    Paused,
}

pub fn auto_record(facts: &AutoRecordFacts) -> AutoRecord {
    let idle = facts.idle.is_some_and(|idle| idle >= facts.idle_needed);
    let checks = [
        (facts.waiting > 0, AutoRecord::Nothing),
        (facts.on, AutoRecord::Off),
        (facts.set_up, AutoRecord::NotSetUp),
        (facts.me_known, AutoRecord::NeedsMe),
        (!facts.recording, AutoRecord::Recording),
        (!facts.paused, AutoRecord::Paused),
        (!facts.game_running, AutoRecord::GameOpen),
        (idle, AutoRecord::NotIdle),
    ];
    let first_failed = checks.into_iter().find(|(passes, _)| !passes);
    first_failed.map_or(AutoRecord::Start, |(_, waits)| waits)
}

pub fn auto_record_line(
    state: AutoRecord,
    waiting: usize,
    idle_needed: Duration,
) -> Option<String> {
    let matches = matches_text(waiting);
    let minutes = idle_needed.as_secs() / 60;
    let line = match state {
        AutoRecord::Nothing | AutoRecord::Off | AutoRecord::Start => return None,
        AutoRecord::NotSetUp => format!("{matches} to record once recording is set up."),
        AutoRecord::NeedsMe => {
            format!("{matches} to record once you press This is me.")
        }
        AutoRecord::Recording => "Recording in CS2.".to_owned(),
        AutoRecord::GameOpen => format!("{matches} to record once CS2 closes."),
        AutoRecord::NotIdle => format!("{matches} to record after {minutes} idle minutes."),
        // The run before made no clip and said so. A run the user starts
        // shows whether the recorder works again.
        AutoRecord::Paused => format!("{matches} to record once you press Record clips."),
    };
    Some(line)
}

/// Whether a run made none of the clips it tried to. The recorder or the
/// game is broken then, and the next match would go the same way. A clip
/// left out for its player's name was not tried.
pub fn recorded_nothing(takes: &[ClipOutcome]) -> bool {
    let tried = takes.iter().filter(|take| **take != ClipOutcome::Skipped);
    let missing = takes.iter().filter(|take| **take == ClipOutcome::Missing);
    let (tried, missing) = (tried.count(), missing.count());
    tried > 0 && missing == tried
}
