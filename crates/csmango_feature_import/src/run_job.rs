use std::path::Path;
use std::time::Duration;

use csmango_engine::{
    JobRow, JobState, Supervision, WorkerDriver, import_arguments, problem_from, supervise,
    supervised,
};

/// How long one wait for the worker lasts. A quiet worker is looked at this
/// often, which is fine against a limit counted in minutes.
const WORKER_WAIT: Duration = Duration::from_secs(1);

/// What a job runs with.
pub struct JobRun<'a> {
    pub worker: &'a dyn WorkerDriver,
    pub library: &'a Path,
    /// The time since the shell started.
    pub now: &'a dyn Fn() -> Duration,
}

/// Runs one import job to its end in a worker process and returns the job
/// in its final state. `progressed` is told each time the job names a new
/// stage. This blocks for as long as the import takes.
pub fn run_import_job(
    job: JobRow,
    run: &JobRun<'_>,
    progressed: &mut dyn FnMut(&JobRow),
) -> JobRow {
    let mut worker = match run.worker.start(&import_arguments(&job, run.library)) {
        Ok(worker) => worker,
        Err(error) => {
            // No job row keeps diagnostics yet, so the system's text stops here.
            let problem = problem_from(error, &mut Vec::new());
            let state = JobState::Failed { problem };
            return JobRow { state, ..job };
        }
    };
    let mut watch = supervised(job, (run.now)());
    loop {
        let event = worker.next_event(WORKER_WAIT);
        match supervise(&mut watch, &event, (run.now)()) {
            Supervision::Wait => {}
            Supervision::Progressed => progressed(&watch.job),
            Supervision::Kill => worker.kill(),
            Supervision::Finished => return watch.job,
        }
    }
}
