//! A second process replaces one bundle over and over and is ended at some
//! moment, twenty times. Whenever it ends, the library must still hold one
//! whole bundle of the match: the app ends its worker the same way when it
//! closes during a catch-up.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread;
use std::time::Duration;

use csmango_driver_library::open_library;
use csmango_engine::{LibraryDriver, MatchId};

const NAME: &str = "a_replace_ended_at_any_moment_leaves_one_whole_bundle";
const REPLACE_FOREVER: &str = "replace-forever";
const DEMO: &[u8] = b"a match";
const TABLES: [&str; 3] = ["kills.parquet", "rounds.parquet", "ticks.parquet"];
const ENDINGS: u64 = 20;
/// What a process that panicked exits with. One that was ended from outside
/// has no code on Unix and code 1 on Windows.
const PANICKED: i32 = 101;

fn main() {
    let asked: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, root, first] = asked.as_slice()
        && mode == REPLACE_FOREVER
    {
        let first = first.parse().expect("the first bundle's number");
        replace_forever(Path::new(root), first);
    }
    let is_asked_for = asked
        .iter()
        .all(|word| NAME.contains(word.as_str()) || word == "--nocapture");
    if !is_asked_for {
        return;
    }
    a_replace_ended_at_any_moment_leaves_one_whole_bundle();
}

/// Every file of bundle `number`, and its manifest, hold that number.
fn replace_forever(root: &Path, first: u64) -> ! {
    let library = open_library(root).expect("the library opens");
    let id = library.match_id(DEMO);
    let mut number = first;
    loop {
        let staging = library.staging_folder(id).expect("staging is made");
        for table in TABLES {
            fs::write(staging.join(table), number.to_string()).expect("a staged file is written");
        }
        library
            .commit_bundle(id, &number.to_string())
            .expect("the bundle is committed");
        number += 1;
    }
}

fn a_replace_ended_at_any_moment_leaves_one_whole_bundle() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("killed_replace");
    let _ = fs::remove_dir_all(&root);
    let library = open_library(&root).expect("the library opens");
    let id = library.match_id(DEMO);
    for ending in 0..ENDINGS {
        let first = ending * 1_000_000;
        let mut replacing = start_replacing(&root, first);
        wait_for_a_bundle(library.as_ref(), id, first);
        // A different moment each time, up to 20 ms into the replacing.
        thread::sleep(Duration::from_micros(ending * 7919 % 20_000));
        let _ = replacing.kill();
        let ended = replacing.wait().expect("the process ended");
        assert_ne!(
            ended.code(),
            Some(PANICKED),
            "ending {ending}: the replacing itself did not fail"
        );
        assert_eq!(
            library.stored_matches(),
            Ok(vec![id]),
            "ending {ending}: the match is still listed"
        );
        let manifest = library.manifest(id).expect("the manifest reads");
        let number = manifest.expect("a listed match has its manifest");
        let folder = library.bundle_folder(id);
        for table in TABLES {
            assert_eq!(
                fs::read_to_string(folder.join(table)).ok(),
                Some(number.clone()),
                "ending {ending}: {table} is of the bundle the manifest is of"
            );
        }
    }
}

fn start_replacing(root: &Path, first: u64) -> Child {
    let this_program = std::env::current_exe().expect("this program has a path");
    Command::new(this_program)
        .arg(REPLACE_FOREVER)
        .arg(root)
        .arg(first.to_string())
        .spawn()
        .expect("the second process starts")
}

/// Waits until the process started last has committed a bundle of its own.
fn wait_for_a_bundle(library: &dyn LibraryDriver, id: MatchId, first: u64) {
    for _ in 0..5_000 {
        let manifest = library.manifest(id).ok().flatten();
        let number = manifest.and_then(|number| number.parse::<u64>().ok());
        if number.is_some_and(|number| number >= first) {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    panic!("the second process committed nothing in five seconds");
}
