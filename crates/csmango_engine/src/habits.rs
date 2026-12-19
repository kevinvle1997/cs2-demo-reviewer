//! Habits: one thing at a time the user is working on, the cue that
//! reminds them of it, and the focuses they had before (HB1). They are
//! the user's own, kept like notes and never rebuilt.

use serde::{Deserialize, Serialize};

use crate::driver::SettingsDriver;
use crate::finding::Flag;
use crate::kept::{read_kept, save_kept};
use crate::log::UnixMillis;
use crate::problem::Problem;

/// What the user means to work on, in their own words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusPlan {
    /// The habit, such as "stop before I shoot".
    pub habit: String,
    /// What reminds them, such as "when I hear footsteps".
    #[serde(default)]
    pub cue: String,
    /// The flag that shows the habit slipping, if one does: its flags
    /// are counted beside the focus.
    #[serde(default)]
    pub flag: Option<Flag>,
}

/// One focus, the current one or one from before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    #[serde(flatten)]
    pub plan: FocusPlan,
    pub started: UnixMillis,
    /// Unset while it is the current focus.
    #[serde(default)]
    pub ended: Option<UnixMillis>,
}

/// Every focus the user has had, the oldest first. At most the last one
/// is open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Habits {
    #[serde(default)]
    pub focuses: Vec<Focus>,
}

/// A change the user made to their focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HabitChange {
    /// Ends the current focus, if any, and starts this one.
    Start(FocusPlan),
    /// Ends the current focus and starts none.
    End,
}

/// A change with the moment it was made, which the shell reads from the
/// clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HabitChangeAt {
    pub change: HabitChange,
    pub at: UnixMillis,
}

impl Habits {
    pub fn current(&self) -> Option<&Focus> {
        self.focuses.last().filter(|focus| focus.ended.is_none())
    }

    /// The focuses that ended, the latest first.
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
