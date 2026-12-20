//! Watched folders: what files a folder holds, and where CS2 keeps the
//! matches it downloads.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use csmango_engine::{DriverError, FileSeen, FolderDriver, Reason};

use crate::recorder::found_game;

/// `cs2.exe` is in `game\bin\win64`, and the game downloads matches into
/// `game\csgo\replays`. Assumed from how CS2 lays out its install;
/// docs/slices/slice-5.md says so.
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
        let entries = fs::read_dir(folder).map_err(|error| DriverError {
            reason: Reason::LibraryReadFailed(format!("listing {}: {error}", folder.display())),
        })?;
        Ok(entries.filter_map(Result::ok).filter_map(seen).collect())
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
        // The folder is made by the game on its first download.
        replays.is_dir().then_some(replays)
    }
}

/// A file as the folder lists it. Folders, and files whose facts the
/// system will not give, are left out.
fn seen(entry: fs::DirEntry) -> Option<FileSeen> {
    let facts = entry.metadata().ok()?;
    if !facts.is_file() {
        return None;
    }
    let changed = facts.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(FileSeen {
        path: entry.path(),
        size: facts.len(),
        changed_ms: u64::try_from(changed.as_millis()).unwrap_or(u64::MAX),
    })
}
