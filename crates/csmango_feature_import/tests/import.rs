// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

use common::store::MemoryIndex;
use csmango_engine::{
    DriverError, ImportStage, IndexDriver, JobId, JobRow, JobState, MatchId, Problem, Reason,
    RunningWorker, WorkerDriver, WorkerEvent, WorkerLine, WorkerPlaces, worker_line_text,
};
use csmango_feature_import::{
    ClearFailedImportsController, ImportDemosController, JobRun, jobs_at_start, record_job,
    run_import_job, start_next_job,
};

fn job(id: u64, state: JobState) -> JobRow {
    JobRow {
        id: JobId(id),
        demo: PathBuf::from(format!("demo-{id}.dem")),
        state,
    }
}

/// A worker that says what the test wrote for it and then ends.
struct ScriptedWorker {
    lines: Vec<WorkerLine>,
    started_with: RefCell<Vec<OsString>>,
}

struct ScriptedRun(VecDeque<WorkerEvent>);

impl WorkerDriver for ScriptedWorker {
    fn start(&self, arguments: &[OsString]) -> Result<Box<dyn RunningWorker>, DriverError> {
        *self.started_with.borrow_mut() = arguments.to_vec();
        let said = self
            .lines
            .iter()
            .map(worker_line_text)
            .map(WorkerEvent::Line);
        Ok(Box::new(ScriptedRun(said.collect())))
    }
}

impl RunningWorker for ScriptedRun {
    fn next_event(&mut self, _wait: Duration) -> WorkerEvent {
        self.0.pop_front().unwrap_or(WorkerEvent::Exited)
    }

    fn kill(&mut self) {
        self.0.clear();
    }
}

struct NoWorker;

impl WorkerDriver for NoWorker {
    fn start(&self, _arguments: &[OsString]) -> Result<Box<dyn RunningWorker>, DriverError> {
        Err(DriverError {
            reason: Reason::WorkerNotStarted("no such program".to_owned()),
        })
    }
}

#[test]
fn demos_handed_over_become_queued_jobs_in_the_index() {
    let index = MemoryIndex::default();
    index.put_job(&job(3, JobState::Queued)).expect("written");
    let controller = ImportDemosController { index: &index };
    let demos = vec![PathBuf::from("a.dem"), PathBuf::from("b.dem")];
    let reply = controller.import(demos).expect("the index takes jobs");
    let ids: Vec<u64> = reply.value.iter().map(|job| job.id.0).collect();
    assert_eq!(ids, [4, 5], "numbered on from job 3");
    assert_eq!(
        index.jobs().map(|jobs| jobs.len()),
        Ok(3),
        "both new jobs are kept in the index beside the old one"
    );
}

#[test]
fn at_start_a_job_left_running_is_queued_again_in_the_index_too() {
    let index = MemoryIndex::default();
    let left_running = JobState::Running {
        stage: Some(ImportStage::Store),
    };
    index.put_job(&job(1, left_running)).expect("written");
    let jobs = jobs_at_start(&index).expect("the index is read");
    assert_eq!(jobs, [job(1, JobState::Queued)], "the job waits again");
    assert_eq!(index.jobs(), Ok(jobs), "and the index says the same");
}

#[test]
fn the_oldest_queued_job_starts_and_then_nothing_waits() {
    let index = MemoryIndex::default();
    index.put_job(&job(1, JobState::Queued)).expect("written");
    let started = start_next_job(&index).expect("the index is read");
    let running = job(1, JobState::Running { stage: None });
    assert_eq!(started, Some(running.clone()), "job 1 starts");
    assert_eq!(index.jobs(), Ok(vec![running]), "the index says it runs");
    assert_eq!(start_next_job(&index), Ok(None), "nothing else waits");
}

#[test]
fn a_job_runs_in_the_worker_and_ends_as_the_worker_says() {
    let worker = ScriptedWorker {
        lines: vec![
            WorkerLine::Stage {
                stage: ImportStage::Store,
            },
            WorkerLine::Stage {
                stage: ImportStage::Decode,
            },
            WorkerLine::Imported {
                match_id: MatchId([5; 32]),
            },
        ],
        started_with: RefCell::default(),
    };
    let run = JobRun {
        worker: &worker,
        places: WorkerPlaces {
            library: "the-library".as_ref(),
            settings: "settings.json".as_ref(),
        },
        now: &|| Duration::ZERO,
    };
    let mut stages = Vec::new();
    let finished = run_import_job(job(1, JobState::Queued), &run, &mut |job| {
        stages.push(job.state.clone());
    });
    let done = JobState::Done {
        match_id: MatchId([5; 32]),
    };
    assert_eq!(finished, job(1, done), "the job ends done");
    assert_eq!(stages.len(), 2, "each stage was passed on once");
    assert_eq!(
        worker.started_with.borrow().last(),
        Some(&OsString::from("demo-1.dem")),
        "the worker was started for the job's demo"
    );
}

#[test]
fn a_failed_job_stays_in_the_index_until_cleared_and_a_done_one_leaves_it() {
    let index = MemoryIndex::default();
    let failed = job(
        1,
        JobState::Failed {
            problem: Problem::NotADemo,
        },
    );
    let done = job(
        2,
        JobState::Done {
            match_id: MatchId([5; 32]),
        },
    );
    index.put_job(&job(2, JobState::Queued)).expect("written");
    index.put_job(&job(3, JobState::Queued)).expect("written");
    record_job(&failed, &index).expect("written");
    record_job(&done, &index).expect("written");
    assert_eq!(
        index.jobs(),
        Ok(vec![failed, job(3, JobState::Queued)]),
        "the failed job is kept to be read, and the done one is gone"
    );
    let controller = ClearFailedImportsController { index: &index };
    let left = controller.clear().expect("the index is written").value;
    assert_eq!(left, [job(3, JobState::Queued)], "the waiting job is left");
    assert_eq!(index.jobs(), Ok(left), "and the index says the same");
}

#[test]
fn a_worker_that_cannot_start_fails_the_job() {
    let run = JobRun {
        worker: &NoWorker,
        places: WorkerPlaces {
            library: "the-library".as_ref(),
            settings: "settings.json".as_ref(),
        },
        now: &|| Duration::ZERO,
    };
    let finished = run_import_job(job(1, JobState::Queued), &run, &mut |_| {});
    let failed = JobState::Failed {
        problem: Problem::WorkerNotStarted,
    };
    assert_eq!(finished, job(1, failed), "the job says why");
}
