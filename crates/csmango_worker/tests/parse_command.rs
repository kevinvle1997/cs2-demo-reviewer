use std::process::ExitCode;

use csmango_driver_demoparser::open_demo_driver;
use csmango_worker::{Console, run};

const VALVE_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cache/valve-de_mirage-472514809.dem"
);

struct Ran {
    exit: ExitCode,
    out: String,
    err: String,
}

fn run_worker(arguments: &[&str]) -> Ran {
    let arguments: Vec<String> = arguments.iter().map(|&word| word.to_owned()).collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let exit = run(
        &arguments,
        open_demo_driver,
        &mut Console {
            out: &mut out,
            err: &mut err,
        },
    );
    Ran {
        exit,
        out: String::from_utf8(out).expect("the worker writes UTF-8"),
        err: String::from_utf8(err).expect("the worker writes UTF-8"),
    }
}

#[test]
fn without_a_command_the_worker_prints_its_usage_and_fails() {
    for arguments in [&[][..], &["parse"], &["replay", "a.dem"]] {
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
fn a_missing_file_is_reported_in_a_sentence_and_logged_without_its_path() {
    let ran = run_worker(&["parse", "no-such-folder/secret-name.dem"]);
    assert_eq!(
        ran.exit,
        ExitCode::FAILURE,
        "a demo that failed fails the run"
    );
    assert!(
        ran.err
            .contains("secret-name.dem: CsMango could not open that file."),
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
    let not_a_demo = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let ran = run_worker(&["parse", not_a_demo, "also-missing.dem"]);
    assert!(
        ran.err.contains("Cargo.toml: That file is not a CS2 demo."),
        "the first file is refused in a sentence, got: {}",
        ran.err
    );
    assert!(
        ran.err.contains("also-missing.dem: CsMango could not open"),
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
