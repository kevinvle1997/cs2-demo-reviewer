use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use csmango_driver_library::open_library;
use csmango_driver_os::{RecorderPlaces, open_recorder_driver, open_recorder_video_driver};
use csmango_engine::{
    ClipOutcome, ClipSettings, LogEvent, MatchId, Problem, Settings, VideoDriver, clip_file,
    pauses_the_queue, read_settings, recorded_nothing, recorder_ready,
};
use csmango_feature_clips::{
    ClipsDeleted, KeptClip, MatchClips, PlanClipsController, PlanRequest, RecordClipsController,
    RecordRequest, WatchClipController, WatchInGame, clip_space, deleted_sentence, over_limits,
    unpacked_demo,
};
use futures_channel::mpsc::UnboundedSender;

use super::{
    CLIPS_FOLDER, ClipsShown, RECORDING_FOLDER, Recorded, Store, StoreEvent, StoreMessage,
    WATCH_STARTED, WatchMoment, recorder_places, sentence,
};
use crate::log_file::append_log;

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
        let match_id = clips.match_id;
        let file = |clip| clip_file(&folder, match_id, clip);
        let files: Vec<PathBuf> = clips.plan.clips.iter().map(file).collect();
        let size = |file: &PathBuf| std::fs::metadata(file).ok().map(|facts| facts.len());
        self.tell(StoreEvent::Clips(Box::new(ClipsShown {
            kept: files.iter().map(size).collect(),
            files,
            clips,
            recording: self.recorder.recording,
            video: self.clip_video(),
            gave_up: self.recorder.queue.problem_of(match_id).map(sentence),
        })));
    }

    fn clip_video(&self) -> Arc<dyn VideoDriver> {
        let settings = read_settings(self.files.settings.as_ref()).unwrap_or_default();
        let places = recorder_places(&settings, &self.data_folder);
        Arc::from(open_recorder_video_driver(places))
    }

    /// The user asked for this run, which lets a paused queue go on if
    /// the run makes a clip. One that did not start shows nothing about
    /// the recorder, so it leaves the queue as it is.
    pub(super) fn record_clips_as_asked(&mut self, clips: MatchClips) {
        let was_recording = self.recorder.recording;
        self.record_clips(clips);
        if self.recorder.recording && !was_recording {
            self.recorder.paused = false;
        }
    }

    pub(super) fn record_clips(&mut self, clips: MatchClips) {
        if self.recorder.recording {
            return self.say_of_clips(&Problem::AlreadyRecording);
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
        let failed = StoreMessage::ClipsRecorded(Box::new(Recorded {
            clips: clips.clone(),
            takes: Err(Problem::Unexpected),
            ran: Duration::ZERO,
        }));
        self.tell_clips(clips);
        self.on_a_thread("record", failed, |work| {
            record_and_report(to_record, work);
        });
    }

    fn ready_to_record(&self) -> Result<Settings, Problem> {
        let settings = read_settings(self.files.settings.as_ref())?;
        let recorder = open_recorder_driver(recorder_places(&settings, &self.data_folder));
        recorder_ready(recorder.as_ref())?;
        Ok(settings)
    }

    /// The demo could not be unpacked, so nothing was recorded. A disk
    /// that is full would fail the next match the same way.
    pub(super) fn recording_not_started(&mut self, (clips, problem): (MatchClips, Problem)) {
        self.recorder.recording = false;
        self.clip_run_failed(clips.match_id, &problem);
        self.tell_clips(clips);
        self.say_of_clips(&problem);
    }

    /// A run that made no clip keeps its match in the queue, with the try
    /// noted. The queue then waits for the user: a recorder that a CS2
    /// update broke would otherwise start the game for every queued match
    /// and make nothing. A PC that was not ready is no sign of that.
    fn clip_run_failed(&mut self, match_id: MatchId, problem: &Problem) {
        self.recorder.paused |= pauses_the_queue(problem);
        self.clip_try_failed(match_id, problem);
        self.tell_recorder();
    }

    pub(super) fn clips_recorded(&mut self, recorded: Recorded) {
        self.recorder.recording = false;
        self.log_recorded(&recorded);
        let failure = match &recorded.takes {
            Ok(reply) if recorded_nothing(&reply.value) => Some(Problem::ClipsNotMade),
            Ok(_) => None,
            Err(problem) => Some(problem.clone()),
        };
        match &failure {
            Some(problem) => self.clip_run_failed(recorded.clips.match_id, problem),
            None => self.clips_done_for(recorded.clips.match_id),
        }
        self.tell_clips(recorded.clips);
        self.tidy_clips();
        self.measure_clips();
        match recorded.takes {
            Ok(reply) => reply
                .sentences
                .into_iter()
                .for_each(|said| self.tell(StoreEvent::ClipsSaid(said))),
            Err(problem) => self.say_of_clips(&problem),
        }
    }

    fn log_recorded(&self, recorded: &Recorded) {
        let takes = recorded
            .takes
            .as_ref()
            .map_or(&[][..], |reply| &reply.value);
        let count = |outcome: ClipOutcome| takes.iter().filter(|take| **take == outcome).count();
        let (missing, skipped) = (count(ClipOutcome::Missing), count(ClipOutcome::Skipped));
        let small = |count: usize| u16::try_from(count).unwrap_or(u16::MAX);
        let clips_recorded = LogEvent::ClipsRecorded {
            planned: small(recorded.clips.plan.clips.len()),
            recorded: small(takes.len() - missing - skipped),
            missing: small(missing),
            ran_ms: u32::try_from(recorded.ran.as_millis()).unwrap_or(u32::MAX),
            problem: recorded.takes.as_ref().err().cloned(),
        };
        append_log(&self.data_folder, &clips_recorded);
    }

    pub(super) fn say_of_clips(&self, problem: &Problem) {
        self.log_said(problem);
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
        let data_folder = self.data_folder.clone();
        let request = WatchInGame {
            match_id: moment.match_id,
            work_folder: self.data_folder.join(RECORDING_FOLDER),
            tick: moment.tick,
            viewer: moment.viewer.clone(),
        };
        let told = self.told.clone();
        thread::spawn(move || {
            watch_and_report(&request, places, &library_folder, &data_folder, &told);
        });
    }
}

impl Store {
    /// Deletes what Settings > Clips asks to go by itself: clips past an
    /// age, then the oldest past a size. Run as the app starts and after a
    /// recording, never during one.
    pub(super) fn tidy_clips(&mut self) {
        let Some(settings) = self.settings_or_say() else {
            return;
        };
        let (days, gb) = (
            settings.clips.delete_after_days,
            settings.clips.keep_at_most_gb,
        );
        if (days, gb) == (0, 0) || self.recorder.recording {
            return;
        }
        let kept = kept_clips(&self.data_folder.join(CLIPS_FOLDER));
        let over = over_limits(&kept, days, gb);
        if !over.is_empty() {
            self.delete_clips(&over.files);
        }
    }

    pub(super) fn measure_clips(&self) {
        let kept = kept_clips(&self.data_folder.join(CLIPS_FOLDER));
        self.tell(StoreEvent::ClipSpace(Box::new(clip_space(&kept))));
    }

    /// Removes the files asked for, and only recorded clips among them.
    /// A run writes into the clips folder, so nothing is removed while one
    /// records.
    pub(super) fn delete_clips(&self, files: &[PathBuf]) {
        if self.recorder.recording {
            return self.tell(StoreEvent::ClipsDeleted(DELETE_WHILE_RECORDING.to_owned()));
        }
        let folder = self.data_folder.join(CLIPS_FOLDER);
        let mut done = ClipsDeleted::default();
        for file in files {
            match remove_clip(file, &folder) {
                Removed::Freed(bytes) => {
                    done.deleted += 1;
                    done.freed += bytes;
                }
                Removed::GoneAlready => {}
                Removed::Stayed => done.left += 1,
            }
        }
        self.tell(StoreEvent::ClipsDeleted(deleted_sentence(&done)));
        self.measure_clips();
    }
}

const DELETE_WHILE_RECORDING: &str = "Can't delete clips while recording.";
/// A player let go of a clip a moment ago: its FFmpeg may still be
/// closing, and Windows keeps an open file from being removed.
const REMOVE_TRIES: u32 = 4;
const REMOVE_WAIT: Duration = Duration::from_millis(150);

fn is_a_clip(file: &Path, folder: &Path) -> bool {
    let ending = file.extension().is_some_and(|ending| ending == CLIP_ENDING);
    ending && file.parent() == Some(folder)
}

const CLIP_ENDING: &str = "mp4";

enum Removed {
    Freed(u64),
    GoneAlready,
    /// Still there, or not a recorded clip.
    Stayed,
}

/// Removes a clip, and believes it gone only once it is seen gone.
fn remove_clip(file: &Path, folder: &Path) -> Removed {
    if !is_a_clip(file, folder) {
        return Removed::Stayed;
    }
    let Ok(facts) = std::fs::metadata(file) else {
        return Removed::GoneAlready;
    };
    for tried in 1..=REMOVE_TRIES {
        if std::fs::remove_file(file).is_ok() || tried == REMOVE_TRIES {
            break;
        }
        thread::sleep(REMOVE_WAIT);
    }
    if file.exists() {
        Removed::Stayed
    } else {
        Removed::Freed(facts.len())
    }
}

fn kept_clips(folder: &Path) -> Vec<KeptClip> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let now = SystemTime::now();
    entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.path();
            let facts = entry.metadata().ok()?;
            (facts.is_file() && is_a_clip(&file, folder)).then_some(())?;
            let written = facts.modified().unwrap_or(now);
            Some(KeptClip {
                file,
                bytes: facts.len(),
                age: now.duration_since(written).unwrap_or_default(),
            })
        })
        .collect()
}

fn watch_and_report(
    request: &WatchInGame,
    places: RecorderPlaces,
    library_folder: &Path,
    data_folder: &Path,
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
        Err(problem) => {
            append_log(
                data_folder,
                &LogEvent::ProblemSaid {
                    problem: problem.clone(),
                },
            );
            sentence(&problem)
        }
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
    let started = Instant::now();
    let takes = controller.record(&request);
    let _ = std::fs::remove_file(&request.demo);
    let recorded = Recorded {
        clips: request.clips,
        takes,
        ran: started.elapsed(),
    };
    let _ = work.send(StoreMessage::ClipsRecorded(Box::new(recorded)));
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{Removed, is_a_clip, kept_clips, remove_clip};

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("csmango-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the temp folder is writable");
        folder
    }

    fn write(file: &Path, bytes: usize) {
        std::fs::write(file, vec![0_u8; bytes]).expect("the temp folder is writable");
    }

    fn assert_kept_is_the_clip_alone(clips: &Path, clip: &Path) {
        let kept = kept_clips(clips);
        assert_eq!(
            kept.len(),
            1,
            "only the clip is listed, not the note beside it"
        );
        assert_eq!(kept[0].file, clip, "the listed clip is the recorded file");
        assert_eq!(kept[0].bytes, 2_000, "the listed clip has its size on disk");
    }

    #[test]
    fn only_recorded_clips_in_the_clips_folder_are_listed_and_removed() {
        let clips = folder("clips-kept");
        let clip = clips.join("01fdf65659abd603_p0_r04_k1_own.mp4");
        let note = clips.join("notes.txt");
        write(&clip, 2_000);
        write(&note, 10);
        assert_kept_is_the_clip_alone(&clips, &clip);

        assert!(
            matches!(remove_clip(&note, &clips), Removed::Stayed),
            "a file that is not a clip is not removed"
        );
        assert!(note.exists(), "the note is still there");
        let elsewhere = folder("clips-elsewhere").join("a.mp4");
        write(&elsewhere, 10);
        assert!(
            !is_a_clip(&elsewhere, &clips),
            "an MP4 outside the clips folder is not a clip"
        );
        assert!(
            matches!(remove_clip(&elsewhere, &clips), Removed::Stayed),
            "an MP4 outside the clips folder is not removed"
        );
        assert!(elsewhere.exists(), "the MP4 elsewhere is still there");

        assert!(
            matches!(remove_clip(&clip, &clips), Removed::Freed(2_000)),
            "removing a clip frees its size"
        );
        assert!(!clip.exists(), "the removed clip is gone from disk");
        assert!(
            matches!(remove_clip(&clip, &clips), Removed::GoneAlready),
            "removing it again finds it gone"
        );
        assert!(
            kept_clips(&clips).is_empty(),
            "no clip is listed once it is removed"
        );
    }

    #[test]
    fn a_missing_clips_folder_holds_no_clips() {
        let gone = std::env::temp_dir().join("csmango-no-such-clips-folder");
        assert!(
            kept_clips(&gone).is_empty(),
            "a folder that is not there lists no clips"
        );
    }
}
