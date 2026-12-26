use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};

use crate::jobs::{Failure, JobState, RunConditions, after_failure, is_due, tries_of};
use crate::kept::Kept;
use crate::needs::{Need, PcNow, recording_needs, unmet_need};
use crate::problem::UserFile;
use crate::problem::{FailureClass, Problem, failure_class};
use crate::recording::ClipOutcome;
use crate::types::MatchId;
use crate::words::matches_text;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClipQueue {
    pub matches: Vec<MatchId>,
    /// What became of the matches whose run failed. Kept beside the list
    /// and not in it, so that a build from before there were states still
    /// reads the file when the user goes back to it.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "states_this_build_reads"
    )]
    pub tried: Vec<TriedMatch>,
}

impl Kept for ClipQueue {
    const FILE: UserFile = UserFile::ClipQueue;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TriedMatch {
    pub match_id: MatchId,
    #[serde(flatten)]
    pub state: JobState,
}

/// A state a newer build wrote may name a problem this build has no word
/// for. It is left out and its match counts as not tried, which costs one
/// try more. Refusing the whole file would stop the queue instead.
fn states_this_build_reads<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<Vec<TriedMatch>, D::Error> {
    let kept: Vec<serde_json::Value> = Deserialize::deserialize(from)?;
    let read = |one| serde_json::from_value(one).ok();
    Ok(kept.into_iter().filter_map(read).collect())
}

impl ClipQueue {
    pub fn add(&mut self, match_id: MatchId) {
        if !self.matches.contains(&match_id) {
            self.matches.push(match_id);
        }
    }

    pub fn remove(&mut self, match_id: MatchId) {
        self.matches.retain(|waiting| *waiting != match_id);
        self.tried.retain(|tried| tried.match_id != match_id);
    }

    /// The first match with a try to make now.
    pub fn next(&self, when: &RunConditions<'_>) -> Option<MatchId> {
        let due = |match_id: &&MatchId| is_due(self.state_of(**match_id), when);
        self.matches.iter().find(due).copied()
    }

    pub fn state_of(&self, match_id: MatchId) -> &JobState {
        let tried = self.tried.iter().find(|tried| tried.match_id == match_id);
        tried.map_or(&JobState::Queued, |tried| &tried.state)
    }

    /// Notes a run of a queued match that failed. The match keeps its
    /// place and waits as an import that failed the same way would, and
    /// stays as failed once its tries are spent.
    pub fn failed(&mut self, (match_id, problem): (MatchId, Problem), when: &RunConditions<'_>) {
        if !self.matches.contains(&match_id) {
            return;
        }
        let state = after_failure(Failure {
            problem,
            tries_before: tries_of(self.state_of(match_id)),
            now_ms: when.now_ms,
            app_version: when.app_version,
        });
        self.tried.retain(|tried| tried.match_id != match_id);
        self.tried.push(TriedMatch { match_id, state });
    }

    /// How many matches a run may still be tried for: all but those that
    /// failed for good.
    pub fn to_record(&self) -> usize {
        let failed = |match_id: &&MatchId| self.problem_of(**match_id).is_some();
        self.matches.len() - self.matches.iter().filter(failed).count()
    }

    /// Why this match was given up, if it was.
    pub fn problem_of(&self, match_id: MatchId) -> Option<&Problem> {
        match self.state_of(match_id) {
            JobState::Failed { problem } => Some(problem),
            JobState::Queued
            | JobState::Running { .. }
            | JobState::Done { .. }
            | JobState::Waiting { .. } => None,
        }
    }
}

/// What recording still needs on this PC before a clip can be made, the
/// one answer the setup row, the queue and Record clips share.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordingTools {
    /// HLAE and CS2 run on Windows alone.
    NeedsWindows,
    /// HLAE and FFmpeg are not in CsMango's folder.
    #[default]
    NotDownloaded,
    GameNotFound,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoRecordFacts {
    pub on: bool,
    pub tools: RecordingTools,
    pub me_known: bool,
    /// Matches in the queue that a run may still be tried for.
    pub waiting: usize,
    pub recording: bool,
    /// The last run made no clip, and the next would go the same way until
    /// the user records by hand or sets recording up again.
    pub paused: bool,
    pub pc: PcNow,
    pub idle_needed: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoRecord {
    Start,
    Nothing,
    Off,
    NeedsWindows,
    NotSetUp,
    GameNotFound,
    NeedsMe,
    Recording,
    Paused,
    /// The PC is not doing what a recording needs. Nothing was started,
    /// so no match has spent a try.
    Needs(Need),
}

pub fn auto_record(facts: &AutoRecordFacts) -> AutoRecord {
    let checks = [
        (facts.waiting > 0, AutoRecord::Nothing),
        (facts.on, AutoRecord::Off),
        (
            facts.tools != RecordingTools::NeedsWindows,
            AutoRecord::NeedsWindows,
        ),
        (
            facts.tools != RecordingTools::NotDownloaded,
            AutoRecord::NotSetUp,
        ),
        (
            facts.tools != RecordingTools::GameNotFound,
            AutoRecord::GameNotFound,
        ),
        (facts.me_known, AutoRecord::NeedsMe),
        (!facts.recording, AutoRecord::Recording),
        (!facts.paused, AutoRecord::Paused),
    ];
    let first_failed = checks.into_iter().find(|(passes, _)| !passes);
    if let Some((_, waits)) = first_failed {
        return waits;
    }
    let need = unmet_need(&recording_needs(facts.idle_needed), &facts.pc);
    need.map_or(AutoRecord::Start, AutoRecord::Needs)
}

pub fn auto_record_line(state: AutoRecord, waiting: usize) -> Option<String> {
    let matches = matches_text(waiting);
    let line = match state {
        AutoRecord::Nothing | AutoRecord::Off | AutoRecord::Start => return None,
        AutoRecord::NeedsWindows => "Clips need Windows.".to_owned(),
        AutoRecord::NotSetUp => format!("{matches} to record once recording is set up."),
        AutoRecord::GameNotFound => format!("{matches} to record once CS2 is found."),
        AutoRecord::NeedsMe => {
            format!("{matches} to record once you press This is me.")
        }
        AutoRecord::Recording => "Recording in CS2.".to_owned(),
        // The run before made no clip and said so. A run the user starts
        // shows whether the recorder works again.
        AutoRecord::Paused => format!("{matches} to record once you press Record clips."),
        AutoRecord::Needs(need) => format!("{matches} to record {}.", once_met(need)),
    };
    Some(line)
}

fn once_met(need: Need) -> String {
    match need {
        Need::GameClosed => "once CS2 closes".to_owned(),
        Need::SteamOpen => "once Steam is open".to_owned(),
        Need::Idle(needed) => format!("after {} idle minutes", needed.as_secs() / 60),
        Need::NothingFullScreen => "once nothing fills the screen".to_owned(),
    }
}

/// Whether a failed run is a sign that the next would fail the same way,
/// so that the queue waits for the user. A PC that was not ready is no
/// such sign: what a run needs is asked again before the next one.
pub fn pauses_the_queue(problem: &Problem) -> bool {
    match failure_class(problem) {
        FailureClass::NotReady => false,
        FailureClass::Transient
        | FailureClass::NeedsUser
        | FailureClass::Unsupported
        | FailureClass::Corrupt
        | FailureClass::Expired
        | FailureClass::Bug => true,
    }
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
