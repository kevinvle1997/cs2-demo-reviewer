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
    fn files_in(&self, folder: &Path) -> Result<Vec<FileSeen>, DriverError> {
        let listed: io::Result<Vec<Option<FileSeen>>> =
            fs::read_dir(folder).and_then(|entries| entries.map(|entry| seen(&entry?)).collect());
        let listed = listed.map_err(|error| DriverError {
            reason: Reason::LibraryReadFailed(format!("listing {}: {error}", folder.display())),
        })?;
        Ok(listed.into_iter().flatten().collect())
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

fn seen(entry: &fs::DirEntry) -> io::Result<Option<FileSeen>> {
    let facts = entry.metadata()?;
    if !facts.is_file() {
        return Ok(None);
    }
    // A file dated before 1970 counts as changed then.
    let changed = facts
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    Ok(Some(FileSeen {
        path: entry.path(),
        size: facts.len(),
        changed_ms: u64::try_from(changed.as_millis()).unwrap_or(u64::MAX),
    }))
}
