use serde::{Deserialize, Serialize};

use crate::driver::SettingsDriver;
use crate::finding::Flag;
use crate::kept::{read_kept, save_kept};
use crate::log::UnixMillis;
use crate::problem::Problem;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusPlan {
    pub habit: String,
    #[serde(default)]
    pub cue: String,
    #[serde(default)]
    pub flag: Option<Flag>,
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
