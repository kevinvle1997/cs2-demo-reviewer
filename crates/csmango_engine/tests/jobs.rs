use std::path::PathBuf;
use std::time::Duration;

use csmango_engine::{
    ImportStage, JobId, JobRow, JobState, MatchId, Problem, Supervised, Supervision, WorkerEvent,
    WorkerLine, WorkerPlaces, import_arguments, job_state_from_json, job_state_json, new_jobs,
    next_job, resumed_jobs, supervise, supervised, worker_line_from, worker_line_text,
};

fn job(id: u64, state: JobState) -> JobRow {
    JobRow {
        id: JobId(id),
        demo: PathBuf::from(format!("demo-{id}.dem")),
        state,
    }
}

fn running() -> Supervised {
    supervised(job(1, JobState::Queued), Duration::ZERO)
}

fn said(line: &WorkerLine) -> WorkerEvent {
    WorkerEvent::Line(worker_line_text(line))
}

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn new_jobs_are_queued_and_numbered_on_from_the_last_one() {
    let known = [job(4, JobState::Queued)];
    let added = new_jobs(vec![PathBuf::from("a.dem"), PathBuf::from("b.dem")], &known);
    let ids: Vec<u64> = added.iter().map(|job| job.id.0).collect();
    assert_eq!(ids, [5, 6], "ids go on from 4");
    assert!(
        added.iter().all(|job| job.state == JobState::Queued),
        "a new job waits its turn"
    );
}

#[test]
fn the_oldest_queued_job_runs_next() {
    let done = JobState::Done {
        match_id: MatchId([1; 32]),
    };
    let jobs = [
        job(1, done),
        job(3, JobState::Queued),
        job(2, JobState::Queued),
    ];
    assert_eq!(
        next_job(&jobs).map(|job| job.id),
        Some(JobId(2)),
        "job 1 is done and job 2 is older than job 3"
    );
}

#[test]
fn a_job_that_was_running_when_the_app_stopped_is_queued_again() {
    let failed = JobState::Failed {
        problem: Problem::NotADemo,
    };
    let running = JobState::Running {
        stage: Some(ImportStage::Decode),
    };
    let resumed = resumed_jobs(vec![job(1, failed.clone()), job(2, running)]);
    assert_eq!(
        resumed,
        [job(1, failed), job(2, JobState::Queued)],
        "only the running job changes"
    );
}

#[test]
fn a_job_state_reads_back_from_its_stored_text() {
    let states = [
        JobState::Queued,
        JobState::Running { stage: None },
        JobState::Done {
            match_id: MatchId([3; 32]),
        },
        JobState::Failed {
            problem: Problem::DemoTruncated { bytes_read: 12 },
        },
    ];
    for state in states {
        assert_eq!(
            job_state_from_json(&job_state_json(&state)),
            Some(state.clone()),
            "{state:?} reads back"
        );
    }
}

#[test]
fn the_worker_is_started_with_words_that_work_by_hand() {
    let places = WorkerPlaces {
        library: "the-library".as_ref(),
        settings: "settings.json".as_ref(),
    };
    let arguments = import_arguments(&job(1, JobState::Queued), places);
    assert_eq!(
        arguments,
        [
            "import",
            "--lines",
            "--library",
            "the-library",
            "--settings",
            "settings.json",
            "demo-1.dem"
        ],
        "the command, the line format, the library and the demo"
    );
}

#[test]
fn a_stage_line_shows_as_progress_and_the_last_word_decides_the_job() {
    let mut watch = running();
    let stage = said(&WorkerLine::Stage {
        stage: ImportStage::Store,
    });
    assert_eq!(
        supervise(&mut watch, &stage, SECOND),
        Supervision::Progressed,
        "a new stage is worth showing"
    );
    let running_store = JobState::Running {
        stage: Some(ImportStage::Store),
    };
    assert_eq!(watch.job.state, running_store, "the job names its stage");
    let imported = said(&WorkerLine::Imported {
        match_id: MatchId([2; 32]),
    });
    assert_eq!(
        supervise(&mut watch, &imported, SECOND * 2),
        Supervision::Wait,
        "the job is not over until the worker is gone"
    );
    assert_eq!(
        supervise(&mut watch, &WorkerEvent::Exited, SECOND * 2),
        Supervision::Finished,
        "the worker ended"
    );
    let done = JobState::Done {
        match_id: MatchId([2; 32]),
    };
    assert_eq!(watch.job.state, done, "the job ends as the worker said");
}

#[test]
fn a_worker_that_ends_without_a_last_word_fails_the_job() {
    let mut watch = running();
    let stage = said(&WorkerLine::Stage {
        stage: ImportStage::Decode,
    });
    supervise(&mut watch, &stage, SECOND);
    supervise(&mut watch, &WorkerEvent::Exited, SECOND);
    let stopped = JobState::Failed {
        problem: Problem::WorkerStopped,
    };
    assert_eq!(
        watch.job.state, stopped,
        "a stage line is progress, never an outcome"
    );
}

#[test]
fn a_problem_the_worker_reports_is_the_job_s_problem() {
    let mut watch = running();
    let failed = said(&WorkerLine::Failed {
        problem: Problem::NotADemo,
    });
    supervise(&mut watch, &failed, SECOND);
    supervise(&mut watch, &WorkerEvent::Exited, SECOND);
    let not_a_demo = JobState::Failed {
        problem: Problem::NotADemo,
    };
    assert_eq!(watch.job.state, not_a_demo, "the worker's own problem");
}

#[test]
fn a_worker_is_stopped_only_after_five_quiet_minutes_and_then_the_job_timed_out() {
    let mut watch = running();
    let stage = said(&WorkerLine::Stage {
        stage: ImportStage::Store,
    });
    supervise(&mut watch, &stage, SECOND * 10);
    assert_eq!(
        supervise(&mut watch, &WorkerEvent::Quiet, SECOND * 310),
        Supervision::Wait,
        "300 s after the last line is still inside the limit"
    );
    assert_eq!(
        supervise(&mut watch, &WorkerEvent::Quiet, SECOND * 311),
        Supervision::Kill,
        "301 s after the last line is past it"
    );
    assert_eq!(
        supervise(&mut watch, &WorkerEvent::Quiet, SECOND * 400),
        Supervision::Wait,
        "the worker is stopped once"
    );
    supervise(&mut watch, &WorkerEvent::Exited, SECOND * 401);
    let timed_out = JobState::Failed {
        problem: Problem::WorkerTimedOut,
    };
    assert_eq!(watch.job.state, timed_out, "a stopped worker timed out");
}

#[test]
fn text_that_is_not_a_worker_line_is_ignored() {
    assert_eq!(worker_line_from("Imported fine, honest"), None, "prose");
    let mut watch = running();
    let noise = WorkerEvent::Line("warning: something".to_owned());
    assert_eq!(
        supervise(&mut watch, &noise, SECOND * 500),
        Supervision::Wait,
        "noise changes nothing"
    );
    assert_eq!(
        supervise(&mut watch, &WorkerEvent::Quiet, SECOND * 500),
        Supervision::Kill,
        "and noise does not count as being heard from"
    );
}
