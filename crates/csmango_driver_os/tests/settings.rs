use std::fs;
use std::path::PathBuf;

use csmango_driver_os::{BackupAsk, back_up_user_data, open_notes_driver, open_settings_driver};
use csmango_engine::{
    BackupDays, MatchId, Moment, NoteChange, Notes, Problem, Settings, SteamId, Tick, UserFile,
    change_kept, is_kept_text, read_kept, read_settings, save_kept,
};

#[test]
fn settings_are_none_before_they_are_kept_and_read_back_once_they_are() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("settings_kept");
    let _ = fs::remove_dir_all(&folder);
    let driver = open_settings_driver(&folder);
    assert_eq!(
        read_settings(driver.as_ref()),
        Ok(Settings::default()),
        "a first run has the settings of a first run"
    );
    let mine = Settings {
        my_steam_id: Some(SteamId(76_561_198_000_000_001)),
        ..Settings::default()
    };
    assert_eq!(
        save_kept(&mine, driver.as_ref()),
        Ok(()),
        "the data folder is made for the first setting kept"
    );
    assert_eq!(
        read_settings(driver.as_ref()),
        Ok(mine),
        "what was kept is read back"
    );
}

fn settings_of(player: u64) -> Settings {
    Settings {
        my_steam_id: Some(SteamId(player)),
        ..Settings::default()
    }
}

#[test]
fn settings_kept_again_take_the_place_of_the_last() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("settings_kept_twice");
    let _ = fs::remove_dir_all(&folder);
    let driver = open_settings_driver(&folder);
    for player in [1, 2] {
        assert_eq!(
            save_kept(&settings_of(player), driver.as_ref()),
            Ok(()),
            "save {player} goes through, over the file of the save before"
        );
    }
    assert_eq!(read_settings(driver.as_ref()), Ok(settings_of(2)));
    assert!(
        !folder.join("settings.json.new").exists(),
        "nothing is left beside the file once it is in place"
    );
}

#[cfg(windows)]
#[test]
fn a_save_while_another_program_holds_the_file_leaves_it_whole() {
    // Named here and not at the top: off Windows this test is not built.
    use std::os::windows::fs::OpenOptionsExt as _;

    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("settings_held");
    let _ = fs::remove_dir_all(&folder);
    let driver = open_settings_driver(&folder);
    save_kept(&settings_of(1), driver.as_ref()).expect("kept");
    // Shared with no one, as a scanner or a backup program opens a file.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(folder.join("settings.json"))
        .expect("the kept file opens");
    let saved = save_kept(&settings_of(2), driver.as_ref());
    drop(held);
    let kept = if saved.is_ok() { 2 } else { 1 };
    assert_eq!(
        read_settings(driver.as_ref()),
        Ok(settings_of(kept)),
        "a save that was refused left the old settings, and one that went through the new"
    );
    assert_eq!(
        save_kept(&settings_of(3), driver.as_ref()),
        Ok(()),
        "once the file is let go a save goes through"
    );
    assert_eq!(read_settings(driver.as_ref()), Ok(settings_of(3)));
}

#[test]
fn the_user_files_are_copied_once_a_day_and_a_week_of_copies_is_kept() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("user_backups");
    let _ = fs::remove_dir_all(&folder);
    let mut notes = Notes::default();
    notes.change(NoteChange::Mark(Moment {
        match_id: MatchId([1; 32]),
        round: 3,
        tick: Tick(4000),
        note: "too wide".to_owned(),
    }));
    save_kept(&notes, open_notes_driver(&folder).as_ref()).expect("kept");
    for day in 1..=8 {
        let today = format!("2026-12-{day:02}");
        let plan = back_up_user_data(&folder, &week(&today)).expect("backed up");
        assert_eq!(plan.make, Some(today.clone()));
        let again = back_up_user_data(&folder, &week(&today)).expect("backed up");
        assert_eq!(again.make, None, "one copy a day");
    }
    let mut days: Vec<String> = fs::read_dir(folder.join("backups"))
        .expect("the backups folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    days.sort();
    assert_eq!(days.len(), 7);
    assert_eq!(days.first().map(String::as_str), Some("2026-12-02"));
    let copied = fs::read_to_string(folder.join("backups/2026-12-08/notes.json"));
    assert!(copied.expect("the notes were copied").contains("too wide"));
    assert!(
        !folder.join("backups/2026-12-08/habits.json").exists(),
        "a file never written is not copied"
    );
}

#[test]
fn a_file_that_no_longer_reads_is_not_copied_over_the_last_copy_that_did() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("user_backups_damaged");
    let _ = fs::remove_dir_all(&folder);
    let mine = Settings {
        my_steam_id: Some(SteamId(76_561_198_000_000_001)),
        ..Settings::default()
    };
    save_kept(&mine, open_settings_driver(&folder).as_ref()).expect("kept");
    back_up_user_data(&folder, &week("2026-12-01")).expect("backed up");
    let kept = fs::read_to_string(folder.join("settings.json")).expect("the settings read");
    fs::write(folder.join("settings.json"), [0_u8; 64]).expect("a crash left zeros");
    for day in ["2026-12-02", "2026-12-03"] {
        back_up_user_data(&folder, &week(day)).expect("backed up");
        assert_eq!(
            fs::read_to_string(folder.join("backups").join(day).join("settings.json")).ok(),
            Some(kept.clone()),
            "the copy of {day} holds the settings as they last read"
        );
    }
}

#[test]
fn a_notes_file_that_does_not_read_is_set_aside_whole_and_the_new_note_is_kept() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("notes_set_aside");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("the folder is made");
    let notes = folder.join("notes.json");
    fs::write(&notes, "[[[").expect("the damaged notes are written");
    let driver = open_notes_driver(&folder);
    let note = NoteChange::Mark(Moment {
        match_id: MatchId([1; 32]),
        round: 1,
        tick: Tick(64),
        note: "qa note one".to_owned(),
    });
    let changed = change_kept(driver.as_ref(), |kept: &mut Notes| kept.change(note))
        .expect("a damaged file does not stop the change");
    assert_eq!(
        changed.set_aside,
        Some(Problem::UserFileSetAside {
            file: UserFile::Notes
        }),
        "the user is told the file was set aside"
    );
    assert_eq!(
        fs::read_to_string(folder.join("notes.json.damaged"))
            .ok()
            .as_deref(),
        Some("[[["),
        "what the damaged file held is kept beside, as it was"
    );
    let read = read_kept::<Notes>(driver.as_ref()).expect("the new file reads");
    assert_eq!(read, changed.value, "the note typed is kept");
}

fn week(today: &str) -> BackupAsk<'_> {
    BackupAsk {
        today,
        kept: BackupDays::Seven,
        reads: &is_kept_text,
    }
}
