use std::fs;
use std::path::PathBuf;

use csmango_driver_os::write_failure_down;

fn scratch(test: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder);
    folder
}

#[test]
fn each_failure_is_added_under_a_line_that_says_when_and_who() {
    let file = scratch("failures_added").join("logs").join("failures.txt");
    write_failure_down(&file, "the store", "the disk said no\n");
    write_failure_down(&file, "csmango_worker import a.dem", "a.dem: not a demo");
    let words = fs::read_to_string(&file).expect("the folder was made and the file written");
    let lines: Vec<&str> = words.lines().collect();
    let [first_from, first, "", second_from, second, ""] = lines[..] else {
        panic!("two pieces, each a heading, its words and an empty line, got: {words}");
    };
    assert!(
        first_from.starts_with("== at_ms=") && first_from.ends_with(" the store =="),
        "the heading says when and who, got: {first_from}"
    );
    assert_eq!(
        first, "the disk said no",
        "the words follow, as they were said"
    );
    assert!(
        second_from.ends_with(" csmango_worker import a.dem =="),
        "the second piece is added after the first, got: {second_from}"
    );
    assert_eq!(second, "a.dem: not a demo");
}

#[test]
fn a_full_file_starts_over_and_the_old_one_is_kept_beside_it() {
    let folder = scratch("failures_full");
    fs::create_dir_all(&folder).expect("the scratch folder is made");
    let file = folder.join("failures.txt");
    let old_words = "x".repeat(1024 * 1024 + 1);
    fs::write(&file, &old_words).expect("the scratch folder is writable");
    write_failure_down(&file, "the store", "one more");
    assert_eq!(
        fs::read_to_string(folder.join("failures.old.txt")).ok(),
        Some(old_words),
        "what was written before is kept under the old name"
    );
    let words = fs::read_to_string(&file).expect("the file was started over");
    assert!(
        words.starts_with("== at_ms=") && words.contains("one more"),
        "the new file holds only the new piece, got: {words}"
    );
}
