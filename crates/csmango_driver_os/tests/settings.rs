use std::fs;
use std::path::PathBuf;

use csmango_driver_os::{back_up_user_data, open_notes_driver, open_settings_driver};
use csmango_engine::{
    MatchId, Moment, NoteChange, Notes, Settings, SteamId, Tick, read_settings, save_notes,
    save_settings,
};

#[test]
fn settings_are_none_before_they_are_kept_and_read_back_once_they_are() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("settings_kept");
    let _ = fs::remove_dir_all(&folder);
    let driver = open_settings_driver(&folder);
    assert_eq!(
        read_settings(driver.as_ref(), &mut Vec::new()),
        Ok(Settings::default()),
        "a first run has the settings of a first run"
    );
    let mine = Settings {
        my_steam_id: Some(SteamId(76_561_198_000_000_001)),
        ..Settings::default()
    };
    assert_eq!(
        save_settings(&mine, driver.as_ref(), &mut Vec::new()),
        Ok(()),
        "the data folder is made for the first setting kept"
    );
    assert_eq!(
        read_settings(driver.as_ref(), &mut Vec::new()),
        Ok(mine),
        "what was kept is read back"
    );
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
    save_notes(&notes, open_notes_driver(&folder).as_ref(), &mut Vec::new()).expect("kept");
    for day in 1..=8 {
        let today = format!("2026-12-{day:02}");
        let plan = back_up_user_data(&folder, &today).expect("backed up");
        assert_eq!(plan.make, Some(today.clone()));
        let again = back_up_user_data(&folder, &today).expect("backed up");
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
