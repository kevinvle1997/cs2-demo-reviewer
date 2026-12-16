use std::path::{Path, PathBuf};

use csmango_engine::{
    ClipSettings, LibraryDriver, MatchId, Problem, RecorderDriver, RecordingJob, Reply, Take, Tick,
    WatchRequest, problem_from, record_clips, recorder_ready,
};

use crate::lines::tally;
use crate::plan::MatchClips;

/// The stored demo written out as the plain file the game plays, in the
/// folder recording works in. The caller removes it after the run.
pub fn unpacked_demo(
    match_id: MatchId,
    library: &dyn LibraryDriver,
    work_folder: &Path,
) -> Result<PathBuf, Problem> {
    // The game is given a short name: the match's first sixteen digits.
    let hex = match_id.hex();
    let name = format!("{}.dem", hex.get(..16).unwrap_or(&hex));
    let demo = work_folder.join(name);
    library
        .unpack_demo(match_id, &demo)
        .map_err(|error| problem_from(error, &mut Vec::new()))?;
    Ok(demo)
}

/// One run of the recorder: a match's clips, its unpacked demo, and the
/// folder the clips are kept in.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordRequest {
    pub clips: MatchClips,
    pub demo: PathBuf,
    pub clips_folder: PathBuf,
    pub settings: ClipSettings,
}

/// Records a match's clips in the game. The call lasts as long as the
/// game runs, so it is made on a thread of its own.
pub struct RecordClipsController<'a> {
    pub recorder: &'a dyn RecorderDriver,
}

impl RecordClipsController<'_> {
    /// One take per planned clip, and a sentence on how the run went.
    pub fn record(&self, request: &RecordRequest) -> Result<Reply<Vec<Take>>, Problem> {
        let job = RecordingJob {
            match_id: request.clips.match_id,
            demo: &request.demo,
            clips: &request.clips_folder,
            players: &request.clips.players,
            plan: &request.clips.plan,
            settings: &request.settings,
        };
        // A run has no job row to keep diagnostics beside yet, so the
        // system's text stops here.
        let takes = record_clips(&job, self.recorder, &mut Vec::new())?;
        Ok(Reply {
            sentences: vec![recorded_sentence(&takes)],
            value: takes,
        })
    }
}

/// How a run went, as the user is told.
pub fn recorded_sentence(takes: &[Take]) -> String {
    let (recorded, missing, skipped) = tally(takes);
    let mut said = format!("Recorded {recorded} of {} clips.", takes.len());
    if missing > 0 {
        said += &format!(" The game left no file for {missing}.");
    }
    if skipped > 0 {
        said += &format!(" {skipped} were skipped: the player's name cannot be given to the game.");
    }
    said
}

/// A moment to watch in the game itself, without recording.
#[derive(Clone, Debug, PartialEq)]
pub struct WatchInGame {
    pub match_id: MatchId,
    /// The folder the demo is unpacked into for the game to play.
    pub work_folder: PathBuf,
    pub tick: Tick,
    /// The name of the player whose eyes to look through.
    pub viewer: String,
}

/// Opens CS2 on a moment of a stored match. It uses the launch the
/// recorder uses, so it is also the first check that the recorder can
/// start the game on this PC.
pub struct WatchClipController<'a> {
    pub recorder: &'a dyn RecorderDriver,
    pub library: &'a dyn LibraryDriver,
}

impl WatchClipController<'_> {
    /// The demo is unpacked only once the game can be started, so a
    /// refusal leaves nothing behind.
    pub fn watch(&self, request: &WatchInGame) -> Result<Reply<()>, Problem> {
        recorder_ready(self.recorder, &mut Vec::new())?;
        let demo = unpacked_demo(request.match_id, self.library, &request.work_folder)?;
        let watch = WatchRequest {
            demo: &demo,
            tick: request.tick,
            viewer: &request.viewer,
        };
        self.recorder
            .watch(&watch)
            .map_err(|error| problem_from(error, &mut Vec::new()))?;
        Ok(Reply::of(()))
    }
}
