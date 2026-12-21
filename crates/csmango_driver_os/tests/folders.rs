use std::path::PathBuf;

use csmango_driver_os::open_folder_driver;

#[test]
fn a_folder_lists_its_files_with_their_size_and_not_its_folders() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("watched-folder");
    if folder.exists() {
        std::fs::remove_dir_all(&folder).expect("an old test folder can be removed");
    }
    std::fs::create_dir_all(folder.join("inner")).expect("the test folder can be made");
    std::fs::write(folder.join("match.dem"), [0_u8; 12]).expect("a file can be written");
    let files = open_folder_driver(None)
        .files_in(&folder)
        .expect("the folder is listed");
    let listed: Vec<(PathBuf, u64)> = files
        .iter()
        .map(|file| (file.path.clone(), file.size))
        .collect();
    assert_eq!(
        listed,
        [(folder.join("match.dem"), 12)],
        "one file, twelve bytes"
    );
    assert!(files[0].changed_ms > 0, "the time it changed is known");
}

#[test]
fn a_folder_that_is_not_there_is_an_error_and_not_an_empty_folder() {
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-folder");
    assert!(
        open_folder_driver(None).files_in(&missing).is_err(),
        "an unplugged drive is not a folder that was emptied"
    );
}
