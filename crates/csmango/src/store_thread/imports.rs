//! Imports on the store thread: the job queue, one worker run at a time
//! on a thread of its own, and what each job's end is told and logged as.

use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

use csmango_driver_os::{open_worker_driver, settings_file};
use csmango_engine::{IndexRequest, JobRow, JobState, LogEvent, WorkerPlaces, problem_from};
use csmango_feature_import::{
    ClearFailedImportsController, ImportDemosController, JobRun, record_job, run_import_job,
    start_next_job,
};
use csmango_feature_library::list_match;

use crate::log_file::append_log;

use super::{Store, StoreEvent, StoreMessage, WORKER_PROGRAM, now};

impl Store {
    pub(super) fn import_demos(&mut self, demos: Vec<PathBuf>) {
        let controller = ImportDemosController {
            index: self.index.as_ref(),
        };
        match controller.import(demos) {
            Ok(_) => self.tell_imports(),
            Err(problem) => self.say(&problem),
        }
        self.start_a_job_if_none_runs();
    }

    pub(super) fn clear_failed_imports(&self) {
        let controller = ClearFailedImportsController {
            index: self.index.as_ref(),
        };
        match controller.clear() {
            Ok(reply) => self.tell(StoreEvent::Imports(reply.value)),
            Err(problem) => self.say(&problem),
        }
    }

    /// The window shows every import the index holds: a done one has left it.
    pub(super) fn tell_imports(&self) {
        match self.index.jobs() {
            Ok(jobs) => self.tell(StoreEvent::Imports(jobs)),
            Err(error) => self.say(&problem_from(error, &mut Vec::new())),
        }
    }

    pub(super) fn keep_job(&self, job: &JobRow) {
        if let Err(problem) = record_job(job, self.index.as_ref()) {
            self.say(&problem);
        }
        self.tell_imports();
    }

    pub(super) fn job_finished(&mut self, job: &JobRow) {
        self.job_running = false;
        self.log_job_ended(job);
        let job = &self.after_its_failure(job.clone());
        self.keep_job(job);
        self.remember_ended(job);
        self.tell_activity();
        if let JobState::Done { match_id } = job.state {
            self.queue_clips_of(match_id);
            let request = IndexRequest {
                match_id,
                now: now(),
            };
            match list_match(request, self.index_drivers()) {
                Ok(rows) => self.tell_matches(rows),
                Err(problem) => self.say(&problem),
            }
        }
        self.start_a_job_if_none_runs();
    }

    fn log_job_ended(&self, job: &JobRow) {
        let problem = match &job.state {
            JobState::Failed { problem } => Some(problem.clone()),
            JobState::Queued
            | JobState::Running { .. }
            | JobState::Done { .. }
            | JobState::Waiting { .. } => None,
        };
        let ran_ms = u32::try_from(self.job_started.elapsed().as_millis()).unwrap_or(u32::MAX);
        append_log(
            &self.data_folder,
            &LogEvent::ImportJobEnded { ran_ms, problem },
        );
    }

    /// One worker at a time for now. The job runs on a thread of its own,
    /// which only waits on the worker process and reports back here.
    pub(super) fn start_a_job_if_none_runs(&mut self) {
        if self.job_running {
            return;
        }
        let started = match start_next_job(self.index.as_ref(), &self.run_conditions()) {
            Ok(Some(started)) => started,
            // Imports come first: a catch-up only runs when none waits.
            Ok(None) => return self.start_a_catch_up(),
            Err(problem) => return self.say(&problem),
        };
        let job = started.job;
        self.running_tries = started.tries;
        self.job_running = true;
        self.job_started = Instant::now();
        self.tell_imports();
        let (work, places, started) = (self.work.clone(), self.worker_places(), self.started);
        thread::spawn(move || run_job_and_report(job, &places, started, &work));
    }

    pub(super) fn worker_places(&self) -> PlacesForWorker {
        PlacesForWorker {
            library: self.library_folder.clone(),
            settings: settings_file(&self.data_folder),
        }
    }
}

/// `WorkerPlaces` as a thread of its own holds them.
pub(super) struct PlacesForWorker {
    library: PathBuf,
    settings: PathBuf,
}

impl PlacesForWorker {
    pub(super) fn places(&self) -> WorkerPlaces<'_> {
        WorkerPlaces {
            library: &self.library,
            settings: &self.settings,
        }
    }
}

fn run_job_and_report(
    job: JobRow,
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
    let finished = run_import_job(job, &run, &mut |job| {
        let _ = work.send(StoreMessage::JobProgressed(job.clone()));
    });
    let _ = work.send(StoreMessage::JobFinished(finished));
}

pub(super) fn worker_program() -> PathBuf {
    let beside_the_app = std::env::current_exe()
        .ok()
        .and_then(|app| Some(app.parent()?.join(WORKER_PROGRAM)));
    // Without a path of its own the app's, the system looks the name up.
    beside_the_app.unwrap_or_else(|| PathBuf::from(WORKER_PROGRAM))
}
