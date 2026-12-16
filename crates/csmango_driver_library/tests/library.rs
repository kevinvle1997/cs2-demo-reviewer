use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use csmango_driver_library::open_library;
use csmango_engine::LibraryDriver;

/// A library folder of its own under the build's scratch space, empty at
/// the start of each test.
fn library(test: &str) -> (Box<dyn LibraryDriver>, PathBuf) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&root);
    let library = open_library(&root).expect("the library opens in a new folder");
    (library, root)
}

/// Not a demo, but as hard to compress as one is not: the library does not
/// look inside.
fn demo_bytes() -> Vec<u8> {
    (0..200_000_u32)
        .flat_map(|number| (number / 7).to_le_bytes())
        .collect()
}

#[test]
fn a_demo_is_stored_once_under_its_match_id_and_smaller_than_it_came() {
    let (library, root) = library("stored_once");
    let demo = demo_bytes();
    let id = library.match_id(&demo);
    let first = library.store_demo(id, &demo).expect("the demo is stored");
    assert!(!first.already_stored, "the library was empty");
    assert!(
        first.size.0 > 0 && first.size.0 < demo.len() as u64,
        "the stored demo is compressed: {} of {} bytes",
        first.size.0,
        demo.len()
    );
    let again = library
        .store_demo(id, &demo)
        .expect("storing twice is fine");
    assert!(again.already_stored, "the same demo is not stored twice");
    assert_eq!(again.size, first.size, "and the stored file is untouched");
    let own = root.join("staging").join(std::process::id().to_string());
    let staged: Vec<_> = fs::read_dir(own)
        .expect("this process has a staging folder")
        .collect();
    assert!(staged.is_empty(), "nothing is left in staging");
}

#[test]
fn the_match_id_follows_the_demo_bytes_alone() {
    let (library, _) = library("match_id");
    let demo = demo_bytes();
    let mut other = demo.clone();
    other[100] ^= 1;
    assert_eq!(
        library.match_id(&demo),
        library.match_id(&demo),
        "the same bytes are the same match"
    );
    assert_ne!(
        library.match_id(&demo),
        library.match_id(&other),
        "one changed bit is another match"
    );
}

#[test]
fn a_bundle_has_no_manifest_until_it_is_committed_and_then_holds_its_files() {
    let (library, _) = library("commit");
    let id = library.match_id(b"a match");
    assert_eq!(library.manifest(id), Ok(None), "nothing is stored yet");
    let staging = library.staging_folder(id).expect("staging is made");
    fs::write(staging.join("kills.parquet"), b"first").expect("a staged file is written");
    assert_eq!(
        library.manifest(id),
        Ok(None),
        "a staged bundle is not a stored one"
    );
    let kept = library
        .commit_bundle(id, "{\"first\": true}")
        .expect("the bundle is committed");
    assert_eq!(kept, library.bundle_folder(id), "it lands in its folder");
    assert_eq!(
        library.manifest(id),
        Ok(Some("{\"first\": true}".to_owned())),
        "the manifest reads back"
    );
    assert_eq!(
        fs::read(kept.join("kills.parquet")).ok(),
        Some(b"first".to_vec()),
        "the staged file moved with it"
    );
    assert!(!staging.exists(), "staging is empty again");
}

#[test]
fn committing_again_replaces_the_whole_bundle() {
    let (library, _) = library("commit_again");
    let id = library.match_id(b"a match");
    let staging = library.staging_folder(id).expect("staging is made");
    fs::write(staging.join("old.parquet"), b"old").expect("a staged file is written");
    library.commit_bundle(id, "1").expect("the first commit");
    let staging = library.staging_folder(id).expect("staging is made again");
    fs::write(staging.join("new.parquet"), b"new").expect("a staged file is written");
    let kept = library.commit_bundle(id, "2").expect("the second commit");
    assert_eq!(
        library.manifest(id),
        Ok(Some("2".to_owned())),
        "the newer manifest stands"
    );
    assert!(
        kept.join("new.parquet").exists() && !kept.join("old.parquet").exists(),
        "no file of the older bundle is left beside the new one"
    );
}

#[test]
fn a_file_is_described_by_its_size_and_blake3_digest() {
    let (library, root) = library("file_facts");
    let file = root.join("abc.txt");
    fs::write(&file, b"abc").expect("the file is written");
    let facts = library.file_facts(&file).expect("the file is read");
    assert_eq!(facts.bytes, 3, "three bytes");
    assert_eq!(
        facts.digest, "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85",
        "the published BLAKE3 digest of abc"
    );
}

#[test]
fn a_process_stages_in_a_folder_named_after_itself() {
    let (library, root) = library("staging_apart");
    let id = library.match_id(b"one demo");
    let staging = library.staging_folder(id).expect("staging is made");
    let own_folder = root.join("staging").join(std::process::id().to_string());
    assert_eq!(
        staging.parent(),
        Some(own_folder.as_path()),
        "another process importing the same demo stages somewhere else"
    );
}

#[test]
fn staging_left_behind_long_ago_is_removed_when_the_library_opens() {
    let (_, root) = library("staging_stale");
    let (stale, fresh) = (root.join("staging/stale"), root.join("staging/fresh"));
    for file in [&stale, &fresh] {
        fs::write(file, b"half a demo").expect("a file left in staging");
    }
    let two_hours_ago = SystemTime::now() - Duration::from_secs(2 * 60 * 60);
    fs::File::options()
        .write(true)
        .open(&stale)
        .and_then(|file| file.set_modified(two_hours_ago))
        .expect("the file's time is set back");
    open_library(&root).expect("the library opens again");
    assert!(!stale.exists(), "what a dead import left is removed");
    assert!(fresh.exists(), "what an import may still be writing stays");
}

#[test]
fn a_stored_demo_unpacks_to_the_bytes_it_came_as() {
    let (library, root) = library("unpacked");
    let demo = demo_bytes();
    let id = library.match_id(&demo);
    library.store_demo(id, &demo).expect("the demo is stored");
    let plain = root.join("recording").join("match.dem");
    library
        .unpack_demo(id, &plain)
        .expect("the stored demo unpacks into a folder that did not exist");
    assert_eq!(
        fs::read(&plain).expect("the unpacked demo reads"),
        demo,
        "the game is given the demo exactly as it was dropped"
    );
}
