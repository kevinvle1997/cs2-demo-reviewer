use std::path::PathBuf;

use csmango_engine::{
    IndexDriver, JobId, JobRow, JobState, Problem, Reply, RunConditions, new_jobs, next_job,
    resumed_jobs, tried_again, tries_of,
};

pub struct ImportDemosController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl ImportDemosController<'_> {
    pub fn import(&self, demos: Vec<PathBuf>) -> Result<Reply<Vec<JobRow>>, Problem> {
        let known = self.index.jobs()?;
        let jobs = new_jobs(demos, &known);
        for job in &jobs {
            self.index.put_job(job)?;
        }
        Ok(Reply::of(jobs))
    }
}

pub struct TryAgainController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl TryAgainController<'_> {
    pub fn try_again(&self, id: JobId) -> Result<Reply<Vec<JobRow>>, Problem> {
        let jobs = self.index.jobs()?;
        let queued = jobs.iter().find(|job| job.id == id).and_then(tried_again);
        if let Some(job) = queued {
            self.index.put_job(&job)?;
        }
        Ok(Reply::of(self.index.jobs()?))
    }
}

pub fn jobs_at_start(index: &dyn IndexDriver) -> Result<Vec<JobRow>, Problem> {
    let stored = index.jobs()?;
    let resumed = resumed_jobs(stored.clone());
    for (job, before) in resumed.iter().zip(&stored) {
        if job != before {
            index.put_job(job)?;
        }
    }
    Ok(resumed)
}

pub fn start_next_job(
    index: &dyn IndexDriver,
    when: &RunConditions<'_>,
) -> Result<Option<StartedJob>, Problem> {
    let jobs = index.jobs()?;
    let Some(next) = next_job(&jobs, when) else {
        return Ok(None);
    };
    let running = JobRow {
        state: JobState::Running { stage: None },
        ..next.clone()
    };
    index.put_job(&running)?;
    Ok(Some(StartedJob {
        job: running,
        tries: tries_of(&next.state),
    }))
}

#[derive(Clone, Debug, PartialEq)]
pub struct StartedJob {
    pub job: JobRow,
    pub tries: u32,
}

pub fn record_job(job: &JobRow, index: &dyn IndexDriver) -> Result<(), Problem> {
    let recorded = match job.state {
        JobState::Done { .. } => {
            remove_stale_jobs_of(job, index)?;
            index.remove_job(job.id)
        }
        JobState::Queued
        | JobState::Running { .. }
        | JobState::Failed { .. }
        | JobState::Waiting { .. } => index.put_job(job),
    };
    recorded.map_err(Problem::from)
}

/// A demo imported at last answers each earlier job of the same file that
/// failed or waits, such as the try at a download that was not yet whole.
fn remove_stale_jobs_of(done: &JobRow, index: &dyn IndexDriver) -> Result<(), Problem> {
    let stale = |job: &JobRow| match job.state {
        JobState::Failed { .. } | JobState::Waiting { .. } => {
            job.id != done.id && job.demo == done.demo
        }
        JobState::Queued | JobState::Running { .. } | JobState::Done { .. } => false,
    };
    for job in index.jobs()?.iter().filter(|job| stale(job)) {
        index.remove_job(job.id)?;
    }
    Ok(())
}

pub struct ClearFailedImportsController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl ClearFailedImportsController<'_> {
    pub fn clear(&self) -> Result<Reply<Vec<JobRow>>, Problem> {
        let jobs = self.index.jobs()?;
        let (gone, left): (Vec<JobRow>, Vec<JobRow>) = jobs
            .into_iter()
            .partition(|job| matches!(job.state, JobState::Failed { .. }));
        for job in gone {
            self.index.remove_job(job.id)?;
        }
        Ok(Reply::of(left))
    }
}
