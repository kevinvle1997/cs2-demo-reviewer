use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::backup::BackupDays;
use crate::clips::{ClipChange, ClipSettings};
use crate::driver::SettingsDriver;
use crate::faceit::{FaceitChange, FaceitSettings};
use crate::import_skips::{ImportChange, ImportFilter, ImportSkips};
use crate::kept::save_kept;
use crate::look::{FontChoice, Look, LookChange, ThemeChoice};
use crate::pack_level::PackLevel;
use crate::pc_settings::{PcChange, PcSettings};
use crate::premier::{PremierChange, PremierSettings};
use crate::problem::Problem;
use crate::replay_settings::{ReplayChange, ReplaySettings};
use crate::review_settings::{ReviewChange, ReviewSettings};
use crate::rules::RULES;
use crate::steam_account::MeGuess;
use crate::tuning::{Preset, ThresholdOf, Tuning};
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
    pub review: ReviewSettings,
    pub import: ImportSkips,
    pub pc: PcSettings,
    pub replay: ReplaySettings,
    pub backup_days: BackupDays,
    pub pack_level: PackLevel,
    /// Shortcuts the user moved to another key: the shortcut's name in the
    /// app's table of keys, and the key as GPUI spells it.
    pub keys: BTreeMap<String, String>,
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
    /// Whether CsMango finds the user by itself: from the Steam account
    /// signed in on this PC, or the player in every demo.
    FindMe(bool),
    Threshold {
        threshold: ThresholdOf,
        value: f32,
    },
    ResetThresholds,
    RuleOn {
        rule: &'static str,
        on: bool,
    },
    /// Moves every limit to a preset, leaving which rules are on.
    Preset(Preset),
    Review(ReviewChange),
    Clips(ClipChange),
    Watch(WatchChange),
    Theme(ThemeChoice),
    Fonts(FontChoice),
    Look(LookChange),
    Premier(PremierChange),
    /// The FACEIT API key as typed; an empty one forgets the key.
    FaceitKey(String),
    Faceit(FaceitChange),
    Import(ImportChange),
    Pc(PcChange),
    Replay(ReplayChange),
    BackupDays(BackupDays),
    PackLevel(PackLevel),
    /// A shortcut moved to a key, or back to its own with `None`.
    Key {
        shortcut: String,
        keys: Option<String>,
    },
    /// Puts one part back as it was, for an undo.
    Restore(Box<SettingsGroup>),
}

/// One part of the settings, kept whole so an undo can put it back.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsGroup {
    Clips(ClipSettings),
    Thresholds(Tuning),
    Look(Look),
    Watch(WatchSettings),
    Premier(PremierSettings),
    Review(ReviewSettings),
    Faceit(FaceitSettings),
    Import(ImportSkips),
    Pc(PcSettings),
    Replay(ReplaySettings),
}

impl SettingsChange {
    /// Whether the rules' findings change with it.
    pub fn retunes(&self) -> bool {
        match self {
            Self::Threshold { .. }
            | Self::ResetThresholds
            | Self::RuleOn { .. }
            | Self::Preset(_) => true,
            Self::Restore(group) => matches!(**group, SettingsGroup::Thresholds(_)),
            Self::Me(_)
            | Self::MeFound(_)
            | Self::NotMe
            | Self::FindMe(_)
            | Self::Clips(_)
            | Self::Review(_)
            | Self::Watch(_)
            | Self::Theme(_)
            | Self::Fonts(_)
            | Self::Look(_)
            | Self::Premier(_)
            | Self::FaceitKey(_)
            | Self::Faceit(_)
            | Self::Import(_)
            | Self::Pc(_)
            | Self::Replay(_)
            | Self::BackupDays(_)
            | Self::PackLevel(_)
            | Self::Key { .. } => false,
        }
    }
}

impl Settings {
    fn move_key(&mut self, shortcut: String, keys: Option<String>) {
        match keys {
            Some(keys) => self.keys.insert(shortcut, keys),
            None => self.keys.remove(&shortcut),
        };
    }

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
            SettingsChange::FindMe(on) => self.me_guess_off = !on,
            SettingsChange::Threshold { threshold, value } => {
                self.thresholds.set(threshold, value);
            }
            SettingsChange::ResetThresholds => self.thresholds.forget(),
            SettingsChange::RuleOn { rule, on } => self.thresholds.turn(rule, on),
            SettingsChange::Preset(preset) => self.thresholds.apply(preset, RULES),
            SettingsChange::Review(change) => self.review.change(change),
            SettingsChange::Clips(change) => self.clips.change(change),
            SettingsChange::Theme(theme) => self.look.theme = theme,
            SettingsChange::Fonts(fonts) => self.look.fonts = fonts,
            SettingsChange::Look(change) => self.look.change(change),
            SettingsChange::Premier(change) => self.premier.change(change),
            SettingsChange::FaceitKey(typed) => self.faceit.set_key(&typed),
            SettingsChange::Faceit(change) => self.faceit.change(change),
            SettingsChange::Import(change) => self.import.change(change),
            SettingsChange::Pc(change) => self.pc.change(change),
            SettingsChange::Replay(change) => self.replay.change(change),
            SettingsChange::BackupDays(days) => self.backup_days = days,
            SettingsChange::PackLevel(level) => self.pack_level = level,
            SettingsChange::Key { shortcut, keys } => self.move_key(shortcut, keys),
            SettingsChange::Watch(change) => {
                self.watch = watch_changed(std::mem::take(&mut self.watch), change);
            }
            SettingsChange::Restore(group) => self.restore(*group),
        }
    }

    /// The part a change touches, as it is before the change, so that an
    /// undo can put it back. `None` for what is typed or dragged, which the
    /// box or the slider itself takes back, and for who the player is.
    pub fn group_touched_by(&self, change: &SettingsChange) -> Option<SettingsGroup> {
        match change {
            SettingsChange::Clips(ClipChange::Length(..))
            | SettingsChange::Threshold { .. }
            | SettingsChange::FaceitKey(_)
            | SettingsChange::Me(_)
            | SettingsChange::MeFound(_)
            | SettingsChange::NotMe
            | SettingsChange::FindMe(_)
            | SettingsChange::BackupDays(_)
            | SettingsChange::PackLevel(_)
            | SettingsChange::Key { .. }
            | SettingsChange::Restore(_) => None,
            SettingsChange::Clips(_) => Some(SettingsGroup::Clips(self.clips.clone())),
            SettingsChange::ResetThresholds
            | SettingsChange::RuleOn { .. }
            | SettingsChange::Preset(_) => Some(SettingsGroup::Thresholds(self.thresholds.clone())),
            SettingsChange::Review(_) => Some(SettingsGroup::Review(self.review.clone())),
            SettingsChange::Faceit(_) => Some(SettingsGroup::Faceit(self.faceit.clone())),
            SettingsChange::Import(_) => Some(SettingsGroup::Import(self.import)),
            SettingsChange::Pc(_) => Some(SettingsGroup::Pc(self.pc)),
            SettingsChange::Replay(_) => Some(SettingsGroup::Replay(self.replay)),
            SettingsChange::Theme(_) | SettingsChange::Fonts(_) | SettingsChange::Look(_) => {
                Some(SettingsGroup::Look(self.look))
            }
            SettingsChange::Watch(_) => Some(SettingsGroup::Watch(self.watch.clone())),
            SettingsChange::Premier(change) => {
                (!change.is_typed()).then(|| SettingsGroup::Premier(self.premier.clone()))
            }
        }
    }

    fn restore(&mut self, group: SettingsGroup) {
        match group {
            SettingsGroup::Clips(clips) => self.clips = clips.within_bounds(),
            SettingsGroup::Thresholds(thresholds) => self.thresholds = thresholds,
            SettingsGroup::Look(look) => self.look = look,
            SettingsGroup::Watch(watch) => self.watch = watch,
            SettingsGroup::Premier(premier) => self.premier = premier,
            SettingsGroup::Review(review) => self.review = review,
            SettingsGroup::Faceit(faceit) => self.faceit = faceit,
            SettingsGroup::Import(import) => self.import = import,
            SettingsGroup::Pc(pc) => self.pc = pc,
            SettingsGroup::Replay(replay) => self.replay = replay,
        }
    }

    /// What an import skips, as the user asked.
    pub fn import_filter(&self) -> ImportFilter {
        self.import.filter(self.my_steam_id)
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
