use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use csmango_engine::{DriverError, FileSeen, FolderDriver, Reason};

use crate::recorder::found_game;

/// `cs2.exe` is in `game\bin\win64`, and the game downloads matches into
/// `game\csgo\replays`, going by how CS2 lays out its install.
const REPLAYS_FROM_GAME: &str = "csgo/replays";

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
