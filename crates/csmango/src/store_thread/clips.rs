use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;

use csmango_driver_library::open_library;
use csmango_driver_os::{RecorderPlaces, open_recorder_driver};
use csmango_engine::{ClipSettings, Problem, Settings, clip_file, read_settings, recorder_ready};
use csmango_feature_clips::{
    MatchClips, PlanClipsController, PlanRequest, RecordClipsController, RecordRequest,
    WatchClipController, WatchInGame, unpacked_demo,
};
use futures_channel::mpsc::UnboundedSender;

use super::{
    CLIPS_FOLDER, ClipsShown, RECORDING_FOLDER, Recorded, Store, StoreEvent, StoreMessage,
    TOOLS_FOLDER, WATCH_STARTED, WatchMoment, recorder_places, sentence,
};

impl Store {
    pub(super) fn plan_clips(&self, request: &PlanRequest) {
        let controller = PlanClipsController {
            store: self.store(),
            tuning: &self.tuning,
        };
        match controller.plan(request) {
            Ok(reply) => self.tell_clips(reply.value),
            Err(problem) => self.say(&problem),
        }
    }

    fn tell_clips(&self, clips: MatchClips) {
        let folder = self.data_folder.join(CLIPS_FOLDER);
        let file = |clip| clip_file(&folder, clips.match_id, clip);
        let files: Vec<PathBuf> = clips.plan.clips.iter().map(file).collect();
        let size = |file: &PathBuf| std::fs::metadata(file).ok().map(|facts| facts.len());
        self.tell(StoreEvent::Clips(Box::new(ClipsShown {
            kept: files.iter().map(size).collect(),
            files,
            clips,
            recording: self.recorder.recording,
            tools: self.data_folder.join(TOOLS_FOLDER),
        })));
    }

    pub(super) fn record_clips(&mut self, clips: MatchClips) {
        if self.recorder.recording {
            return;
        }
        let settings = match self.ready_to_record() {
            Ok(settings) => settings,
            Err(problem) => return self.say_of_clips(&problem),
        };
        let to_record = ToRecord {
            clips: clips.clone(),
            settings: settings.clips.clone(),
            clips_folder: self.data_folder.join(CLIPS_FOLDER),
            library_folder: self.library_folder.clone(),
            work_folder: self.data_folder.join(RECORDING_FOLDER),
            places: recorder_places(&settings, &self.data_folder),
        };
        self.recorder.recording = true;
        self.tell_clips(clips);
        let work = self.work.clone();
        thread::spawn(move || record_and_report(to_record, &work));
    }

    fn ready_to_record(&self) -> Result<Settings, Problem> {
        let settings = read_settings(self.files.settings.as_ref())?;
        let recorder = open_recorder_driver(recorder_places(&settings, &self.data_folder));
        recorder_ready(recorder.as_ref())?;
        Ok(settings)
    }

    /// The demo could not be unpacked, so nothing was recorded; the match
    /// stays in the queue, as when the recorder is not ready.
    pub(super) fn recording_not_started(&mut self, (clips, problem): (MatchClips, Problem)) {
        self.recorder.recording = false;
        self.tell_clips(clips);
        self.say_of_clips(&problem);
    }

    pub(super) fn clips_recorded(&mut self, recorded: Recorded) {
        self.recorder.recording = false;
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

    /// Unpacks the demo and starts the game on a thread of their own: the
    /// unpack alone takes 0.2-0.3 s, which the store spent not answering.
    pub(super) fn watch_in_game(&self, moment: &WatchMoment) {
        if self.recorder.recording {
            return self.say_of_clips(&Problem::GameIsOpen);
        }
        let settings = match read_settings(self.files.settings.as_ref()) {
            Ok(settings) => settings,
            Err(problem) => return self.say_of_clips(&problem),
        };
        let places = recorder_places(&settings, &self.data_folder);
        let library_folder = self.library_folder.clone();
        let request = WatchInGame {
            match_id: moment.match_id,
            work_folder: self.data_folder.join(RECORDING_FOLDER),
            tick: moment.tick,
            viewer: moment.viewer.clone(),
        };
        let told = self.told.clone();
        thread::spawn(move || watch_and_report(&request, places, &library_folder, &told));
    }
}

fn watch_and_report(
    request: &WatchInGame,
    places: RecorderPlaces,
    library_folder: &std::path::Path,
    told: &UnboundedSender<StoreEvent>,
) {
    let watched = open_library(library_folder)
        .map_err(Problem::from)
        .and_then(|library| {
            let recorder = open_recorder_driver(places);
            let controller = WatchClipController {
                recorder: recorder.as_ref(),
                library: library.as_ref(),
            };
            controller.watch(request)
        });
    let said = match watched {
        Ok(_) => WATCH_STARTED.to_owned(),
        Err(problem) => sentence(&problem),
    };
    let _ = told.unbounded_send(StoreEvent::ClipsSaid(said));
}

/// What a recording needs, gathered on the store thread and taken to the
/// recorder's.
struct ToRecord {
    clips: MatchClips,
    settings: ClipSettings,
    clips_folder: PathBuf,
    library_folder: PathBuf,
    work_folder: PathBuf,
    places: RecorderPlaces,
}

/// The demo is unpacked here rather than on the store thread: it takes
/// 0.2-0.3 s, and every request asked meanwhile waited for it.
fn unpack_for(to_record: &ToRecord) -> Result<PathBuf, Problem> {
    let library = open_library(&to_record.library_folder)?;
    unpacked_demo(
        to_record.clips.match_id,
        library.as_ref(),
        &to_record.work_folder,
    )
}

fn record_and_report(to_record: ToRecord, work: &Sender<StoreMessage>) {
    let demo = match unpack_for(&to_record) {
        Ok(demo) => demo,
        Err(problem) => {
            let message = StoreMessage::RecordingNotStarted(Box::new((to_record.clips, problem)));
            let _ = work.send(message);
            return;
        }
    };
    let request = RecordRequest {
        clips: to_record.clips,
        demo,
        clips_folder: to_record.clips_folder,
        settings: to_record.settings,
    };
    let recorder = open_recorder_driver(to_record.places);
    let controller = RecordClipsController {
        recorder: recorder.as_ref(),
    };
    let said = controller.record(&request).map(|reply| reply.sentences);
    let _ = std::fs::remove_file(&request.demo);
    let recorded = Recorded {
        clips: request.clips,
        said,
    };
    let _ = work.send(StoreMessage::ClipsRecorded(Box::new(recorded)));
}
