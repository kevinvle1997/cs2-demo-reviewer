//! Runs the worker in this process, with its real drivers.
#![allow(
    dead_code,
    reason = "each test file uses its own share of these helpers"
)]

use std::process::ExitCode;

use csmango_driver_demoparser::open_demo_driver;
use csmango_driver_library::open_library;
use csmango_driver_os::open_machine_driver;
use csmango_driver_parquet::open_table_driver;
use csmango_worker::{Console, Openers, run};

pub(crate) const VALVE_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cache/valve-de_mirage-472514809.dem"
);

pub(crate) struct Ran {
    pub(crate) exit: ExitCode,
    pub(crate) out: String,
    pub(crate) err: String,
}

pub(crate) fn run_worker(arguments: &[&str]) -> Ran {
    let arguments: Vec<String> = arguments.iter().map(|&word| word.to_owned()).collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let exit = run(
        &arguments,
        &Openers {
            demo: open_demo_driver,
            library: open_library,
            tables: open_table_driver,
            machine: open_machine_driver,
        },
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
