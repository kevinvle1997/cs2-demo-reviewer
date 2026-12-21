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
use crate::driver::{ArchiveFile, DriverError, problem_from};
use crate::facts::PlayerFact;
use crate::problem::Problem;
use crate::types::{MatchId, Tick};

/// Every clip of one match, recorded in one launch of the game.
#[derive(Clone, Copy, Debug)]
pub struct RecordingJob<'a> {
    pub match_id: MatchId,
    /// The demo as a plain file the game can play. Whoever unpacked it
    /// removes it when the run is over.
    pub demo: &'a Path,
    /// The folder finished clips are kept in.
    pub clips: &'a Path,
    pub players: &'a [PlayerFact],
    pub plan: &'a RecordingPlan,
    pub settings: &'a ClipSettings,
}

/// How one clip of a run came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipOutcome {
    Recorded {
        bytes: u64,
    },
    /// The game ran and left no file for this clip.
    Missing,
    /// The player whose eyes it wanted cannot be named to the game.
    Skipped,
}

/// What the recorder needs before it may start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecorderFacts {
    pub game_found: bool,
    pub recorder_found: bool,
    /// CS2 is open. The recorder never starts beside a game being played.
    pub game_running: bool,
}

/// The seam for the program that records clips in the game. `Send`, so
/// that a run can wait on a thread of its own.
pub trait RecorderDriver: Send {
    fn facts(&self) -> Result<RecorderFacts, DriverError>;
    /// Records every clip of the job in one launch of the game and stops
    /// the game if it runs past `limit`. One take per clip, in order.
    fn record(
        &self,
        job: &RecordingJob<'_>,
        limit: Duration,
    ) -> Result<Vec<ClipOutcome>, DriverError>;
    /// Plays a demo in the game from a tick, through one player's eyes,
    /// without recording.
    fn watch(&self, watch: &WatchRequest<'_>) -> Result<(), DriverError>;
    /// Keeps HLAE's files, named from its own folder, where the recorder
    /// looks for them first. A copy kept before is replaced whole.
    fn install(&self, files: &[ArchiveFile]) -> Result<(), DriverError>;
}

/// A moment of a demo to watch in the game itself.
#[derive(Clone, Copy, Debug)]
pub struct WatchRequest<'a> {
    pub demo: &'a Path,
    pub tick: Tick,
    /// Whose eyes to look through, by the name the game knows them by.
    pub viewer: &'a str,
}

/// Where a clip's file is kept, whether or not it has been recorded.
pub fn clip_file(clips: &Path, match_id: MatchId, clip: &ClipRequest) -> PathBuf {
    clips.join(format!("{}.{CLIP_FILE_ENDING}", clip_stem(match_id, clip)))
}

/// What the recorder does once a take has stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecorderStep {
    /// The next take is near: let the demo play up to it.
    PlayOn,
    /// Skip ahead to this tick.
    JumpTo(Tick),
    /// This pass is done: go through the demo again for the next one.
    NextPass,
    Quit,
}

/// One clip's recording as ticks of the demo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeSteps {
    /// Which of the plan's clips.
    pub clip: usize,
    /// When the view is put on the clip's viewer and the file is named.
    pub look: Tick,
    pub start: Tick,
    pub stop: Tick,
    pub then: RecorderStep,
}

/// One run through the demo, forwards only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    /// Where the demo is put before the pass plays.
    pub enter: Tick,
    pub takes: Vec<TakeSteps>,
}

/// A plan as the recorder walks it. Two clips of the same ticks, such as
/// a death from both players' eyes, cannot be recorded in one run through
/// the demo, so the clips are dealt into as few passes as hold them.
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

/// Says what follows each take: the next of its pass, the next pass, or
/// the end of the run.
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

/// Records a match's clips, after checking that the recorder may start.
/// The takes come back in the order of the plan's clips.
pub fn record_clips(
    job: &RecordingJob<'_>,
    recorder: &dyn RecorderDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Vec<ClipOutcome>, Problem> {
    recorder_ready(recorder, diagnostics)?;
    recorder
        .record(job, recording_time_limit(job.plan))
        .map_err(|error| problem_from(error, diagnostics))
}

/// Whether the recorder can start the game now: the game and the
/// recorder's program are found on this PC and the game is closed. It is
/// asked before anything is written for a run, so a refusal leaves
/// nothing behind.
pub fn recorder_ready(
    recorder: &dyn RecorderDriver,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    let facts = recorder
        .facts()
        .map_err(|error| problem_from(error, diagnostics))?;
    if !facts.game_found {
        return Err(Problem::GameNotFound);
    }
    if !facts.recorder_found {
        return Err(Problem::RecorderNotFound);
    }
    if facts.game_running {
        return Err(Problem::GameIsOpen);
    }
    Ok(())
}
