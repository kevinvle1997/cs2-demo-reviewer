use serde::{Deserialize, Serialize};

use crate::clips::ClipSettings;
use crate::driver::{SettingsDriver, problem_from};
use crate::problem::Problem;
use crate::tuning::Tuning;
use crate::types::SteamId;
use crate::watch::WatchSettings;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub my_steam_id: Option<SteamId>,
    #[serde(default)]
    pub me_found: Option<MeFound>,
    #[serde(default)]
    pub me_name: Option<String>,
    #[serde(default)]
    pub me_guess_off: bool,
    #[serde(default)]
    pub clips: ClipSettings,
    #[serde(default)]
    pub thresholds: Tuning,
    #[serde(default)]
    pub watch: WatchSettings,
}

pub fn read_settings(
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Settings, Problem> {
    let kept = driver
        .read()
        .map_err(|error| problem_from(error, diagnostics))?;
    Ok(kept.as_deref().map(settings_from_json).unwrap_or_default())
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeFound {
    SteamSignIn,
    InEveryMatch,
}
