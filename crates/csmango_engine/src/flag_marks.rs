//! Where each of a match's flags happened, kept in the index beside the
//! match's row, so that a habit across matches is found without opening
//! a single match.

use crate::finding::Flag;
use crate::import::OpenMatch;
use crate::review::finding_place;
use crate::types::{MatchId, Side, SteamId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagMark {
    pub match_id: MatchId,
    pub steam_id: SteamId,
    pub flag: Flag,
    pub round: u16,
    /// The event the flag is about, which with the round names it the way
    /// a judgment does.
    pub event: u16,
    pub side: Side,
    /// The map's callout as the game names it, empty where it named none.
    pub place: String,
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
                side: round.side_of(player.team),
                place: finding_place(finding).unwrap_or_default().to_owned(),
            })
        })
        .collect()
}
