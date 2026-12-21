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
    /// Set when the app worked out who the user is by itself, so it can
    /// say how and let the user say it is wrong. `None` once they chose.
    #[serde(default)]
    pub me_found: Option<MeFound>,
    /// The name Steam gave for the account found, if that is how.
    #[serde(default)]
    pub me_name: Option<String>,
    /// The user said the app's guess was wrong: it guesses no more.
    #[serde(default)]
    pub me_guess_off: bool,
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

/// How the app came to know who the user is, when it worked it out itself.
/// The user is told, and can say it is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeFound {
    /// The account that last signed in to Steam on this PC.
    SteamSignIn,
    /// The one player in every match of the library.
    InEveryMatch,
}
