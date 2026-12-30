mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{NOT_A_DEMO, VALVE_FIXTURE, scratch_folder};
use csmango_driver_library::open_library;
use csmango_driver_os::{KeptOutput, open_worker_driver};
use csmango_engine::{
    ImportStage, JobId, JobOrigin, JobRow, JobState, Problem, Reason, Supervision, WorkerEvent,
    WorkerPlaces, import_arguments, supervise, supervised,
};

const WORKER: &str = env!("CARGO_BIN_EXE_csmango_worker");

fn job_for(demo: &str) -> JobRow {
    JobRow {
        id: JobId(1),
        demo: PathBuf::from(demo),
        state: JobState::Queued,
        origin: JobOrigin::Handed,
    }
}

fn places_of(library: &Path) -> WorkerPlaces<'_> {
    WorkerPlaces {
        library,
        settings: "no-settings-here.json".as_ref(),
        app_build: csmango_worker::BUILD,
    }
}

#[derive(Default)]
struct Run<'a> {
    kill_at: Option<ImportStage>,
    kept: Option<&'a KeptOutput>,
    /// The build the worker is told the app is of, where not its own.
    app_build: Option<&'a str>,
}

fn run_job(job: JobRow, library: &Path, run: &Run<'_>) -> JobState {
    let started = Instant::now();
    let kill_at = run.kill_at;
    let places = WorkerPlaces {
        app_build: run.app_build.unwrap_or(csmango_worker::BUILD),
        ..places_of(library)
    };
    let mut worker = open_worker_driver(WORKER.as_ref(), run.kept)
        .start(&import_arguments(&job, places))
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
            Supervision::Progressed | Supervision::Wait | Supervision::Verdict => {}
        }
    }
}

#[test]
fn a_file_that_is_not_a_demo_fails_its_job_with_the_workers_own_problem() {
    let library = scratch_folder("supervised_not_a_demo");
    let failed = JobState::Failed {
        problem: Problem::NotADemo,
    };
    assert_eq!(
        run_job(job_for(NOT_A_DEMO), &library, &Run::default()),
        failed,
        "the job fails as the worker said"
    );
}

#[test]
fn a_worker_told_the_app_is_of_another_build_does_nothing_and_says_so() {
    let library = scratch_folder("supervised_another_build");
    let run = Run {
        app_build: Some("the build before this one"),
        ..Run::default()
    };
    let refused = JobState::Failed {
        problem: Problem::WorkerOfAnotherBuild,
    };
    assert_eq!(
        run_job(job_for(NOT_A_DEMO), &library, &run),
        refused,
        "it says what is wrong, and never looks at the file"
    );
    let made = std::fs::read_dir(&library).expect("the scratch folder is there");
    assert_eq!(
        made.count(),
        0,
        "and it opens no library: a worker of another build stores nothing"
    );
}

/// The worker's error output is read on a thread of its own, which may end
/// a moment after the job does.
fn read_once_written(file: &Path) -> String {
    let asked = Instant::now();
    loop {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        if !text.is_empty() || asked.elapsed() > Duration::from_secs(10) {
            return text;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn what_the_worker_says_of_a_failed_job_is_kept_its_log_line_in_the_log_and_its_words_beside_it() {
    let folder = scratch_folder("supervised_kept_output");
    let kept = KeptOutput {
        log: folder.join("csmango.log"),
        failures: folder.join("failures.txt"),
    };
    let run = Run {
        kept: Some(&kept),
        ..Run::default()
    };
    run_job(job_for(NOT_A_DEMO), &folder.join("library"), &run);
    let words = read_once_written(&kept.failures);
    let demo = Path::new(NOT_A_DEMO)
        .file_name()
        .expect("the fixture has a name")
        .to_string_lossy();
    assert!(
        words.contains("csmango_worker") && words.contains(" import "),
        "the words are under a line that names the run, got: {words}"
    );
    assert!(
        words.contains(&format!("{demo}: That's not a CS2 demo.")),
        "the file and what was wrong with it are kept as the worker said them, got: {words}"
    );
    let log = read_once_written(&kept.log);
    assert!(
        log.contains("\"event\":\"demo_rejected\""),
        "the worker's own log line is in the log, got: {log}"
    );
    assert!(
        !log.contains(demo.as_ref()),
        "the file's name stays out of the log, got: {log}"
    );
}

#[test]
fn a_worker_that_crashes_leaves_what_it_said_and_the_calls_that_led_to_the_crash() {
    let folder = scratch_folder("supervised_crash");
    let kept = KeptOutput {
        log: folder.join("csmango.log"),
        failures: folder.join("failures.txt"),
    };
    let mut worker = open_worker_driver(WORKER.as_ref(), Some(&kept))
        .start(&["crash".into()])
        .expect("the worker starts");
    let started = Instant::now();
    while worker.next_event(Duration::from_millis(100)) != WorkerEvent::Exited {
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "a worker that crashes ends by itself"
        );
    }
    let words = read_once_written(&kept.failures);
    assert!(
        words.contains("csmango_worker was asked to crash"),
        "what the crash said is kept, got: {words}"
    );
    assert!(
        words.contains("csmango_worker::"),
        "and so are the calls that led to it, by name, got: {words}"
    );
}

#[test]
fn a_program_that_is_not_there_is_reported_as_a_worker_that_did_not_start() {
    let nowhere = open_worker_driver("no-such-folder/no-such-worker".as_ref(), None);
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
    let library = scratch_folder("supervised_killed");
    let at_the_write = Run {
        kill_at: Some(ImportStage::Write),
        ..Run::default()
    };
    let killed = run_job(job_for(VALVE_FIXTURE), &library, &at_the_write);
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
    let again = run_job(job_for(VALVE_FIXTURE), &library, &Run::default());
    let [match_id] = stored()[..] else {
        panic!("the second run stores one match, got {:?}", stored());
    };
    let done = JobState::Done {
        match_id,
        already_there: false,
    };
    assert_eq!(again, done, "the job ends done, with a match that is new");
}

#[test]
#[ignore = "needs the fixture demos: cargo xtask fixtures"]
fn a_library_under_a_name_with_spaces_and_letters_beyond_english_stores_its_match() {
    // The data folder is under the user's own, which carries their name.
    let library = scratch_folder("Jörg Åkesson 試合").join("library");
    let stored = run_job(job_for(VALVE_FIXTURE), &library, &Run::default());
    let listed = open_library(&library)
        .expect("the library opens")
        .stored_matches()
        .expect("the library is listed");
    let [match_id] = listed[..] else {
        panic!("the run stores one match, got {listed:?}");
    };
    let done = JobState::Done {
        match_id,
        already_there: false,
    };
    assert_eq!(stored, done, "the job ends done");
}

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
    let library = scratch_folder("supervised_app_gone");
    let mut worker = started_by_an_app(&library);
    let said = worker.stdout.take().expect("the worker's output is piped");
    let mut said = BufReader::new(said).lines();
    let mut next_line = || said.next().and_then(Result::ok).unwrap_or_default();
    let (first_line, second_line) = (next_line(), next_line());
    assert!(
        first_line.contains("ready") && second_line.contains("stage"),
        "it is of the app's build and is importing: {first_line} {second_line}"
    );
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
