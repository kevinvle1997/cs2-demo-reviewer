//! Recording without being asked: each match imported waits in a queue
//! until CS2 is closed and the PC has been left alone for a while, and is
//! then recorded like a press of Record clips.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::driver::SettingsDriver;
use crate::kept::{read_kept, save_kept};
use crate::problem::Problem;
use crate::types::MatchId;

/// The matches whose clips wait to be recorded, oldest first. Kept in a
/// file, so a queue survives the app closing before the PC was idle.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipQueue {
    pub matches: Vec<MatchId>,
}

impl ClipQueue {
    /// Adds a match at the end, once.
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

pub fn read_clip_queue(
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<ClipQueue, Problem> {
    read_kept(driver, diagnostics)
}

pub fn save_clip_queue(
    queue: &ClipQueue,
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    save_kept(queue, driver, diagnostics)
}

/// What decides whether a waiting match is recorded now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoRecordFacts {
    /// The user has not switched recording by itself off.
    pub on: bool,
    /// HLAE and the game are found.
    pub set_up: bool,
    /// The user has said which player they are.
    pub me_known: bool,
    pub waiting: usize,
    /// A run is under way already.
    pub recording: bool,
    pub game_running: bool,
    /// How long since the last key press or mouse move. `None` where the
    /// system does not say, which never counts as idle.
    pub idle: Option<Duration>,
    pub idle_needed: Duration,
}

/// Whether to start the next run, or what it waits for.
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
}

/// The order of the checks is the order the user would be told them in:
/// the first thing that stops a run is the one worth saying.
pub fn auto_record(facts: &AutoRecordFacts) -> AutoRecord {
    let idle = facts.idle.is_some_and(|idle| idle >= facts.idle_needed);
    let checks = [
        (facts.waiting > 0, AutoRecord::Nothing),
        (facts.on, AutoRecord::Off),
        (facts.set_up, AutoRecord::NotSetUp),
        (facts.me_known, AutoRecord::NeedsMe),
        (!facts.recording, AutoRecord::Recording),
        (!facts.game_running, AutoRecord::GameOpen),
        (idle, AutoRecord::NotIdle),
    ];
    let first_failed = checks.into_iter().find(|(passes, _)| !passes);
    first_failed.map_or(AutoRecord::Start, |(_, waits)| waits)
}

/// What the Clips screen says about the queue, `None` when there is
/// nothing to say.
pub fn auto_record_line(
    state: AutoRecord,
    waiting: usize,
    idle_needed: Duration,
) -> Option<String> {
    let matches = if waiting == 1 {
        "1 match waits".to_owned()
    } else {
        format!("{waiting} matches wait")
    };
    let minutes = idle_needed.as_secs() / 60;
    let line = match state {
        AutoRecord::Nothing | AutoRecord::Off | AutoRecord::Start => return None,
        AutoRecord::NotSetUp => format!("{matches} to be recorded once recording is set up."),
        AutoRecord::NeedsMe => {
            format!("{matches} to be recorded once you say which player you are.")
        }
        AutoRecord::Recording => "Recording in CS2.".to_owned(),
        AutoRecord::GameOpen => format!("{matches} to be recorded once CS2 is closed."),
        AutoRecord::NotIdle => format!(
            "{matches} to be recorded once the PC has been left alone for {minutes} minutes."
        ),
    };
    Some(line)
}
