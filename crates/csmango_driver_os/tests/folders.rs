use std::path::PathBuf;

use csmango_driver_os::open_folder_driver;

fn fresh_folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        std::fs::remove_dir_all(&folder).expect("an old test folder can be removed");
    }
    std::fs::create_dir_all(&folder).expect("the test folder can be made");
    folder
}

#[test]
fn a_folder_lists_its_files_with_their_size_and_those_one_folder_down() {
    let folder = fresh_folder("watched-folder");
    let deeper = folder.join("week 1").join("deeper");
    std::fs::create_dir_all(&deeper).expect("the test folders can be made");
    std::fs::write(folder.join("match.dem"), [0_u8; 12]).expect("a file can be written");
    std::fs::write(folder.join("week 1").join("next.dem"), [0_u8; 3]).expect("a file is written");
    std::fs::write(deeper.join("far.dem"), [0_u8; 5]).expect("a file can be written");
    let files = open_folder_driver(None)
        .files_in(&folder)
        .expect("the folder is listed");
    let mut listed: Vec<(PathBuf, u64)> = files
        .iter()
        .map(|file| (file.path.clone(), file.size))
        .collect();
    listed.sort();
    assert_eq!(
        listed,
        [
            (folder.join("match.dem"), 12),
            (folder.join("week 1").join("next.dem"), 3)
        ],
        "the folder's file and its subfolder's, and no deeper"
    );
    assert!(files[0].changed_ms > 0, "the time it changed is known");
}

#[cfg(unix)]
#[test]
fn a_link_to_a_demo_is_listed_as_the_demo_it_names() {
    let folder = fresh_folder("watched-links");
    let elsewhere = fresh_folder("linked-from");
    std::fs::write(elsewhere.join("real.dem"), [0_u8; 7]).expect("a file can be written");
    let link = folder.join("linked.dem");
    std::os::unix::fs::symlink(elsewhere.join("real.dem"), &link).expect("a link can be made");
    std::os::unix::fs::symlink(folder.join("gone.dem"), folder.join("dangling.dem"))
        .expect("a link to nothing can be made");
    let files = open_folder_driver(None)
        .files_in(&folder)
        .expect("the folder is listed");
    let listed: Vec<(PathBuf, u64)> = files
        .iter()
        .map(|file| (file.path.clone(), file.size))
        .collect();
    assert_eq!(
        listed,
        [(link, 7)],
        "the link reads as the demo, and one naming nothing is passed over"
    );
}

#[test]
fn a_folder_that_is_not_there_is_an_error_and_not_an_empty_folder() {
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-folder");
    assert!(
        open_folder_driver(None).files_in(&missing).is_err(),
        "an unplugged drive is not a folder that was emptied"
    );
}
