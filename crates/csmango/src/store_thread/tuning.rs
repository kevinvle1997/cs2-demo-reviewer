//! The user's thresholds on the store thread: the open match's flags made
//! again on every move, and stored matches caught up one at a time when
//! the user is done moving them.

use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

use csmango_driver_os::open_worker_driver;
use csmango_engine::{
    IndexRequest, JobRow, JobState, LogEvent, MatchId, Settings, problem_from, stale_in_index,
    stored_match, todays_analysis,
};
use csmango_feature_import::{JobRun, run_catch_up};
use csmango_feature_library::list_match;
use csmango_feature_review::{Tune, TuneController, retuned};

use super::imports::{PlacesForWorker, worker_program};
use super::{CatchUpShown, RetunedFindings, Store, StoreEvent, StoreMessage, now};
use crate::log_file::append_log;

/// The catch-up of stored matches. One match at a time, in the worker
/// slot imports use, and only when no import waits.
#[derive(Debug, Default, PartialEq)]
pub(super) struct CatchUp {
    /// The match under way.
    running: Option<MatchId>,
    /// Matches whose catch-up failed in this run of the app. They are not
    /// tried again until the app starts again, so one damaged match does
    /// not keep the worker busy.
    failed: Vec<MatchId>,
    /// The user is moving thresholds: a catch-up now would be made again
    /// on the next move.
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
        let failed = match job.state {
            JobState::Failed { .. } => ended,
            JobState::Queued
            | JobState::Running { .. }
            | JobState::Done { .. }
            | JobState::Waiting { .. } => None,
        };
        self.failed.extend(failed);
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
    /// The settings as kept now: the window is told, and matches open and
    /// import with their thresholds from here on.
    pub(super) fn settings_changed(&mut self, settings: Settings) {
        self.tuning.clone_from(&settings.thresholds);
        self.tell(StoreEvent::Settings(settings));
    }

    pub(super) fn tune(&mut self, tune: Tune) {
        let controller = TuneController {
            settings: self.settings.as_ref(),
        };
        match controller.tune(tune) {
            Ok(reply) => self.settings_changed(reply.value),
            Err(problem) => return self.say(&problem),
        }
        self.catch_up.hold();
        self.retune_open_match();
    }

    /// Makes the open match's flags again with the thresholds as they are.
    /// Its facts are read the first time only.
    fn retune_open_match(&mut self) {
        let Some(match_id) = self.open_match else {
            return;
        };
        if self.open_facts.is_none() {
            match stored_match(match_id, self.store(), &mut Vec::new()) {
                Ok(facts) => self.open_facts = Some(facts),
                Err(problem) => return self.say(&problem),
            }
        }
        let Some(facts) = &self.open_facts else {
            return;
        };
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

    /// Starts the worker on the first stored match that is not current,
    /// unless the user is still tuning. Called only when no job runs.
    pub(super) fn start_a_catch_up(&mut self) {
        // A catch-up is the app's own work: it waits while CS2 runs.
        if self.catch_up.held || self.game_running {
            return;
        }
        // The index keeps what each match's flags were made with, so this
        // reads no manifest: it runs after every import and every tick.
        let rows = match self.index.matches() {
            Ok(rows) => rows,
            Err(error) => return self.say(&problem_from(error, &mut Vec::new())),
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
        self.job_running = true;
        self.job_started = Instant::now();
        let (work, places, started) = (self.work.clone(), self.worker_places(), self.started);
        thread::spawn(move || catch_up_and_report(match_id, &places, started, &work));
    }

    pub(super) fn catch_up_progressed(&mut self, job: &JobRow) {
        self.catch_up.progressed(job);
        self.tell(StoreEvent::CatchUp(self.catch_up.shown));
    }

    pub(super) fn catch_up_finished(&mut self, job: &JobRow) {
        self.job_running = false;
        self.catch_up.finished(job);
        let ran_ms = u32::try_from(self.job_started.elapsed().as_millis()).unwrap_or(u32::MAX);
        let problem = match &job.state {
            JobState::Failed { problem } => Some(problem.clone()),
            JobState::Queued
            | JobState::Running { .. }
            | JobState::Done { .. }
            | JobState::Waiting { .. } => None,
        };
        append_log(
            &self.data_folder,
            &LogEvent::CatchUpEnded {
                ran_ms,
                problem: problem.clone(),
            },
        );
        match (problem, job.state.clone()) {
            (Some(problem), _) => self.say(&problem),
            (None, JobState::Done { match_id }) => self.match_caught_up(match_id),
            (
                None,
                JobState::Queued
                | JobState::Running { .. }
                | JobState::Failed { .. }
                | JobState::Waiting { .. },
            ) => {}
        }
        self.start_a_job_if_none_runs();
    }

    /// The index row follows the bundle that was rewritten.
    fn match_caught_up(&mut self, match_id: MatchId) {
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
    let worker = open_worker_driver(&worker_program());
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
