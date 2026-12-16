use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use csmango_engine::{DriverError, Reason, SettingsDriver};

const SETTINGS_FILE: &str = "settings.json";
/// Written beside the settings file and renamed over it, so that a crash
/// mid-write leaves the old settings and never half of the new ones.
const SETTINGS_BEING_WRITTEN: &str = "settings.json.new";

/// The settings file in `data_folder`, which need not exist yet.
pub fn open_settings_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    Box::new(SettingsFile {
        folder: data_folder.to_owned(),
    })
}

struct SettingsFile {
    folder: PathBuf,
}

impl SettingsDriver for SettingsFile {
    fn read(&self) -> Result<Option<String>, DriverError> {
        match fs::read_to_string(self.folder.join(SETTINGS_FILE)) {
            Ok(settings) => Ok(Some(settings)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(&error)),
        }
    }

    fn write(&self, settings: &str) -> Result<(), DriverError> {
        let being_written = self.folder.join(SETTINGS_BEING_WRITTEN);
        fs::create_dir_all(&self.folder)
            .and_then(|()| fs::write(&being_written, settings))
            .and_then(|()| fs::rename(&being_written, self.folder.join(SETTINGS_FILE)))
            .map_err(|error| failed(&error))
    }
}

fn failed(error: &std::io::Error) -> DriverError {
    DriverError {
        reason: Reason::SettingsFailed(error.to_string()),
    }
}
