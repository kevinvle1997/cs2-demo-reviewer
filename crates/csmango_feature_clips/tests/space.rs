use std::path::PathBuf;
use std::time::Duration;

use csmango_feature_clips::{
    ClipsDeleted, ClipsToDelete, KeptClip, OLD_CLIP_DAYS, clip_space, deleted_sentence, size_of,
};

const DAY: u64 = 24 * 60 * 60;
const MEGABYTE: u64 = 1024 * 1024;

fn kept(name: &str, megabytes: u64, days: u64) -> KeptClip {
    KeptClip {
        file: PathBuf::from(name),
        bytes: megabytes * MEGABYTE,
        age: Duration::from_secs(days * DAY),
    }
}

#[test]
fn old_clips_are_those_recorded_more_than_a_month_ago() {
    let clips = [
        kept("new.mp4", 10, 1),
        kept("month.mp4", 20, OLD_CLIP_DAYS),
        kept("old.mp4", 30, OLD_CLIP_DAYS + 1),
        kept("older.mp4", 40, 400),
    ];
    let space = clip_space(&clips);
    assert_eq!(space.all.files.len(), 4);
    assert_eq!(space.all.bytes, 100 * MEGABYTE);
    assert_eq!(
        space.old.files,
        vec![PathBuf::from("old.mp4"), PathBuf::from("older.mp4")]
    );
    assert_eq!(space.old.size_line(), "2 clips (70.0 MB)");
}

#[test]
fn no_clips_take_no_space() {
    let space = clip_space(&[]);
    assert!(space.all.is_empty());
    assert!(space.old.is_empty());
    assert_eq!(space.all.size_line(), "0 clips (0.0 MB)");
}

#[test]
fn sizes_read_in_megabytes_then_gigabytes() {
    assert_eq!(size_of(18 * MEGABYTE + MEGABYTE / 3), "18.3 MB");
    assert_eq!(size_of(999 * MEGABYTE), "999.0 MB");
    assert_eq!(size_of(2_457 * MEGABYTE), "2.4 GB");
}

#[test]
fn a_line_adds_its_views() {
    let mut files = ClipsToDelete::default();
    files.add(PathBuf::from("own.mp4"), 9 * MEGABYTE);
    files.add(PathBuf::from("killer.mp4"), 8 * MEGABYTE);
    assert_eq!(files.size_line(), "2 clips (17.0 MB)");
}

#[test]
fn a_delete_says_what_it_freed_and_what_stayed() {
    let done = ClipsDeleted {
        deleted: 2,
        freed: 17 * MEGABYTE,
        left: 0,
    };
    assert_eq!(deleted_sentence(&done), "Deleted 2 clips, freed 17.0 MB.");
    let stuck = ClipsDeleted {
        deleted: 0,
        freed: 0,
        left: 1,
    };
    assert_eq!(
        deleted_sentence(&stuck),
        "No clips deleted. 1 clip could not be deleted: close any player showing it, then try again."
    );
}
