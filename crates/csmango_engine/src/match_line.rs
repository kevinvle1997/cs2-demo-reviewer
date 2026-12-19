//! Each player's part of a listed match, so that the list of matches can
//! say how a match went for the user without opening it.

use crate::finding::Finding;
use crate::import::OpenMatch;
use crate::scoreboard::{ScoreFacts, scoreboard};
use crate::types::{PlayerSlot, SteamId, Team};

/// One player's line of a listed match: the counts the list shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLine {
    pub steam_id: SteamId,
    pub team: Team,
    pub kills: u16,
    /// Every death, the fall and the bomb included.
    pub deaths: u16,
    /// Health taken off enemies over the match.
    pub damage: u32,
    /// The scored rounds the player was in.
    pub rounds: u16,
    /// The flags the rules raised about the player.
    pub flags: u16,
}

impl PlayerLine {
    /// Average damage per round.
    pub fn adr(&self) -> f32 {
        if self.rounds == 0 {
            return 0.0;
        }
        self.damage as f32 / f32::from(self.rounds)
    }
}

/// One line per roster slot, in slot order, counted from the match's facts
/// and the findings its bundle holds.
pub(crate) fn player_lines(open: &OpenMatch) -> Vec<PlayerLine> {
    let lines = scoreboard(ScoreFacts {
        players: &open.players,
        rounds: &open.rounds,
        kills: &open.kills,
        damages: &open.events.damages,
    });
    open.players
        .iter()
        .zip(lines)
        .map(|(player, line)| PlayerLine {
            steam_id: player.steam_id,
            team: player.team,
            kills: line.kills,
            deaths: line.deaths,
            damage: line.damage,
            rounds: line.rounds,
            flags: flags_about(&open.findings, player.slot),
        })
        .collect()
}

fn flags_about(findings: &[Finding], slot: PlayerSlot) -> u16 {
    let about = findings.iter().filter(|finding| finding.player == slot);
    u16::try_from(about.count()).unwrap_or(u16::MAX)
}
