use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Instant;

use csmango_driver_os::{KeptOutput, open_worker_driver, settings_file};
use csmango_engine::{
    JobRow, JobState, LogEvent, MatchRow, Problem, WorkerPlaces, keep_missing_demo_records,
};
use csmango_feature_import::{
    ClearFailedImportsController, ImportDemosController, JobRun, record_job, run_import_job,
    start_next_job,
};

use crate::build_identity::APP_VERSION;
use crate::log_file::{append_log, failures_file_of, log_file_of, now};

use super::{Store, StoreEvent, StoreMessage, WORKER_PROGRAM};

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

    /// A build from before records were kept stored its demos without
    /// one. They get theirs at the first list of a run, while the index
    /// still knows the day each match was added.
    pub(super) fn keep_missing_demo_records(&mut self, rows: &[MatchRow]) {
        if !std::mem::take(&mut self.demo_records_to_keep) {
            return;
        }
        match keep_missing_demo_records(rows, now(), self.library.as_ref()) {
            Ok(0) => {}
            Ok(kept) => {
                let kept = u32::try_from(kept).unwrap_or(u32::MAX);
                append_log(&self.data_folder, &LogEvent::DemoRecordsKept { kept });
            }
            Err(error) => self.say_failed(error),
        }
    }

    pub(super) fn tell_imports(&self) {
        match self.index.jobs() {
            Ok(jobs) => self.tell(StoreEvent::Imports(jobs)),
            Err(error) => self.say_failed(error),
        }
    }

    pub(super) fn keep_job(&self, job: &JobRow) {
        let Err(problem) = record_job(job, self.index.as_ref()) else {
            return self.tell_imports();
        };
        self.say(&problem);
        // The index was not written, most often as the disk is full: the
        // job is shown as it is, not as the index last had it.
        match self.index.jobs() {
            Ok(jobs) => self.tell(StoreEvent::Imports(jobs_with(jobs, job))),
            Err(error) => self.say_failed(error),
        }
    }

    /// The app's worker has ended, by itself or not: what it left in
    /// staging is given back to the disk.
    pub(super) fn worker_ended(&mut self) {
        self.job.running = false;
        self.library.remove_left_staging();
    }

    pub(super) fn job_finished(&mut self, job: &JobRow) {
        self.worker_ended();
        self.log_job_ended(job);
        let job = &self.after_its_failure(job.clone());
        self.keep_job(job);
        self.remember_ended(job);
        self.tell_activity();
        if let JobState::Done { match_id, .. } = job.state {
            self.let_go_of_premier_demo(&job.demo);
            self.queue_clips_of(match_id);
            self.tell_listed(match_id);
        }
        self.start_a_job_if_none_runs();
    }

    fn log_job_ended(&self, job: &JobRow) {
        let problem = failure_of(job);
        let ran_ms = u32::try_from(self.job.started.elapsed().as_millis()).unwrap_or(u32::MAX);
        append_log(
            &self.data_folder,
            &LogEvent::ImportJobEnded { ran_ms, problem },
        );
    }

    pub(super) fn start_a_job_if_none_runs(&mut self) {
        if self.job.running {
            return self.stop_catch_ups_if_waited_on();
        }
        let started = match start_next_job(self.index.as_ref(), &self.run_conditions()) {
            Ok(Some(started)) => started,
            // Imports come first: a catch-up only runs when none waits.
            Ok(None) => return self.start_a_catch_up(),
            Err(problem) => return self.say(&problem),
        };
        let job = started.job;
        self.job.tries = started.tries;
        self.job.running = true;
        self.job.started = Instant::now();
        self.tell_imports();
        let (places, started) = (self.worker_places(), self.started);
        let failed = StoreMessage::JobFinished(failed_unexpectedly(job.clone()));
        self.on_a_thread("import", failed, move |work| {
            run_job_and_report(job, &places, started, work);
        });
    }

    pub(super) fn worker_places(&self) -> PlacesForWorker {
        PlacesForWorker {
            program: self.worker.clone(),
            library: self.library_folder.clone(),
            settings: settings_file(&self.data_folder),
            kept: KeptOutput {
                log: log_file_of(&self.data_folder),
                failures: failures_file_of(&self.data_folder),
            },
        }
    }
}

pub(super) struct PlacesForWorker {
    pub(super) program: PathBuf,
    pub(super) library: PathBuf,
    settings: PathBuf,
    pub(super) kept: KeptOutput,
}

impl PlacesForWorker {
    pub(super) fn places(&self) -> WorkerPlaces<'_> {
        WorkerPlaces {
            library: &self.library,
            settings: &self.settings,
            app_build: APP_VERSION,
        }
    }
}

fn run_job_and_report(
    job: JobRow,
    places: &PlacesForWorker,
    started: Instant,
    work: &Sender<StoreMessage>,
) {
    let worker = open_worker_driver(&places.program, Some(&places.kept));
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

/// The job as it ends when the thread that ran it panicked.
pub(super) fn failed_unexpectedly(job: JobRow) -> JobRow {
    let state = JobState::Failed {
        problem: Problem::Unexpected,
    };
    JobRow { state, ..job }
}

pub(super) fn failure_of(job: &JobRow) -> Option<Problem> {
    match &job.state {
        JobState::Failed { problem } => Some(problem.clone()),
        JobState::Queued
        | JobState::Running { .. }
        | JobState::Done { .. }
        | JobState::Waiting { .. } => None,
    }
}

pub(super) fn worker_program() -> PathBuf {
    let beside_the_app = std::env::current_exe()
        .ok()
        .and_then(|app| Some(app.parent()?.join(WORKER_PROGRAM)));
    beside_the_app.unwrap_or_else(|| PathBuf::from(WORKER_PROGRAM))
}

/// The jobs as the index has them, with one in the state it has now.
fn jobs_with(mut jobs: Vec<JobRow>, job: &JobRow) -> Vec<JobRow> {
    jobs.retain(|kept| kept.id != job.id);
    let ended = matches!(job.state, JobState::Done { .. });
    if !ended {
        jobs.push(job.clone());
        jobs.sort_by_key(|kept| kept.id);
    }
    jobs
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use csmango_engine::{JobId, JobOrigin, JobRow, JobState, MatchId, Problem};

    use super::jobs_with;

    fn job(id: u64, state: JobState) -> JobRow {
        JobRow {
            id: JobId(id),
            demo: PathBuf::from(format!("demo-{id}.dem")),
            state,
            origin: JobOrigin::Handed,
        }
    }

    #[test]
    fn a_job_the_index_could_not_note_as_ended_is_shown_as_it_ended() {
        let running = JobState::Running { stage: None };
        let in_index = vec![job(1, running.clone()), job(2, JobState::Queued)];
        let failed = job(
            1,
            JobState::Failed {
                problem: Problem::LibraryFull,
            },
        );
        assert_eq!(
            jobs_with(in_index.clone(), &failed),
            [failed.clone(), job(2, JobState::Queued)],
            "a failed job is no longer shown storing"
        );
        let done = JobState::Done {
            match_id: MatchId([1; 32]),
            already_there: false,
        };
        assert_eq!(
            jobs_with(in_index, &job(1, done)),
            [job(2, JobState::Queued)],
            "and a done one leaves the line"
        );
    }
}
