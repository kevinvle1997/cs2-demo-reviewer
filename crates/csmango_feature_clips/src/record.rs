use std::path::{Path, PathBuf};

use csmango_engine::{
    ClipOutcome, ClipSettings, LibraryDriver, MatchId, Problem, RecorderDriver, RecordingJob,
    Reply, Tick, WatchRequest, problem_from, record_clips, recorder_ready,
};

use crate::lines::tally;
use crate::plan::MatchClips;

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

#[derive(Clone, Debug, PartialEq)]
pub struct RecordRequest {
    pub clips: MatchClips,
    pub demo: PathBuf,
    pub clips_folder: PathBuf,
    pub settings: ClipSettings,
}

pub struct RecordClipsController<'a> {
    pub recorder: &'a dyn RecorderDriver,
}

impl RecordClipsController<'_> {
    pub fn record(&self, request: &RecordRequest) -> Result<Reply<Vec<ClipOutcome>>, Problem> {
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

pub fn recorded_sentence(takes: &[ClipOutcome]) -> String {
    let (recorded, missing, skipped) = tally(takes);
    let mut said = format!("Recorded {recorded} of {} clips.", takes.len());
    if missing > 0 {
        said += &format!(" {missing} missing.");
    }
    if skipped > 0 {
        said += &format!(" {skipped} skipped: player name not supported.");
    }
    said
}

#[derive(Clone, Debug, PartialEq)]
pub struct WatchInGame {
    pub match_id: MatchId,
    pub work_folder: PathBuf,
    pub tick: Tick,
    pub viewer: String,
}

pub struct WatchClipController<'a> {
    pub recorder: &'a dyn RecorderDriver,
    pub library: &'a dyn LibraryDriver,
}

impl WatchClipController<'_> {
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
