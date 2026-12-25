mod common;

use std::fs;

use std::process::ExitCode;

use common::{Ran, VALVE_FIXTURE, run_worker, scratch_folder};

fn match_id_in(out: &str) -> String {
    out.lines()
        .find_map(|line| line.trim().strip_prefix("Match"))
        .map(|id| id.trim().to_owned())
        .expect("the import names the match")
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_moved_threshold_makes_a_stored_match_catch_up_once() {
    let folder = scratch_folder("catch_up_fixture");
    let library = folder.join("library");
    let library = library.to_string_lossy();
    let settings = folder.join("settings.json");
    let settings_argument = settings.to_string_lossy();
    let import = ["import", "--library", &library, VALVE_FIXTURE];
    let imported = run_worker(&import);
    assert_eq!(imported.exit, ExitCode::SUCCESS, "{}", imported.err);
    let match_id = match_id_in(&imported.out);
    let catch_up = [
        "catch-up",
        "--library",
        &library,
        "--settings",
        &settings_argument,
        &match_id,
    ];
    let current = run_worker(&catch_up);
    assert!(
        current.out.contains("Already current"),
        "no settings file means the defaults the import used, got:\n{}",
        current.out
    );
    fs::write(
        &settings,
        r#"{"thresholds": {"untraded_death.trade_window": 2.0}}"#,
    )
    .expect("the settings file is written");
    assert_rules_ran_again(&run_worker(&catch_up));
    let again = run_worker(&catch_up);
    assert!(again.out.contains("Already current"), "got:\n{}", again.out);
}

fn assert_rules_ran_again(ran: &Ran) {
    assert_eq!(ran.exit, ExitCode::SUCCESS, "{}", ran.err);
    assert!(
        ran.out.contains("Rules ran again over the stored tables"),
        "got:\n{}",
        ran.out
    );
    assert!(
        ran.err.contains(r#""event":"match_analyzed_again""#),
        "got: {}",
        ran.err
    );
}
