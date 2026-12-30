mod common;

use std::time::Duration;

use common::{FREE, PLAYING, job};
use csmango_engine::{
    Failure, ImportStage, JobId, JobOrigin, JobRow, JobState, JobWait, MatchId, Problem, RetryWhen,
    RunConditions, Supervised, Supervision, WorkerEvent, WorkerLine, WorkerPlaces, after_failure,
    import_arguments, job_state_from_json, job_state_json, job_wait, may_fare_better, may_run,
    next_job, resumed_jobs, supervise, supervised, tried_again, tries_of, worker_line_from,
    worker_line_text,
};

fn running() -> Supervised {
    supervised(job(1, JobState::Queued), Duration::ZERO)
}

fn said(line: &WorkerLine) -> WorkerEvent {
    WorkerEvent::Line(worker_line_text(line))
}

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn the_oldest_queued_job_runs_next() {
    let done = JobState::Done {
        match_id: MatchId([1; 32]),
        already_there: false,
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
            already_there: false,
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
        app_build: "this-build",
    };
    let arguments = import_arguments(&job(1, JobState::Queued), places);
    assert_eq!(
        arguments,
        [
            "for-build",
            "this-build",
            "import",
            "--lines",
            "--library",
            "the-library",
            "--settings",
            "settings.json",
            "demo-1.dem"
        ],
        "the app's build first, then the command, the line format, the library and the demo"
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
        already_there: true,
    });
    assert_eq!(
        supervise(&mut watch, &imported, SECOND * 2),
        Supervision::Verdict,
        "the verdict is heard, and the job is not over until the worker is gone"
    );
    assert_eq!(
        supervise(&mut watch, &WorkerEvent::Exited, SECOND * 2),
        Supervision::Finished,
        "the worker ended"
    );
    let done = JobState::Done {
        match_id: MatchId([2; 32]),
        already_there: true,
    };
    assert_eq!(
        watch.job.state, done,
        "the job ends as the worker said, the match already there with it"
    );
}

#[test]
fn a_worker_that_ends_without_a_last_word_fails_the_job() {
    let mut watch = running();
    let stage = said(&WorkerLine::Stage {
        stage: ImportStage::Decode,
    });
    supervise(&mut watch, &said(&WorkerLine::Ready), SECOND);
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
fn a_worker_that_ends_before_it_says_it_is_ready_is_of_another_build() {
    let mut watch = running();
    // A worker from before the app told it its build takes the first word
    // for a command it does not know: it prints how it is used and ends.
    let usage = WorkerEvent::Line("Usage: csmango_worker parse <demo>".to_owned());
    supervise(&mut watch, &usage, SECOND);
    supervise(&mut watch, &WorkerEvent::Exited, SECOND);
    let another_build = JobState::Failed {
        problem: Problem::WorkerOfAnotherBuild,
    };
    assert_eq!(
        watch.job.state, another_build,
        "the user is told to update again, not that the reader broke"
    );
    assert_eq!(
        failed_with(Problem::WorkerOfAnotherBuild, 0),
        another_build,
        "and it is not tried again by itself: only an update mends it"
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
fn a_stored_demo_is_given_up_on_for_what_it_holds_and_not_for_a_full_disk() {
    for passes in [Problem::LibraryWriteFailed, Problem::LibraryReadFailed] {
        assert!(
            may_fare_better(&passes),
            "{passes:?} is the disk's doing: the demo is decoded again another day"
        );
    }
    for stays in [
        Problem::DemoTruncated { bytes_read: 512 },
        Problem::DemoFailedChecks,
        Problem::DemoNotDecoded,
        Problem::WorkerStopped,
        Problem::WorkerTimedOut,
        Problem::DownloadGone,
    ] {
        assert!(
            !may_fare_better(&stays),
            "{stays:?} is the demo's doing: this build would only fail again"
        );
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
    for problem in [
        Problem::NotADemo,
        Problem::DemoUnreadable,
        Problem::PackedDemoBroken,
        Problem::DownloadNotAllowed,
        Problem::DownloadGone,
    ] {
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
    let failed_again = after_failure(Failure {
        problem: Problem::DemoNotDecoded,
        tries_before: 1,
        now_ms: FREE.now_ms,
        app_version: updated.app_version,
    });
    let waits_again = JobState::Waiting {
        problem: Problem::DemoNotDecoded,
        tries: 2,
        until: RetryWhen::NewerApp {
            version: "0.2.0".to_owned(),
        },
    };
    assert_eq!(
        failed_again, waits_again,
        "the build that reads it may be many updates on, so each one tries"
    );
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

type WaitCase = (JobRow, RunConditions<'static>, JobWait);

fn wait_cases() -> Vec<WaitCase> {
    let playing = PLAYING;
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

#[test]
fn a_found_demo_imports_while_cs2_runs_when_settings_ask() {
    let found = JobRow {
        origin: JobOrigin::Found,
        ..job(1, JobState::Queued)
    };
    let asked = RunConditions {
        import_while_playing: true,
        ..PLAYING
    };
    assert_eq!(
        job_wait(&found, &asked),
        JobWait::InLine,
        "it waits for nothing"
    );
    assert!(may_run(&found, &asked), "and runs now");
    assert!(
        !may_run(&found, &PLAYING),
        "unasked, it waits for CS2 to close"
    );
}
