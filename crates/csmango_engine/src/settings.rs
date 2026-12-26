use serde::{Deserialize, Serialize};

use crate::clips::{ClipLength, ClipSettings, ClipSwitch};
use crate::driver::SettingsDriver;
use crate::faceit::FaceitSettings;
use crate::kept::save_kept;
use crate::look::{FontChoice, Look, ThemeChoice};
use crate::premier::{PremierChange, PremierSettings};
use crate::problem::Problem;
use crate::steam_account::MeGuess;
use crate::tuning::{ThresholdOf, Tuning};
use crate::types::SteamId;
use crate::watch::{WatchChange, WatchSettings, watch_changed};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub my_steam_id: Option<SteamId>,
    pub me_found: Option<MeFound>,
    pub me_name: Option<String>,
    pub me_guess_off: bool,
    pub clips: ClipSettings,
    pub thresholds: Tuning,
    pub watch: WatchSettings,
    pub look: Look,
    pub premier: PremierSettings,
    pub faceit: FaceitSettings,
}

/// Settings that do not read are an error, never the defaults: the next
/// change would save the defaults over the user's Steam ID, thresholds and
/// watched folders.
pub fn settings_from_json(json: &str) -> Result<Settings, Problem> {
    let settings: Settings = serde_json::from_str(json).map_err(|_| Problem::SettingsNotRead)?;
    Ok(Settings {
        clips: settings.clips.within_bounds(),
        ..settings
    })
}

/// Settings that do not read are not set aside, as the user's other files
/// are: one value a newer build wrote would cost the Steam ID, every limit
/// and every watched folder.
pub fn read_settings(file: &dyn SettingsDriver) -> Result<Settings, Problem> {
    let text = file.read().map_err(|_| Problem::SettingsNotRead)?;
    text.as_deref()
        .map_or_else(|| Ok(Settings::default()), settings_from_json)
}

pub fn change_settings(
    file: &dyn SettingsDriver,
    change: SettingsChange,
) -> Result<Settings, Problem> {
    let mut settings = read_settings(file)?;
    settings.change(change);
    save_kept(&settings, file)?;
    Ok(settings)
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsChange {
    Me(Option<SteamId>),
    MeFound(MeGuess),
    NotMe,
    Threshold {
        threshold: ThresholdOf,
        value: f32,
    },
    ResetThresholds,
    Clips(ClipSwitch, bool),
    /// A clip length in milliseconds; more than can be set is cut to the most.
    ClipLength(ClipLength, u32),
    Watch(WatchChange),
    Theme(ThemeChoice),
    Fonts(FontChoice),
    Premier(PremierChange),
    /// The FACEIT API key as typed; an empty one forgets the key.
    FaceitKey(String),
}

impl SettingsChange {
    /// Whether the rules' findings change with it.
    pub fn retunes(&self) -> bool {
        match self {
            Self::Threshold { .. } | Self::ResetThresholds => true,
            Self::Me(_)
            | Self::MeFound(_)
            | Self::NotMe
            | Self::Clips(..)
            | Self::ClipLength(..)
            | Self::Watch(_)
            | Self::Theme(_)
            | Self::Fonts(_)
            | Self::Premier(_)
            | Self::FaceitKey(_) => false,
        }
    }
}

impl Settings {
    pub fn change(&mut self, change: SettingsChange) {
        match change {
            SettingsChange::Me(me) => {
                self.forget_me();
                self.my_steam_id = me;
            }
            SettingsChange::MeFound(guess) => {
                self.my_steam_id = Some(guess.steam_id);
                self.me_found = Some(guess.found);
                self.me_name = guess.name;
            }
            SettingsChange::NotMe => {
                self.forget_me();
                self.me_guess_off = true;
            }
            SettingsChange::Threshold { threshold, value } => {
                self.thresholds.set(threshold, value);
            }
            SettingsChange::ResetThresholds => self.thresholds.forget(),
            SettingsChange::Clips(switch, on) => self.clips.switch(switch, on),
            SettingsChange::ClipLength(length, millis) => self.clips.set_length(length, millis),
            SettingsChange::Theme(theme) => self.look.theme = theme,
            SettingsChange::Fonts(fonts) => self.look.fonts = fonts,
            SettingsChange::Premier(change) => self.premier.change(change),
            SettingsChange::FaceitKey(typed) => self.faceit.set_key(&typed),
            SettingsChange::Watch(change) => {
                self.watch = watch_changed(std::mem::take(&mut self.watch), change);
            }
        }
    }

    fn forget_me(&mut self) {
        self.my_steam_id = None;
        self.me_found = None;
        self.me_name = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeFound {
    SteamSignIn,
    InEveryMatch,
}
