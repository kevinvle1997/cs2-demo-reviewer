use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use csmango_engine::{BackupPlan, DriverError, Reason, SettingsDriver, backup_plan};

const SETTINGS_FILE: &str = "settings.json";
/// The user's word on which flags were right: theirs, like the settings,
/// and kept the same way beside them.
const JUDGMENTS_FILE: &str = "judgments.json";
/// Bookmarks and notes, kept the same way.
const NOTES_FILE: &str = "notes.json";
/// The focus habit and the ones before it, kept the same way.
const HABITS_FILE: &str = "habits.json";
/// The matches whose clips wait to be recorded. Not backed up: it is
/// worked out again from what is imported next.
const CLIP_QUEUE_FILE: &str = "clip_queue.json";
/// Every file the user writes to, which the daily backup copies.
const USER_FILES: [&str; 4] = [SETTINGS_FILE, JUDGMENTS_FILE, NOTES_FILE, HABITS_FILE];
const BACKUPS_FOLDER: &str = "backups";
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

/// The notes file in `data_folder`, which need not exist yet.
pub fn open_notes_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    Box::new(SettingsFile {
        folder: data_folder.to_owned(),
        name: NOTES_FILE,
    })
}

/// The clip queue in `data_folder`, which need not exist yet.
pub fn open_clip_queue_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    Box::new(SettingsFile {
        folder: data_folder.to_owned(),
        name: CLIP_QUEUE_FILE,
    })
}

/// The habits file in `data_folder`, which need not exist yet.
pub fn open_habits_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    Box::new(SettingsFile {
        folder: data_folder.to_owned(),
        name: HABITS_FILE,
    })
}

/// Copies the user's files into `backups/<today>/` once a day and removes
/// the copies of days past the last few. Returns what it did. The copy
/// is made in a folder of another name and renamed when whole, so a
/// crash never leaves half a day's copy under the day's name.
pub fn back_up_user_data(data_folder: &Path, today: &str) -> Result<BackupPlan, DriverError> {
    let backups = data_folder.join(BACKUPS_FOLDER);
    let plan = backup_plan(
        &backup_days(&backups).map_err(|error| failed(&error))?,
        today,
    );
    if let Some(day) = &plan.make {
        copy_user_files(data_folder, &backups.join(day)).map_err(|error| failed(&error))?;
    }
    for day in &plan.remove {
        fs::remove_dir_all(backups.join(day)).map_err(|error| failed(&error))?;
    }
    Ok(plan)
}

/// The days that have a whole copy.
fn backup_days(backups: &Path) -> std::io::Result<Vec<String>> {
    let entries = match fs::read_dir(backups) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut days = Vec::new();
    for entry in entries {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if !name.ends_with(BEING_WRITTEN) {
            days.push(name);
        }
    }
    Ok(days)
}

fn copy_user_files(data_folder: &Path, to: &Path) -> std::io::Result<()> {
    let being_written = to.with_extension(BEING_WRITTEN.trim_start_matches('.'));
    if being_written.exists() {
        fs::remove_dir_all(&being_written)?;
    }
    fs::create_dir_all(&being_written)?;
    for name in USER_FILES {
        match fs::copy(data_folder.join(name), being_written.join(name)) {
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    fs::rename(&being_written, to)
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
