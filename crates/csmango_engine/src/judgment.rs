use std::collections::{HashMap, HashSet};

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use crate::finding::{Evidence, Finding, Flag, is_retired};
use crate::flag_marks::FlagMark;
use crate::types::{MatchId, SteamId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Right,
    Wrong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotOnMe {
    TeammatesJob,
    InfoPlay,
    SaveRound,
    FlagIsWrong,
}

pub const NOT_ON_ME: [NotOnMe; 4] = [
    NotOnMe::TeammatesJob,
    NotOnMe::InfoPlay,
    NotOnMe::SaveRound,
    NotOnMe::FlagIsWrong,
];

/// One flag the user judged. It names its finding the way a finding's
/// key does, with the player's Steam ID in place of their roster slot,
/// so that it reads on its own outside the match.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judgment {
    pub match_id: MatchId,
    pub flag: Flag,
    pub player: SteamId,
    pub round: u16,
    pub event: u16,
    pub verdict: Verdict,
    /// What the rule measured when the flag was judged, so that the
    /// judgment still says what it was about after the rule changes.
    pub evidence: Vec<Evidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<NotOnMe>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judgments {
    #[serde(default, deserialize_with = "known_judgments")]
    pub judged: Vec<Judgment>,
}

/// The judgments, less those of a kind of flag that is no longer raised.
/// Any other judgment this version cannot read is still an error.
fn known_judgments<'de, D: Deserializer<'de>>(kept: D) -> Result<Vec<Judgment>, D::Error> {
    let names_retired = |judgment: &serde_json::Value| {
        judgment
            .get("flag")
            .and_then(serde_json::Value::as_str)
            .is_some_and(is_retired)
    };
    Vec::<serde_json::Value>::deserialize(kept)?
        .into_iter()
        .filter(|judgment| !names_retired(judgment))
        .map(|judgment| serde_json::from_value(judgment).map_err(D::Error::custom))
        .collect()
}

/// A flag named the way a judgment and a mark both name it.
type FlagKey = (MatchId, Flag, SteamId, u16, u16);

fn mark_key(mark: &FlagMark) -> FlagKey {
    (
        mark.match_id,
        mark.flag,
        mark.steam_id,
        mark.round,
        mark.event,
    )
}

/// The flags the user set aside, gathered once to test many marks
/// against: a library holds thousands of marks and judgments, and testing
/// each mark against every judgment grows with the product of the two.
#[derive(Clone, Debug, Default)]
pub(crate) struct SetAside(HashSet<FlagKey>);

impl SetAside {
    pub(crate) fn of(judgments: &Judgments) -> Self {
        let keys = judgments
            .judged
            .iter()
            .filter(|judgment| judgment.verdict == Verdict::Wrong)
            .map(|judgment| {
                (
                    judgment.match_id,
                    judgment.flag,
                    judgment.player,
                    judgment.round,
                    judgment.event,
                )
            });
        Self(keys.collect())
    }

    pub(crate) fn holds(&self, mark: &FlagMark) -> bool {
        self.0.contains(&mark_key(mark))
    }
}

/// How many flags were judged in each match for each player, gathered
/// once to look up many matches.
#[derive(Clone, Debug, Default)]
pub(crate) struct JudgedCounts(HashMap<(MatchId, SteamId), u16>);

impl JudgedCounts {
    pub(crate) fn of(judgments: &Judgments) -> Self {
        let mut counts: HashMap<(MatchId, SteamId), u16> = HashMap::new();
        for judgment in &judgments.judged {
            let count = counts
                .entry((judgment.match_id, judgment.player))
                .or_default();
            *count = count.saturating_add(1);
        }
        Self(counts)
    }

    pub(crate) fn of_player(&self, match_id: MatchId, player: SteamId) -> u16 {
        self.0.get(&(match_id, player)).copied().unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Judged<'a> {
    pub match_id: MatchId,
    pub player: SteamId,
    pub finding: &'a Finding,
}

impl Judgments {
    fn place(&self, of: &Judged<'_>) -> Option<usize> {
        let finding = of.finding;
        self.judged.iter().position(|judgment| {
            judgment.match_id == of.match_id
                && judgment.flag == finding.flag
                && judgment.player == of.player
                && judgment.round == finding.round
                && judgment.event == finding.event
        })
    }

    /// Whether the user set this flag aside as not a mistake. It stays
    /// set aside after the rules run again, since the key it is kept
    /// under names the event and not a tick.
    pub fn dismissed(&self, of: &Judged<'_>) -> bool {
        self.verdict(of) == Some(Verdict::Wrong)
    }

    pub fn verdict(&self, of: &Judged<'_>) -> Option<Verdict> {
        let judgment = self.place(of).and_then(|place| self.judged.get(place))?;
        Some(judgment.verdict)
    }

    pub fn judge(&mut self, of: &Judged<'_>, verdict: Option<Verdict>) {
        if let Some(place) = self.place(of) {
            self.judged.remove(place);
        }
        let Some(verdict) = verdict else {
            return;
        };
        self.judged.push(Judgment {
            match_id: of.match_id,
            flag: of.finding.flag,
            player: of.player,
            round: of.finding.round,
            event: of.finding.event,
            verdict,
            evidence: of.finding.evidence.clone(),
            reason: None,
        });
    }

    pub fn give_reason(&mut self, of: &Judged<'_>, reason: Option<NotOnMe>) {
        let place = self.place(of);
        let judgment = place.and_then(|place| self.judged.get_mut(place));
        if let Some(judgment) = judgment.filter(|judgment| judgment.verdict == Verdict::Wrong) {
            judgment.reason = reason;
        }
    }

    pub fn reason(&self, of: &Judged<'_>) -> Option<NotOnMe> {
        let judgment = self.place(of).and_then(|place| self.judged.get(place))?;
        judgment.reason
    }

    pub fn wrong_flags(&self, flag: Flag) -> usize {
        self.judged
            .iter()
            .filter(|judgment| {
                judgment.flag == flag && judgment.reason == Some(NotOnMe::FlagIsWrong)
            })
            .count()
    }

    pub fn tally(&self, flag: Flag) -> (usize, usize) {
        let of_flag = || self.judged.iter().filter(|judgment| judgment.flag == flag);
        let right = of_flag()
            .filter(|judgment| judgment.verdict == Verdict::Right)
            .count();
        (right, of_flag().count() - right)
    }
}
