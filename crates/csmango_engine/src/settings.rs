use serde::{Deserialize, Serialize};

use crate::clips::ClipSettings;
use crate::driver::{SettingsDriver, problem_from};
use crate::problem::Problem;
use crate::tuning::Tuning;
use crate::types::SteamId;
use crate::watch::WatchSettings;

/// What the user has told the app about themselves. Kept as one small
/// file in the data folder, outside the library and its index.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Whose flags the review queue opens on.
    #[serde(default)]
    pub my_steam_id: Option<SteamId>,
    /// How clips are cut and recorded.
    #[serde(default)]
    pub clips: ClipSettings,
    /// The thresholds the user moved away from their defaults.
    #[serde(default)]
    pub thresholds: Tuning,
    /// The folders new demos are picked up from.
    #[serde(default)]
    pub watch: WatchSettings,
}

/// The settings as kept. A file that was never written, or that this
/// version cannot read, gives the settings of a first run.
pub fn read_settings(
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Settings, Problem> {
    let kept = driver
        .read()
        .map_err(|error| problem_from(error, diagnostics))?;
    Ok(kept.as_deref().map(settings_from_json).unwrap_or_default())
}

/// Settings as kept in a file, for a program that reads the file itself.
/// Text this version cannot read gives the settings of a first run.
pub fn settings_from_json(json: &str) -> Settings {
    serde_json::from_str(json).unwrap_or_default()
}

pub fn save_settings(
    settings: &Settings,
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    let json = serde_json::to_string_pretty(settings).expect("settings hold only numbers and text");
    driver
        .write(&json)
        .map_err(|error| problem_from(error, diagnostics))
}
