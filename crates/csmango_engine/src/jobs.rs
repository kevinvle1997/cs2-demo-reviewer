use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::constants::{
    BUG_RETRY_AFTER, NOT_READY_RETRY_AFTER, NOT_READY_TRIES, RETRY_AFTER, WORKER_QUIET_LIMIT,
};
use crate::driver::WorkerEvent;
use crate::needs::{FOUND_IMPORT_NEEDS, PcNow, unmet_need};
use crate::problem::{FailureClass, Problem, failure_class};
use crate::types::MatchId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportStage {
    Store,
    Decode,
    Analyze,
    Write,
    Check,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JobId(pub u64);

#[derive(Clone, Debug, PartialEq)]
pub struct JobRow {
    pub id: JobId,
    pub demo: PathBuf,
    pub state: JobState,
    pub origin: JobOrigin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobOrigin {
    Handed,
    Found,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running {
        stage: Option<ImportStage>,
    },
    Done {
        match_id: MatchId,
        /// The library held the match already, decoded by this build, so
        /// nothing was done.
        #[serde(default)]
        already_there: bool,
    },
    Failed {
        problem: Problem,
    },
    Waiting {
        problem: Problem,
        tries: u32,
        until: RetryWhen,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "until", rename_all = "snake_case")]
pub enum RetryWhen {
    /// A time, in milliseconds since 1970.
    Time {
        at_ms: u64,
    },
    NewerApp {
        version: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunConditions<'a> {
    pub pc: PcNow,
    pub now_ms: u64,
    pub app_version: &'a str,
    /// Settings > This PC lets found demos import while CS2 runs.
    pub import_while_playing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Failure<'a> {
    pub problem: Problem,
    pub tries_before: u32,
    pub now_ms: u64,
    pub app_version: &'a str,
}

pub fn job_state_json(state: &JobState) -> String {
    serde_json::to_string(state).expect("a job state holds only numbers and enums")
}

pub fn job_state_from_json(json: &str) -> Option<JobState> {
    serde_json::from_str(json).ok()
}

pub fn new_jobs(demos: Vec<PathBuf>, known: &[JobRow]) -> Vec<JobRow> {
    jobs_of(demos, known, JobOrigin::Handed)
}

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

pub fn next_job<'a>(jobs: &'a [JobRow], when: &RunConditions<'_>) -> Option<&'a JobRow> {
    jobs.iter()
        .filter(|job| may_run(job, when))
        .min_by_key(|job| job.id)
}

pub fn may_run(job: &JobRow, when: &RunConditions<'_>) -> bool {
    !is_held(job, when) && is_due(&job.state, when)
}

/// A demo the user handed over is imported whatever the PC is doing. One
/// that was found by itself waits for what its kind of work needs, unless
/// the user asked for imports while they play.
fn is_held(job: &JobRow, when: &RunConditions<'_>) -> bool {
    let waits = job.origin == JobOrigin::Found && !when.import_while_playing;
    waits && unmet_need(&FOUND_IMPORT_NEEDS, &when.pc).is_some()
}

/// Whether work in this state has a try to make now: one not tried yet,
/// or one whose wait is over.
pub fn is_due(state: &JobState, when: &RunConditions<'_>) -> bool {
    match state {
        JobState::Queued => true,
        JobState::Waiting { until, .. } => may_run_by_time(until, when),
        JobState::Running { .. } | JobState::Done { .. } | JobState::Failed { .. } => false,
    }
}

pub fn tries_of(state: &JobState) -> u32 {
    match state {
        JobState::Waiting { tries, .. } => *tries,
        JobState::Queued
        | JobState::Running { .. }
        | JobState::Done { .. }
        | JobState::Failed { .. } => 0,
    }
}

pub fn after_failure(failure: Failure<'_>) -> JobState {
    let tries = failure.tries_before + 1;
    let at = |after: Duration| RetryWhen::Time {
        at_ms: failure.now_ms + u64::try_from(after.as_millis()).unwrap_or(u64::MAX),
    };
    let until = match failure_class(&failure.problem) {
        FailureClass::Transient => RETRY_AFTER.get(tries as usize - 1).copied().map(at),
        FailureClass::NotReady => (tries <= NOT_READY_TRIES).then(|| at(NOT_READY_RETRY_AFTER)),
        FailureClass::Bug => (tries == 1).then(|| at(BUG_RETRY_AFTER)),
        // Each newer build tries once: the build that reads the demo may
        // be many updates on from the one that first could not.
        FailureClass::Unsupported => Some(RetryWhen::NewerApp {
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

/// Whether the same build may fare better another day with a stored demo
/// it could not decode again: with a disk that was full or unplugged it
/// may, with a demo it cannot make sense of it will not.
pub fn may_fare_better(problem: &Problem) -> bool {
    match failure_class(problem) {
        FailureClass::Transient | FailureClass::NotReady | FailureClass::NeedsUser => true,
        FailureClass::Unsupported
        | FailureClass::Corrupt
        | FailureClass::Expired
        | FailureClass::Bug => false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobWait {
    Running,
    InLine,
    ForTheGame,
    ForTime { at_ms: u64 },
    ForUpdate,
    ForYou,
    Done,
}

pub fn job_wait(job: &JobRow, when: &RunConditions<'_>) -> JobWait {
    let held = is_held(job, when);
    match &job.state {
        JobState::Running { .. } => JobWait::Running,
        JobState::Done { .. } => JobWait::Done,
        JobState::Failed { .. } => JobWait::ForYou,
        JobState::Queued => in_line(held),
        JobState::Waiting { until, .. } => waiting(until, when, held),
    }
}

fn in_line(held: bool) -> JobWait {
    if held {
        return JobWait::ForTheGame;
    }
    JobWait::InLine
}

fn waiting(until: &RetryWhen, when: &RunConditions<'_>, held: bool) -> JobWait {
    if may_run_by_time(until, when) {
        return in_line(held);
    }
    match until {
        RetryWhen::Time { at_ms } => JobWait::ForTime { at_ms: *at_ms },
        RetryWhen::NewerApp { .. } => JobWait::ForUpdate,
    }
}

fn may_run_by_time(until: &RetryWhen, when: &RunConditions<'_>) -> bool {
    match until {
        RetryWhen::Time { at_ms } => *at_ms <= when.now_ms,
        RetryWhen::NewerApp { version } => version != when.app_version,
    }
}

pub fn tried_again(job: &JobRow) -> Option<JobRow> {
    let failed = match job.state {
        JobState::Failed { .. } | JobState::Waiting { .. } => true,
        JobState::Queued | JobState::Running { .. } | JobState::Done { .. } => false,
    };
    failed.then(|| JobRow {
        state: JobState::Queued,
        ..job.clone()
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkerPlaces<'a> {
    pub library: &'a Path,
    pub settings: &'a Path,
    /// What tells the app's build from another. A worker of another build
    /// refuses the job: an update that ended midway can leave such a pair.
    pub app_build: &'a str,
}

/// The first word to a worker that is told the build of the app that
/// started it. A worker from before this word takes it for a command it
/// does not know and does nothing.
pub const FOR_BUILD: &str = "for-build";

pub fn import_arguments(job: &JobRow, places: WorkerPlaces<'_>) -> Vec<OsString> {
    worker_arguments("import", vec![job.demo.clone().into()], places)
}

/// One worker for many matches: it opens the library and reads the
/// settings once, and says how each match ended in the order given.
pub fn catch_up_arguments(match_ids: &[MatchId], places: WorkerPlaces<'_>) -> Vec<OsString> {
    let targets = match_ids.iter().map(|id| id.hex().into()).collect();
    worker_arguments("catch-up", targets, places)
}

fn worker_arguments(
    command: &str,
    targets: Vec<OsString>,
    places: WorkerPlaces<'_>,
) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = vec![
        FOR_BUILD.into(),
        places.app_build.into(),
        command.into(),
        "--lines".into(),
        "--library".into(),
        places.library.into(),
        "--settings".into(),
        places.settings.into(),
    ];
    arguments.extend(targets);
    arguments
}

pub fn catch_up_job(match_id: MatchId) -> JobRow {
    JobRow {
        id: JobId(0),
        demo: PathBuf::from(match_id.hex()),
        state: JobState::Queued,
        origin: JobOrigin::Found,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum WorkerLine {
    /// The worker is of the build it was told and has begun.
    Ready,
    Stage {
        stage: ImportStage,
    },
    Imported {
        match_id: MatchId,
        #[serde(default)]
        already_there: bool,
    },
    Failed {
        problem: Problem,
    },
}

pub fn worker_line_text(line: &WorkerLine) -> String {
    serde_json::to_string(line).expect("a worker line holds only numbers and enums")
}

pub fn worker_line_from(text: &str) -> Option<WorkerLine> {
    serde_json::from_str(text.trim()).ok()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Supervised {
    pub job: JobRow,
    last_heard: Duration,
    ready: bool,
    verdict: Option<JobState>,
    killed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supervision {
    Wait,
    Progressed,
    /// The worker said how its demo or match ended. The job is over once
    /// the worker is gone, or, for a worker given many, once it moves on.
    Verdict,
    Kill,
    Finished,
}

pub fn supervised(job: JobRow, now: Duration) -> Supervised {
    Supervised {
        job: JobRow {
            state: JobState::Running { stage: None },
            ..job
        },
        last_heard: now,
        ready: false,
        verdict: None,
        killed: false,
    }
}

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
        WorkerLine::Ready => {
            watch.ready = true;
            Supervision::Wait
        }
        WorkerLine::Stage { stage } => {
            watch.job.state = JobState::Running { stage: Some(stage) };
            Supervision::Progressed
        }
        WorkerLine::Imported {
            match_id,
            already_there,
        } => {
            watch.verdict = Some(JobState::Done {
                match_id,
                already_there,
            });
            Supervision::Verdict
        }
        WorkerLine::Failed { problem } => {
            watch.verdict = Some(JobState::Failed { problem });
            Supervision::Verdict
        }
    }
}

/// The job the worker just gave its verdict on, as it ended. The watch
/// goes on to the next job the same worker was given.
pub fn next_in_the_worker(watch: &mut Supervised, next: JobRow) -> JobRow {
    let verdict = watch.verdict.take().expect("a verdict was just heard");
    let running = supervised(next, watch.last_heard).job;
    let ended = std::mem::replace(&mut watch.job, running);
    JobRow {
        state: verdict,
        ..ended
    }
}

fn final_state(watch: &Supervised) -> JobState {
    if watch.killed {
        return JobState::Failed {
            problem: Problem::WorkerTimedOut,
        };
    }
    // A worker that ends before it says it is ready is not one this build
    // can talk to: one from before `FOR_BUILD` prints how it is used and ends.
    let stopped = if watch.ready {
        Problem::WorkerStopped
    } else {
        Problem::WorkerOfAnotherBuild
    };
    let verdict = watch.verdict.clone();
    verdict.unwrap_or(JobState::Failed { problem: stopped })
}
