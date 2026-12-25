use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use csmango_driver_os::hold_instance_lock;
use csmango_engine::Reason;

#[test]
fn a_data_folder_has_one_app_at_a_time_and_is_free_again_when_that_app_ends() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("one_instance");
    let _ = fs::remove_dir_all(&folder);
    let first = hold_instance_lock(&folder).expect("the first app takes the folder");
    let second = hold_instance_lock(&folder).map(|_| ());
    assert_eq!(
        second.map_err(|error| error.reason),
        Err(Reason::AlreadyRunning),
        "a second app is told the folder is taken"
    );
    drop(first);
    assert!(
        hold_instance_lock(&folder).is_ok(),
        "once the first app is gone the folder is free"
    );
}

/// Set for the copy of this test program that plays the other app.
const OTHER_APP_HOLDS: &str = "CSMANGO_TEST_OTHER_APP_HOLDS";
const KILLED_TEST: &str = "a_folder_is_free_at_once_when_the_app_that_held_it_is_killed";
/// Made by the other app once it holds the folder.
const HELD: &str = "held";

/// The other app: it takes the folder, says so, and stays until killed.
fn hold_until_killed(folder: &Path) {
    let _held = hold_instance_lock(folder).expect("the other app takes the folder");
    fs::write(folder.join(HELD), "").expect("the folder is writable");
    std::thread::sleep(Duration::from_secs(60));
}

fn wait_for(file: &Path) {
    let asked = Instant::now();
    while !file.exists() && asked.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_folder_is_free_at_once_when_the_app_that_held_it_is_killed() {
    // A lock is between programs, so this test starts its own program
    // again to run this one test, as the other app.
    if let Some(folder) = std::env::var_os(OTHER_APP_HOLDS) {
        return hold_until_killed(Path::new(&folder));
    }
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("killed_instance");
    let _ = fs::remove_dir_all(&folder);
    let this_program = std::env::current_exe().expect("a test program knows its file");
    let mut other = Command::new(this_program)
        .args(["--exact", KILLED_TEST])
        .env(OTHER_APP_HOLDS, &folder)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the test program starts again");
    wait_for(&folder.join(HELD));
    let while_held = hold_instance_lock(&folder).map(|_| ());
    other.kill().expect("the other app is killed");
    other.wait().expect("the other app has ended");
    assert_eq!(
        while_held.map_err(|error| error.reason),
        Err(Reason::AlreadyRunning),
        "an app in another process holds the folder"
    );
    assert!(
        hold_instance_lock(&folder).is_ok_and(|lock| lock.is_held()),
        "a killed app leaves the folder free at once: a crash never locks the user out"
    );
}
