use std::ffi::OsString;
use std::time::Duration;

use csmango_engine::{
    JobRow, JobState, MatchId, Problem, Supervised, Supervision, WorkerDriver, WorkerPlaces,
    catch_up_arguments, catch_up_job, import_arguments, next_in_the_worker, supervise, supervised,
};

const WORKER_WAIT: Duration = Duration::from_secs(1);

pub struct JobRun<'a> {
    pub worker: &'a dyn WorkerDriver,
    pub places: WorkerPlaces<'a>,
    /// The time since the shell started.
    pub now: &'a dyn Fn() -> Duration,
}

pub fn run_import_job(
    job: JobRow,
    run: &JobRun<'_>,
    progressed: &mut dyn FnMut(&JobRow),
) -> JobRow {
    let arguments = import_arguments(&job, run.places);
    follow(
        WorkerJob {
            job,
            arguments: &arguments,
        },
        run,
        progressed,
    )
}

/// One match a worker made up to date, or could not.
#[derive(Clone, Debug, PartialEq)]
pub struct CaughtUp {
    pub match_id: MatchId,
    pub job: JobRow,
    /// From the end of the match before it in the same worker, or from
    /// the worker's start.
    pub ran: Duration,
}

pub struct CatchUpCalls<'a> {
    pub progressed: &'a mut dyn FnMut(&JobRow),
    pub ended: &'a mut dyn FnMut(CaughtUp),
    /// Asked as each match ends. True ends the worker there, and the
    /// match it had begun waits for another.
    pub stop: &'a dyn Fn() -> bool,
}

/// Brings the matches up to date in one worker, in their order, and
/// returns those it did not get to: it was stopped, or it ended before
/// them. A match the worker failed on is told as failed, as it would be
/// in a worker of its own.
pub fn run_catch_ups(
    match_ids: &[MatchId],
    run: &JobRun<'_>,
    calls: &mut CatchUpCalls<'_>,
) -> Vec<MatchId> {
    let Some(&first) = match_ids.first() else {
        return Vec::new();
    };
    let started = (run.now)();
    let mut worker = match run.worker.start(&catch_up_arguments(match_ids, run.places)) {
        Ok(worker) => worker,
        Err(error) => return left_when_not_started(match_ids, &Problem::from(error), calls),
    };
    let mut batch = Batch {
        match_ids,
        place: 0,
        since: started,
        last_ran: None,
        stopping: false,
        watch: supervised(catch_up_job(first), started),
    };
    loop {
        let event = worker.next_event(WORKER_WAIT);
        let now = (run.now)();
        match supervise(&mut batch.watch, &event, now) {
            Supervision::Wait => {}
            Supervision::Progressed => (calls.progressed)(&batch.watch.job),
            Supervision::Kill => worker.kill(),
            Supervision::Verdict => {
                if batch.heard_verdict(now, calls) {
                    worker.kill();
                }
            }
            Supervision::Finished => return batch.left_when_finished(now, calls),
        }
    }
}

/// As with a worker of its own, the first match fails, and the rest wait
/// for the next worker.
fn left_when_not_started(
    match_ids: &[MatchId],
    problem: &Problem,
    calls: &mut CatchUpCalls<'_>,
) -> Vec<MatchId> {
    let (&first, rest) = match_ids
        .split_first()
        .expect("a worker is started for a match");
    let state = JobState::Failed {
        problem: problem.clone(),
    };
    let job = JobRow {
        state,
        ..catch_up_job(first)
    };
    (calls.ended)(CaughtUp {
        match_id: first,
        job,
        ran: Duration::ZERO,
    });
    rest.to_vec()
}

/// Where a worker given many matches has got to.
struct Batch<'a> {
    match_ids: &'a [MatchId],
    /// The place in `match_ids` of the match the worker is on.
    place: usize,
    /// When the match before it ended.
    since: Duration,
    /// How long the last match ran, once the worker gave its verdict.
    last_ran: Option<Duration>,
    stopping: bool,
    watch: Supervised,
}

impl Batch<'_> {
    /// Whether the worker is to be stopped now.
    fn heard_verdict(&mut self, now: Duration, calls: &mut CatchUpCalls<'_>) -> bool {
        let ran = now.saturating_sub(self.since);
        let Some(&next) = self.match_ids.get(self.place + 1) else {
            self.last_ran = Some(ran);
            return false;
        };
        let job = next_in_the_worker(&mut self.watch, catch_up_job(next));
        let match_id = self.match_ids[self.place];
        (calls.ended)(CaughtUp { match_id, job, ran });
        self.place += 1;
        self.since = now;
        let stops = !self.stopping && (calls.stop)();
        self.stopping |= stops;
        stops
    }

    fn left_when_finished(self, now: Duration, calls: &mut CatchUpCalls<'_>) -> Vec<MatchId> {
        let match_id = self.match_ids[self.place];
        let ended_by_itself = self.last_ran.is_some() || !self.stopping;
        if !ended_by_itself {
            return self.match_ids[self.place..].to_vec();
        }
        let ran = self.last_ran.unwrap_or(now.saturating_sub(self.since));
        let job = self.watch.job;
        (calls.ended)(CaughtUp { match_id, job, ran });
        self.match_ids[self.place + 1..].to_vec()
    }
}

struct WorkerJob<'a> {
    job: JobRow,
    arguments: &'a [OsString],
}

fn follow(
    worker_job: WorkerJob<'_>,
    run: &JobRun<'_>,
    progressed: &mut dyn FnMut(&JobRow),
) -> JobRow {
    let WorkerJob { job, arguments } = worker_job;
    let mut worker = match run.worker.start(arguments) {
        Ok(worker) => worker,
        Err(error) => {
            let problem = Problem::from(error);
            let state = JobState::Failed { problem };
            return JobRow { state, ..job };
        }
    };
    let mut watch = supervised(job, (run.now)());
    loop {
        let event = worker.next_event(WORKER_WAIT);
        match supervise(&mut watch, &event, (run.now)()) {
            Supervision::Wait | Supervision::Verdict => {}
            Supervision::Progressed => progressed(&watch.job),
            Supervision::Kill => worker.kill(),
            Supervision::Finished => return watch.job,
        }
    }
}
