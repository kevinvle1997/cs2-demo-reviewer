mod catch_up;
mod import;
mod import_report;
mod lines;
mod parse;
mod report;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use csmango_driver_demoparser::open_demo_driver;
use csmango_driver_library::open_library_packing;
use csmango_driver_os::{open_kept_file, open_machine_driver};
use csmango_driver_parquet::open_table_driver;
use csmango_engine::{
    DriverError, FOR_BUILD, Failed, Language, Problem, Settings, WorkerLine, problem_message,
    read_settings, words_in,
};

use crate::import::Opened;

const USAGE: &str = "\
Usage: csmango_worker parse <demo> [<demo> ...]
       csmango_worker import [--lines] [--library <folder>] [--settings <file>] <demo> [<demo> ...]
       csmango_worker catch-up [--lines] [--library <folder>] [--settings <file>] <match> [<match> ...]
       csmango_worker for-build <build> import|catch-up ...
       csmango_worker crash
       csmango_worker --help

parse   prints each demo's map, game build, rounds, players and timings.
import  stores each demo and its tables in the library, reads them back,
        and prints what was stored and how long each stage took. Without
        --library, the library is the one in CsMango's data folder. With
        --lines it prints one line of JSON per stage and per demo, and
        stops as soon as its input closes, which is how CsMango itself
        follows an import and ends one. With --settings the rules run with
        the thresholds that settings file holds, and at their defaults
        without it.
catch-up  brings stored matches, named by their match IDs, up to this
        build and those thresholds: the rules run again over the stored
        tables, or the stored demo is decoded again when this build would
        decode it differently. It takes the same flags as import.
for-build  is how CsMango itself starts the worker. A worker of another
        build than the one named does nothing and says so in one line.
crash   ends in a crash on purpose, as a bug in the worker would. It is
        there to show what a crash leaves behind: with csmango_worker.pdb
        beside the worker on Windows, the code that led to it by name.";

/// What tells this build from another, worked out as the app works out
/// its own: the commit CI hands the compiler, or the package version.
pub const BUILD: &str = match option_env!("CSMANGO_BUILD_COMMIT") {
    Some(commit) => commit,
    None => env!("CARGO_PKG_VERSION"),
};

const LIBRARY_FOLDER: &str = "library";

pub struct Console<'a> {
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

pub fn run(arguments: &[String], console: &mut Console<'_>) -> ExitCode {
    let outcome = match arguments {
        [first, app_build, rest @ ..] if first == FOR_BUILD => {
            run_for_build(app_build, rest, console)
        }
        _ => run_command(arguments, console),
    };
    // A console that cannot be written to, such as a closed pipe, is a failed run.
    outcome.unwrap_or(ExitCode::FAILURE)
}

/// The app's two programs are replaced together. Where an update ended
/// midway they are not of one build, and this one would store matches the
/// other reads differently.
fn run_for_build(
    app_build: &str,
    arguments: &[String],
    console: &mut Console<'_>,
) -> io::Result<ExitCode> {
    if app_build != BUILD {
        let problem = Problem::WorkerOfAnotherBuild;
        lines::write_failed(console.out, &problem)?;
        report::write_problem(console.err, &problem)?;
        return Ok(ExitCode::FAILURE);
    }
    lines::write_line(console.out, &WorkerLine::Ready)?;
    run_command(arguments, console)
}

fn run_command(arguments: &[String], console: &mut Console<'_>) -> io::Result<ExitCode> {
    let (command, rest) = match arguments.split_first() {
        Some((command, rest)) => (command.as_str(), rest),
        None => ("", arguments),
    };
    match command {
        "parse" => parse_command(rest, console),
        "import" => import_command(rest, console),
        "catch-up" => catch_up_command(rest, console),
        "crash" => crash_on_purpose(),
        "help" | "--help" | "-h" => help(console),
        "" => usage(console),
        unknown => {
            writeln!(console.err, "Unknown command: {unknown}")?;
            usage(console)
        }
    }
}

fn help(console: &mut Console<'_>) -> io::Result<ExitCode> {
    writeln!(console.out, "{USAGE}")?;
    Ok(ExitCode::SUCCESS)
}

/// A crash nothing else can cause on request. The build and the tests
/// run it to read what a crash leaves behind.
fn crash_on_purpose() -> ! {
    panic!("csmango_worker was asked to crash");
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

fn parse_command(demos: &[String], console: &mut Console<'_>) -> io::Result<ExitCode> {
    if demos.is_empty() {
        return usage(console);
    }
    let driver = open_demo_driver();
    let mut every_demo_parsed = true;
    for demo in demos {
        every_demo_parsed &= parse::parse_one(demo.as_ref(), driver.as_ref(), console)?;
    }
    report::write_driver_build(console.out, &driver.build())?;
    Ok(exit_for(every_demo_parsed))
}

struct StoreRequest<'a> {
    library: Option<&'a Path>,
    settings: Option<&'a Path>,
    lines: bool,
    items: &'a [String],
}

fn store_request(arguments: &[String]) -> Option<StoreRequest<'_>> {
    let mut request = StoreRequest {
        library: None,
        settings: None,
        lines: false,
        items: arguments,
    };
    loop {
        match request.items {
            [flag, rest @ ..] if flag == "--lines" => {
                request.lines = true;
                request.items = rest;
            }
            [flag, folder, rest @ ..] if flag == "--library" => {
                request.library = Some(Path::new(folder));
                request.items = rest;
            }
            [flag, file, rest @ ..] if flag == "--settings" => {
                request.settings = Some(Path::new(file));
                request.items = rest;
            }
            [flag] if flag == "--library" || flag == "--settings" => return None,
            [] => return None,
            [..] => return Some(request),
        }
    }
}

fn import_command(arguments: &[String], console: &mut Console<'_>) -> io::Result<ExitCode> {
    let Some(request) = store_request(arguments) else {
        return usage(console);
    };
    let Some(opened) = opened_or_reported(&request, console)? else {
        return Ok(ExitCode::FAILURE);
    };
    let mut every_demo_imported = true;
    for demo in request.items {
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

fn catch_up_command(arguments: &[String], console: &mut Console<'_>) -> io::Result<ExitCode> {
    let Some(request) = store_request(arguments) else {
        return usage(console);
    };
    let Some(opened) = opened_or_reported(&request, console)? else {
        return Ok(ExitCode::FAILURE);
    };
    let run = catch_up::CatchUpRun {
        opened: &opened,
        lines: request.lines,
    };
    let mut every_match_caught_up = true;
    for item in request.items {
        every_match_caught_up &= catch_up::catch_up_one(item, &run, console)?;
    }
    Ok(exit_for(every_match_caught_up))
}

fn opened_or_reported(
    request: &StoreRequest<'_>,
    console: &mut Console<'_>,
) -> io::Result<Option<Opened>> {
    let failed = match open_for_store(request) {
        Ok(opened) => return Ok(Some(opened)),
        Err(failed) => failed,
    };
    let problem = failed.problem;
    if request.lines {
        lines::write_failed(console.out, &problem)?;
    }
    report::write_problem(console.err, &problem)?;
    report::write_said(console.err, failed.said.as_deref())?;
    Ok(None)
}

fn open_for_store(request: &StoreRequest<'_>) -> Result<Opened, Failed> {
    let folder = match request.library {
        Some(folder) => folder.to_owned(),
        None => default_library()?,
    };
    let settings = match request.settings {
        Some(file) => read_settings(open_kept_file(file).as_ref())?,
        None => Settings::default(),
    };
    Ok(Opened {
        demo: open_demo_driver(),
        library: open_library_packing(&folder, settings.pack_level)?,
        tables: open_table_driver(),
        filter: settings.import_filter(),
        tuning: settings.thresholds,
    })
}

fn default_library() -> Result<PathBuf, DriverError> {
    let data_folder = open_machine_driver()?.data_folder()?;
    Ok(data_folder.join(LIBRARY_FOLDER))
}

pub(crate) fn sentence_for(problem: &Problem) -> String {
    words_in(Language::English).sentence(&problem_message(problem))
}
