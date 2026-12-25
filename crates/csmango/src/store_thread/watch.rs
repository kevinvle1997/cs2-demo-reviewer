use std::path::PathBuf;

use csmango_driver_os::open_folder_driver;
use csmango_engine::{
    Failure, JobId, JobRow, JobState, RunConditions, Settings, UnixMillis, after_failure,
    watched_folders,
};
use csmango_feature_import::{TryAgainController, WatchController};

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
        let Some(settings) = self.settings_or_say() else {
            return;
        };
        self.activity.game_running = self.recorder_facts(&settings).game_running;
        self.look_in_watched_folders(&settings);
        self.start_a_job_if_none_runs();
        self.tell_activity();
    }

    fn look_in_watched_folders(&mut self, settings: &Settings) {
        let places = recorder_places(settings, &self.data_folder);
        let folders = open_folder_driver(places.game);
        self.activity.game_replays = self.game_replays(settings);
        let watched = watched_folders(&settings.watch, self.activity.game_replays.clone());
        let controller = WatchController {
            folders: folders.as_ref(),
            index: self.index.as_ref(),
        };
        let looked = controller.look(&watched, &self.activity.listed);
        self.activity.watched = watched;
        match looked {
            Ok(reply) => {
                self.say_new_sentences(reply.sentences);
                self.activity.listed = reply.value.listed;
                if !reply.value.queued.is_empty() {
                    self.tell_imports();
                }
            }
            Err(problem) => self.say(&problem),
        }
    }

    fn say_new_sentences(&mut self, sentences: Vec<String>) {
        let new: Vec<String> = sentences
            .iter()
            .filter(|said| !self.activity.unlisted_said.contains(said))
            .cloned()
            .collect();
        new.into_iter()
            .for_each(|said| self.tell(StoreEvent::Said(said)));
        self.activity.unlisted_said = sentences;
    }

    pub(super) fn tell_activity(&self) {
        self.tell(StoreEvent::Activity(Box::new(ActivityShown {
            game_running: self.activity.game_running,
            watched: self.activity.watched.clone(),
            game_replays: self.activity.game_replays.clone(),
            recent: self.activity.recent.iter().cloned().collect(),
            now_ms: now().0,
        })));
    }

    pub(super) fn remember_ended(&mut self, job: &JobRow) {
        self.activity.recent.push_front(Ended {
            job: job.clone(),
            at: now(),
        });
        self.activity.recent.truncate(RECENT_KEPT);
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

    pub(super) fn run_conditions(&self) -> RunConditions<'static> {
        RunConditions {
            game_running: self.activity.game_running,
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
            tries_before: self.job.tries,
            now_ms: now().0,
            app_version: APP_VERSION,
        });
        JobRow { state, ..job }
    }
}
