use csmango_engine::{Problem, problem_message};
use strum::IntoEnumIterator;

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
    "recorder_not_installed",
    "recorder_download_unexpected",
    "settings_not_read",
    "already_recording",
    "instance_not_locked",
    "index_is_newer",
    "demo_not_decoded",
    "worker_of_another_build",
    "clips_not_made",
    "download_not_allowed",
    "download_gone",
    "library_full",
    "library_not_allowed",
    "library_not_a_folder",
    "stored_demo_missing",
    "index_damaged",
    "user_file_not_read",
    "user_file_set_aside",
    "judgment_changes_set_aside",
    "stored_match_being_remade",
    "demo_in_archive",
    "updater_missing",
    "file_not_opened",
    "steam_signed_out",
    "game_coordinator_busy",
    "premier_helper_missing",
    "premier_helper_failed",
    "premier_setup_failed",
    "premier_list_unreadable",
    "steam_key_refused",
    "share_code_refused",
    "faceit_key_refused",
    "faceit_player_not_found",
    "faceit_not_reached",
    "faceit_answer_unread",
    "demo_too_short",
    "demo_without_me",
    "demo_on_skipped_map",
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
