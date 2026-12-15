use crate::constants::{FULL_HEALTH, TRADE_WINDOW_TICKS};
use crate::event_facts::DamageFact;
use crate::facts::{KillFact, PlayerFact, RoundFact};
use crate::types::{PlayerSlot, Team};

/// What the scoreboard is counted from: fact tables alone, no ticks.
#[derive(Clone, Copy)]
pub struct ScoreFacts<'a> {
    pub players: &'a [PlayerFact],
    pub rounds: &'a [RoundFact],
    pub kills: &'a [KillFact],
    pub damages: &'a [DamageFact],
}

/// One player's row of the scoreboard. Counts only: the shares are worked
/// out from them on request, so a row never disagrees with itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScoreLine {
    /// The scored rounds the player was in.
    pub rounds: u16,
    /// Enemies killed. A teammate killed is no kill.
    pub kills: u16,
    /// Every death, the fall and the bomb included.
    pub deaths: u16,
    /// Kills helped by damage. A flash assist is counted apart.
    pub assists: u16,
    pub flash_assists: u16,
    pub headshots: u16,
    /// Health taken off enemies, never more than the enemy had left.
    pub damage: u32,
    /// Rounds with a kill, an assist, a survival or a traded death.
    pub kast_rounds: u16,
    /// Rounds with two kills or more.
    pub multi_kill_rounds: u16,
}

impl ScoreLine {
    /// Average damage per round.
    pub fn adr(&self) -> f32 {
        share(self.damage, u32::from(self.rounds))
    }

    /// The part of the kills that were headshots, from 0 to 1.
    pub fn headshot_share(&self) -> f32 {
        share(u32::from(self.headshots), u32::from(self.kills))
    }

    /// The part of the rounds that count for KAST, from 0 to 1.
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

/// The scoreboard of a match: one line per roster slot, in slot order.
pub fn scoreboard(facts: ScoreFacts<'_>) -> Vec<ScoreLine> {
    let mut lines = vec![ScoreLine::default(); facts.players.len()];
    let teams: Vec<Team> = facts.players.iter().map(|player| player.team).collect();
    count_damage(&mut lines, facts.damages, &teams);
    let mut first_kill = 0;
    for round in facts.rounds {
        let kills = round_kills(facts.kills, round.number, &mut first_kill);
        let marks = round_marks(kills, &teams);
        for (slot, line) in lines.iter_mut().enumerate() {
            let played = u8::try_from(slot).is_ok_and(|slot| round.played(PlayerSlot(slot)));
            if played {
                count_round(line, marks.get(slot).copied().unwrap_or_default());
            }
        }
    }
    lines
}

/// The kills of one round. Kills are stored in round order, so each round
/// starts where the last one stopped.
fn round_kills<'a>(kills: &'a [KillFact], round: u16, first: &mut usize) -> &'a [KillFact] {
    let rest = kills.get(*first..).unwrap_or_default();
    let before = rest.iter().take_while(|kill| kill.round < round).count();
    let rest = rest.get(before..).unwrap_or_default();
    let count = rest.iter().take_while(|kill| kill.round == round).count();
    *first += before + count;
    rest.get(..count).unwrap_or_default()
}

/// What one player did in one round.
#[derive(Clone, Copy, Default)]
struct RoundMarks {
    kills: u16,
    headshots: u16,
    assists: u16,
    flash_assists: u16,
    died: bool,
    traded: bool,
}

fn round_marks(kills: &[KillFact], teams: &[Team]) -> Vec<RoundMarks> {
    let mut marks = vec![RoundMarks::default(); teams.len()];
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

fn team_of(teams: &[Team], slot: PlayerSlot) -> Option<Team> {
    teams.get(usize::from(slot.0)).copied()
}

/// A death is traded when the killer dies to the victim's team inside the
/// trade window. `kills` is one round's kills in tick order.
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

fn count_round(line: &mut ScoreLine, marks: RoundMarks) {
    line.rounds += 1;
    line.kills += marks.kills;
    line.headshots += marks.headshots;
    line.assists += marks.assists;
    line.flash_assists += marks.flash_assists;
    line.deaths += u16::from(marks.died);
    line.multi_kill_rounds += u16::from(marks.kills >= 2);
    let helped = marks.kills > 0 || marks.assists > 0;
    line.kast_rounds += u16::from(helped || !marks.died || marks.traded);
}

/// Adds each hit's damage to its attacker. The game reports the full hit
/// even when the victim had less health, so a hit counts for no more than
/// the victim had left.
fn count_damage(lines: &mut [ScoreLine], damages: &[DamageFact], teams: &[Team]) {
    let mut health = vec![FULL_HEALTH; teams.len()];
    let mut round = None;
    for damage in damages {
        if round != Some(damage.round) {
            round = Some(damage.round);
            health.fill(FULL_HEALTH);
        }
        let Some(left) = health.get_mut(usize::from(damage.victim.0)) else {
            continue;
        };
        let taken = damage.health_damage.min(*left);
        *left = u16::from(damage.health_left);
        let enemy = damage
            .attacker
            .filter(|attacker| team_of(teams, *attacker) != team_of(teams, damage.victim));
        if let Some(attacker) = enemy
            && let Some(line) = lines.get_mut(usize::from(attacker.0))
        {
            line.damage += u32::from(taken);
        }
    }
}
