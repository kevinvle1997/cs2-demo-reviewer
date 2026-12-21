use std::path::PathBuf;
use std::time::Duration;

use csmango_engine::{
    Failure, ImportStage, JobId, JobOrigin, JobRow, JobState, JobWait, MatchId, Problem, RetryWhen,
    RunConditions, Supervised, Supervision, WorkerEvent, WorkerLine, WorkerPlaces, after_failure,
    found_jobs, import_arguments, job_state_from_json, job_state_json, job_wait, may_run, new_jobs,
    next_job, resumed_jobs, supervise, supervised, tried_again, tries_of, worker_line_from,
    worker_line_text,
};

fn job(id: u64, state: JobState) -> JobRow {
    JobRow {
        id: JobId(id),
        demo: PathBuf::from(format!("demo-{id}.dem")),
        state,
        origin: JobOrigin::Handed,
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
        next_job(&jobs, &FREE).map(|job| job.id),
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

/// A PC with CS2 closed, at a fixed time, in this version of the app.
const FREE: RunConditions<'static> = RunConditions {
    game_running: false,
    now_ms: 1_000_000,
    app_version: "0.1.0",
};

const MINUTE_MS: u64 = 60_000;

fn failed_with(problem: Problem, tries_before: u32) -> JobState {
    after_failure(Failure {
        problem,
        tries_before,
        now_ms: FREE.now_ms,
        app_version: FREE.app_version,
    })
}

fn waiting_until(problem: Problem, tries: u32, at_ms: u64) -> JobState {
    JobState::Waiting {
        problem,
        tries,
        until: RetryWhen::Time { at_ms },
    }
}

#[test]
fn a_download_that_failed_is_tried_after_a_minute_then_ten_then_an_hour_then_left() {
    let problem = Problem::DownloadFailed;
    let waits: Vec<JobState> = (0..4)
        .map(|tries| failed_with(problem.clone(), tries))
        .collect();
    let now = FREE.now_ms;
    assert_eq!(
        waits,
        [
            waiting_until(problem.clone(), 1, now + MINUTE_MS),
            waiting_until(problem.clone(), 2, now + 10 * MINUTE_MS),
            waiting_until(problem.clone(), 3, now + 60 * MINUTE_MS),
            JobState::Failed { problem },
        ],
        "three tries further apart, then the user is shown it"
    );
}

#[test]
fn a_job_blocked_by_the_open_game_is_tried_every_minute_ten_times() {
    let tenth = failed_with(Problem::GameIsOpen, 9);
    let now = FREE.now_ms;
    assert_eq!(
        tenth,
        waiting_until(Problem::GameIsOpen, 10, now + MINUTE_MS),
        "the tenth failure still waits a minute"
    );
    let eleventh = failed_with(Problem::GameIsOpen, 10);
    assert_eq!(
        eleventh,
        JobState::Failed {
            problem: Problem::GameIsOpen
        },
        "the eleventh is left for the user"
    );
}

#[test]
fn a_bug_is_tried_once_more_and_a_broken_demo_never() {
    let now = FREE.now_ms;
    assert_eq!(
        failed_with(Problem::WorkerStopped, 0),
        waiting_until(Problem::WorkerStopped, 1, now + MINUTE_MS),
        "a stopped worker may be a fluke"
    );
    assert_eq!(
        failed_with(Problem::WorkerStopped, 1),
        JobState::Failed {
            problem: Problem::WorkerStopped
        },
        "twice is not a fluke"
    );
    for problem in [Problem::NotADemo, Problem::DemoUnreadable] {
        assert_eq!(
            failed_with(problem.clone(), 0),
            JobState::Failed {
                problem: problem.clone()
            },
            "{problem:?} does not mend by waiting"
        );
    }
}

#[test]
fn a_demo_the_app_cannot_read_yet_waits_for_another_version_of_the_app() {
    let waiting = failed_with(Problem::DemoFailedChecks, 0);
    let expected = JobState::Waiting {
        problem: Problem::DemoFailedChecks,
        tries: 1,
        until: RetryWhen::NewerApp {
            version: "0.1.0".to_owned(),
        },
    };
    assert_eq!(waiting, expected, "it waits for an update");
    let row = JobRow {
        state: waiting,
        ..job(1, JobState::Queued)
    };
    assert!(!may_run(&row, &FREE), "not in the app it failed in");
    let updated = RunConditions {
        app_version: "0.2.0",
        ..FREE
    };
    assert!(may_run(&row, &updated), "the next version tries it");
    assert_eq!(tries_of(&row.state), 1, "it has failed once");
}

#[test]
fn a_waiting_job_runs_once_its_time_has_come() {
    let row = job(
        1,
        waiting_until(Problem::DownloadFailed, 1, FREE.now_ms + 1),
    );
    assert!(!may_run(&row, &FREE), "a millisecond early");
    let later = RunConditions {
        now_ms: FREE.now_ms + 1,
        ..FREE
    };
    assert!(may_run(&row, &later), "on time");
}

#[test]
fn work_the_app_found_waits_while_cs2_runs_and_work_the_user_handed_over_does_not() {
    let found = found_jobs(vec![PathBuf::from("a.dem")], &[job(1, JobState::Queued)]);
    let jobs = [found[0].clone(), job(3, JobState::Queued)];
    assert_eq!(jobs[0].id, JobId(2), "found jobs are numbered on as well");
    let playing = RunConditions {
        game_running: true,
        ..FREE
    };
    assert_eq!(
        next_job(&jobs, &playing).map(|job| job.id),
        Some(JobId(3)),
        "the user's own demo runs while CS2 does"
    );
    assert_eq!(
        next_job(&jobs, &FREE).map(|job| job.id),
        Some(JobId(2)),
        "the found one, being older, runs once CS2 closes"
    );
}

#[test]
fn trying_again_queues_a_failed_or_waiting_job_and_nothing_else() {
    let failed = job(
        1,
        JobState::Failed {
            problem: Problem::NotADemo,
        },
    );
    let waiting = job(2, waiting_until(Problem::DownloadFailed, 2, 5));
    let queued: Vec<Option<JobState>> = [failed, waiting, job(3, JobState::Queued)]
        .iter()
        .map(|row| tried_again(row).map(|row| row.state))
        .collect();
    assert_eq!(
        queued,
        [Some(JobState::Queued), Some(JobState::Queued), None],
        "only a job that failed can be tried again"
    );
}

#[test]
fn a_waiting_job_still_waits_after_the_app_starts_again() {
    let waiting = job(1, waiting_until(Problem::DownloadFailed, 2, 5));
    assert_eq!(
        resumed_jobs(vec![waiting.clone()]),
        [waiting],
        "its wait and its tries are kept"
    );
}

/// A job, the moment it is looked at, and what it waits for then.
type WaitCase = (JobRow, RunConditions<'static>, JobWait);

fn wait_cases() -> Vec<WaitCase> {
    let playing = RunConditions {
        game_running: true,
        ..FREE
    };
    let found = |state: JobState| JobRow {
        origin: JobOrigin::Found,
        ..job(1, state)
    };
    let later = FREE.now_ms + MINUTE_MS;
    vec![
        (job(1, JobState::Queued), playing, JobWait::InLine),
        (found(JobState::Queued), playing, JobWait::ForTheGame),
        (found(JobState::Queued), FREE, JobWait::InLine),
        (
            found(waiting_until(Problem::DownloadFailed, 1, later)),
            playing,
            JobWait::ForTime { at_ms: later },
        ),
        (
            found(failed_with(Problem::DemoFailedChecks, 0)),
            FREE,
            JobWait::ForUpdate,
        ),
        (
            job(
                1,
                JobState::Failed {
                    problem: Problem::NotADemo,
                },
            ),
            FREE,
            JobWait::ForYou,
        ),
        (
            job(1, JobState::Running { stage: None }),
            FREE,
            JobWait::Running,
        ),
    ]
}

#[test]
fn each_job_says_what_it_waits_for() {
    for (row, when, expected) in wait_cases() {
        assert_eq!(job_wait(&row, &when), expected, "{row:?} with {when:?}");
    }
}
