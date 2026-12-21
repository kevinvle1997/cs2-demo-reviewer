//! Each player's part of a listed match, so that the list of matches can
//! say how a match went for the user without opening it.

use crate::finding::Finding;
use crate::import::OpenMatch;
use crate::scoreboard::{ScoreFacts, scoreboard};
use crate::types::{PlayerSlot, SteamId, Team};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLine {
    pub steam_id: SteamId,
    pub team: Team,
    pub kills: u16,
    pub deaths: u16,
    pub damage: u32,
    pub rounds: u16,
    pub flags: u16,
}

impl PlayerLine {
    pub fn adr(&self) -> f32 {
        if self.rounds == 0 {
            return 0.0;
        }
        self.damage as f32 / f32::from(self.rounds)
    }
}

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
