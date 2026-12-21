//! Judgments: the user's own word on whether a flag was right. They are
//! the first tuning data for the thresholds, and they are the user's, so
//! they are kept apart from everything worked out from a demo and
//! survive every re-decode.

use serde::{Deserialize, Serialize};

use crate::driver::SettingsDriver;
use crate::finding::{Evidence, Finding, Flag};
use crate::kept::{read_kept, save_kept};
use crate::problem::Problem;
use crate::types::{MatchId, SteamId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Right,
    Wrong,
}

/// Why a flag was not on the user, when they say. "The flag is wrong"
/// is the one that counts against the rule's thresholds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotOnMe {
    TeammatesJob,
    InfoPlay,
    SaveRound,
    FlagIsWrong,
}

/// Every reason, in the order they are offered.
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
    /// Why it was not on the user, if they said. Only a "not on me" has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<NotOnMe>,
}

/// Every judgment the user has made, in the order first made.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judgments {
    #[serde(default)]
    pub judged: Vec<Judgment>,
}

/// A finding of a match, with the Steam ID of the player it is about.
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

    /// Keeps the user's word on a finding in place of any earlier one.
    /// `None` takes the judgment back.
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

    /// Says why a flag set aside as not on the user was not; `None` takes
    /// the reason back. A flag without that verdict keeps no reason.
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

    /// How many flags of a kind the user said the rule got wrong.
    pub fn wrong_flags(&self, flag: Flag) -> usize {
        self.judged
            .iter()
            .filter(|judgment| {
                judgment.flag == flag && judgment.reason == Some(NotOnMe::FlagIsWrong)
            })
            .count()
    }

    /// How many flags of a kind were judged right, and how many wrong.
    pub fn tally(&self, flag: Flag) -> (usize, usize) {
        let of_flag = || self.judged.iter().filter(|judgment| judgment.flag == flag);
        let right = of_flag()
            .filter(|judgment| judgment.verdict == Verdict::Right)
            .count();
        (right, of_flag().count() - right)
    }
}

/// The judgments as kept.
pub fn read_judgments(
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<Judgments, Problem> {
    read_kept(driver, diagnostics)
}

pub fn save_judgments(
    judgments: &Judgments,
    driver: &dyn SettingsDriver,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    save_kept(judgments, driver, diagnostics)
}
