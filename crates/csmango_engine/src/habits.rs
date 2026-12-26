use serde::{Deserialize, Serialize};

use crate::finding::{Flag, is_retired};
use crate::kept::Kept;
use crate::log::UnixMillis;
use crate::problem::UserFile;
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "KeptPlan", into = "KeptPlan")]
pub struct FocusPlan {
    pub habit: String,
    pub cue: String,
    pub flag: Option<Flag>,
    pub spot: Option<FocusSpot>,
    /// The flag as the file names it, where this build has no such flag
    /// and another build may: the focus watches none here, and is written
    /// back naming the flag it was read with.
    pub flag_of_another_build: Option<String>,
}

/// A focus plan as its file holds it.
#[derive(Serialize, Deserialize)]
struct KeptPlan {
    habit: String,
    #[serde(default)]
    cue: String,
    #[serde(default)]
    flag: Option<KeptFlag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    spot: Option<FocusSpot>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum KeptFlag {
    Known(Flag),
    Other(String),
}

impl From<KeptPlan> for FocusPlan {
    fn from(kept: KeptPlan) -> Self {
        let (flag, other) = match kept.flag {
            Some(KeptFlag::Known(flag)) => (Some(flag), None),
            // A kind of flag no longer raised is forgotten: no build
            // names it again.
            Some(KeptFlag::Other(key)) => (None, Some(key).filter(|key| !is_retired(key))),
            None => (None, None),
        };
        Self {
            habit: kept.habit,
            cue: kept.cue,
            flag,
            spot: kept.spot,
            flag_of_another_build: other,
        }
    }
}

impl From<FocusPlan> for KeptPlan {
    fn from(plan: FocusPlan) -> Self {
        let known = plan.flag.map(KeptFlag::Known);
        Self {
            habit: plan.habit,
            cue: plan.cue,
            flag: known.or(plan.flag_of_another_build.map(KeptFlag::Other)),
            spot: plan.spot,
        }
    }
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

impl Kept for Habits {
    const FILE: UserFile = UserFile::Habits;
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
