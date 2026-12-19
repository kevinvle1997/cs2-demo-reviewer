use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::constants::WORKER_QUIET_LIMIT;
use crate::driver::WorkerEvent;
use crate::problem::Problem;
use crate::types::MatchId;

/// A stage of an import that takes long enough to be worth naming while it
/// runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportStage {
    Store,
    Decode,
    /// The rules run over what was decoded.
    Analyze,
    Write,
    Check,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct JobId(pub u64);

/// One demo waiting to be imported, being imported, or finished. The index
/// keeps every job, so a queue outlives the app.
#[derive(Clone, Debug, PartialEq)]
pub struct JobRow {
    pub id: JobId,
    pub demo: PathBuf,
    pub state: JobState,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running {
        /// `None` until the worker names its first stage.
        stage: Option<ImportStage>,
    },
    Done {
        match_id: MatchId,
    },
    Failed {
        problem: Problem,
    },
}

/// The text a job's state is stored as.
pub fn job_state_json(state: &JobState) -> String {
    serde_json::to_string(state).expect("a job state holds only numbers and enums")
}

pub fn job_state_from_json(json: &str) -> Option<JobState> {
    serde_json::from_str(json).ok()
}

/// A job for each demo, numbered on from the jobs there already are.
pub fn new_jobs(demos: Vec<PathBuf>, known: &[JobRow]) -> Vec<JobRow> {
    let last = known.iter().map(|job| job.id.0).max().unwrap_or(0);
    demos
        .into_iter()
        .zip(last + 1..)
        .map(|(demo, id)| JobRow {
            id: JobId(id),
            demo,
            state: JobState::Queued,
        })
        .collect()
}

/// The jobs as the app finds them when it starts: one that was running when
/// the app last stopped is queued again. An import does nothing twice, so
/// running it again picks up wherever the first run got to.
pub fn resumed_jobs(jobs: Vec<JobRow>) -> Vec<JobRow> {
    let resumed = |job: JobRow| match job.state {
        JobState::Running { .. } => JobRow {
            state: JobState::Queued,
            ..job
        },
        JobState::Queued | JobState::Done { .. } | JobState::Failed { .. } => job,
    };
    jobs.into_iter().map(resumed).collect()
}

/// The job to run next: the oldest one still queued.
pub fn next_job(jobs: &[JobRow]) -> Option<&JobRow> {
    jobs.iter()
        .filter(|job| job.state == JobState::Queued)
        .min_by_key(|job| job.id)
}

/// The files a worker is pointed at: the library it stores into, and the
/// settings file whose thresholds its rules run with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkerPlaces<'a> {
    pub library: &'a Path,
    pub settings: &'a Path,
}

/// What the worker is started with for a job. The same words work by hand.
pub fn import_arguments(job: &JobRow, places: WorkerPlaces<'_>) -> Vec<OsString> {
    vec![
        "import".into(),
        "--lines".into(),
        "--library".into(),
        places.library.into(),
        "--settings".into(),
        places.settings.into(),
        job.demo.clone().into(),
    ]
}

/// What the worker is started with to catch one stored match up.
pub fn catch_up_arguments(match_id: MatchId, places: WorkerPlaces<'_>) -> Vec<OsString> {
    vec![
        "catch-up".into(),
        "--lines".into(),
        "--library".into(),
        places.library.into(),
        "--settings".into(),
        places.settings.into(),
        match_id.hex().into(),
    ]
}

/// A catch-up is followed as an import job is, but the index never keeps
/// it: whether a match needs one is worked out again from its bundle.
/// Its `demo` names the match.
pub fn catch_up_job(match_id: MatchId) -> JobRow {
    JobRow {
        id: JobId(0),
        demo: PathBuf::from(match_id.hex()),
        state: JobState::Queued,
    }
}

/// What a worker prints when the app runs it: one of these per line, as JSON.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum WorkerLine {
    Stage { stage: ImportStage },
    Imported { match_id: MatchId },
    Failed { problem: Problem },
}

pub fn worker_line_text(line: &WorkerLine) -> String {
    serde_json::to_string(line).expect("a worker line holds only numbers and enums")
}

/// `None` for anything that is not a worker line. The supervisor ignores it.
pub fn worker_line_from(text: &str) -> Option<WorkerLine> {
    serde_json::from_str(text.trim()).ok()
}

/// One running worker as the app sees it from outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Supervised {
    pub job: JobRow,
    last_heard: Duration,
    verdict: Option<JobState>,
    killed: bool,
}

/// What to do after a worker event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supervision {
    Wait,
    /// The job's stage changed: worth showing.
    Progressed,
    /// Stop the worker: it has been quiet for too long.
    Kill,
    /// The worker is gone and the job's state is final.
    Finished,
}

pub fn supervised(job: JobRow, now: Duration) -> Supervised {
    Supervised {
        job: JobRow {
            state: JobState::Running { stage: None },
            ..job
        },
        last_heard: now,
        verdict: None,
        killed: false,
    }
}

/// Follows one worker. The job ends as the worker's last word says, and a
/// worker that ends without one, or has to be stopped, fails the job: what
/// it printed along the way is never taken as an outcome.
pub fn supervise(watch: &mut Supervised, event: &WorkerEvent, now: Duration) -> Supervision {
    match event {
        WorkerEvent::Line(text) => heard(watch, worker_line_from(text), now),
        WorkerEvent::Quiet => {
            let too_quiet = now.saturating_sub(watch.last_heard) > WORKER_QUIET_LIMIT;
            if too_quiet && !watch.killed {
                watch.killed = true;
                return Supervision::Kill;
            }
            Supervision::Wait
        }
        WorkerEvent::Exited => {
            watch.job.state = final_state(watch);
            Supervision::Finished
        }
    }
}

fn heard(watch: &mut Supervised, line: Option<WorkerLine>, now: Duration) -> Supervision {
    let Some(line) = line else {
        return Supervision::Wait;
    };
    watch.last_heard = now;
    match line {
        WorkerLine::Stage { stage } => {
            watch.job.state = JobState::Running { stage: Some(stage) };
            Supervision::Progressed
        }
        WorkerLine::Imported { match_id } => {
            watch.verdict = Some(JobState::Done { match_id });
            Supervision::Wait
        }
        WorkerLine::Failed { problem } => {
            watch.verdict = Some(JobState::Failed { problem });
            Supervision::Wait
        }
    }
}

fn final_state(watch: &Supervised) -> JobState {
    if watch.killed {
        return JobState::Failed {
            problem: Problem::WorkerTimedOut,
        };
    }
    watch.verdict.clone().unwrap_or(JobState::Failed {
        problem: Problem::WorkerStopped,
    })
}
