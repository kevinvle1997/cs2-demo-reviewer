use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use csmango_engine::{DriverError, Reason, SettingsDriver};

const SETTINGS_FILE: &str = "settings.json";
/// The user's word on which flags were right: theirs, like the settings,
/// and kept the same way beside them.
const JUDGMENTS_FILE: &str = "judgments.json";
/// A file is written under its name with this added and renamed over the
/// old one, so that a crash mid-write leaves the old text and never half
/// of the new one.
const BEING_WRITTEN: &str = ".new";

/// The settings file in `data_folder`, which need not exist yet.
pub fn open_settings_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    Box::new(SettingsFile {
        folder: data_folder.to_owned(),
        name: SETTINGS_FILE,
    })
}

/// Where the settings file in `data_folder` is, for a program that reads
/// it itself: the worker, for the thresholds.
pub fn settings_file(data_folder: &Path) -> PathBuf {
    data_folder.join(SETTINGS_FILE)
}

/// The judgments file in `data_folder`, which need not exist yet.
pub fn open_judgments_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    Box::new(SettingsFile {
        folder: data_folder.to_owned(),
        name: JUDGMENTS_FILE,
    })
}

struct SettingsFile {
    folder: PathBuf,
    name: &'static str,
}

impl SettingsDriver for SettingsFile {
    fn read(&self) -> Result<Option<String>, DriverError> {
        match fs::read_to_string(self.folder.join(self.name)) {
            Ok(settings) => Ok(Some(settings)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(&error)),
        }
    }

    fn write(&self, settings: &str) -> Result<(), DriverError> {
        let being_written = self.folder.join(format!("{}{BEING_WRITTEN}", self.name));
        fs::create_dir_all(&self.folder)
            .and_then(|()| fs::write(&being_written, settings))
            .and_then(|()| fs::rename(&being_written, self.folder.join(self.name)))
            .map_err(|error| failed(&error))
    }
}

fn failed(error: &std::io::Error) -> DriverError {
    DriverError {
        reason: Reason::SettingsFailed(error.to_string()),
    }
}
