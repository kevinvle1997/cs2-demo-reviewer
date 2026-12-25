//! A second process replaces one bundle over and over and is ended at some
//! moment, twenty times. Whenever it ends, the library must still hold one
//! whole bundle of the match: the app ends its worker the same way when it
//! closes during a catch-up. The same is done to a process that only puts
//! new flag tables and a new manifest into a bundle, as a catch-up that
//! leaves the facts alone does.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread;
use std::time::Duration;

use csmango_driver_library::open_library;
use csmango_engine::{LibraryDriver, MatchId};

type Test = (&'static str, fn());

const TESTS: [Test; 2] = [
    (
        "a_replace_ended_at_any_moment_leaves_one_whole_bundle",
        a_replace_ended_at_any_moment_leaves_one_whole_bundle,
    ),
    (
        "a_flags_pass_ended_at_any_moment_leaves_a_manifest_and_every_file_it_names",
        a_flags_pass_ended_at_any_moment_leaves_a_manifest_and_every_file_it_names,
    ),
];
const REPLACE_FOREVER: &str = "replace-forever";
const FLAGS_FOREVER: &str = "flags-forever";
/// What the fact tables hold in the bundle whose flags are made again.
const FACTS: &str = "facts";
const DEMO: &[u8] = b"a match";
const TABLES: [&str; 3] = ["kills.parquet", "rounds.parquet", "ticks.parquet"];
const ENDINGS: u64 = 20;
/// What a process that panicked exits with. One that was ended from outside
/// has no code on Unix and code 1 on Windows.
const PANICKED: i32 = 101;

fn main() {
    let asked: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, root, first] = asked.as_slice() {
        let first = first.parse().expect("the first bundle's number");
        match mode.as_str() {
            REPLACE_FOREVER => replace_forever(Path::new(root), first),
            FLAGS_FOREVER => flags_forever(Path::new(root), first),
            _ => {}
        }
    }
    for (name, test) in TESTS {
        let is_asked_for = asked
            .iter()
            .all(|word| name.contains(word.as_str()) || word == "--nocapture");
        if is_asked_for {
            test();
        }
    }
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

/// The two flag tables of pass `number`, as a manifest names them.
fn flag_files(number: u64) -> [String; 2] {
    ["findings", "metrics"].map(|table| format!("{table}.{number}.parquet"))
}

/// Pass `number` writes its pair holding that number, puts a manifest
/// holding it in place, and removes what the manifest no longer names.
fn flags_forever(root: &Path, first: u64) -> ! {
    let library = open_library(root).expect("the library opens");
    let id = library.match_id(DEMO);
    let folder = library.bundle_folder(id);
    let mut number = first;
    loop {
        let pair = flag_files(number);
        for file in &pair {
            fs::write(folder.join(file), number.to_string()).expect("a flag table is written");
        }
        library
            .replace_manifest(id, &number.to_string())
            .expect("the manifest is replaced");
        let mut named: Vec<String> = TABLES.map(str::to_owned).into();
        named.extend(pair);
        library.remove_unnamed(id, &named);
        number += 1;
    }
}

fn a_flags_pass_ended_at_any_moment_leaves_a_manifest_and_every_file_it_names() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("killed_flags_pass");
    let _ = fs::remove_dir_all(&root);
    let library = open_library(&root).expect("the library opens");
    let id = library.match_id(DEMO);
    let staging = library.staging_folder(id).expect("staging is made");
    for table in TABLES {
        fs::write(staging.join(table), FACTS).expect("a staged file is written");
    }
    let folder = library.commit_bundle(id, "0").expect("the bundle is there");
    for ending in 0..ENDINGS {
        let first = (ending + 1) * 1_000_000;
        let mut passing = start(FLAGS_FOREVER, &root, first);
        wait_for_a_bundle(library.as_ref(), id, first);
        thread::sleep(Duration::from_micros(ending * 7919 % 20_000));
        let _ = passing.kill();
        let ended = passing.wait().expect("the process ended");
        assert_ne!(
            ended.code(),
            Some(PANICKED),
            "ending {ending}: the passes themselves did not fail"
        );
        let manifest = library.manifest(id).expect("the manifest reads");
        let manifest = manifest.expect("the match has its manifest");
        assert_the_match_is_whole(&folder, &manifest, ending);
    }
    let files = fs::read_dir(&folder).expect("the folder lists").count();
    assert!(
        files <= TABLES.len() + 2 * 2 + 2,
        "what passes cut short left is removed by those after them, got {files} files"
    );
}

/// The manifest is of one pass, whole, the pair it names is of that pass,
/// and the fact tables are as the bundle was committed with.
fn assert_the_match_is_whole(folder: &Path, manifest: &str, ending: u64) {
    let number: u64 = manifest
        .parse()
        .unwrap_or_else(|_| panic!("ending {ending}: a manifest cut short: {manifest:?}"));
    for file in flag_files(number) {
        assert_eq!(
            fs::read_to_string(folder.join(&file)).ok().as_deref(),
            Some(manifest),
            "ending {ending}: {file} is of the pass the manifest is of"
        );
    }
    for table in TABLES {
        assert_eq!(
            fs::read_to_string(folder.join(table)).ok().as_deref(),
            Some(FACTS),
            "ending {ending}: no pass touches {table}"
        );
    }
}

fn start_replacing(root: &Path, first: u64) -> Child {
    start(REPLACE_FOREVER, root, first)
}

fn start(mode: &str, root: &Path, first: u64) -> Child {
    let this_program = std::env::current_exe().expect("this program has a path");
    Command::new(this_program)
        .arg(mode)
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
