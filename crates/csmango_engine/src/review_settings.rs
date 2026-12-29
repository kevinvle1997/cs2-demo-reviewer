//! How the review queue is laid out: its order, how long a session is, how
//! much each rule counts, and how distances read. None of it changes what
//! the rules flag, so none of it makes a stored match stale.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReviewSettings {
    pub order: ReviewOrder,
    pub session: SessionSize,
    /// Flags marked Not on me stay in the queue, greyed, instead of
    /// leaving it.
    pub show_set_aside: bool,
    pub distances: Distances,
    /// By rule key; a rule not listed counts as Normal.
    pub weights: BTreeMap<String, RuleWeight>,
    pub weekly_goal: WeeklyGoal,
}

/// How many of the week's matches Home asks to see reviewed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeeklyGoal {
    Off,
    One,
    /// A few evenings' play: a goal met most weeks without every match.
    #[default]
    Three,
    Five,
    Ten,
}

pub const WEEKLY_GOALS: [WeeklyGoal; 5] = [
    WeeklyGoal::Off,
    WeeklyGoal::One,
    WeeklyGoal::Three,
    WeeklyGoal::Five,
    WeeklyGoal::Ten,
];

impl WeeklyGoal {
    pub fn matches(self) -> Option<usize> {
        match self {
            Self::Off => None,
            Self::One => Some(1),
            Self::Three => Some(3),
            Self::Five => Some(5),
            Self::Ten => Some(10),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewOrder {
    /// The flags that cost the most first: lost rounds, rules that count
    /// for more.
    #[default]
    CostliestFirst,
    MatchOrder,
    ByRule,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionSize {
    /// Chess coaches and inbox tools alike lead with a handful: few enough
    /// to take in at a glance, enough that a short match's whole queue
    /// often fits.
    #[default]
    Five,
    Ten,
    All,
}

impl SessionSize {
    /// How many flags a session shows before "show all", if it stops.
    pub fn flags(self) -> Option<usize> {
        match self {
            Self::Five => Some(5),
            Self::Ten => Some(10),
            Self::All => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Distances {
    #[default]
    GameUnits,
    Metres,
}

/// A game unit is an inch: a player standing is 72 units, six feet.
pub const METRES_PER_UNIT: f32 = 0.0254;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleWeight {
    Low,
    #[default]
    Normal,
    High,
}

impl RuleWeight {
    /// What a flag's cost is multiplied by in the costliest-first order.
    pub fn factor(self) -> f32 {
        match self {
            Self::Low => 0.5,
            Self::Normal => 1.0,
            Self::High => 2.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReviewChange {
    Order(ReviewOrder),
    Session(SessionSize),
    ShowSetAside(bool),
    Distances(Distances),
    Weight {
        rule: &'static str,
        weight: RuleWeight,
    },
    WeeklyGoal(WeeklyGoal),
}

impl ReviewSettings {
    pub fn change(&mut self, change: ReviewChange) {
        match change {
            ReviewChange::Order(order) => self.order = order,
            ReviewChange::Session(session) => self.session = session,
            ReviewChange::ShowSetAside(show) => self.show_set_aside = show,
            ReviewChange::Distances(distances) => self.distances = distances,
            ReviewChange::WeeklyGoal(goal) => self.weekly_goal = goal,
            ReviewChange::Weight { rule, weight } => {
                if weight == RuleWeight::Normal {
                    self.weights.remove(rule);
                } else {
                    self.weights.insert(rule.to_owned(), weight);
                }
            }
        }
    }

    pub fn weight(&self, rule: &str) -> RuleWeight {
        self.weights.get(rule).copied().unwrap_or_default()
    }
}
