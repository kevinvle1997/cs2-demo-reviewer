//! The command line: one demo in, its summary out. It calls the engine
//! directly and is the only program that links the demo driver.

mod parse;
mod report;

use std::io::{self, Write};
use std::process::ExitCode;

use csmango_engine::{DemoDriver, DriverError, Language, Problem, problem_message, words_in};

const USAGE: &str = "\
Usage: csmango_worker parse <demo> [<demo> ...]

Prints each demo's map, game build, rounds, players and timings.";

/// Where the command writes: summaries to `out`, failures and log lines to `err`.
pub struct Console<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

pub fn run(
    arguments: &[String],
    open_demo_driver: fn() -> Result<Box<dyn DemoDriver>, DriverError>,
    console: &mut Console<'_>,
) -> ExitCode {
    let outcome = match arguments.split_first() {
        Some((command, demos)) if command == "parse" && !demos.is_empty() => {
            parse_command(demos, open_demo_driver, console)
        }
        Some(_) | None => usage(console),
    };
    // A console that cannot be written to, such as a closed pipe, is a failed run.
    outcome.unwrap_or(ExitCode::FAILURE)
}

fn usage(console: &mut Console<'_>) -> io::Result<ExitCode> {
    writeln!(console.err, "{USAGE}")?;
    Ok(ExitCode::FAILURE)
}

fn parse_command(
    demos: &[String],
    open_demo_driver: fn() -> Result<Box<dyn DemoDriver>, DriverError>,
    console: &mut Console<'_>,
) -> io::Result<ExitCode> {
    let Ok(driver) = open_demo_driver() else {
        report::write_problem(console.err, &Problem::Unexpected)?;
        return Ok(ExitCode::FAILURE);
    };
    let mut every_demo_parsed = true;
    for demo in demos {
        every_demo_parsed &= parse::parse_one(demo.as_ref(), driver.as_ref(), console)?;
    }
    report::write_driver_build(console.out, &driver.build())?;
    if every_demo_parsed {
        return Ok(ExitCode::SUCCESS);
    }
    Ok(ExitCode::FAILURE)
}

pub(crate) fn sentence_for(problem: &Problem) -> String {
    words_in(Language::English).sentence(&problem_message(problem))
}
