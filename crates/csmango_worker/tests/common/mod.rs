#![allow(
    dead_code,
    reason = "each test file uses its own share of these helpers"
)]

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use csmango_worker::{Console, run};

pub(crate) const VALVE_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cache/valve-de_mirage-472514809.dem"
);

pub(crate) const NOT_A_DEMO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");

pub(crate) fn scratch_folder(test: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("the scratch folder is made");
    folder
}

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
