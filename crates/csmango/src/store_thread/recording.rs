use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use csmango_driver_download::open_download_driver;
use csmango_driver_os::{
    RecorderPlaces, clips_record_here, full_screen, idle_time, open_folder_driver,
    open_recorder_driver, open_settings_driver,
};
use csmango_engine::{
    AutoRecord, AutoRecordFacts, ClipQueue, HLAE_PROGRAM, KeptRead, MatchAsk, MatchId, PcNow,
    Problem, RecorderFacts, RecordingTools, Settings, SetupDrivers, auto_record, auto_record_line,
    change_kept, open_match, read_kept_or_set_aside, read_settings, set_up_recorder,
};
use csmango_feature_clips::{PlanClipsController, plan_request};

use super::{Store, StoreEvent, StoreMessage, TOOLS_FOLDER, recorder_places};
use crate::panics::JOB_THREADS;

/// How often the queue looks whether it may record. Each look asks the
/// system whether CS2 runs, so not more often than this.
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(30);
const SET_UP_DONE: &str = "Recording is ready.";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RecorderShown {
    pub(crate) tools: RecordingTools,
    pub(crate) setting_up: bool,
    pub(crate) waiting: Option<String>,
}

/// What the clock found out about the PC, on its own thread. A look
/// starts programs (`tasklist`, and `reg` while no game folder is set) that
/// take a few hundred milliseconds on Windows. On the store thread, four
/// looks every 30 seconds held up opening a match or a round.
pub(super) struct Looked {
    /// The places looked in; the facts hold only while the settings name
    /// the same ones.
    places: RecorderPlaces,
    facts: RecorderFacts,
    game_replays: Option<PathBuf>,
}

pub(super) fn start_the_clock(work: Sender<StoreMessage>, data_folder: PathBuf) {
    let tick = move || {
        let settings = open_settings_driver(&data_folder);
        loop {
            // Settings that cannot be read now leave the look to the store,
            // and so does a look that panicked: the clock itself goes on,
            // or nothing would be imported or recorded for the rest of
            // the run with nothing to show it.
            let look = || {
                let settings = read_settings(settings.as_ref()).ok()?;
                Some(Box::new(look_at_the_pc(&settings, &data_folder)))
            };
            let looked = catch_unwind(AssertUnwindSafe(look)).ok().flatten();
            if work.send(StoreMessage::RecordingTick(looked)).is_err() {
                return;
            }
            thread::sleep(LOOK_EVERY);
        }
    };
    thread::Builder::new()
        .name(format!("{JOB_THREADS}clock"))
        .spawn(tick)
        .expect("the PC can start one more thread");
}

fn look_at_the_pc(settings: &Settings, data_folder: &Path) -> Looked {
    let places = recorder_places(settings, data_folder);
    Looked {
        facts: facts_at(places.clone(), data_folder),
        game_replays: open_folder_driver(places.game.clone()).game_replays(),
        places,
    }
}

fn facts_at(places: RecorderPlaces, data_folder: &Path) -> RecorderFacts {
    let recorder = open_recorder_driver(places);
    recorder.facts().unwrap_or(RecorderFacts {
        game_found: false,
        recorder_found: data_folder.join(TOOLS_FOLDER).join(HLAE_PROGRAM).is_file(),
        game_running: false,
        steam_running: false,
    })
}

impl Store {
    pub(super) fn read_the_clip_queue(&mut self) {
        let read = read_kept_or_set_aside(self.files.clip_queue.as_ref());
        self.keep_the_clip_queue(read);
    }

    fn change_the_clip_queue(&mut self, change: impl FnOnce(&mut ClipQueue)) {
        let changed = change_kept(self.files.clip_queue.as_ref(), change);
        self.keep_the_clip_queue(changed);
    }

    fn keep_the_clip_queue(&mut self, read: Result<KeptRead<ClipQueue>, Problem>) {
        match read {
            Ok(KeptRead { value, set_aside }) => {
                self.recorder.queue = value;
                if let Some(problem) = set_aside {
                    self.say(&problem);
                }
            }
            Err(problem) => self.say(&problem),
        }
    }

    /// The clock's last look, while the settings name the same places.
    fn last_look(&self, settings: &Settings) -> Option<&Looked> {
        let places = recorder_places(settings, &self.data_folder);
        self.recorder
            .looked
            .as_deref()
            .filter(|looked| looked.places == places)
    }

    pub(super) fn recorder_facts(&self, settings: &Settings) -> RecorderFacts {
        match self.last_look(settings) {
            Some(looked) => looked.facts,
            None => facts_at(
                recorder_places(settings, &self.data_folder),
                &self.data_folder,
            ),
        }
    }

    fn recording_tools(&self, settings: &Settings) -> RecordingTools {
        if !clips_record_here() {
            return RecordingTools::NeedsWindows;
        }
        let facts = self.recorder_facts(settings);
        if !facts.recorder_found {
            return RecordingTools::NotDownloaded;
        }
        if !facts.game_found {
            return RecordingTools::GameNotFound;
        }
        RecordingTools::Ready
    }

    /// What the PC is doing: the clock's last look at its programs, and
    /// the two things the system answers at once.
    pub(super) fn pc_now(&self, settings: &Settings) -> PcNow {
        let facts = self.recorder_facts(settings);
        PcNow {
            game_running: facts.game_running,
            steam_running: facts.steam_running,
            idle: idle_time(),
            full_screen: full_screen(),
        }
    }

    pub(super) fn game_replays(&self, settings: &Settings) -> Option<PathBuf> {
        match self.last_look(settings) {
            Some(looked) => looked.game_replays.clone(),
            None => {
                let places = recorder_places(settings, &self.data_folder);
                open_folder_driver(places.game).game_replays()
            }
        }
    }

    pub(super) fn looked_at_the_pc(&mut self, looked: Option<Box<Looked>>) {
        self.recorder.looked = looked;
    }

    pub(super) fn set_up_recorder(&mut self) {
        if self.recorder.setting_up {
            return;
        }
        let settings = match read_settings(self.files.settings.as_ref()) {
            Ok(settings) => settings,
            Err(problem) => return self.say_of_clips(&problem),
        };
        self.recorder.setting_up = true;
        self.tell_recorder();
        let places = recorder_places(&settings, &self.data_folder);
        let failed = StoreMessage::RecorderSetUp(Err(Problem::Unexpected));
        self.on_a_thread("recorder setup", failed, |work| {
            let download = open_download_driver();
            let recorder = open_recorder_driver(places);
            let drivers = SetupDrivers {
                download: download.as_ref(),
                recorder: recorder.as_ref(),
            };
            let done = set_up_recorder(drivers).map_err(Problem::from);
            let _ = work.send(StoreMessage::RecorderSetUp(done));
        });
    }

    pub(super) fn recorder_set_up(&mut self, done: Result<(), Problem>) {
        self.recorder.setting_up = false;
        // The tools are new: the next facts look again.
        self.recorder.looked = None;
        match done {
            Ok(()) => {
                // The tools were what a run with no clips was missing.
                self.recorder.paused = false;
                self.tell(StoreEvent::ClipsSaid(SET_UP_DONE.to_owned()));
            }
            Err(problem) => self.say_of_clips(&problem),
        }
        self.tell_recorder();
    }

    pub(super) fn queue_clips_of(&mut self, match_id: MatchId) {
        let records = self
            .settings_or_say()
            .is_some_and(|settings| settings.clips.record_by_itself);
        if records {
            self.change_the_clip_queue(|queue| queue.add(match_id));
            self.tell_recorder();
        }
    }

    pub(super) fn clips_done_for(&mut self, match_id: MatchId) {
        if self.recorder.queue.matches.contains(&match_id) {
            self.change_the_clip_queue(|queue| queue.remove(match_id));
        }
        self.tell_recorder();
    }

    /// Keeps a failed try with its match, which stays in the queue: it
    /// waits or is given up as an import that failed the same way would be.
    pub(super) fn clip_try_failed(&mut self, match_id: MatchId, problem: &Problem) {
        if !self.recorder.queue.matches.contains(&match_id) {
            return;
        }
        let when = self.run_conditions();
        self.change_the_clip_queue(|queue| queue.failed((match_id, problem.clone()), &when));
    }

    fn auto_record_now(&self, settings: &Settings) -> AutoRecord {
        auto_record(&AutoRecordFacts {
            on: settings.clips.record_by_itself,
            tools: self.recording_tools(settings),
            me_known: settings.my_steam_id.is_some(),
            waiting: self.recorder.queue.to_record(),
            recording: self.recorder.recording,
            paused: self.recorder.paused,
            pc: self.pc_now(settings),
            idle_needed: Duration::from_secs(u64::from(settings.clips.idle_minutes) * 60),
        })
    }

    pub(super) fn tell_recorder(&mut self) {
        let Some(settings) = self.settings_or_say() else {
            return;
        };
        let state = self.auto_record_now(&settings);
        let waiting = self.recorder.queue.to_record();
        self.tell(StoreEvent::Recorder(RecorderShown {
            tools: self.recording_tools(&settings),
            setting_up: self.recorder.setting_up,
            waiting: auto_record_line(state, waiting),
        }));
    }

    pub(super) fn recording_tick(&mut self) {
        let Some(settings) = self.settings_or_say() else {
            return;
        };
        let state = self.auto_record_now(&settings);
        if state == AutoRecord::Start {
            self.record_the_next(&settings);
        }
        self.tell_recorder();
    }

    fn record_the_next(&mut self, settings: &Settings) {
        let Some(match_id) = self.recorder.queue.next(&self.run_conditions()) else {
            return;
        };
        let ask = MatchAsk {
            match_id,
            tuning: &self.tuning,
        };
        let planned = open_match(ask, self.store())
            .map_err(Problem::from)
            .and_then(|open| {
                let request = plan_request(&open, settings).ok_or(Problem::Unexpected)?;
                let controller = PlanClipsController {
                    store: self.store(),
                    tuning: &self.tuning,
                };
                controller.plan(&request)
            });
        match planned {
            Ok(reply) if !reply.value.plan.clips.is_empty() => self.record_clips(reply.value),
            Ok(_) => self.clips_done_for(match_id),
            // The game was not started, so the recorder is not in doubt:
            // the queue goes on to its next match.
            Err(problem) => {
                self.clip_try_failed(match_id, &problem);
                self.say_of_clips(&problem);
            }
        }
    }
}
