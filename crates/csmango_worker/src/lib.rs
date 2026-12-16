//! The command line: demos in, their summaries or their stored matches out.
//! It calls the engine directly and is the only program that links the
//! demo driver.

mod import;
mod import_report;
mod lines;
mod parse;
mod report;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use csmango_engine::{
    DemoDriver, DriverError, Language, LibraryDriver, MachineDriver, Problem, TableDriver,
    problem_from, problem_message, words_in,
};

use crate::import::Opened;

const USAGE: &str = "\
Usage: csmango_worker parse <demo> [<demo> ...]
       csmango_worker import [--lines] [--library <folder>] <demo> [<demo> ...]

parse   prints each demo's map, game build, rounds, players and timings.
import  stores each demo and its tables in the library, reads them back,
        and prints what was stored and how long each stage took. Without
        --library, the library is the one in CsMango's data folder. With
        --lines it prints one line of JSON per stage and per demo, and
        stops as soon as its input closes, which is how CsMango itself
        follows an import and ends one.";

/// The library folder inside CsMango's data folder.
const LIBRARY_FOLDER: &str = "library";

/// Where the command writes: summaries to `out`, failures and log lines to `err`.
pub struct Console<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

/// One field per outside thing, each opened once at this edge.
pub struct Openers {
    pub demo: fn() -> Result<Box<dyn DemoDriver>, DriverError>,
    pub library: fn(&Path) -> Result<Box<dyn LibraryDriver>, DriverError>,
    pub tables: fn() -> Box<dyn TableDriver>,
    pub machine: fn() -> Result<Box<dyn MachineDriver>, DriverError>,
}

pub fn run(arguments: &[String], openers: &Openers, console: &mut Console<'_>) -> ExitCode {
    let (command, rest) = match arguments.split_first() {
        Some((command, rest)) => (command.as_str(), rest),
        None => ("", arguments),
    };
    let outcome = match command {
        "parse" => parse_command(rest, openers, console),
        "import" => import_command(rest, openers, console),
        _ => usage(console),
    };
    // A console that cannot be written to, such as a closed pipe, is a failed run.
    outcome.unwrap_or(ExitCode::FAILURE)
}

fn usage(console: &mut Console<'_>) -> io::Result<ExitCode> {
    writeln!(console.err, "{USAGE}")?;
    Ok(ExitCode::FAILURE)
}

fn exit_for(every_demo_succeeded: bool) -> ExitCode {
    if every_demo_succeeded {
        return ExitCode::SUCCESS;
    }
    ExitCode::FAILURE
}

fn parse_command(
    demos: &[String],
    openers: &Openers,
    console: &mut Console<'_>,
) -> io::Result<ExitCode> {
    if demos.is_empty() {
        return usage(console);
    }
    let Ok(driver) = (openers.demo)() else {
        report::write_problem(console.err, &Problem::Unexpected)?;
        return Ok(ExitCode::FAILURE);
    };
    let mut every_demo_parsed = true;
    for demo in demos {
        every_demo_parsed &= parse::parse_one(demo.as_ref(), driver.as_ref(), console)?;
    }
    report::write_driver_build(console.out, &driver.build())?;
    Ok(exit_for(every_demo_parsed))
}

/// What an import command line asks for.
struct ImportRequest<'a> {
    library: Option<&'a Path>,
    /// Whether to print worker lines for the app in place of sentences.
    lines: bool,
    demos: &'a [String],
}

/// The flags come first, in any order, and at least one demo follows.
fn import_request(arguments: &[String]) -> Option<ImportRequest<'_>> {
    let mut request = ImportRequest {
        library: None,
        lines: false,
        demos: arguments,
    };
    loop {
        match request.demos {
            [flag, rest @ ..] if flag == "--lines" => {
                request.lines = true;
                request.demos = rest;
            }
            [flag, folder, rest @ ..] if flag == "--library" => {
                request.library = Some(Path::new(folder));
                request.demos = rest;
            }
            [flag] if flag == "--library" => return None,
            [] => return None,
            [..] => return Some(request),
        }
    }
}

fn import_command(
    arguments: &[String],
    openers: &Openers,
    console: &mut Console<'_>,
) -> io::Result<ExitCode> {
    let Some(request) = import_request(arguments) else {
        return usage(console);
    };
    let mut diagnostics = Vec::new();
    let opened = match open_for_import(request.library, openers) {
        Ok(opened) => opened,
        Err(error) => {
            let problem = problem_from(error, &mut diagnostics);
            if request.lines {
                lines::write_failed(console.out, &problem)?;
            }
            report::write_problem(console.err, &problem)?;
            report::write_diagnostics(console.err, &diagnostics)?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let mut every_demo_imported = true;
    for demo in request.demos {
        every_demo_imported &= if request.lines {
            lines::import_one(demo.as_ref(), &opened, console)?
        } else {
            import::import_one(demo.as_ref(), &opened, console)?
        };
    }
    if !request.lines {
        report::write_driver_build(console.out, &opened.demo.build())?;
    }
    Ok(exit_for(every_demo_imported))
}

fn open_for_import(library: Option<&Path>, openers: &Openers) -> Result<Opened, DriverError> {
    let folder = match library {
        Some(folder) => folder.to_owned(),
        None => default_library(openers)?,
    };
    Ok(Opened {
        demo: (openers.demo)()?,
        library: (openers.library)(&folder)?,
        tables: (openers.tables)(),
    })
}

fn default_library(openers: &Openers) -> Result<PathBuf, DriverError> {
    let data_folder = (openers.machine)()?.data_folder()?;
    Ok(data_folder.join(LIBRARY_FOLDER))
}

pub(crate) fn sentence_for(problem: &Problem) -> String {
    words_in(Language::English).sentence(&problem_message(problem))
}
