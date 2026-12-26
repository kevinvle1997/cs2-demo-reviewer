use std::fs;
use std::path::PathBuf;

use csmango_driver_os::{
    HelperEnd, HelperSaid, helper_end, open_folder_driver, open_steam_match_driver, steam_id_in,
};
use csmango_engine::{DriverError, Reason, SteamId};

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("csmango-steam-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a scratch folder");
    folder
}

fn ended(exit_code: Option<i32>) -> Result<HelperEnd, Reason> {
    let said = HelperSaid {
        exit_code,
        output: "STEAMID:76561198000000001\n".to_owned(),
    };
    helper_end(&said).map_err(|error| error.reason)
}

#[test]
fn the_helpers_exit_says_whether_steam_answered_and_why_not() {
    assert_eq!(ended(Some(0)), Ok(HelperEnd::Written), "0 wrote the list");
    assert_eq!(ended(Some(8)), Ok(HelperEnd::NoMatches), "8 found none");
    assert_eq!(
        ended(Some(6)),
        Err(Reason::SteamNotRunning),
        "6 is Steam closed"
    );
    assert_eq!(
        ended(Some(7)),
        Err(Reason::SteamSignedOut),
        "7 is signed out"
    );
    assert_eq!(
        ended(Some(4)),
        Err(Reason::GameCoordinatorBusy),
        "4 is no answer from the game coordinator"
    );
    assert!(
        matches!(ended(Some(1)), Err(Reason::SteamHelperFailed(_))),
        "anything else is the helper failing"
    );
    assert!(
        matches!(ended(None), Err(Reason::SteamHelperFailed(_))),
        "and so is a helper that was stopped"
    );
}

#[test]
fn the_account_asked_for_is_read_from_the_helpers_first_line() {
    assert_eq!(
        steam_id_in("STEAMID:76561198000000001\r\nother words\n"),
        Some(SteamId(76_561_198_000_000_001)),
        "the line Steam's id is printed on"
    );
    assert_eq!(steam_id_in("Fatal error:\n"), None, "no id, none read");
}

#[test]
fn a_helper_that_is_not_set_up_is_said_before_anything_runs() {
    let data = scratch("missing");
    let steam = open_steam_match_driver(&data);
    assert!(!steam.is_installed(), "nothing is set up in a new folder");
    assert_eq!(
        steam.recent_matches(),
        Err(DriverError {
            reason: Reason::SteamHelperMissing
        }),
        "no helper, no run"
    );
}

/// A stand-in helper with the real one's ways: it writes what it was
/// asked to the file it is given, prints the account and exits with 0.
#[cfg(unix)]
#[test]
fn the_helper_runs_in_its_folder_and_its_answer_is_read_back() {
    use csmango_engine::ArchiveFile;

    let data = scratch("runs");
    let script = "#!/bin/sh\n\
                  test -f steam_appid.txt || exit 1\n\
                  echo STEAMID:76561198000000001\n\
                  shift_out=\"$1\"; shift\n\
                  printf 'asked %s' \"$*\" > \"$shift_out\"\n\
                  exit 0\n";
    let file = |name: &str, contents: &str| ArchiveFile {
        name: name.to_owned(),
        contents: contents.as_bytes().to_vec(),
    };
    let steam = open_steam_match_driver(&data);
    steam
        .install(&[
            file("boiler-writter", script),
            file("steam_appid.txt", "730"),
        ])
        .expect("the helper is put in place");
    assert!(steam.is_installed(), "and is found there");
    let recent = steam.recent_matches().expect("the helper ran");
    assert_eq!(recent.steam_id, Some(SteamId(76_561_198_000_000_001)));
    assert_eq!(
        recent.list, b"asked ",
        "the last eight are asked with no code"
    );
    let one = steam
        .one_match(csmango_engine::MatchCode {
            match_id: 1,
            outcome_id: 2,
            token: 3,
        })
        .expect("the helper ran");
    assert_eq!(
        one.list, b"asked 1 2 3",
        "one match is asked by its three numbers"
    );
}

#[test]
fn a_file_put_in_a_new_folder_is_there_whole_and_can_be_removed_twice() {
    let folder = scratch("put").join("downloads/premier");
    let file = folder.join("match730_1_2_183.dem.bz2");
    let folders = open_folder_driver(None);
    folders
        .put_file(&file, b"demo")
        .expect("the file is written");
    assert_eq!(fs::read(&file).expect("it reads"), b"demo", "whole");
    let left: Vec<_> = fs::read_dir(&folder)
        .expect("the folder lists")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(left.len(), 1, "nothing half-written is left beside it");
    folders.remove_file(&file).expect("removed");
    folders
        .remove_file(&file)
        .expect("a file already gone is no failure");
    assert!(!file.exists(), "and it is gone");
}
