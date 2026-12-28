//! Demos the user asked not to import: too short to say much, or matches
//! they did not play.

use serde::{Deserialize, Serialize};

use crate::facts::MatchFacts;
use crate::problem::Problem;
use crate::types::SteamId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportSkips {
    /// Fewer scored rounds than this are skipped; 0 imports every demo.
    pub least_rounds: u16,
    /// Matches without the user's Steam account are skipped, once the app
    /// knows who the user is.
    pub only_mine: bool,
}

/// The shortest matches worth a review: a Wingman half, a short match's
/// half, a full one.
pub const LEAST_ROUNDS_CHOICES: [u16; 4] = [0, 8, 13, 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportChange {
    LeastRounds(u16),
    OnlyMine(bool),
}

/// What one import is asked to skip, with who the user is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportFilter {
    pub least_rounds: u16,
    pub only: Option<SteamId>,
}

impl ImportSkips {
    pub fn change(&mut self, change: ImportChange) {
        match change {
            ImportChange::LeastRounds(rounds) => self.least_rounds = rounds,
            ImportChange::OnlyMine(on) => self.only_mine = on,
        }
    }

    pub fn filter(self, me: Option<SteamId>) -> ImportFilter {
        ImportFilter {
            least_rounds: self.least_rounds,
            only: me.filter(|_| self.only_mine),
        }
    }
}

/// Why a decoded match is not kept, if the filter skips it.
pub(crate) fn skipped(facts: &MatchFacts, filter: ImportFilter) -> Option<Problem> {
    let rounds = u16::try_from(facts.rounds.len()).unwrap_or(u16::MAX);
    if rounds < filter.least_rounds {
        return Some(Problem::DemoTooShort {
            rounds,
            least_rounds: filter.least_rounds,
        });
    }
    let me = filter.only?;
    let played = facts.players.iter().any(|player| player.steam_id == me);
    (!played).then_some(Problem::DemoWithoutMe)
}
