//! Where each of a match's flags happened, kept in the index beside the
//! match's row, so that a habit across matches is found without opening
//! a single match.

use crate::finding::Flag;
use crate::import::OpenMatch;
use crate::judgment::FlagName;
use crate::review::finding_place;
use crate::types::{MatchId, Side, SteamId, Tick};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagMark {
    pub match_id: MatchId,
    pub steam_id: SteamId,
    pub flag: Flag,
    pub round: u16,
    /// Where the event stood in its list: what a judgment from before
    /// ticks were kept names the flag by.
    pub event: u16,
    /// The tick of the event, which with the rest names the flag the way
    /// a judgment does.
    pub tick: Tick,
    pub side: Side,
    /// The map's callout as the game names it, empty where it named none.
    pub place: String,
}

impl FlagMark {
    pub(crate) fn name(&self) -> FlagName {
        FlagName {
            match_id: self.match_id,
            flag: self.flag,
            player: self.steam_id,
            round: self.round,
            event: self.event,
            tick: self.tick,
        }
    }
}

pub(crate) fn flag_marks(open: &OpenMatch) -> Vec<FlagMark> {
    open.findings
        .iter()
        .filter_map(|finding| {
            let player = open.players.get(usize::from(finding.player.0))?;
            let round = open
                .rounds
                .iter()
                .find(|round| round.number == finding.round)?;
            Some(FlagMark {
                match_id: open.match_id,
                steam_id: player.steam_id,
                flag: finding.flag,
                round: finding.round,
                event: finding.event,
                tick: finding.tick,
                side: round.side_of(player.team),
                place: finding_place(finding).unwrap_or_default().to_owned(),
            })
        })
        .collect()
}
