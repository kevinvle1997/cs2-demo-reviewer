use std::path::{Path, PathBuf};

use csmango_engine::{
    FileSeen, WatchChange, WatchSettings, files_to_take, is_demo_name, watch_changed,
    watched_folders,
};

fn seen(path: &str, size: u64) -> FileSeen {
    FileSeen {
        path: PathBuf::from(path),
        size,
        changed_ms: 1,
    }
}

#[test]
fn demos_packed_or_not_are_told_apart_from_other_files_by_name() {
    let names = [
        "match.dem",
        "MATCH.DEM",
        "a.dem.zst",
        "a.dem.gz",
        "a.dem.bz2",
        "a.dem.part",
        "notes.txt",
        "dem",
    ];
    let demos: Vec<bool> = names
        .iter()
        .map(|name| is_demo_name(Path::new(name)))
        .collect();
    assert_eq!(
        demos,
        [true, true, true, true, true, false, false, false],
        "only the four demo endings, in any case"
    );
}

#[test]
fn the_game_s_folder_is_watched_first_unless_turned_off_and_no_folder_twice() {
    let game = PathBuf::from("replays");
    let settings = WatchSettings {
        game_replays: true,
        folders: vec![PathBuf::from("mine"), game.clone(), PathBuf::from("mine")],
    };
    assert_eq!(
        watched_folders(&settings, Some(game.clone())),
        [game.clone(), PathBuf::from("mine")],
        "the game's folder, then the user's, each once"
    );
    let off = WatchSettings {
        game_replays: false,
        folders: Vec::new(),
    };
    assert!(
        watched_folders(&off, Some(game)).is_empty(),
        "the game's folder can be turned off"
    );
    assert!(
        watched_folders(&WatchSettings::default(), None).is_empty(),
        "a PC without CS2 watches nothing by default"
    );
}

#[test]
fn a_demo_is_taken_once_it_is_listed_the_same_twice_and_never_again() {
    let growing = [seen("a.dem", 10)];
    let grown = [seen("a.dem", 20), seen("b.txt", 1)];
    assert!(
        files_to_take(&grown, &growing, &[]).is_empty(),
        "a demo that grew between looks is still being written"
    );
    assert_eq!(
        files_to_take(&grown, &grown, &[]),
        [seen("a.dem", 20)],
        "the same twice is settled, and the text file is not a demo"
    );
    assert!(
        files_to_take(&grown, &grown, &[seen("a.dem", 20)]).is_empty(),
        "a demo taken once is not taken again"
    );
    assert_eq!(
        files_to_take(
            &[seen("a.dem", 30)],
            &[seen("a.dem", 30)],
            &[seen("a.dem", 20)]
        ),
        [seen("a.dem", 30)],
        "a demo written over with another match is new"
    );
}

#[test]
fn a_folder_added_twice_is_watched_once_and_one_removed_is_gone() {
    let mine = PathBuf::from("mine");
    let added = [
        WatchChange::Add(mine.clone()),
        WatchChange::Add(mine.clone()),
    ]
    .into_iter()
    .fold(WatchSettings::default(), watch_changed);
    assert_eq!(added.folders, std::slice::from_ref(&mine), "added once");
    let removed = watch_changed(added, WatchChange::Remove(mine));
    assert!(removed.folders.is_empty(), "and removed");
    let off = watch_changed(removed, WatchChange::GameReplays(false));
    assert!(!off.game_replays, "the game's folder is turned off");
}
