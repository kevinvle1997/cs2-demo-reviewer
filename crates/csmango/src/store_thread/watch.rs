//! The hands-off library on the store thread: the watched folders looked
//! in on every tick, work the app found by itself held back while CS2
//! runs, and a failed import tried again by itself when its kind of
//! failure says so.

use csmango_driver_os::open_folder_driver;
use csmango_engine::{
    Failure, JobRow, JobState, RunConditions, Settings, after_failure, watched_folders,
};
use csmango_feature_import::WatchController;
use csmango_feature_review::kept_settings;

use super::{Store, now, recorder_places};

/// The version a failed job remembers, to be tried again after an update.
pub(super) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

impl Store {
    /// Every tick: whether CS2 runs, what the watched folders hold, and
    /// whether a job may start now that it could not before.
    pub(super) fn watch_tick(&mut self) {
        let Ok(settings) = kept_settings(self.settings.as_ref()) else {
            return;
        };
        self.game_running = self.recorder_facts(&settings).game_running;
        self.look_in_watched_folders(&settings);
        self.start_a_job_if_none_runs();
    }

    fn look_in_watched_folders(&mut self, settings: &Settings) {
        let places = recorder_places(settings, &self.data_folder);
        let folders = open_folder_driver(places.game);
        let watched = watched_folders(&settings.watch, folders.game_replays());
        let controller = WatchController {
            folders: folders.as_ref(),
            index: self.index.as_ref(),
        };
        match controller.look(&watched, &self.watch_listed) {
            Ok(reply) => {
                self.watch_listed = reply.value.listed;
                if !reply.value.queued.is_empty() {
                    self.tell_imports();
                }
            }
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

    /// A job the worker failed waits to be tried again, or is left for
    /// the user, by the kind of failure.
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
