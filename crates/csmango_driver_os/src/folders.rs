use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use csmango_engine::{DriverError, FileSeen, FolderDriver, Reason};

use crate::recorder::found_game;

/// `cs2.exe` is in `game\bin\win64`, and the game downloads matches into
/// `game\csgo\replays`, going by how CS2 lays out its install.
const REPLAYS_FROM_GAME: &str = "csgo/replays";
/// Added to a file's name while it is written, so that a demo half
/// downloaded never has a demo's name.
const BEING_WRITTEN: &str = ".part";
const RENAME_TRIES: u32 = 10;
const BETWEEN_RENAME_TRIES: Duration = Duration::from_millis(100);

/// `game` is the folder of `cs2.exe` or the program itself, when the user
/// named it in Settings; otherwise CS2 is looked for through Steam.
pub fn open_folder_driver(game: Option<PathBuf>) -> Box<dyn FolderDriver> {
    Box::new(SystemFolders { game })
}

struct SystemFolders {
    game: Option<PathBuf>,
}

impl FolderDriver for SystemFolders {
    /// The files in the folder and in its subfolders one level down, as a
    /// user who sorts demos into a folder per event or week keeps them. A
    /// link is followed to what it names.
    fn files_in(&self, folder: &Path) -> Result<Vec<FileSeen>, DriverError> {
        let entries = listed(folder).map_err(|error| DriverError {
            reason: Reason::LibraryReadFailed(format!("listing {}: {error}", folder.display())),
        })?;
        let mut files = Vec::new();
        for entry in entries {
            match entry {
                Entry::File(file) => files.push(file),
                // A subfolder that cannot be listed leaves the rest watched.
                Entry::Folder(sub) => files.extend(files_of(listed(&sub).unwrap_or_default())),
            }
        }
        Ok(files)
    }

    fn game_replays(&self) -> Option<PathBuf> {
        if !cfg!(windows) {
            return None;
        }
        let game = self.game.clone().or_else(found_game)?;
        let win64 = if game.is_dir() {
            game
        } else {
            game.parent()?.to_owned()
        };
        let replays = win64.parent()?.parent()?.join(REPLAYS_FROM_GAME);
        replays.is_dir().then_some(replays)
    }

    fn put_file(&self, file: &Path, contents: &[u8]) -> Result<(), DriverError> {
        let mut being_written = file.as_os_str().to_owned();
        being_written.push(BEING_WRITTEN);
        let being_written = PathBuf::from(being_written);
        let folder = file.parent().unwrap_or(Path::new("."));
        let written = fs::create_dir_all(folder)
            .and_then(|()| fs::write(&being_written, contents))
            .and_then(|()| renamed(&being_written, file));
        written.map_err(|error| {
            let _ = fs::remove_file(&being_written);
            not_written(file, &error)
        })
    }

    fn remove_file(&self, file: &Path) -> Result<(), DriverError> {
        let removed = fs::remove_file(file);
        let gone_already = removed
            .as_ref()
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        if gone_already {
            return Ok(());
        }
        removed.map_err(|error| not_written(file, &error))
    }
}

/// On Windows a virus scanner opens a new file moments after it is
/// written, and a file it has open cannot be renamed. It lets go well
/// inside a second.
fn renamed(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 1..RENAME_TRIES {
        let renamed = fs::rename(from, to);
        let held = renamed
            .as_ref()
            .is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied);
        if !held {
            return renamed;
        }
        thread::sleep(BETWEEN_RENAME_TRIES);
    }
    fs::rename(from, to)
}

fn not_written(file: &Path, error: &io::Error) -> DriverError {
    DriverError {
        reason: Reason::LibraryWriteFailed(format!("writing {}: {error}", file.display())),
    }
}

/// Where the browser saves what the user downloads, as the system names it.
pub fn downloads_folder() -> Option<PathBuf> {
    dirs::download_dir()
}

enum Entry {
    File(FileSeen),
    Folder(PathBuf),
}

fn files_of(entries: Vec<Entry>) -> impl Iterator<Item = FileSeen> {
    entries.into_iter().filter_map(|entry| match entry {
        Entry::File(file) => Some(file),
        Entry::Folder(_) => None,
    })
}

fn listed(folder: &Path) -> io::Result<Vec<Entry>> {
    let entries = fs::read_dir(folder)?;
    let seen: io::Result<Vec<Option<Entry>>> = entries.map(|entry| seen(&entry?)).collect();
    Ok(seen?.into_iter().flatten().collect())
}

fn seen(entry: &fs::DirEntry) -> io::Result<Option<Entry>> {
    // `fs::metadata` follows a link, where the entry's own does not. A link
    // that names nothing is passed over.
    let Ok(facts) = fs::metadata(entry.path()) else {
        return Ok(None);
    };
    if facts.is_dir() {
        return Ok(Some(Entry::Folder(entry.path())));
    }
    if !facts.is_file() {
        return Ok(None);
    }
    // A file dated before 1970 counts as changed then.
    let changed = facts
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    Ok(Some(Entry::File(FileSeen {
        path: entry.path(),
        size: facts.len(),
        changed_ms: u64::try_from(changed.as_millis()).unwrap_or(u64::MAX),
    })))
}
