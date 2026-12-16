use std::fs;
use std::path::PathBuf;

use csmango_driver_os::open_settings_driver;
use csmango_engine::{Settings, SteamId, read_settings, save_settings};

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
