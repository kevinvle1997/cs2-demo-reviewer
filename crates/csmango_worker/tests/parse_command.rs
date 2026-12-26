mod common;

use std::process::ExitCode;

use common::{NOT_A_DEMO, VALVE_FIXTURE, run_worker};

#[test]
fn without_a_command_the_worker_prints_its_usage_and_fails() {
    let commands: [&[&str]; 6] = [
        &[],
        &["parse"],
        &["replay", "a.dem"],
        &["import"],
        &["import", "--library", "a-folder"],
        &["catch-up", "--library", "anywhere"],
    ];
    for arguments in commands {
        let ran = run_worker(arguments);
        assert_eq!(
            ran.exit,
            ExitCode::FAILURE,
            "{arguments:?} is not a command the worker can run"
        );
        assert!(
            ran.err.contains("Usage: csmango_worker parse"),
            "{arguments:?} shows the usage, got: {}",
            ran.err
        );
    }
}

#[test]
fn help_prints_the_usage_and_succeeds() {
    for asked in ["--help", "-h", "help"] {
        let ran = run_worker(&[asked]);
        assert_eq!(
            ran.exit,
            ExitCode::SUCCESS,
            "{asked} is asked for, so it succeeds"
        );
        assert!(
            ran.out.contains("Usage: csmango_worker parse"),
            "{asked} prints the usage where it was asked for, got: {}",
            ran.out
        );
    }
}

#[test]
fn an_unknown_command_is_named() {
    let ran = run_worker(&["bogus"]);
    assert!(
        ran.err.contains("Unknown command: bogus"),
        "the word the worker did not know is named, got: {}",
        ran.err
    );
}

#[test]
fn a_missing_file_is_reported_in_a_sentence_and_logged_without_its_path() {
    let ran = run_worker(&["parse", "no-such-folder/secret-name.dem"]);
    assert_eq!(
        ran.exit,
        ExitCode::FAILURE,
        "a demo that failed fails the run"
    );
    assert!(
        ran.err.contains("secret-name.dem: Can't open that file."),
        "the failure names the file and says what happened, got: {}",
        ran.err
    );
    let log_line = ran
        .err
        .lines()
        .find(|line| line.starts_with('{'))
        .expect("one JSON log line is written for the demo");
    assert!(
        log_line.contains(r#""event":"demo_rejected""#) && log_line.contains("demo_unreadable"),
        "the log line names the event and the Problem key, got: {log_line}"
    );
    assert!(
        !log_line.contains("secret-name"),
        "the log line holds no path, got: {log_line}"
    );
}

#[test]
fn a_file_that_is_not_a_demo_does_not_stop_the_demos_after_it() {
    let ran = run_worker(&["parse", NOT_A_DEMO, "also-missing.dem"]);
    assert!(
        ran.err.contains("Cargo.toml: That's not a CS2 demo."),
        "the first file is refused in a sentence, got: {}",
        ran.err
    );
    assert!(
        ran.err.contains("also-missing.dem: Can't open"),
        "the second file is still tried, got: {}",
        ran.err
    );
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn parsing_a_demo_prints_its_map_build_rounds_players_and_timings() {
    let ran = run_worker(&["parse", VALVE_FIXTURE]);
    assert_eq!(
        ran.exit,
        ExitCode::SUCCESS,
        "the fixture parses: {}",
        ran.err
    );
    for expected in [
        "valve-de_mirage-472514809.dem",
        "Map         de_mirage",
        "Game build  14169",
        "Rounds      13",
        "Players     10",
        "bargota22",
        "Timings     read ",
        "demoparser2 at 2e83bd2b",
    ] {
        assert!(
            ran.out.contains(expected),
            "the summary shows `{expected}`, got:\n{}",
            ran.out
        );
    }
    assert!(
        ran.err.contains(r#""event":"demo_summarized""#) && ran.err.contains(r#""rounds":13"#),
        "one log line records the summary, got: {}",
        ran.err
    );
    assert!(
        !ran.err.contains("bargota22"),
        "the log holds no player name, got: {}",
        ran.err
    );
}
