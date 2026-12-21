use std::path::PathBuf;

use csmango_engine::{
    IndexDriver, JobId, JobRow, JobState, Problem, Reply, RunConditions, new_jobs, next_job,
    problem_from, resumed_jobs, tried_again, tries_of,
};

/// The user handed over demos: each becomes a queued job in the index.
pub struct ImportDemosController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl ImportDemosController<'_> {
    /// The new jobs, oldest first. Nothing is checked about a file here: a
    /// file that is not a demo fails its own job, with its own sentence.
    pub fn import(&self, demos: Vec<PathBuf>) -> Result<Reply<Vec<JobRow>>, Problem> {
        let mut diagnostics = Vec::new();
        let mut failed = |error| problem_from(error, &mut diagnostics);
        let known = self.index.jobs().map_err(&mut failed)?;
        let jobs = new_jobs(demos, &known);
        for job in &jobs {
            self.index.put_job(job).map_err(&mut failed)?;
        }
        Ok(Reply::of(jobs))
    }
}

/// The user asks for an import that failed to be tried again now.
pub struct TryAgainController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl TryAgainController<'_> {
    /// Every job afterwards. A job that is gone, or did not fail, is left
    /// as it is: the list the user saw was a moment old.
    pub fn try_again(&self, id: JobId) -> Result<Reply<Vec<JobRow>>, Problem> {
        let mut diagnostics = Vec::new();
        let mut failed = |error| problem_from(error, &mut diagnostics);
        let jobs = self.index.jobs().map_err(&mut failed)?;
        let queued = jobs.iter().find(|job| job.id == id).and_then(tried_again);
        if let Some(job) = queued {
            self.index.put_job(&job).map_err(&mut failed)?;
        }
        Ok(Reply::of(self.index.jobs().map_err(&mut failed)?))
    }
}

/// The jobs as the app finds them when it starts. One that was running when
/// the app last stopped is queued again, in the index too.
pub fn jobs_at_start(index: &dyn IndexDriver) -> Result<Vec<JobRow>, Problem> {
    let mut diagnostics = Vec::new();
    let mut failed = |error| problem_from(error, &mut diagnostics);
    let stored = index.jobs().map_err(&mut failed)?;
    let resumed = resumed_jobs(stored.clone());
    for (job, before) in resumed.iter().zip(&stored) {
        if job != before {
            index.put_job(job).map_err(&mut failed)?;
        }
    }
    Ok(resumed)
}

/// The oldest queued job, marked as running in the index. `None` when
/// nothing waits.
pub fn start_next_job(
    index: &dyn IndexDriver,
    when: &RunConditions<'_>,
) -> Result<Option<StartedJob>, Problem> {
    let mut diagnostics = Vec::new();
    let mut failed = |error| problem_from(error, &mut diagnostics);
    let jobs = index.jobs().map_err(&mut failed)?;
    let Some(next) = next_job(&jobs, when) else {
        return Ok(None);
    };
    let running = JobRow {
        state: JobState::Running { stage: None },
        ..next.clone()
    };
    index.put_job(&running).map_err(&mut failed)?;
    Ok(Some(StartedJob {
        job: running,
        tries: tries_of(&next.state),
    }))
}

/// A job that just started, and how many times it had failed before.
#[derive(Clone, Debug, PartialEq)]
pub struct StartedJob {
    pub job: JobRow,
    pub tries: u32,
}

/// Keeps a job's latest state in the index. A job that is done leaves the
/// index: its match is in the library, and that is all there is to say.
pub fn record_job(job: &JobRow, index: &dyn IndexDriver) -> Result<(), Problem> {
    let recorded = match job.state {
        JobState::Done { .. } => index.remove_job(job.id),
        JobState::Queued
        | JobState::Running { .. }
        | JobState::Failed { .. }
        | JobState::Waiting { .. } => index.put_job(job),
    };
    recorded.map_err(|error| problem_from(error, &mut Vec::new()))
}

/// The user clears the imports that failed.
pub struct ClearFailedImportsController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl ClearFailedImportsController<'_> {
    /// The jobs that are left: the ones waiting or running.
    pub fn clear(&self) -> Result<Reply<Vec<JobRow>>, Problem> {
        let mut diagnostics = Vec::new();
        let mut failed = |error| problem_from(error, &mut diagnostics);
        let jobs = self.index.jobs().map_err(&mut failed)?;
        let (gone, left): (Vec<JobRow>, Vec<JobRow>) = jobs
            .into_iter()
            .partition(|job| matches!(job.state, JobState::Failed { .. }));
        for job in gone {
            self.index.remove_job(job.id).map_err(&mut failed)?;
        }
        Ok(Reply::of(left))
    }
}
