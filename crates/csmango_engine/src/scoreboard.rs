use crate::constants::{FULL_HEALTH, TRADE_WINDOW_TICKS};
use crate::event_facts::DamageFact;
use crate::facts::{KillFact, PlayerFact, RoundFact};
use crate::types::{PlayerSlot, Side, Team};

#[derive(Clone, Copy)]
pub struct ScoreFacts<'a> {
    pub players: &'a [PlayerFact],
    pub rounds: &'a [RoundFact],
    pub kills: &'a [KillFact],
    pub damages: &'a [DamageFact],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScoreLine {
    pub rounds: u16,
    pub kills: u16,
    pub deaths: u16,
    pub assists: u16,
    pub flash_assists: u16,
    pub headshots: u16,
    pub damage: u32,
    pub kast_rounds: u16,
    pub multi_kill_rounds: u16,
}

impl ScoreLine {
    pub fn adr(&self) -> f32 {
        share(self.damage, u32::from(self.rounds))
    }

    pub fn headshot_share(&self) -> f32 {
        share(u32::from(self.headshots), u32::from(self.kills))
    }

    pub fn kast_share(&self) -> f32 {
        share(u32::from(self.kast_rounds), u32::from(self.rounds))
    }
}

fn share(part: u32, whole: u32) -> f32 {
    if whole == 0 {
        return 0.0;
    }
    part as f32 / whole as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerRound {
    pub round: u16,
    pub slot: PlayerSlot,
    pub side: Side,
    pub won: bool,
    pub kills: u16,
    pub headshots: u16,
    pub assists: u16,
    pub flash_assists: u16,
    pub died: bool,
    pub traded: bool,
    pub damage: u16,
}

pub fn player_rounds(facts: ScoreFacts<'_>) -> Vec<PlayerRound> {
    let teams: Vec<Team> = facts.players.iter().map(|player| player.team).collect();
    let mut rows = Vec::new();
    let (mut first_kill, mut first_damage) = (0, 0);
    for round in facts.rounds {
        let kills = round_kills(facts.kills, round.number, &mut first_kill);
        let damages = round_damages(facts.damages, round.number, &mut first_damage);
        let mut marks = round_marks(kills, round, &teams);
        add_damage(&mut marks, damages, &teams);
        rows.extend(marks.into_iter().filter(|mark| round.played(mark.slot)));
    }
    rows
}

pub fn scoreboard(facts: ScoreFacts<'_>) -> Vec<ScoreLine> {
    let mut lines = vec![ScoreLine::default(); facts.players.len()];
    for row in player_rounds(facts) {
        if let Some(line) = lines.get_mut(usize::from(row.slot.0)) {
            count_round(line, &row);
        }
    }
    lines
}

pub(crate) fn round_kills<'a>(
    kills: &'a [KillFact],
    round: u16,
    first: &mut usize,
) -> &'a [KillFact] {
    let rest = kills.get(*first..).unwrap_or_default();
    let before = rest.iter().take_while(|kill| kill.round < round).count();
    let rest = rest.get(before..).unwrap_or_default();
    let count = rest.iter().take_while(|kill| kill.round == round).count();
    *first += before + count;
    rest.get(..count).unwrap_or_default()
}

fn round_damages<'a>(damages: &'a [DamageFact], round: u16, first: &mut usize) -> &'a [DamageFact] {
    let rest = damages.get(*first..).unwrap_or_default();
    let before = rest.iter().take_while(|hit| hit.round < round).count();
    let rest = rest.get(before..).unwrap_or_default();
    let count = rest.iter().take_while(|hit| hit.round == round).count();
    *first += before + count;
    rest.get(..count).unwrap_or_default()
}

fn round_marks(kills: &[KillFact], round: &RoundFact, teams: &[Team]) -> Vec<PlayerRound> {
    let mut marks: Vec<PlayerRound> = teams.iter().zip(0..).map(blank_row(round)).collect();
    for (index, kill) in kills.iter().enumerate() {
        let victim_team = team_of(teams, kill.victim);
        if let Some(mark) = marks.get_mut(usize::from(kill.victim.0)) {
            mark.died = true;
            mark.traded |= was_traded(kills, index, teams);
        }
        let enemy = |slot: PlayerSlot| team_of(teams, slot) != victim_team;
        if let Some(attacker) = kill.attacker.filter(|attacker| enemy(*attacker))
            && let Some(mark) = marks.get_mut(usize::from(attacker.0))
        {
            mark.kills += 1;
            mark.headshots += u16::from(kill.headshot);
        }
        if let Some(assister) = kill.assister.filter(|assister| enemy(*assister))
            && let Some(mark) = marks.get_mut(usize::from(assister.0))
        {
            mark.assists += u16::from(!kill.flash_assist);
            mark.flash_assists += u16::from(kill.flash_assist);
        }
    }
    marks
}

fn blank_row(round: &RoundFact) -> impl Fn((&Team, u8)) -> PlayerRound {
    |(team, slot)| PlayerRound {
        round: round.number,
        slot: PlayerSlot(slot),
        side: round.side_of(*team),
        won: round.winning_team() == *team,
        kills: 0,
        headshots: 0,
        assists: 0,
        flash_assists: 0,
        died: false,
        traded: false,
        damage: 0,
    }
}

pub(crate) fn team_of(teams: &[Team], slot: PlayerSlot) -> Option<Team> {
    teams.get(usize::from(slot.0)).copied()
}

pub(crate) fn was_traded(kills: &[KillFact], index: usize, teams: &[Team]) -> bool {
    let Some(kill) = kills.get(index) else {
        return false;
    };
    let Some(killer) = kill.attacker else {
        return false;
    };
    let victim_team = team_of(teams, kill.victim);
    if team_of(teams, killer) == victim_team {
        return false;
    }
    let later = kills.get(index + 1..).unwrap_or_default();
    later
        .iter()
        .take_while(|next| next.tick.0 - kill.tick.0 <= TRADE_WINDOW_TICKS)
        .any(|next| {
            next.victim == killer
                && next
                    .attacker
                    .is_some_and(|avenger| team_of(teams, avenger) == victim_team)
        })
}

fn count_round(line: &mut ScoreLine, row: &PlayerRound) {
    line.rounds += 1;
    line.kills += row.kills;
    line.headshots += row.headshots;
    line.assists += row.assists;
    line.flash_assists += row.flash_assists;
    line.deaths += u16::from(row.died);
    line.damage += u32::from(row.damage);
    line.multi_kill_rounds += u16::from(row.kills >= 2);
    let helped = row.kills > 0 || row.assists > 0;
    line.kast_rounds += u16::from(helped || !row.died || row.traded);
}

fn add_damage(marks: &mut [PlayerRound], damages: &[DamageFact], teams: &[Team]) {
    let mut health = vec![FULL_HEALTH; teams.len()];
    for damage in damages {
        let Some(left) = health.get_mut(usize::from(damage.victim.0)) else {
            continue;
        };
        let taken = damage.health_damage.min(*left);
        *left = u16::from(damage.health_left);
        let enemy = damage
            .attacker
            .filter(|attacker| team_of(teams, *attacker) != team_of(teams, damage.victim));
        if let Some(attacker) = enemy
            && let Some(mark) = marks.get_mut(usize::from(attacker.0))
        {
            mark.damage += taken;
        }
    }
}
