use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use csmango_engine::{
    ClipOutcome, ClipSettings, Language, LibraryDriver, MatchId, Message, Problem, RecorderDriver,
    RecordingJob, Reply, Tick, WatchRequest, Words, record_clips, recorder_ready, words_in,
};

use crate::plan::MatchClips;

pub fn unpacked_demo(
    match_id: MatchId,
    library: &dyn LibraryDriver,
    work_folder: &Path,
) -> Result<PathBuf, Problem> {
    // The game is given a short name: the match's first sixteen digits.
    let hex = match_id.hex();
    let name = format!("{}.dem", &hex[..16]);
    let demo = work_folder.join(name);
    library.unpack_demo(match_id, &demo)?;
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
        let takes = record_clips(&job, self.recorder)?;
        Ok(Reply {
            sentences: vec![recorded_sentence(&takes)],
            value: takes,
        })
    }
}

#[derive(Default)]
struct TakeCounts {
    recorded: usize,
    not_filled: usize,
    missing: usize,
    not_replaced: usize,
    skipped: usize,
}

impl TakeCounts {
    fn of(takes: &[ClipOutcome]) -> Self {
        let mut counts = Self::default();
        for take in takes {
            counts.count(*take);
        }
        counts
    }

    fn count(&mut self, take: ClipOutcome) {
        match take {
            ClipOutcome::Recorded { .. } => self.recorded += 1,
            ClipOutcome::NotFilled { .. } => {
                self.recorded += 1;
                self.not_filled += 1;
            }
            ClipOutcome::Missing => self.missing += 1,
            ClipOutcome::NotReplaced => self.not_replaced += 1,
            ClipOutcome::Skipped => self.skipped += 1,
        }
    }
}

pub fn recorded_sentence(takes: &[ClipOutcome]) -> String {
    let words = words_in(Language::English);
    let counts = TakeCounts::of(takes);
    let recorded = Message {
        key: "clips_recorded".to_owned(),
        facts: BTreeMap::from([
            ("recorded".to_owned(), counts.recorded.to_string()),
            ("planned".to_owned(), takes.len().to_string()),
        ]),
    };
    let said = [
        Some(words.sentence(&recorded)),
        counted(&words, "clips_not_filled", counts.not_filled),
        counted(&words, "clips_missing", counts.missing),
        counted(&words, "clips_not_replaced", counts.not_replaced),
        counted(&words, "clips_skipped", counts.skipped),
    ];
    said.into_iter().flatten().collect::<Vec<_>>().join(" ")
}

fn counted(words: &Words, key: &str, count: usize) -> Option<String> {
    if count == 0 {
        return None;
    }
    Some(words.sentence(&Message {
        key: key.to_owned(),
        facts: BTreeMap::from([("count".to_owned(), count.to_string())]),
    }))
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
        recorder_ready(self.recorder)?;
        let demo = unpacked_demo(request.match_id, self.library, &request.work_folder)?;
        let watch = WatchRequest {
            demo: &demo,
            tick: request.tick,
            viewer: &request.viewer,
        };
        self.recorder.watch(&watch)?;
        Ok(Reply::of(()))
    }
}
