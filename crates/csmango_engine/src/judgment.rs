use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::constants::SAME_MOMENT_TICKS;
use crate::driver::{IndexDriver, SettingsDriver};
use crate::finding::{Evidence, Finding, Flag, flag_named, judged_as};
use crate::flag_marks::FlagMark;
use crate::kept::{Kept, save_kept};
use crate::problem::Problem;
use crate::problem::UserFile;
use crate::types::{MatchId, SteamId, Tick};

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

/// One flag the user judged. It names its flag the way a mark in the
/// index does: by the match, the kind of flag, the player's Steam ID in
/// place of their roster slot, the round and the tick of the event. So it
/// reads on its own outside the match, and names the same event after the
/// match is decoded again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judgment {
    pub match_id: MatchId,
    pub flag: Flag,
    pub player: SteamId,
    pub round: u16,
    /// Where the event stood in its list when the flag was judged. Builds
    /// from before `tick` name a flag by it, and so does a judgment they
    /// wrote until it is given its tick.
    pub event: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tick: Option<Tick>,
    pub verdict: Verdict,
    /// What the rule measured when the flag was judged, so that the
    /// judgment still says what it was about after the rule changes.
    pub evidence: Vec<Evidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<NotOnMe>,
}

/// What names a flag over time, as a judged finding and a mark both give
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FlagName {
    pub(crate) match_id: MatchId,
    pub(crate) flag: Flag,
    pub(crate) player: SteamId,
    pub(crate) round: u16,
    pub(crate) event: u16,
    pub(crate) tick: Tick,
}

impl Judgment {
    /// How many ticks lie between this judgment and a flag it names, and
    /// `None` when it names another. One from before ticks were kept
    /// names the flag at its place in the list, and counts as further off
    /// than any that names it by tick: a place can come to mean another
    /// event, a tick cannot.
    fn ticks_from(&self, name: &FlagName) -> Option<u32> {
        let could_name = self.match_id == name.match_id
            && judged_as(self.flag) == judged_as(name.flag)
            && self.player == name.player
            && self.round == name.round;
        if !could_name {
            return None;
        }
        match self.tick {
            Some(tick) => {
                let apart = tick.0.abs_diff(name.tick.0);
                (apart <= SAME_MOMENT_TICKS).then_some(apart)
            }
            None => (self.event == name.event).then_some(SAME_MOMENT_TICKS + 1),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "KeptJudgments", into = "KeptJudgments")]
pub struct Judgments {
    pub judged: Vec<Judgment>,
    /// Judgments of flags this build does not raise, as the build that
    /// raises them wrote them. They are written back untouched, so that
    /// running another build for a day never costs a verdict.
    of_other_builds: Vec<serde_json::Value>,
    /// The one rewrite from places in a list to ticks has been done on
    /// this file. What it left named by a place stays so.
    named_by_tick: bool,
    /// Which whole write of the file this is. The verdicts kept as lines
    /// after the file name the write they follow, so that lines left
    /// behind a file another build wrote since are never given over it.
    /// `None` in a file a build that keeps no lines wrote.
    write_number: Option<u64>,
}

impl Kept for Judgments {
    const FILE: UserFile = UserFile::Judgments;
}

/// The file as it is kept: every judgment as its build left it.
#[derive(Serialize, Deserialize)]
struct KeptJudgments {
    #[serde(default)]
    judged: Vec<serde_json::Value>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    named_by_tick: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    write_number: Option<u64>,
}

impl TryFrom<KeptJudgments> for Judgments {
    type Error = serde_json::Error;

    /// A judgment of a known flag that does not read is still an error.
    fn try_from(kept: KeptJudgments) -> Result<Self, Self::Error> {
        let mut judgments = Self {
            named_by_tick: kept.named_by_tick,
            write_number: kept.write_number,
            ..Self::default()
        };
        for judgment in kept.judged {
            let flag = judgment.get("flag").and_then(serde_json::Value::as_str);
            let is_of_another_build = flag.is_some_and(|flag| flag_named(flag).is_none());
            if is_of_another_build {
                judgments.of_other_builds.push(judgment);
            } else {
                judgments.judged.push(serde_json::from_value(judgment)?);
            }
        }
        Ok(judgments)
    }
}

impl From<Judgments> for KeptJudgments {
    fn from(judgments: Judgments) -> Self {
        let ours = judgments.judged.iter().map(|judgment| {
            serde_json::to_value(judgment).expect("a judgment holds only text and numbers")
        });
        Self {
            judged: ours.chain(judgments.of_other_builds).collect(),
            named_by_tick: judgments.named_by_tick,
            write_number: judgments.write_number,
        }
    }
}

impl From<Vec<Judgment>> for Judgments {
    fn from(judged: Vec<Judgment>) -> Self {
        Self {
            judged,
            ..Self::default()
        }
    }
}

/// The judgments gathered once by the flags they could name, to look many
/// flags up: a library holds thousands of marks and judgments, and
/// testing each mark against every judgment grows with the product of the
/// two.
pub struct JudgedFlags<'a>(HashMap<(MatchId, Flag, SteamId, u16), Vec<&'a Judgment>>);

impl<'a> JudgedFlags<'a> {
    pub fn of(judgments: &'a Judgments) -> Self {
        let mut gathered: HashMap<_, Vec<&Judgment>> = HashMap::new();
        for judgment in &judgments.judged {
            let could_name = (
                judgment.match_id,
                judged_as(judgment.flag),
                judgment.player,
                judgment.round,
            );
            gathered.entry(could_name).or_default().push(judgment);
        }
        Self(gathered)
    }

    /// The judgment that names a flag: of those close enough in time, the
    /// nearest.
    pub(crate) fn about(&self, name: &FlagName) -> Option<&'a Judgment> {
        let could_name = (name.match_id, judged_as(name.flag), name.player, name.round);
        let near = self.0.get(&could_name)?.iter();
        near.filter_map(|judgment| Some((judgment.ticks_from(name)?, *judgment)))
            .min_by_key(|(apart, _)| *apart)
            .map(|(_, judgment)| judgment)
    }

    /// The judgment of a flag, as `Judgments::verdict` and `reason` find
    /// it.
    pub fn judgment_of(&self, of: &Judged<'_>) -> Option<&'a Judgment> {
        self.about(&of.name())
    }

    pub(crate) fn set_aside(&self, mark: &FlagMark) -> bool {
        self.about(&mark.name())
            .is_some_and(|judgment| judgment.verdict == Verdict::Wrong)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Judged<'a> {
    pub match_id: MatchId,
    pub player: SteamId,
    pub finding: &'a Finding,
}

impl Judged<'_> {
    fn name(&self) -> FlagName {
        FlagName {
            match_id: self.match_id,
            flag: self.finding.flag,
            player: self.player,
            round: self.finding.round,
            event: self.finding.event,
            tick: self.finding.tick,
        }
    }
}

impl Judgments {
    pub fn write_number(&self) -> Option<u64> {
        self.write_number
    }

    /// Numbers the judgments as the next whole write of their file, before
    /// they are written.
    pub fn number_the_next_write(&mut self) {
        self.write_number = Some(self.write_number.map_or(1, |number| number + 1));
    }

    fn place(&self, of: &Judged<'_>) -> Option<usize> {
        let name = of.name();
        let near = self.judged.iter().enumerate();
        near.filter_map(|(place, judgment)| Some((judgment.ticks_from(&name)?, place)))
            .min()
            .map(|(_, place)| place)
    }

    pub fn verdict(&self, of: &Judged<'_>) -> Option<Verdict> {
        self.place(of).map(|place| self.judged[place].verdict)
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
            tick: Some(of.finding.tick),
            verdict,
            evidence: of.finding.evidence.clone(),
            reason: None,
        });
    }

    pub fn give_reason(&mut self, of: &Judged<'_>, reason: Option<NotOnMe>) {
        let place = self.place(of);
        let judgment = place.map(|place| &mut self.judged[place]);
        if let Some(judgment) = judgment.filter(|judgment| judgment.verdict == Verdict::Wrong) {
            judgment.reason = reason;
        }
    }

    pub fn reason(&self, of: &Judged<'_>) -> Option<NotOnMe> {
        self.place(of).and_then(|place| self.judged[place].reason)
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

    /// Whose flags hold a judgment from before ticks were kept that the
    /// rewrite has not looked at yet. Nobody's once it has been done.
    pub fn players_to_name(&self) -> BTreeSet<SteamId> {
        let unnamed = self
            .judged
            .iter()
            .filter(|judgment| judgment.tick.is_none() && !self.named_by_tick);
        unnamed.map(|judgment| judgment.player).collect()
    }

    /// Gives each judgment from before ticks were kept the tick of the
    /// flag it names, where the index lists that flag, and says how many
    /// it named. A place in a list means what it meant when the verdict
    /// was given only until the match is decoded otherwise, so this is
    /// for the first start of the build that brought ticks and not later:
    /// the judgments remember that it was done.
    pub fn name_by_tick(&mut self, marks: &[FlagMark]) -> usize {
        self.named_by_tick = true;
        let listed: HashMap<_, Tick> = marks
            .iter()
            .map(|mark| (old_name(&mark.name()), mark.tick))
            .collect();
        let mut named = 0;
        let unnamed = self
            .judged
            .iter_mut()
            .filter(|judgment| judgment.tick.is_none());
        for judgment in unnamed {
            let name = (
                judgment.match_id,
                judgment.flag,
                judgment.player,
                judgment.round,
                judgment.event,
            );
            judgment.tick = listed.get(&name).copied();
            named += usize::from(judgment.tick.is_some());
        }
        named
    }
}

/// What the one rewrite of the judgments reads and writes.
#[derive(Clone, Copy)]
pub struct JudgmentFiles<'a> {
    pub judgments: &'a dyn SettingsDriver,
    /// The judgments as they were before the rewrite, to go back to.
    pub as_they_were: &'a dyn SettingsDriver,
    pub index: &'a dyn IndexDriver,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JudgmentsNamed {
    pub judgments: Judgments,
    pub named: usize,
    /// Those whose flag the index does not list. They go on naming it by
    /// its place in the list, as they did.
    pub left: usize,
}

/// Rewrites the judgments once so that each names its flag by the tick of
/// the event, after keeping a copy of the file as it was. `None` when
/// there is nothing to rewrite or it was done before. It must run while
/// the index lists every stored match.
pub fn name_judgments_by_tick(files: JudgmentFiles<'_>) -> Result<Option<JudgmentsNamed>, Problem> {
    let Some(text) = files.judgments.read()? else {
        return Ok(None);
    };
    let mut judgments: Judgments =
        serde_json::from_str(&text).map_err(|_| Problem::UserFileNotRead {
            file: UserFile::Judgments,
        })?;
    let players = judgments.players_to_name();
    if players.is_empty() {
        return Ok(None);
    }
    let mut marks = Vec::new();
    for player in players {
        marks.extend(files.index.marks_of(player)?);
    }
    // Never written over: a rewrite cut short after this line begins
    // again at the next start, and the copy is still the file as it was.
    if files.as_they_were.read()?.is_none() {
        files.as_they_were.write(&text)?;
    }
    let named = judgments.name_by_tick(&marks);
    save_kept(&judgments, files.judgments)?;
    let unnamed = judgments
        .judged
        .iter()
        .filter(|judgment| judgment.tick.is_none());
    Ok(Some(JudgmentsNamed {
        left: unnamed.count(),
        judgments,
        named,
    }))
}

fn old_name(name: &FlagName) -> (MatchId, Flag, SteamId, u16, u16) {
    (
        name.match_id,
        name.flag,
        name.player,
        name.round,
        name.event,
    )
}
