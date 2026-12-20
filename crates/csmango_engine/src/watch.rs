//! Watched folders: CS2's replays folder and any folder the user adds. A
//! demo that appears in one is queued as if it had been dropped, once it
//! has stopped growing, and never twice.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The names a demo file can have, as CS2 writes it or as it is sent
/// packed. Anything else in a watched folder is passed over.
const DEMO_ENDINGS: &[&str] = &[".dem", ".dem.zst", ".dem.gz", ".dem.bz2"];

/// One file in a watched folder, as the system lists it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileSeen {
    pub path: PathBuf,
    pub size: u64,
    /// When the file last changed, in milliseconds since 1970.
    pub changed_ms: u64,
}

/// Which folders are watched.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchSettings {
    /// CS2's own replays folder, where the game keeps matches it downloads.
    pub game_replays: bool,
    /// Folders the user added.
    pub folders: Vec<PathBuf>,
}

impl Default for WatchSettings {
    fn default() -> Self {
        Self {
            game_replays: true,
            folders: Vec::new(),
        }
    }
}

pub fn is_demo_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let name = name.to_lowercase();
    DEMO_ENDINGS.iter().any(|ending| name.ends_with(ending))
}

/// Every folder to look in: the game's replays folder when it is watched
/// and found, then the user's own, each once.
pub fn watched_folders(settings: &WatchSettings, game_replays: Option<PathBuf>) -> Vec<PathBuf> {
    let game = game_replays.filter(|_| settings.game_replays);
    let mut folders: Vec<PathBuf> = game.into_iter().collect();
    for folder in &settings.folders {
        if !folders.contains(folder) {
            folders.push(folder.clone());
        }
    }
    folders
}

/// The demos to queue now. A file is taken once it is listed the same in
/// two looks in a row, so a demo still being written is left for later,
/// and once taken it is never taken again, even after its match is
/// removed from the library. A file that changes after it was taken is a
/// new file.
pub fn files_to_take(now: &[FileSeen], before: &[FileSeen], taken: &[FileSeen]) -> Vec<FileSeen> {
    now.iter()
        .filter(|file| is_demo_name(&file.path))
        .filter(|file| before.contains(file))
        .filter(|file| !taken.contains(file))
        .cloned()
        .collect()
}

/// The user changes which folders are watched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchChange {
    GameReplays(bool),
    Add(PathBuf),
    Remove(PathBuf),
}

/// The watched folders after a change. A folder added twice is kept once.
pub fn watch_changed(settings: WatchSettings, change: WatchChange) -> WatchSettings {
    let mut settings = settings;
    match change {
        WatchChange::GameReplays(on) => settings.game_replays = on,
        WatchChange::Add(folder) => {
            if !settings.folders.contains(&folder) {
                settings.folders.push(folder);
            }
        }
        WatchChange::Remove(folder) => settings.folders.retain(|kept| *kept != folder),
    }
    settings
}
