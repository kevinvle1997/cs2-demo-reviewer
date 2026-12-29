//! Demos the user asked not to import: too short to say much, or matches
//! they did not play.

use serde::{Deserialize, Serialize};

use crate::facts::MatchFacts;
use crate::maps::map_title;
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
    /// Maps whose demos are skipped.
    pub skip_maps: SkippedMaps,
}

/// The maps Settings lists to skip: the map pool of the last few seasons.
/// A demo on another map is never skipped by map.
pub const SKIPPABLE_MAPS: [&str; 9] = [
    "de_ancient",
    "de_anubis",
    "de_dust2",
    "de_inferno",
    "de_mirage",
    "de_nuke",
    "de_overpass",
    "de_train",
    "de_vertigo",
];

/// Which of [`SKIPPABLE_MAPS`] are skipped, one bit each. Kept in the
/// settings file as the map names, so the file reads as it says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<String>", into = "Vec<String>")]
pub struct SkippedMaps(u16);

impl SkippedMaps {
    pub fn skips(self, map: &str) -> bool {
        place_of(map).is_some_and(|place| self.0 & (1 << place) != 0)
    }

    fn with(self, map: &str, skipped: bool) -> Self {
        let Some(place) = place_of(map) else {
            return self;
        };
        if skipped {
            Self(self.0 | (1 << place))
        } else {
            Self(self.0 & !(1 << place))
        }
    }

    pub fn count(self) -> u32 {
        self.0.count_ones()
    }
}

fn place_of(map: &str) -> Option<usize> {
    SKIPPABLE_MAPS.iter().position(|known| *known == map)
}

impl From<Vec<String>> for SkippedMaps {
    /// A name this build does not list is dropped: it could never match.
    fn from(names: Vec<String>) -> Self {
        names
            .iter()
            .fold(Self::default(), |maps, name| maps.with(name, true))
    }
}

impl From<SkippedMaps> for Vec<String> {
    fn from(maps: SkippedMaps) -> Self {
        SKIPPABLE_MAPS
            .iter()
            .filter(|map| maps.skips(map))
            .map(|map| (*map).to_owned())
            .collect()
    }
}

/// The shortest matches worth a review: a Wingman half, a short match's
/// half, a full one.
pub const LEAST_ROUNDS_CHOICES: [u16; 4] = [0, 8, 13, 16];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportChange {
    LeastRounds(u16),
    OnlyMine(bool),
    /// One of [`SKIPPABLE_MAPS`], skipped or not.
    SkipMap(&'static str, bool),
}

/// What one import is asked to skip, with who the user is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportFilter {
    pub least_rounds: u16,
    pub only: Option<SteamId>,
    pub skip_maps: SkippedMaps,
}

impl ImportSkips {
    pub fn change(&mut self, change: ImportChange) {
        match change {
            ImportChange::LeastRounds(rounds) => self.least_rounds = rounds,
            ImportChange::OnlyMine(on) => self.only_mine = on,
            ImportChange::SkipMap(map, skipped) => {
                self.skip_maps = self.skip_maps.with(map, skipped);
            }
        }
    }

    pub fn filter(self, me: Option<SteamId>) -> ImportFilter {
        ImportFilter {
            least_rounds: self.least_rounds,
            only: me.filter(|_| self.only_mine),
            skip_maps: self.skip_maps,
        }
    }
}

/// Why a decoded match is not kept, if the filter skips it.
pub(crate) fn skipped(facts: &MatchFacts, filter: ImportFilter) -> Option<Problem> {
    let map = &facts.header.map;
    if filter.skip_maps.skips(map) {
        return Some(Problem::DemoOnSkippedMap {
            map: map_title(map),
        });
    }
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
