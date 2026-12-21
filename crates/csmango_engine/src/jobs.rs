use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::constants::{
    BUG_RETRY_AFTER, NOT_READY_RETRY_AFTER, NOT_READY_TRIES, RETRY_AFTER, WORKER_QUIET_LIMIT,
};
use crate::driver::WorkerEvent;
use crate::problem::{FailureClass, Problem, failure_class};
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
    pub origin: JobOrigin,
}

/// Who asked for a job. What the user asked for runs at once; what the
/// app found by itself waits until the PC is free for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobOrigin {
    /// Dropped on the window or opened with the app.
    #[default]
    Handed,
    /// Found in a watched folder.
    Found,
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
    /// Failed, and tried again by itself later.
    Waiting {
        problem: Problem,
        /// How many times it has failed so far.
        tries: u32,
        until: RetryWhen,
    },
}

/// What a job that failed waits for before it is tried again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "until", rename_all = "snake_case")]
pub enum RetryWhen {
    /// A time, in milliseconds since 1970.
    Time { at_ms: u64 },
    /// An app other than the one it failed in: a demo the parser could
    /// not read yet is tried again after an update.
    NewerApp { version: String },
}

/// What decides whether a job may start now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunConditions<'a> {
    /// Work the app found by itself waits while CS2 runs.
    pub game_running: bool,
    pub now_ms: u64,
    pub app_version: &'a str,
}

/// How a job that just failed goes on: tried again later by itself, or
/// left for the user, by what kind of failure it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure<'a> {
    pub problem: Problem,
    /// How many times the job had failed before this.
    pub tries_before: u32,
    pub now_ms: u64,
    pub app_version: &'a str,
}

/// The text a job's state is stored as.
pub fn job_state_json(state: &JobState) -> String {
    serde_json::to_string(state).expect("a job state holds only numbers and enums")
}

pub fn job_state_from_json(json: &str) -> Option<JobState> {
    serde_json::from_str(json).ok()
}

/// A job for each demo the user handed over, numbered on from the jobs
/// there already are.
pub fn new_jobs(demos: Vec<PathBuf>, known: &[JobRow]) -> Vec<JobRow> {
    jobs_of(demos, known, JobOrigin::Handed)
}

/// A job for each demo found in a watched folder.
pub fn found_jobs(demos: Vec<PathBuf>, known: &[JobRow]) -> Vec<JobRow> {
    jobs_of(demos, known, JobOrigin::Found)
}

fn jobs_of(demos: Vec<PathBuf>, known: &[JobRow], origin: JobOrigin) -> Vec<JobRow> {
    let last = known.iter().map(|job| job.id.0).max().unwrap_or(0);
    demos
        .into_iter()
        .zip(last + 1..)
        .map(|(demo, id)| JobRow {
            id: JobId(id),
            demo,
            state: JobState::Queued,
            origin,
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
        JobState::Queued
        | JobState::Done { .. }
        | JobState::Failed { .. }
        | JobState::Waiting { .. } => job,
    };
    jobs.into_iter().map(resumed).collect()
}

/// The job to run next: the oldest one that may run now.
pub fn next_job<'a>(jobs: &'a [JobRow], when: &RunConditions<'_>) -> Option<&'a JobRow> {
    jobs.iter()
        .filter(|job| may_run(job, when))
        .min_by_key(|job| job.id)
}

/// A queued job may run, and a waiting one once what it waits for came,
/// but what the app found by itself never while CS2 runs.
pub fn may_run(job: &JobRow, when: &RunConditions<'_>) -> bool {
    let free = job.origin == JobOrigin::Handed || !when.game_running;
    let due = match &job.state {
        JobState::Queued => true,
        JobState::Waiting { until, .. } => may_run_by_time(until, when),
        JobState::Running { .. } | JobState::Done { .. } | JobState::Failed { .. } => false,
    };
    free && due
}

/// How many times a job has failed so far.
pub fn tries_of(state: &JobState) -> u32 {
    match state {
        JobState::Waiting { tries, .. } => *tries,
        JobState::Queued
        | JobState::Running { .. }
        | JobState::Done { .. }
        | JobState::Failed { .. } => 0,
    }
}

/// The state a job takes after it failed. One rule per failure class, so
/// a new Problem is handled the moment it is classed.
pub fn after_failure(failure: Failure<'_>) -> JobState {
    let tries = failure.tries_before + 1;
    let at = |after: Duration| RetryWhen::Time {
        at_ms: failure.now_ms + u64::try_from(after.as_millis()).unwrap_or(u64::MAX),
    };
    let until = match failure_class(&failure.problem) {
        FailureClass::Transient => RETRY_AFTER.get(tries as usize - 1).copied().map(at),
        FailureClass::NotReady => (tries <= NOT_READY_TRIES).then(|| at(NOT_READY_RETRY_AFTER)),
        FailureClass::Bug => (tries == 1).then(|| at(BUG_RETRY_AFTER)),
        FailureClass::Unsupported => (tries == 1).then(|| RetryWhen::NewerApp {
            version: failure.app_version.to_owned(),
        }),
        FailureClass::NeedsUser | FailureClass::Corrupt | FailureClass::Expired => None,
    };
    match until {
        Some(until) => JobState::Waiting {
            problem: failure.problem,
            tries,
            until,
        },
        None => JobState::Failed {
            problem: failure.problem,
        },
    }
}

/// Where a job that is not done stands, as the Activity screen says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobWait {
    Running,
    /// Runs when the jobs before it are done.
    InLine,
    /// Found by the app, and held back while CS2 runs.
    ForTheGame,
    /// Failed, and tried again by itself at this time.
    ForTime {
        at_ms: u64,
    },
    /// Failed, and tried again by itself after an update.
    ForUpdate,
    /// Failed, and left for the user.
    ForYou,
    Done,
}

pub fn job_wait(job: &JobRow, when: &RunConditions<'_>) -> JobWait {
    let held = job.origin == JobOrigin::Found && when.game_running;
    let due = match &job.state {
        JobState::Running { .. } => return JobWait::Running,
        JobState::Done { .. } => return JobWait::Done,
        JobState::Failed { .. } => return JobWait::ForYou,
        JobState::Queued => true,
        JobState::Waiting { until, .. } => may_run_by_time(until, when),
    };
    match (&job.state, due, held) {
        (_, true, true) => JobWait::ForTheGame,
        (_, true, false) => JobWait::InLine,
        (JobState::Waiting { until, .. }, false, _) => match until {
            RetryWhen::Time { at_ms } => JobWait::ForTime { at_ms: *at_ms },
            RetryWhen::NewerApp { .. } => JobWait::ForUpdate,
        },
        (_, false, _) => JobWait::InLine,
    }
}

fn may_run_by_time(until: &RetryWhen, when: &RunConditions<'_>) -> bool {
    match until {
        RetryWhen::Time { at_ms } => *at_ms <= when.now_ms,
        RetryWhen::NewerApp { version } => version != when.app_version,
    }
}

/// The user asks for a job that failed to be tried again now.
pub fn tried_again(job: &JobRow) -> Option<JobRow> {
    let failed = matches!(
        job.state,
        JobState::Failed { .. } | JobState::Waiting { .. }
    );
    failed.then(|| JobRow {
        state: JobState::Queued,
        ..job.clone()
    })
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
        origin: JobOrigin::Found,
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
