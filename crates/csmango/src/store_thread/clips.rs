//! Clips on the store thread: planning a match's clips, recording them
//! on a thread of their own, and opening the game on one moment.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use csmango_driver_os::{RecorderPlaces, open_recorder_driver};
use csmango_engine::{MatchId, Problem, Settings, clip_file, recorder_ready};
use csmango_feature_clips::{
    MatchClips, PlanClipsController, PlanRequest, RecordClipsController, RecordRequest,
    WatchClipController, WatchInGame, unpacked_demo,
};
use csmango_feature_review::kept_settings;

use super::{
    CLIPS_FOLDER, ClipsShown, RECORDING_FOLDER, Recorded, Store, StoreEvent, StoreMessage,
    TOOLS_FOLDER, WATCH_STARTED, WatchMoment, recorder_places, sentence,
};

impl Store {
    pub(super) fn plan_clips(&self, request: &PlanRequest) {
        let controller = PlanClipsController {
            store: self.store(),
        };
        match controller.plan(request) {
            Ok(reply) => self.tell_clips(reply.value),
            Err(problem) => self.say(&problem),
        }
    }

    /// The clips with which of their files are there now.
    fn tell_clips(&self, clips: MatchClips) {
        let folder = self.data_folder.join(CLIPS_FOLDER);
        let file = |clip| clip_file(&folder, clips.match_id, clip);
        let files: Vec<PathBuf> = clips.plan.clips.iter().map(file).collect();
        let size = |file: &PathBuf| std::fs::metadata(file).ok().map(|facts| facts.len());
        self.tell(StoreEvent::Clips(Box::new(ClipsShown {
            kept: files.iter().map(size).collect(),
            files,
            clips,
            recording: self.recording,
            tools: self.data_folder.join(TOOLS_FOLDER),
        })));
    }

    /// The demo is unpacked here, and the run itself waits on the game on
    /// a thread of its own, which reports back when the game has closed.
    pub(super) fn record_clips(&mut self, clips: MatchClips) {
        if self.recording {
            return;
        }
        let (settings, demo) = match self.ready_to_record(clips.match_id) {
            Ok(ready) => ready,
            Err(problem) => return self.say_of_clips(&problem),
        };
        let request = RecordRequest {
            clips: clips.clone(),
            demo,
            clips_folder: self.data_folder.join(CLIPS_FOLDER),
            settings: settings.clips.clone(),
        };
        self.recording = true;
        self.tell_clips(clips);
        let (work, places) = (
            self.work.clone(),
            recorder_places(&settings, &self.data_folder),
        );
        thread::spawn(move || record_and_report(request, places, &work));
    }

    /// The settings and the unpacked demo of a run. The recorder is asked
    /// first whether it can start, so a refusal unpacks nothing.
    fn ready_to_record(&self, match_id: MatchId) -> Result<(Settings, PathBuf), Problem> {
        let settings = kept_settings(self.settings.as_ref())?;
        let recorder = open_recorder_driver(recorder_places(&settings, &self.data_folder));
        recorder_ready(recorder.as_ref(), &mut Vec::new())?;
        let work_folder = self.data_folder.join(RECORDING_FOLDER);
        let demo = unpacked_demo(match_id, self.library.as_ref(), &work_folder)?;
        Ok((settings, demo))
    }

    pub(super) fn clips_recorded(&mut self, recorded: Recorded) {
        self.recording = false;
        self.clips_done_for(recorded.clips.match_id);
        self.tell_clips(recorded.clips);
        match recorded.said {
            Ok(sentences) => sentences
                .into_iter()
                .for_each(|said| self.tell(StoreEvent::ClipsSaid(said))),
            Err(problem) => self.say_of_clips(&problem),
        }
    }

    pub(super) fn say_of_clips(&self, problem: &Problem) {
        self.tell(StoreEvent::ClipsSaid(sentence(problem)));
    }

    pub(super) fn watch_in_game(&self, moment: &WatchMoment) {
        if self.recording {
            return self.say_of_clips(&Problem::GameIsOpen);
        }
        let watched = kept_settings(self.settings.as_ref()).and_then(|settings| {
            let recorder = open_recorder_driver(recorder_places(&settings, &self.data_folder));
            let controller = WatchClipController {
                recorder: recorder.as_ref(),
                library: self.library.as_ref(),
            };
            controller.watch(&WatchInGame {
                match_id: moment.match_id,
                work_folder: self.data_folder.join(RECORDING_FOLDER),
                tick: moment.tick,
                viewer: moment.viewer.clone(),
            })
        });
        match watched {
            Ok(_) => self.tell(StoreEvent::ClipsSaid(WATCH_STARTED.to_owned())),
            Err(problem) => self.say_of_clips(&problem),
        }
    }
}

fn record_and_report(request: RecordRequest, places: RecorderPlaces, work: &Sender<StoreMessage>) {
    let recorder = open_recorder_driver(places);
    let controller = RecordClipsController {
        recorder: recorder.as_ref(),
    };
    let said = controller.record(&request).map(|reply| reply.sentences);
    // The unpacked demo is as large as the match and of no use after the run.
    let _ = std::fs::remove_file(&request.demo);
    let recorded = Recorded {
        clips: request.clips,
        said,
    };
    let _ = work.send(StoreMessage::ClipsRecorded(Box::new(recorded)));
}
