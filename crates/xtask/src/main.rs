//! Repository tooling, run as `cargo xtask <task>`.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "xtask is a command-line tool: what it prints is its output, not a log"
)]

mod fixtures;

use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask fixtures    download the sample demos into fixtures/cache";

fn main() -> ExitCode {
    let task = std::env::args().nth(1);
    match task.as_deref() {
        Some("fixtures") => fixtures_exit_code(),
        Some(unknown) => usage_exit_code(&format!("xtask has no task named `{unknown}`")),
        None => usage_exit_code("xtask needs a task"),
    }
}

fn fixtures_exit_code() -> ExitCode {
    match fixtures::download_fixtures() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => failure_exit_code(&error.to_string()),
    }
}

fn usage_exit_code(complaint: &str) -> ExitCode {
    failure_exit_code(&format!("{complaint}\n{USAGE}"))
}

fn failure_exit_code(sentence: &str) -> ExitCode {
    eprintln!("{sentence}");
    ExitCode::FAILURE
}
