//! A helper program must end when the app does, however the app ends.
//! This test plays all three parts: started plainly it starts itself as
//! the app, that copy starts itself once more as a helper, through the
//! driver, and the first one kills the app and looks for the helper.

#![cfg(windows)]

use std::ffi::OsString;
use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use csmango_driver_os::open_worker_driver;

const TEST: &str = "a_helper_ends_when_the_app_that_started_it_is_killed";
/// A word more on the command line says which part a copy plays. The
/// test runner takes it for the name of a test that is not there.
const AS_THE_APP: &str = "as-the-app";
const AS_THE_HELPER: &str = "as-the-helper";
/// Names the file the helper holds open for as long as it lives.
const HELD_FILE: &str = "CSMANGO_TEST_HELD_FILE";
const A_MINUTE: Duration = Duration::from_secs(60);
const SOON: Duration = Duration::from_secs(20);

#[test]
fn a_helper_ends_when_the_app_that_started_it_is_killed() {
    let part = std::env::args().find(|word| word == AS_THE_APP || word == AS_THE_HELPER);
    match part.as_deref() {
        Some(AS_THE_HELPER) => hold_the_file(),
        Some(_) => start_a_helper_and_stay(),
        None => kill_the_app_and_look_for_its_helper(),
    }
}

fn myself() -> std::path::PathBuf {
    std::env::current_exe().expect("a test knows its own program")
}

/// Unlike the worker, this helper does not watch its input close, so
/// only the job can end it.
fn hold_the_file() {
    let file = std::env::var_os(HELD_FILE).expect("the app's stand-in names the file");
    let mut alone = OpenOptions::new();
    alone.write(true).create(true).truncate(true).share_mode(0);
    let _held = alone.open(file).expect("the file can be made and held");
    thread::sleep(A_MINUTE);
}

fn start_a_helper_and_stay() {
    let words = ["--exact", TEST, AS_THE_HELPER].map(OsString::from);
    let helper = open_worker_driver(&myself(), None).start(&words);
    let _helper = helper.expect("the driver starts the helper");
    thread::sleep(A_MINUTE);
}

fn is_held(file: &Path) -> bool {
    file.exists() && OpenOptions::new().write(true).open(file).is_err()
}

fn within(limit: Duration, is_so: impl Fn() -> bool) -> bool {
    let began = Instant::now();
    while began.elapsed() < limit {
        if is_so() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

fn kill_the_app_and_look_for_its_helper() {
    let held = std::env::temp_dir().join(format!("csmango-job-test-{}", std::process::id()));
    let _ = std::fs::remove_file(&held);
    let mut app = Command::new(myself())
        .args(["--exact", TEST, AS_THE_APP])
        .env(HELD_FILE, &held)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the test can start itself");
    let started = within(SOON, || is_held(&held));
    let _ = app.kill();
    let _ = app.wait();
    assert!(started, "the helper started and holds its file");
    assert!(
        within(SOON, || !is_held(&held)),
        "a helper in the app's job ends with the app, and this one still holds its file"
    );
    let _ = std::fs::remove_file(&held);
}
