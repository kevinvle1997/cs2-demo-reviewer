use std::path::PathBuf;

use csmango_engine::{
    IndexDriver, JobId, JobRow, JobState, Problem, Reply, RunConditions, new_jobs, next_job,
    problem_from, resumed_jobs, tried_again, tries_of,
};

pub struct ImportDemosController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl ImportDemosController<'_> {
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

pub struct TryAgainController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl TryAgainController<'_> {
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

#[derive(Clone, Debug, PartialEq)]
pub struct StartedJob {
    pub job: JobRow,
    pub tries: u32,
}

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

pub struct ClearFailedImportsController<'a> {
    pub index: &'a dyn IndexDriver,
}

impl ClearFailedImportsController<'_> {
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
