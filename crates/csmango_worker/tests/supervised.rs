//! The worker as the app runs it: its own process, followed by its lines.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::VALVE_FIXTURE;
use csmango_driver_library::open_library;
use csmango_driver_os::open_worker_driver;
use csmango_engine::{
    ImportStage, JobId, JobOrigin, JobRow, JobState, Problem, Reason, Supervision, WorkerPlaces,
    import_arguments, supervise, supervised,
};

const WORKER: &str = env!("CARGO_BIN_EXE_csmango_worker");

fn scratch_library(test: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

fn job_for(demo: &str) -> JobRow {
    JobRow {
        id: JobId(1),
        demo: PathBuf::from(demo),
        state: JobState::Queued,
        origin: JobOrigin::Handed,
    }
}

/// The test's library, and a settings file that is never there: the
/// rules run at their defaults.
fn places_of(library: &Path) -> WorkerPlaces<'_> {
    WorkerPlaces {
        library,
        settings: "no-settings-here.json".as_ref(),
    }
}

/// Runs one job to its end the way the app does. `kill_at` stops the worker
/// from outside the moment it names that stage, as a crash would.
fn run_job(job: JobRow, library: &Path, kill_at: Option<ImportStage>) -> JobState {
    let started = Instant::now();
    let mut worker = open_worker_driver(WORKER.as_ref())
        .start(&import_arguments(&job, places_of(library)))
        .expect("the worker starts");
    let mut watch = supervised(job, started.elapsed());
    loop {
        let event = worker.next_event(Duration::from_millis(100));
        let step = supervise(&mut watch, &event, started.elapsed());
        let at_the_stage = kill_at
            .is_some_and(|stage| watch.job.state == JobState::Running { stage: Some(stage) });
        match step {
            Supervision::Finished => return watch.job.state,
            Supervision::Kill => worker.kill(),
            Supervision::Progressed if at_the_stage => worker.kill(),
            Supervision::Progressed | Supervision::Wait => {}
        }
    }
}

#[test]
fn a_file_that_is_not_a_demo_fails_its_job_with_the_workers_own_problem() {
    let library = scratch_library("supervised_not_a_demo");
    let not_a_demo = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let failed = JobState::Failed {
        problem: Problem::NotADemo,
    };
    assert_eq!(
        run_job(job_for(not_a_demo), &library, None),
        failed,
        "the job fails as the worker said"
    );
}

#[test]
fn a_program_that_is_not_there_is_reported_as_a_worker_that_did_not_start() {
    let nowhere = open_worker_driver("no-such-folder/no-such-worker".as_ref());
    let Err(error) = nowhere.start(&[]) else {
        panic!("a program that does not exist cannot start");
    };
    assert!(
        matches!(error.reason, Reason::WorkerNotStarted(_)),
        "got {error:?}"
    );
}

#[test]
#[ignore = "needs the fixture demos: cargo xtask fixtures"]
fn a_worker_killed_mid_import_leaves_no_match_and_the_job_run_again_stores_it() {
    let library = scratch_library("supervised_killed");
    let killed = run_job(job_for(VALVE_FIXTURE), &library, Some(ImportStage::Write));
    let stopped = JobState::Failed {
        problem: Problem::WorkerStopped,
    };
    assert_eq!(killed, stopped, "a worker that vanishes fails its job");
    let stored = || {
        open_library(&library)
            .expect("the library opens")
            .stored_matches()
            .expect("the library is listed")
    };
    assert_eq!(stored(), [], "half an import is not a match");
    let again = run_job(job_for(VALVE_FIXTURE), &library, None);
    let [match_id] = stored()[..] else {
        panic!("the second run stores one match, got {:?}", stored());
    };
    assert_eq!(again, JobState::Done { match_id }, "the job ends done");
}

/// The worker as the app starts it, with the app's end of its input kept.
fn started_by_an_app(library: &Path) -> std::process::Child {
    std::process::Command::new(WORKER)
        .args(import_arguments(
            &job_for(VALVE_FIXTURE),
            places_of(library),
        ))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the worker starts")
}

#[test]
#[ignore = "needs the fixture demos: cargo xtask fixtures"]
fn a_worker_whose_app_is_gone_stops_at_once_and_stores_no_match() {
    use std::io::{BufRead, BufReader};
    let library = scratch_library("supervised_app_gone");
    let mut worker = started_by_an_app(&library);
    let said = worker.stdout.take().expect("the worker's output is piped");
    let mut first_line = String::new();
    BufReader::new(said)
        .read_line(&mut first_line)
        .expect("the worker says which stage it is in");
    assert!(
        first_line.contains("stage"),
        "it is importing: {first_line}"
    );
    // An app that ends, however it ends, closes its end of the input.
    drop(worker.stdin.take());
    let asked = Instant::now();
    let ended = loop {
        let ended = worker.try_wait().expect("the worker can be waited on");
        if ended.is_some() || asked.elapsed() > Duration::from_secs(10) {
            break ended;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let _ = worker.kill();
    assert_eq!(
        ended.and_then(|status| status.code()),
        Some(3),
        "the worker ends on its own, with the code for an app that is gone"
    );
    let stored = open_library(&library)
        .expect("the library opens")
        .stored_matches()
        .expect("the library is listed");
    assert_eq!(stored, [], "an import nobody waits for stores no match");
}
