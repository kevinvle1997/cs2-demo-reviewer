//! Recording on the store thread: setting HLAE and FFmpeg up with one
//! click, and the queue of imported matches recorded by themselves once
//! CS2 is closed and the PC has been left alone.

use std::thread;
use std::time::Duration;

use csmango_driver_download::open_download_driver;
use csmango_driver_os::{idle_time, open_recorder_driver};
use csmango_engine::{
    AutoRecord, AutoRecordFacts, HLAE_PROGRAM, MatchAsk, MatchId, Problem, RecorderFacts, Settings,
    SetupDrivers, auto_record, auto_record_line, open_match, read_clip_queue, save_clip_queue,
    set_up_recorder,
};
use csmango_feature_clips::{PlanClipsController, plan_request};

use super::{
    Store, StoreEvent, StoreMessage, TOOLS_FOLDER, kept_settings, recorder_places, sentence,
};

/// How often the queue looks whether it may record. Each look asks the
/// system whether CS2 runs, so not more often than this.
pub(super) const LOOK_EVERY: Duration = Duration::from_secs(30);
const SET_UP_DONE: &str = "Recording is ready.";

/// What the Clips screen shows about the recorder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RecorderShown {
    pub(crate) set_up: bool,
    pub(crate) setting_up: bool,
    /// What the queue of matches waits for, when one waits.
    pub(crate) waiting: Option<String>,
}

/// Tells the store thread to look at the queue now and then, for as long
/// as it runs.
pub(super) fn start_the_clock(work: std::sync::mpsc::Sender<StoreMessage>) {
    thread::spawn(move || {
        while work.send(StoreMessage::RecordingTick).is_ok() {
            thread::sleep(LOOK_EVERY);
        }
    });
}

impl Store {
    pub(super) fn read_the_clip_queue(&mut self) {
        match read_clip_queue(self.clip_queue_file.as_ref(), &mut Vec::new()) {
            Ok(queue) => self.clip_queue = queue,
            Err(problem) => self.say(&problem),
        }
    }

    fn save_the_clip_queue(&self) {
        if let Err(problem) = save_clip_queue(
            &self.clip_queue,
            self.clip_queue_file.as_ref(),
            &mut Vec::new(),
        ) {
            self.say(&problem);
        }
    }

    /// What the recorder says about this PC. An error (no Windows) reads
    /// as nothing found.
    pub(super) fn recorder_facts(&self, settings: &Settings) -> RecorderFacts {
        let recorder = open_recorder_driver(recorder_places(settings, &self.data_folder));
        recorder.facts().unwrap_or(RecorderFacts {
            game_found: false,
            recorder_found: self
                .data_folder
                .join(TOOLS_FOLDER)
                .join(HLAE_PROGRAM)
                .is_file(),
            game_running: false,
        })
    }

    pub(super) fn set_up_recorder(&mut self) {
        if self.setting_up {
            return;
        }
        let settings = match kept_settings(self.settings.as_ref()) {
            Ok(settings) => settings,
            Err(problem) => return self.say_of_clips(&problem),
        };
        self.setting_up = true;
        self.tell_recorder();
        let (work, places) = (
            self.work.clone(),
            recorder_places(&settings, &self.data_folder),
        );
        thread::spawn(move || {
            let download = open_download_driver();
            let recorder = open_recorder_driver(places);
            let drivers = SetupDrivers {
                download: download.as_ref(),
                recorder: recorder.as_ref(),
            };
            let done = set_up_recorder(drivers, &mut Vec::new());
            let _ = work.send(StoreMessage::RecorderSetUp(done));
        });
    }

    pub(super) fn recorder_set_up(&mut self, done: Result<(), Problem>) {
        self.setting_up = false;
        match done {
            Ok(()) => self.tell(StoreEvent::ClipsSaid(SET_UP_DONE.to_owned())),
            Err(problem) => self.say_of_clips(&problem),
        }
        self.tell_recorder();
    }

    /// A match was imported: its clips wait for the PC to be free.
    pub(super) fn queue_clips_of(&mut self, match_id: MatchId) {
        let records = kept_settings(self.settings.as_ref())
            .is_ok_and(|settings| settings.clips.record_by_itself);
        if records {
            self.clip_queue.add(match_id);
            self.save_the_clip_queue();
            self.tell_recorder();
        }
    }

    /// A run for this match ended, by itself or on a press: it waits no more.
    pub(super) fn clips_done_for(&mut self, match_id: MatchId) {
        if self.clip_queue.matches.contains(&match_id) {
            self.clip_queue.remove(match_id);
            self.save_the_clip_queue();
        }
        self.tell_recorder();
    }

    fn auto_record_now(&self, settings: &Settings) -> (AutoRecord, Duration) {
        let facts = self.recorder_facts(settings);
        let idle_needed = Duration::from_secs(u64::from(settings.clips.idle_minutes) * 60);
        let state = auto_record(&AutoRecordFacts {
            on: settings.clips.record_by_itself,
            set_up: facts.recorder_found && facts.game_found,
            me_known: settings.my_steam_id.is_some(),
            waiting: self.clip_queue.matches.len(),
            recording: self.recording,
            game_running: facts.game_running,
            idle: idle_time(),
            idle_needed,
        });
        (state, idle_needed)
    }

    pub(super) fn tell_recorder(&self) {
        let Ok(settings) = kept_settings(self.settings.as_ref()) else {
            return;
        };
        let (state, idle_needed) = self.auto_record_now(&settings);
        let waiting = self.clip_queue.matches.len();
        self.tell(StoreEvent::Recorder(RecorderShown {
            set_up: self.recorder_facts(&settings).recorder_found,
            setting_up: self.setting_up,
            waiting: auto_record_line(state, waiting, idle_needed),
        }));
    }

    /// Starts the next waiting match's run when the PC is free for it.
    pub(super) fn recording_tick(&mut self) {
        let Ok(settings) = kept_settings(self.settings.as_ref()) else {
            return;
        };
        let (state, _) = self.auto_record_now(&settings);
        if state == AutoRecord::Start {
            self.record_the_next(&settings);
        }
        self.tell_recorder();
    }

    /// Plans the next waiting match the way the Clips screen would, with
    /// its flags as the user's thresholds make them, and records it.
    fn record_the_next(&mut self, settings: &Settings) {
        let Some(match_id) = self.clip_queue.next() else {
            return;
        };
        let ask = MatchAsk {
            match_id,
            tuning: &self.tuning,
        };
        let planned = open_match(ask, self.store(), &mut Vec::new()).and_then(|open| {
            let request = plan_request(&open, settings).ok_or(Problem::Unexpected)?;
            let controller = PlanClipsController {
                store: self.store(),
            };
            controller.plan(&request)
        });
        match planned {
            Ok(reply) if !reply.value.plan.clips.is_empty() => self.record_clips(reply.value),
            // Not a match the user played in, or one without a death.
            Ok(_) => self.clips_done_for(match_id),
            Err(problem) => {
                self.clips_done_for(match_id);
                self.tell(StoreEvent::ClipsSaid(sentence(&problem)));
            }
        }
    }
}
