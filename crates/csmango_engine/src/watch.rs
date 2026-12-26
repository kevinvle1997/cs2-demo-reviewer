use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The names a demo file can have, as CS2 writes it or as it is sent
/// packed. Anything else in a watched folder is passed over.
const DEMO_ENDINGS: &[&str] = &[".dem", ".dem.zst", ".dem.gz", ".dem.bz2"];

/// Archives a demo is often sent in. They are not opened: the user is told
/// they are there, so a demo in one is not thought lost.
const ARCHIVE_ENDINGS: &[&str] = &[".zip", ".rar", ".7z"];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileSeen {
    pub path: PathBuf,
    pub size: u64,
    /// When the file last changed, in milliseconds since 1970.
    pub changed_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchSettings {
    pub game_replays: bool,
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
    ends_in(path, DEMO_ENDINGS)
}

pub fn is_archive_name(path: &Path) -> bool {
    ends_in(path, ARCHIVE_ENDINGS)
}

fn ends_in(path: &Path, endings: &[&str]) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let name = name.to_lowercase();
    endings.iter().any(|ending| name.ends_with(ending))
}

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

pub fn files_to_take(now: &[FileSeen], before: &[FileSeen], taken: &[FileSeen]) -> Vec<FileSeen> {
    now.iter()
        .filter(|file| is_demo_name(&file.path))
        .filter(|file| before.contains(file))
        .filter(|file| !taken.contains(file))
        .cloned()
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchChange {
    GameReplays(bool),
    Add(PathBuf),
    Remove(PathBuf),
}

pub fn watch_changed(mut settings: WatchSettings, change: WatchChange) -> WatchSettings {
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
