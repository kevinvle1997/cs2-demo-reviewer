use csmango_engine::{FailureClass, Problem, failure_class, problem_message};
use strum::IntoEnumIterator;

/// A key is stored with failed jobs. Add a key at the end; never change one.
const KEYS_EVER_SHIPPED: &[&str] = &[
    "demo_unreadable",
    "not_a_demo",
    "demo_truncated",
    "demo_too_large",
    "data_folder_missing",
    "disk_not_found",
    "unexpected",
    "demo_failed_checks",
    "library_write_failed",
    "library_read_failed",
    "stored_match_damaged",
    "stored_match_differs",
    "index_failed",
    "worker_not_started",
    "worker_stopped",
    "worker_timed_out",
    "download_failed",
    "radar_images_not_fetched",
    "settings_not_kept",
    "already_running",
    "clips_need_windows",
    "game_not_found",
    "recorder_not_found",
    "game_is_open",
    "recording_failed",
    "recording_timed_out",
    "recorder_setup_failed",
    "steam_not_running",
    "packed_demo_broken",
    "updater_not_started",
];

#[test]
fn a_problem_key_is_never_renamed() {
    let keys: Vec<String> = Problem::iter()
        .map(|problem| problem_message(&problem).key)
        .collect();
    assert_eq!(
        keys, KEYS_EVER_SHIPPED,
        "every key that ever shipped still names the same Problem"
    );
}

#[test]
fn a_problem_survives_being_stored_with_a_failed_job() {
    for problem in Problem::iter() {
        let stored = serde_json::to_string(&problem).expect("a Problem serializes");
        let loaded: Problem = serde_json::from_str(&stored).expect("a stored Problem loads");
        assert_eq!(loaded, problem, "{stored} loads as the Problem it was");
    }
}

#[test]
fn a_file_that_is_not_a_demo_is_not_retried() {
    assert_eq!(
        failure_class(&Problem::NotADemo),
        FailureClass::Corrupt,
        "a file that is not a demo stops with a message"
    );
}
