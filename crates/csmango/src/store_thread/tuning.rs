use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

use csmango_driver_os::open_worker_driver;
use csmango_engine::{
    IndexRequest, JobRow, JobState, LogEvent, MatchId, Problem, Settings, SettingsChange,
    change_settings, read_settings, stale_in_index, stored_match, todays_analysis,
};
use csmango_feature_import::{JobRun, run_catch_up};
use csmango_feature_library::list_match;
use csmango_feature_review::retuned;

use super::imports::{PlacesForWorker, failure_of, worker_program};
use super::{CatchUpShown, RetunedFindings, Store, StoreEvent, StoreMessage, now};
use crate::log_file::append_log;

#[derive(Debug, Default, PartialEq)]
pub(super) struct CatchUp {
    running: Option<MatchId>,
    failed: Vec<MatchId>,
    held: bool,
    shown: CatchUpShown,
}

impl CatchUp {
    fn hold(&mut self) {
        self.held = true;
    }

    fn release(&mut self) {
        self.held = false;
    }

    fn started(&mut self, match_id: MatchId, left: usize) {
        self.running = Some(match_id);
        self.shown = CatchUpShown { left, stage: None };
    }

    fn progressed(&mut self, job: &JobRow) {
        if let JobState::Running { stage } = job.state {
            self.shown.stage = stage;
        }
    }

    fn finished(&mut self, job: &JobRow) {
        let ended = self.running.take();
        self.failed.extend(failure_of(job).and(ended));
        self.shown = CatchUpShown {
            left: self.shown.left.saturating_sub(1),
            stage: None,
        };
    }

    fn nothing_left(&mut self) {
        self.shown = CatchUpShown::default();
    }
}

impl Store {
    pub(super) fn settings_changed(&mut self, settings: Settings) {
        self.tuning.clone_from(&settings.thresholds);
        let me_changed = self.me != settings.my_steam_id;
        self.me = settings.my_steam_id;
        self.tell(StoreEvent::Settings(settings));
        if me_changed {
            self.tell_marks();
        }
    }

    /// The settings, or None when they do not read. The user is told once,
    /// and again only after they have read in between.
    pub(super) fn settings_or_say(&mut self) -> Option<Settings> {
        let read = read_settings(self.files.settings.as_ref());
        let newly_unread = read.is_err() && !self.settings_unread_said;
        self.settings_unread_said = read.is_err();
        if newly_unread {
            self.say(&Problem::SettingsNotRead);
        }
        read.ok()
    }

    pub(super) fn change_settings(&mut self, change: SettingsChange) {
        let retunes = change.retunes();
        match change_settings(self.files.settings.as_ref(), change) {
            Ok(settings) => self.settings_changed(settings),
            Err(problem) => return self.say(&problem),
        }
        if retunes {
            self.catch_up.hold();
            self.retune_open_match();
        }
    }

    fn retune_open_match(&mut self) {
        let Some(match_id) = self.open.match_id else {
            return;
        };
        if self.open.facts.is_none() {
            match stored_match(match_id, self.store()) {
                Ok(facts) => self.open.facts = Some(facts),
                Err(failed) => return self.say(&failed.problem),
            }
        }
        let facts = self.open.facts.as_ref().expect("the facts were just read");
        let run = retuned(facts, &self.tuning);
        self.tell(StoreEvent::RetunedFindings(Box::new(RetunedFindings {
            match_id,
            findings: run.findings,
            metrics: run.metrics,
        })));
    }

    pub(super) fn catch_up_now(&mut self) {
        self.catch_up.release();
        self.start_a_job_if_none_runs();
    }

    pub(super) fn start_a_catch_up(&mut self) {
        // A catch-up is the app's own work: it waits while CS2 runs.
        if self.catch_up.held || self.activity.game_running {
            return;
        }
        // The index keeps what each match's flags were made with, so this
        // reads no manifest: it runs after every import and every tick.
        let rows = match self.index.matches() {
            Ok(rows) => rows,
            Err(error) => return self.say(&Problem::from(error)),
        };
        let today = todays_analysis(&self.tuning, self.library.as_ref());
        let stale = stale_in_index(&rows, &today);
        let failed = &self.catch_up.failed;
        let waiting: Vec<MatchId> = stale
            .into_iter()
            .filter(|id| !failed.contains(id))
            .collect();
        let Some(&match_id) = waiting.first() else {
            self.catch_up.nothing_left();
            return self.tell(StoreEvent::CatchUp(self.catch_up.shown));
        };
        self.catch_up.started(match_id, waiting.len());
        self.tell(StoreEvent::CatchUp(self.catch_up.shown));
        self.job.running = true;
        self.job.started = Instant::now();
        let (work, places, started) = (self.work.clone(), self.worker_places(), self.started);
        thread::spawn(move || catch_up_and_report(match_id, &places, started, &work));
    }

    pub(super) fn catch_up_progressed(&mut self, job: &JobRow) {
        self.catch_up.progressed(job);
        self.tell(StoreEvent::CatchUp(self.catch_up.shown));
    }

    pub(super) fn catch_up_finished(&mut self, job: &JobRow) {
        self.job.running = false;
        self.catch_up.finished(job);
        let ran_ms = u32::try_from(self.job.started.elapsed().as_millis()).unwrap_or(u32::MAX);
        let problem = failure_of(job);
        append_log(
            &self.data_folder,
            &LogEvent::CatchUpEnded { ran_ms, problem },
        );
        match &job.state {
            JobState::Failed { problem } => self.say(problem),
            JobState::Done { match_id } => self.tell_listed(*match_id),
            JobState::Queued | JobState::Running { .. } | JobState::Waiting { .. } => {}
        }
        self.start_a_job_if_none_runs();
    }

    pub(super) fn tell_listed(&mut self, match_id: MatchId) {
        let request = IndexRequest {
            match_id,
            now: now(),
        };
        match list_match(request, self.index_drivers()) {
            Ok(rows) => self.tell_matches(rows),
            Err(problem) => self.say(&problem),
        }
    }
}

fn catch_up_and_report(
    match_id: MatchId,
    places: &PlacesForWorker,
    started: Instant,
    work: &Sender<StoreMessage>,
) {
    let worker = open_worker_driver(&worker_program(), Some(&places.log));
    let run = JobRun {
        worker: worker.as_ref(),
        places: places.places(),
        now: &|| started.elapsed(),
    };
    let finished = run_catch_up(match_id, &run, &mut |job| {
        let _ = work.send(StoreMessage::CatchUpProgressed(job.clone()));
    });
    let _ = work.send(StoreMessage::CatchUpFinished(finished));
}
