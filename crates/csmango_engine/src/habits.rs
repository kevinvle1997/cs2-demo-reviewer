use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use crate::driver::SettingsDriver;
use crate::finding::{Flag, flag_named, is_retired};
use crate::kept::{read_kept, save_kept};
use crate::log::UnixMillis;
use crate::problem::Problem;
use crate::types::Side;

/// Where a focus is about, when it is about one habit at one spot rather
/// than a kind of flag anywhere.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FocusSpot {
    pub map: String,
    pub side: Side,
    /// The map's callout, as the game names it.
    pub place: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusPlan {
    pub habit: String,
    #[serde(default)]
    pub cue: String,
    #[serde(default, deserialize_with = "known_flag")]
    pub flag: Option<Flag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot: Option<FocusSpot>,
}

/// A focus that watched a kind of flag no longer raised watches none.
fn known_flag<'de, D: Deserializer<'de>>(kept: D) -> Result<Option<Flag>, D::Error> {
    let Some(key) = Option::<String>::deserialize(kept)? else {
        return Ok(None);
    };
    if is_retired(&key) {
        return Ok(None);
    }
    flag_named(&key)
        .map(Some)
        .ok_or_else(|| D::Error::custom(format!("a flag this version does not know: {key}")))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    #[serde(flatten)]
    pub plan: FocusPlan,
    pub started: UnixMillis,
    #[serde(default)]
    pub ended: Option<UnixMillis>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Habits {
    #[serde(default)]
    pub focuses: Vec<Focus>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HabitChange {
    Start(FocusPlan),
    End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HabitChangeAt {
    pub change: HabitChange,
    pub at: UnixMillis,
}

impl Habits {
    pub fn current(&self) -> Option<&Focus> {
        self.focuses.last().filter(|focus| focus.ended.is_none())
    }

    pub fn history(&self) -> impl Iterator<Item = &Focus> {
        self.focuses
            .iter()
            .rev()
            .filter(|focus| focus.ended.is_some())
    }

    pub fn change(&mut self, change: HabitChangeAt) {
        let at = change.at;
        if let Some(open) = self
            .focuses
            .last_mut()
            .filter(|focus| focus.ended.is_none())
        {
            open.ended = Some(at);
        }
        match change.change {
            HabitChange::Start(plan) => self.focuses.push(Focus {
                plan,
                started: at,
                ended: None,
            }),
            HabitChange::End => {}
        }
    }
}

pub fn read_habits(
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Habits, Problem> {
    read_kept(driver, diagnostics)
}

pub fn save_habits(
    habits: &Habits,
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    save_kept(habits, driver, diagnostics)
}
