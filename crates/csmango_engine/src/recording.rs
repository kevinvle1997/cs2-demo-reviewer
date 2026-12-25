//! Recording: what the recorder is asked for one match, what it answers,
//! and the checks around a run. The recorder itself is a driver, since it
//! starts the game.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::clips::{ClipRequest, ClipSettings, RecordingPlan, clip_stem};
use crate::constants::{
    CAPTURE_LEAD_TICKS, CLIP_FILE_ENDING, GAME_LAUNCH_ALLOWANCE, JUMP_MARGIN_TICKS,
    RECORDING_SLOWDOWN, TICKS_PER_SECOND, WORTH_A_JUMP_TICKS,
};
use crate::driver::{ArchiveFile, DriverError, Failed};
use crate::facts::PlayerFact;
use crate::problem::Problem;
use crate::types::{MatchId, Tick};

#[derive(Clone, Copy, Debug)]
pub struct RecordingJob<'a> {
    pub match_id: MatchId,
    pub demo: &'a Path,
    pub clips: &'a Path,
    pub players: &'a [PlayerFact],
    pub plan: &'a RecordingPlan,
    pub settings: &'a ClipSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipOutcome {
    Recorded {
        bytes: u64,
    },
    Missing,
    Skipped,
    /// Recorded, but FFmpeg could not widen it, so it is kept as recorded.
    NotFilled {
        bytes: u64,
    },
    /// Recorded, but the old clip could not be replaced, so the new one is
    /// left in its take folder.
    NotReplaced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecorderFacts {
    pub game_found: bool,
    pub recorder_found: bool,
    pub game_running: bool,
    /// The game is started through Steam, which has to be open for it.
    pub steam_running: bool,
}

/// The seam for the program that records clips in the game. `Send`, so
/// that a run can wait on a thread of its own.
pub trait RecorderDriver: Send {
    fn facts(&self) -> Result<RecorderFacts, DriverError>;
    fn record(
        &self,
        job: &RecordingJob<'_>,
        limit: Duration,
    ) -> Result<Vec<ClipOutcome>, DriverError>;
    fn watch(&self, watch: &WatchRequest<'_>) -> Result<(), DriverError>;
    fn install(&self, files: &[ArchiveFile]) -> Result<(), DriverError>;
}

#[derive(Clone, Copy, Debug)]
pub struct WatchRequest<'a> {
    pub demo: &'a Path,
    pub tick: Tick,
    pub viewer: &'a str,
}

pub fn clip_file(clips: &Path, match_id: MatchId, clip: &ClipRequest) -> PathBuf {
    clips.join(format!("{}.{CLIP_FILE_ENDING}", clip_stem(match_id, clip)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecorderStep {
    PlayOn,
    JumpTo(Tick),
    NextPass,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeSteps {
    pub clip: usize,
    pub look: Tick,
    pub start: Tick,
    pub stop: Tick,
    pub then: RecorderStep,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    pub enter: Tick,
    pub takes: Vec<TakeSteps>,
}

pub fn recording_passes(plan: &RecordingPlan) -> Vec<Pass> {
    let mut passes: Vec<Pass> = Vec::new();
    for (clip, request) in plan.clips.iter().enumerate() {
        let look = Tick(request.first.0 - CAPTURE_LEAD_TICKS);
        let take = TakeSteps {
            clip,
            look,
            start: request.first,
            stop: request.last,
            then: RecorderStep::Quit,
        };
        let enter = Tick(look.0 - JUMP_MARGIN_TICKS);
        let has_room = |pass: &&mut Pass| pass.takes.last().is_none_or(|last| last.stop < enter);
        match passes.iter_mut().find(has_room) {
            Some(pass) => pass.takes.push(take),
            None => passes.push(Pass {
                enter,
                takes: vec![take],
            }),
        }
    }
    link_takes(&mut passes);
    passes
}

fn link_takes(passes: &mut [Pass]) {
    let last_pass = passes.len().saturating_sub(1);
    for (number, pass) in passes.iter_mut().enumerate() {
        let looks: Vec<Tick> = pass.takes.iter().map(|take| take.look).collect();
        for (place, take) in pass.takes.iter_mut().enumerate() {
            take.then = match looks.get(place + 1) {
                Some(next) if next.0 - take.stop.0 > WORTH_A_JUMP_TICKS => {
                    RecorderStep::JumpTo(Tick(next.0 - JUMP_MARGIN_TICKS))
                }
                Some(_) => RecorderStep::PlayOn,
                None if number < last_pass => RecorderStep::NextPass,
                None => RecorderStep::Quit,
            };
        }
    }
}

/// How long a run may take before the game is taken to have hung: the
/// launch, and each clip's own length many times over, since capture runs
/// slower than the demo plays.
pub fn recording_time_limit(plan: &RecordingPlan) -> Duration {
    let lead = f64::from(CAPTURE_LEAD_TICKS) / TICKS_PER_SECOND;
    let played: f64 = plan.clips.iter().map(|clip| clip.seconds() + lead).sum();
    GAME_LAUNCH_ALLOWANCE + Duration::from_secs_f64(played * RECORDING_SLOWDOWN)
}

pub fn record_clips(
    job: &RecordingJob<'_>,
    recorder: &dyn RecorderDriver,
) -> Result<Vec<ClipOutcome>, Failed> {
    recorder_ready(recorder)?;
    recorder
        .record(job, recording_time_limit(job.plan))
        .map_err(Failed::from)
}

pub fn recorder_ready(recorder: &dyn RecorderDriver) -> Result<(), Failed> {
    let facts = recorder.facts()?;
    if !facts.game_found {
        return Err(Problem::GameNotFound.into());
    }
    if !facts.recorder_found {
        return Err(Problem::RecorderNotFound.into());
    }
    if facts.game_running {
        return Err(Problem::GameIsOpen.into());
    }
    if !facts.steam_running {
        return Err(Problem::SteamNotRunning.into());
    }
    Ok(())
}
