use std::path::PathBuf;

use csmango_driver_os::open_folder_driver;
use csmango_engine::{
    Failure, JobId, JobRow, JobState, RunConditions, Settings, UnixMillis, WatchChange,
    after_failure, watched_folders,
};
use csmango_feature_import::{TryAgainController, WatchController, WatchSettingsController};
use csmango_feature_review::kept_settings;

use super::{Store, StoreEvent, now, recorder_places};

pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const RECENT_KEPT: usize = 50;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ended {
    pub(crate) job: JobRow,
    pub(crate) at: UnixMillis,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ActivityShown {
    pub(crate) game_running: bool,
    pub(crate) watched: Vec<PathBuf>,
    pub(crate) game_replays: Option<PathBuf>,
    /// Imports that ended since the app started, newest first.
    pub(crate) recent: Vec<Ended>,
    /// When this was said, in milliseconds since 1970.
    pub(crate) now_ms: u64,
}

impl ActivityShown {
    pub(crate) fn run_conditions(&self) -> RunConditions<'static> {
        RunConditions {
            game_running: self.game_running,
            now_ms: self.now_ms,
            app_version: APP_VERSION,
        }
    }
}

impl Store {
    pub(super) fn watch_tick(&mut self) {
        let Ok(settings) = kept_settings(self.settings.as_ref()) else {
            return;
        };
        self.game_running = self.recorder_facts(&settings).game_running;
        self.look_in_watched_folders(&settings);
        self.start_a_job_if_none_runs();
        self.tell_activity();
    }

    fn look_in_watched_folders(&mut self, settings: &Settings) {
        let places = recorder_places(settings, &self.data_folder);
        let folders = open_folder_driver(places.game);
        self.game_replays = folders.game_replays();
        let watched = watched_folders(&settings.watch, self.game_replays.clone());
        let controller = WatchController {
            folders: folders.as_ref(),
            index: self.index.as_ref(),
        };
        let looked = controller.look(&watched, &self.watch_listed);
        self.watched = watched;
        match looked {
            Ok(reply) => {
                self.watch_listed = reply.value.listed;
                if !reply.value.queued.is_empty() {
                    self.tell_imports();
                }
            }
            Err(problem) => self.say(&problem),
        }
    }

    pub(super) fn tell_activity(&self) {
        self.tell(StoreEvent::Activity(Box::new(ActivityShown {
            game_running: self.game_running,
            watched: self.watched.clone(),
            game_replays: self.game_replays.clone(),
            recent: self.recent.iter().cloned().collect(),
            now_ms: now().0,
        })));
    }

    pub(super) fn remember_ended(&mut self, job: &JobRow) {
        self.recent.push_front(Ended {
            job: job.clone(),
            at: now(),
        });
        self.recent.truncate(RECENT_KEPT);
    }

    pub(super) fn try_again(&mut self, id: JobId) {
        let controller = TryAgainController {
            index: self.index.as_ref(),
        };
        match controller.try_again(id) {
            Ok(reply) => self.tell(StoreEvent::Imports(reply.value)),
            Err(problem) => self.say(&problem),
        }
        self.start_a_job_if_none_runs();
    }

    pub(super) fn change_watch(&mut self, change: WatchChange) {
        let controller = WatchSettingsController {
            settings: self.settings.as_ref(),
        };
        match controller.change(change) {
            Ok(reply) => self.settings_changed(reply.value),
            Err(problem) => self.say(&problem),
        }
    }

    pub(super) fn run_conditions(&self) -> RunConditions<'static> {
        RunConditions {
            game_running: self.game_running,
            now_ms: now().0,
            app_version: APP_VERSION,
        }
    }

    pub(super) fn after_its_failure(&self, job: JobRow) -> JobRow {
        let JobState::Failed { problem } = job.state else {
            return job;
        };
        let state = after_failure(Failure {
            problem,
            tries_before: self.running_tries,
            now_ms: now().0,
            app_version: APP_VERSION,
        });
        JobRow { state, ..job }
    }
}
