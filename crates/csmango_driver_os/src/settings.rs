use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use csmango_engine::{BackupDays, BackupPlan, DriverError, Reason, SettingsDriver, backup_plan};

const SETTINGS_FILE: &str = "settings.json";
const JUDGMENTS_FILE: &str = "judgments.json";
/// The judgment changes: the verdicts given since the judgments file was
/// last written whole, one line each, so that a verdict writes one line
/// and not every judgment.
const JUDGMENT_CHANGES_FILE: &str = "judgments.changes.jsonl";
/// The judgments as they were before each was rewritten to name its flag
/// by a tick. Written once and left alone.
const JUDGMENTS_BEFORE_TICKS_FILE: &str = "judgments.before-ticks.json";
const NOTES_FILE: &str = "notes.json";
const HABITS_FILE: &str = "habits.json";
const CLIP_QUEUE_FILE: &str = "clip_queue.json";
/// What the looks for Premier matches have done: which demos were taken.
const PREMIER_FILE: &str = "premier.json";
/// The judgment changes are not copied: a copy of them read with another
/// day's judgments would give verdicts over a file they do not follow, and
/// the store writes them into the judgments file within seconds.
const USER_FILES: [&str; 4] = [SETTINGS_FILE, JUDGMENTS_FILE, NOTES_FILE, HABITS_FILE];
const BACKUPS_FOLDER: &str = "backups";
/// A file is written under its name with this added and renamed over the
/// old one, so that a crash mid-write leaves the old text and never half
/// of the new one.
const BEING_WRITTEN: &str = ".new";
/// What a file that did not read is renamed with, beside where it was. The
/// words that tell the user so name this ending.
const SET_ASIDE: &str = ".damaged";

/// On Windows a virus scanner or the search indexer opens a file moments
/// after it is written, and a file it has open cannot be renamed over. It
/// lets go well inside a second, so a refused rename is tried again for
/// that long.
const RENAME_TRIES: u32 = 10;
const BETWEEN_RENAME_TRIES: Duration = Duration::from_millis(100);

pub fn open_settings_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    open_kept_file(&data_folder.join(SETTINGS_FILE))
}

pub fn settings_file(data_folder: &Path) -> PathBuf {
    data_folder.join(SETTINGS_FILE)
}

pub fn open_judgments_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    open_kept_file(&data_folder.join(JUDGMENTS_FILE))
}

pub fn open_judgment_changes_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    open_kept_file(&data_folder.join(JUDGMENT_CHANGES_FILE))
}

pub fn open_judgments_before_ticks_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    open_kept_file(&data_folder.join(JUDGMENTS_BEFORE_TICKS_FILE))
}

pub fn open_notes_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    open_kept_file(&data_folder.join(NOTES_FILE))
}

pub fn open_clip_queue_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    open_kept_file(&data_folder.join(CLIP_QUEUE_FILE))
}

pub fn open_premier_record_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    open_kept_file(&data_folder.join(PREMIER_FILE))
}

pub fn open_habits_driver(data_folder: &Path) -> Box<dyn SettingsDriver> {
    open_kept_file(&data_folder.join(HABITS_FILE))
}

pub fn open_kept_file(file: &Path) -> Box<dyn SettingsDriver> {
    Box::new(KeptFile {
        file: file.to_owned(),
    })
}

/// Today's backup, and how many days of them are kept.
pub struct BackupAsk<'a> {
    pub today: &'a str,
    pub kept: BackupDays,
    /// Whether a file's text is still what some version wrote.
    pub reads: &'a dyn Fn(&str) -> bool,
}

/// Where the daily copies of the user's files are, for Open backups.
pub fn backups_folder(data_folder: &Path) -> PathBuf {
    data_folder.join(BACKUPS_FOLDER)
}

pub fn back_up_user_data(
    data_folder: &Path,
    ask: &BackupAsk<'_>,
) -> Result<BackupPlan, DriverError> {
    let (today, reads) = (ask.today, ask.reads);
    let backups = data_folder.join(BACKUPS_FOLDER);
    let days = backup_days(&backups).map_err(|error| failed(&error))?;
    let plan = backup_plan(&days, today, ask.kept);
    if let Some(day) = &plan.make {
        let copied = UserFilesCopied {
            data_folder,
            last_copy: days.iter().max().map(|last| backups.join(last)),
            reads,
        };
        copy_user_files(&copied, &backups.join(day)).map_err(|error| failed(&error))?;
    }
    for day in &plan.remove {
        fs::remove_dir_all(backups.join(day)).map_err(|error| failed(&error))?;
    }
    Ok(plan)
}

fn backup_days(backups: &Path) -> io::Result<Vec<String>> {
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

struct UserFilesCopied<'a> {
    data_folder: &'a Path,
    last_copy: Option<PathBuf>,
    reads: &'a dyn Fn(&str) -> bool,
}

impl UserFilesCopied<'_> {
    /// A file that no longer reads is not what the user kept. The copy made
    /// before is carried on in its place, so that a week of copies never
    /// ends up holding only the damage.
    fn source_of(&self, name: &str) -> PathBuf {
        let kept = self.data_folder.join(name);
        let Ok(bytes) = fs::read(&kept) else {
            return kept;
        };
        let reads = std::str::from_utf8(&bytes).is_ok_and(|text| (self.reads)(text));
        match &self.last_copy {
            Some(last_copy) if !reads => last_copy.join(name),
            Some(_) | None => kept,
        }
    }
}

fn copy_user_files(copied: &UserFilesCopied<'_>, to: &Path) -> io::Result<()> {
    let being_written = to.with_extension(BEING_WRITTEN.trim_start_matches('.'));
    if being_written.exists() {
        fs::remove_dir_all(&being_written)?;
    }
    fs::create_dir_all(&being_written)?;
    for name in USER_FILES {
        match fs::copy(copied.source_of(name), being_written.join(name)) {
            Ok(_) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    fs::rename(&being_written, to)
}

struct KeptFile {
    file: PathBuf,
}

impl SettingsDriver for KeptFile {
    fn read(&self) -> Result<Option<String>, DriverError> {
        match fs::read_to_string(&self.file) {
            Ok(settings) => Ok(Some(settings)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(&error)),
        }
    }

    fn write(&self, settings: &str) -> Result<(), DriverError> {
        let folder = self
            .file
            .parent()
            .expect("a kept file is named inside a folder");
        let mut being_written = self.file.clone().into_os_string();
        being_written.push(BEING_WRITTEN);
        let being_written = PathBuf::from(being_written);
        fs::create_dir_all(folder)
            .and_then(|()| write_to_disk(&being_written, settings))
            .and_then(|()| rename_patiently(&being_written, &self.file))
            .map_err(|error| failed(&error))
    }

    /// The text is on the disk before it returns, as a whole write is. A
    /// crash leaves at most its end cut short or filled with zeros.
    fn append(&self, text: &str) -> Result<(), DriverError> {
        let folder = self
            .file
            .parent()
            .expect("a kept file is named inside a folder");
        fs::create_dir_all(folder)
            .and_then(|()| {
                let mut out = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&self.file)?;
                out.write_all(text.as_bytes())?;
                out.sync_data()
            })
            .map_err(|error| failed(&error))
    }

    /// Only the latest file set aside is kept: one before it was set aside
    /// at an earlier start, and the backups hold what it held.
    fn set_aside(&self) -> Result<(), DriverError> {
        let mut aside = self.file.clone().into_os_string();
        aside.push(SET_ASIDE);
        match rename_patiently(&self.file, Path::new(&aside)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(failed(&error)),
        }
    }
}

/// The text is on the disk before the file takes the old one's name. A
/// rename can outlast a power cut that the text itself did not, which
/// leaves an empty file under the right name. The sync goes through the
/// handle that wrote: Windows refuses to flush a file opened only for
/// reading.
fn write_to_disk(file: &Path, text: &str) -> io::Result<()> {
    let mut out = File::create(file)?;
    out.write_all(text.as_bytes())?;
    out.sync_all()
}

fn rename_patiently(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 1;
    loop {
        match fs::rename(from, to) {
            Err(error) if tries < RENAME_TRIES && is_held_for_a_moment(&error) => {
                thread::sleep(BETWEEN_RENAME_TRIES);
                tries += 1;
            }
            renamed => return renamed,
        }
    }
}

fn is_held_for_a_moment(error: &io::Error) -> bool {
    // Windows' sharing violation and lock violation, which have no kind of
    // their own.
    let held_open = matches!(error.raw_os_error(), Some(32 | 33));
    cfg!(windows) && (held_open || error.kind() == ErrorKind::PermissionDenied)
}

fn failed(error: &io::Error) -> DriverError {
    DriverError {
        reason: Reason::SettingsFailed(error.to_string()),
    }
}
