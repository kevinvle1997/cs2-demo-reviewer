use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use csmango_driver_library::{open_library, open_library_packing};
use csmango_engine::{
    Bytes, DemoPacking, DriverError, LibraryDriver, PackLevel, Reason, packing_of,
};

fn library(test: &str) -> (Box<dyn LibraryDriver>, PathBuf) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&root);
    let library = open_library(&root).expect("the library opens in a new folder");
    (library, root)
}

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
    assert!(
        !kept.with_extension("old").exists(),
        "and the older bundle is not kept anywhere else"
    );
}

#[test]
fn a_manifest_takes_the_place_of_the_one_in_use_and_unnamed_files_are_removed() {
    let (library, _) = library("replace_manifest");
    let folder = commit(library.as_ref(), b"a match", "1");
    fs::write(folder.join("findings.1.parquet"), b"new").expect("a flag table is written");
    library
        .replace_manifest(library.match_id(b"a match"), "2")
        .expect("the manifest is replaced");
    let id = library.match_id(b"a match");
    assert_eq!(library.manifest(id), Ok(Some("2".to_owned())));
    let names = |folder: &PathBuf| -> Vec<String> {
        let entries = fs::read_dir(folder).expect("the folder lists");
        let mut names: Vec<String> = entries
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    };
    assert_eq!(
        names(&folder),
        ["findings.1.parquet", "kills.parquet", "manifest.json"],
        "nothing is left of the manifest's arrival, and no file was touched"
    );
    library.remove_unnamed(id, &["findings.1.parquet".to_owned()]);
    assert_eq!(
        names(&folder),
        ["findings.1.parquet", "manifest.json"],
        "what the manifest does not name is removed, and the manifest stays"
    );
}

/// A bundle of one file, committed with this text as its manifest.
fn commit(library: &dyn LibraryDriver, demo: &[u8], manifest: &str) -> PathBuf {
    let id = library.match_id(demo);
    let staging = library.staging_folder(id).expect("staging is made");
    fs::write(staging.join("kills.parquet"), manifest).expect("a staged file is written");
    library
        .commit_bundle(id, manifest)
        .expect("the bundle is committed")
}

#[test]
fn a_replace_that_ended_before_the_newer_bundle_arrived_leaves_the_older_one() {
    let (library, _) = library("replace_cut_early");
    let id = library.match_id(b"a match");
    let kept = commit(library.as_ref(), b"a match", "older");
    let set_aside = kept.with_extension("old");
    fs::rename(&kept, &set_aside).expect("the bundle is where a replace leaves it midway");
    assert_eq!(
        library.stored_matches(),
        Ok(vec![id]),
        "the match is still listed"
    );
    assert_eq!(
        library.manifest(id),
        Ok(Some("older".to_owned())),
        "with the bundle it had"
    );
    assert!(!set_aside.exists(), "which is back under its own name");
}

#[test]
fn a_replace_that_ended_after_the_newer_bundle_arrived_leaves_the_newer_one() {
    let (library, _) = library("replace_cut_late");
    let id = library.match_id(b"a match");
    let kept = commit(library.as_ref(), b"a match", "older");
    let set_aside = kept.with_extension("old");
    fs::rename(&kept, &set_aside).expect("the older bundle is set aside");
    fs::create_dir(&kept).expect("the newer bundle's folder");
    fs::write(kept.join("manifest.json"), "newer").expect("the newer bundle's manifest");
    assert_eq!(library.stored_matches(), Ok(vec![id]), "listed once");
    assert_eq!(library.manifest(id), Ok(Some("newer".to_owned())));
    assert!(!set_aside.exists(), "the older bundle is removed");
}

#[test]
fn a_commit_after_a_replace_that_ended_midway_leaves_only_the_new_bundle() {
    let (library, _) = library("replace_then_commit");
    let id = library.match_id(b"a match");
    let kept = commit(library.as_ref(), b"a match", "older");
    let set_aside = kept.with_extension("old");
    fs::rename(&kept, &set_aside).expect("the bundle is where a replace leaves it midway");
    commit(library.as_ref(), b"a match", "newer");
    assert_eq!(library.manifest(id), Ok(Some("newer".to_owned())));
    assert!(!set_aside.exists(), "the older bundle is removed");
}

#[test]
fn a_folder_that_only_looks_set_aside_is_left_alone() {
    let (library, root) = library("not_set_aside");
    let stray = root.join("bundles/ab/notes.old");
    fs::create_dir_all(&stray).expect("a folder someone else made");
    fs::create_dir_all(root.join("bundles/ab/notes")).expect("and one beside it");
    fs::write(root.join("bundles/ab/notes/manifest.json"), "{}").expect("a file in it");
    assert_eq!(
        library.stored_matches(),
        Ok(Vec::new()),
        "no match is listed"
    );
    assert!(stray.exists(), "and nothing was removed");
}

#[test]
fn a_stored_demo_is_listed_whether_or_not_a_match_was_made_of_it() {
    let (library, root) = library("stored_demos");
    assert_eq!(library.stored_demos(), Ok(Vec::new()), "an empty library");
    let demo = demo_bytes();
    let id = library.match_id(&demo);
    library.store_demo(id, &demo).expect("the demo is stored");
    let shard = root.join("demos").join(&id.hex()[..2]);
    fs::write(shard.join("readme.txt"), "not a demo").expect("a stray file beside it");
    assert_eq!(
        library.stored_demos(),
        Ok(vec![id]),
        "the demo, by its match"
    );
    assert_eq!(
        library.stored_matches(),
        Ok(Vec::new()),
        "though no bundle was committed for it"
    );
}

#[test]
fn a_demo_record_is_written_once_and_a_later_one_does_not_replace_it() {
    let (library, _) = library("record_once");
    let demo = demo_bytes();
    let id = library.match_id(&demo);
    library.store_demo(id, &demo).expect("the demo is stored");
    assert_eq!(
        library.demo_record(id).expect("the folder is read"),
        None,
        "a demo has no record until one is kept"
    );
    let keep = |record: &str| {
        library
            .keep_demo_record(id, record)
            .expect("the record is kept");
        library.demo_record(id).expect("the record is read")
    };
    assert_eq!(keep("the first").as_deref(), Some("the first"));
    assert_eq!(
        keep("a later one").as_deref(),
        Some("the first"),
        "what a record holds cannot be worked out again, so it is never written over"
    );
    assert_eq!(
        library.stored_demos().expect("the demos are listed"),
        vec![id],
        "a record is not taken for a demo"
    );
}

#[test]
fn a_stored_demo_is_listed_as_without_a_record_until_it_has_one() {
    let (library, _) = library("without_a_record");
    let demo = demo_bytes();
    let mut other = demo.clone();
    other[100] ^= 1;
    let (id, other_id) = (library.match_id(&demo), library.match_id(&other));
    library.store_demo(id, &demo).expect("the demo is stored");
    library
        .store_demo(other_id, &other)
        .expect("the other demo is stored");
    library
        .keep_demo_record(id, "kept")
        .expect("the record is kept");
    assert_eq!(
        library
            .demos_without_a_record()
            .expect("the demos are read"),
        vec![other_id],
        "only the demo with nothing beside it"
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

/// What a few dozen bytes of demo look like packed by bzip2, as Valve
/// packs match downloads. Made with Python's `bz2.compress`.
const BZIP2_PACKED: &[u8] = &[
    66, 90, 104, 57, 49, 65, 89, 38, 83, 89, 109, 94, 130, 56, 0, 0, 4, 147, 128, 64, 4, 1, 0, 46,
    78, 205, 160, 32, 0, 49, 77, 50, 49, 49, 49, 6, 166, 129, 144, 196, 122, 134, 246, 85, 154,
    194, 196, 141, 157, 133, 201, 158, 163, 145, 224, 204, 31, 65, 144, 20, 199, 197, 220, 145, 78,
    20, 36, 27, 87, 160, 142, 0,
];

fn gzipped(demo: &[u8]) -> Vec<u8> {
    let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    packer.write_all(demo).expect("memory takes any bytes");
    packer.finish().expect("memory takes any bytes")
}

#[test]
fn a_demo_packed_by_any_of_the_three_tools_unpacks_to_the_demo() {
    let (library, _) = library("unpacked_three_ways");
    let demo = demo_bytes();
    let roomy = Bytes(demo.len() as u64);
    let zstd_packed = zstd::encode_all(demo.as_slice(), 3).expect("memory takes any bytes");
    for (packing, packed) in [
        (DemoPacking::Zstd, zstd_packed),
        (DemoPacking::Gzip, gzipped(&demo)),
    ] {
        assert_eq!(
            packing_of(&packed),
            packing,
            "the first bytes say {packing:?}"
        );
        assert_eq!(
            library.unpacked(&packed, roomy),
            Ok(demo.clone()),
            "{packing:?} unpacks to the demo"
        );
    }
    assert_eq!(
        packing_of(BZIP2_PACKED),
        DemoPacking::Bzip2,
        "the first bytes say bzip2"
    );
    assert_eq!(
        library.unpacked(BZIP2_PACKED, Bytes(100)),
        Ok(b"a demo, packed the way Valve packs them".to_vec()),
        "bzip2 unpacks to the demo"
    );
}

#[test]
fn unpacking_stops_a_byte_past_the_limit_and_a_cut_stream_is_broken() {
    let (library, _) = library("unpacked_limit");
    let demo = demo_bytes();
    let packed = gzipped(&demo);
    let cut_off = library.unpacked(&packed, Bytes(1000));
    assert_eq!(
        cut_off.map(|plain| plain.len()),
        Ok(1001),
        "a byte past the limit is enough to refuse the demo by size"
    );
    let half = &packed[..packed.len() / 2];
    let broken = library.unpacked(half, Bytes(demo.len() as u64));
    assert!(
        matches!(
            broken,
            Err(DriverError {
                reason: Reason::PackedDemoBroken(_)
            })
        ),
        "half a stream does not unpack, got {broken:?}"
    );
}

fn reason_of(failed: Result<impl std::fmt::Debug, DriverError>) -> Reason {
    failed.expect_err("the library refused").reason
}

#[test]
fn a_file_where_the_library_should_be_is_named_as_such() {
    let file = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("library_is_a_file");
    let _ = fs::remove_dir_all(&file);
    fs::write(&file, b"not a folder").expect("the file is written");
    let reason = reason_of(open_library(&file).map(|_| ()));
    assert!(
        matches!(reason, Reason::LibraryNotAFolder(_)),
        "a file in the library's place is not a full disk, got {reason:?}"
    );
}

#[test]
fn a_stored_demo_that_is_not_there_is_missing_not_unreadable() {
    let (library, _) = library("stored_demo_missing");
    let id = library.match_id(&demo_bytes());
    let reason = reason_of(library.stored_demo(id));
    assert!(
        matches!(reason, Reason::StoredDemoMissing(_)),
        "a demo this library never stored is missing, got {reason:?}"
    );
}

fn own_staging(root: &std::path::Path) -> PathBuf {
    root.join("staging").join(std::process::id().to_string())
}

#[cfg(unix)]
#[test]
fn a_demo_that_cannot_be_put_in_place_leaves_nothing_in_staging() {
    let (library, root) = library("stored_demo_not_placed");
    let demo = demo_bytes();
    let id = library.match_id(&demo);
    // A link to nothing where the demo's folder goes: the demo is written
    // in staging and then cannot move into place, as when the disk fills.
    let shard = root.join("demos").join(&id.hex()[..2]);
    std::os::unix::fs::symlink(root.join("nowhere"), shard).expect("a link can be made");
    assert!(
        library.store_demo(id, &demo).is_err(),
        "the demo is not stored"
    );
    let staged: Vec<_> = fs::read_dir(own_staging(&root))
        .expect("this process has a staging folder")
        .collect();
    assert!(staged.is_empty(), "what was written is given back");
}

#[test]
fn a_stored_demo_is_removed_with_its_record() {
    let (library, _) = library("stored_demo_removed");
    let demo = demo_bytes();
    let id = library.match_id(&demo);
    library.store_demo(id, &demo).expect("the demo is stored");
    library
        .keep_demo_record(id, "{}")
        .expect("the record is kept");
    library.remove_demo(id).expect("the demo is removed");
    assert_eq!(library.stored_demos(), Ok(vec![]), "no demo is left");
    assert_eq!(library.demo_record(id), Ok(None), "nor its record");
    assert!(library.remove_demo(id).is_ok(), "removing it again is fine");
}

/// Sets back when a file or folder last changed. Windows opens a folder only
/// with backup semantics, and changes its time only through a write handle.
fn set_back(path: &std::path::Path, when: SystemTime) {
    let mut options = fs::File::options();
    options.write(true);
    if path.is_dir() {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
            options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
        }
        #[cfg(not(windows))]
        {
            options.write(false).read(true);
        }
    }
    options
        .open(path)
        .and_then(|opened| opened.set_modified(when))
        .expect("the time is set back");
}

#[test]
fn staging_another_process_left_a_minute_ago_is_removed_when_asked() {
    let (library, root) = library("staging_left");
    let (left, writing) = (root.join("staging/111"), root.join("staging/222"));
    for folder in [&left, &writing, &own_staging(&root)] {
        fs::create_dir_all(folder).expect("a staging folder");
        fs::write(folder.join("part.dem.zst"), b"half a demo").expect("a file in it");
    }
    let two_minutes_ago = SystemTime::now() - Duration::from_secs(2 * 60);
    for file in [
        left.clone(),
        left.join("part.dem.zst"),
        own_staging(&root).join("part.dem.zst"),
    ] {
        set_back(&file, two_minutes_ago);
    }
    library.remove_left_staging();
    assert!(!left.exists(), "what a stopped worker left is removed");
    assert!(writing.exists(), "what a running import writes stays");
    assert!(
        own_staging(&root).exists(),
        "and so does this process's own"
    );
}

#[test]
fn every_pack_level_reads_back_the_same_demo_and_smallest_is_no_bigger_than_fast() {
    let demo = demo_bytes();
    let sizes: Vec<u64> = [PackLevel::Fast, PackLevel::Smallest]
        .into_iter()
        .map(|level| {
            let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pack_{level:?}"));
            let _ = fs::remove_dir_all(&root);
            let library = open_library_packing(&root, level).expect("opens");
            let id = library.match_id(&demo);
            let stored = library.store_demo(id, &demo).expect("stored");
            let read = library.stored_demo(id).expect("reads back");
            assert_eq!(read, demo, "{level:?} gives back the very bytes");
            stored.size.0
        })
        .collect();
    assert!(
        sizes[1] <= sizes[0],
        "Smallest {} vs Fast {}",
        sizes[1],
        sizes[0]
    );
}
