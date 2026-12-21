//! The model: the fact tables joined into the rows the rules ask about.
//! It is built in memory when a match is analysed and never stored, since
//! building it again costs less than reading it would.

use crate::aim::Spot;
use crate::constants::EFFECT_JOIN_TICKS;
use crate::decoded::GrenadeKind;
use crate::engagements::{Engagement, Fighter, round_engagements};
use crate::event_facts::{BlindFact, DamageFact, GrenadeFact};
use crate::facts::{KillFact, MatchFacts, RoundFact, RoundTicks};
use crate::gear::{Gear, match_gear};
use crate::round_view::of_round;
use crate::scoreboard::{PlayerRound, ScoreFacts, player_rounds, round_kills, team_of};
use crate::shots::{AimRound, Shot, round_shots};
use crate::types::{PlayerSlot, Side, Team, Tick};
use crate::weapons::{WeaponTable, weapon_table};

#[derive(Clone, Debug, PartialEq)]
pub struct Death {
    pub round: u16,
    pub order: u16,
    pub tick: Tick,
    pub victim: PlayerSlot,
    pub side: Side,
    pub killer: Option<PlayerSlot>,
    pub spot: Spot,
    pub killer_spot: Option<Spot>,
    pub place: u16,
    pub traded_after: Option<i32>,
    pub teammates_alive: u8,
    pub nearest_teammate: Option<f32>,
    pub after_the_end: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blinded {
    pub player: PlayerSlot,
    pub seconds: f32,
    pub teammate: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GrenadeEffect {
    pub round: u16,
    pub order: u16,
    pub kind: GrenadeKind,
    pub thrower: PlayerSlot,
    pub tick: Tick,
    pub blinded: Vec<Blinded>,
    pub enemy_damage: u16,
    pub team_damage: u16,
    pub after_the_end: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchModel {
    pub teams: Vec<Team>,
    pub player_rounds: Vec<PlayerRound>,
    pub deaths: Vec<Death>,
    pub grenades: Vec<GrenadeEffect>,
    pub shots: Vec<Shot>,
    pub engagements: Vec<Engagement>,
    pub gear: Vec<Gear>,
}

#[derive(Clone, Copy, Debug)]
pub struct LostDuel<'a> {
    pub engagement: &'a Engagement,
    pub loser: &'a Fighter,
    pub winner: &'a Fighter,
    pub death: &'a Death,
}

impl MatchModel {
    pub fn lost_duels(&self) -> impl Iterator<Item = LostDuel<'_>> {
        self.engagements.iter().filter_map(|engagement| {
            let died = usize::from(engagement.died?);
            let loser = engagement.fighters.get(died)?;
            let winner = engagement.fighters.get(1 - died)?;
            let is_theirs =
                |death: &&Death| death.round == engagement.round && death.victim == loser.player;
            Some(LostDuel {
                engagement,
                loser,
                winner,
                death: self.deaths.iter().find(is_theirs)?,
            })
        })
    }

    pub fn bullets_at<'a>(
        &'a self,
        engagement: &'a Engagement,
        shooter: PlayerSlot,
    ) -> impl Iterator<Item = &'a Shot> {
        let other = engagement.sides(shooter).map(|(_, other)| other.player);
        self.shots.iter().filter(move |shot| {
            shot.round == engagement.round
                && shot.shooter == shooter
                && shot.target == other
                && (engagement.first..=engagement.last).contains(&shot.tick)
        })
    }
}

pub fn match_model(facts: &MatchFacts) -> MatchModel {
    let teams: Vec<Team> = facts.players.iter().map(|player| player.team).collect();
    let score_facts = ScoreFacts {
        players: &facts.players,
        rounds: &facts.rounds,
        kills: &facts.kills,
        damages: &facts.events.damages,
    };
    let guns = weapon_table(facts.header.game_build);
    let (shots, engagements) = aim_model(facts, &teams, &guns);
    MatchModel {
        gear: match_gear(facts, &guns),
        player_rounds: player_rounds(score_facts),
        deaths: deaths(facts, &teams),
        grenades: grenade_effects(facts, &teams),
        shots,
        engagements,
        teams,
    }
}

fn aim_model(
    facts: &MatchFacts,
    teams: &[Team],
    guns: &WeaponTable,
) -> (Vec<Shot>, Vec<Engagement>) {
    let (mut shots, mut engagements) = (Vec::new(), Vec::new());
    for round in &facts.rounds {
        let Some(ticks) = round_ticks(&facts.ticks, round.number) else {
            continue;
        };
        let input = AimRound {
            guns,
            teams,
            round,
            kills: of_round(&facts.kills, round.number, |kill| kill.round),
            shots: of_round(&facts.events.shots, round.number, |shot| shot.round),
            damages: of_round(&facts.events.damages, round.number, |hit| hit.round),
            ticks,
        };
        let round_shots = round_shots(&input);
        engagements.extend(round_engagements(&input, &round_shots));
        shots.extend(round_shots);
    }
    (shots, engagements)
}

struct RoundScene<'a> {
    round: &'a RoundFact,
    kills: &'a [KillFact],
    ticks: &'a RoundTicks,
    teams: &'a [Team],
}

fn deaths(facts: &MatchFacts, teams: &[Team]) -> Vec<Death> {
    let mut deaths = Vec::with_capacity(facts.kills.len());
    let mut first = 0;
    for round in &facts.rounds {
        let kills = round_kills(&facts.kills, round.number, &mut first);
        let Some(ticks) = round_ticks(&facts.ticks, round.number) else {
            continue;
        };
        let scene = RoundScene {
            round,
            kills,
            ticks,
            teams,
        };
        deaths.extend((0..kills.len()).filter_map(|index| death(&scene, index)));
    }
    deaths
}

pub(crate) fn round_ticks(ticks: &[RoundTicks], round: u16) -> Option<&RoundTicks> {
    let at_its_place = ticks.get(usize::from(round).checked_sub(1)?);
    at_its_place
        .filter(|ticks| ticks.round == round)
        .or_else(|| ticks.iter().find(|ticks| ticks.round == round))
}

fn death(scene: &RoundScene<'_>, index: usize) -> Option<Death> {
    let kill = scene.kills.get(index)?;
    let team = team_of(scene.teams, kill.victim)?;
    let row = scene.ticks.row(kill.victim, kill.tick)?;
    let killer = kill
        .attacker
        .filter(|attacker| team_of(scene.teams, *attacker) != Some(team));
    let spot = spot_at(scene.ticks, row);
    let (teammates_alive, nearest_teammate) = teammates(scene, kill, spot);
    Some(Death {
        round: kill.round,
        order: u16::try_from(index).unwrap_or(u16::MAX),
        tick: kill.tick,
        victim: kill.victim,
        side: scene.round.side_of(team),
        killer,
        spot,
        killer_spot: killer
            .and_then(|killer| scene.ticks.row(killer, kill.tick))
            .map(|row| spot_at(scene.ticks, row)),
        place: scene.ticks.place.get(row).copied().unwrap_or_default(),
        traded_after: traded_after(scene, index),
        teammates_alive,
        nearest_teammate,
        after_the_end: kill.tick > scene.round.end,
    })
}

fn spot_at(ticks: &RoundTicks, row: usize) -> Spot {
    let at = |column: &[f32]| column.get(row).copied().unwrap_or_default();
    Spot {
        x: at(&ticks.x),
        y: at(&ticks.y),
        z: at(&ticks.z),
    }
}

fn teammates(scene: &RoundScene<'_>, kill: &KillFact, spot: Spot) -> (u8, Option<f32>) {
    let team = team_of(scene.teams, kill.victim);
    let mut alive = 0;
    let mut nearest: Option<f32> = None;
    for slot in (0..scene.ticks.players).map(PlayerSlot) {
        let is_teammate = slot != kill.victim && team_of(scene.teams, slot) == team;
        let Some(row) = scene.ticks.row(slot, kill.tick).filter(|_| is_teammate) else {
            continue;
        };
        if scene.ticks.alive.get(row).copied().unwrap_or_default() {
            alive += 1;
            let away = spot.distance(spot_at(scene.ticks, row));
            nearest = Some(nearest.map_or(away, |nearest| nearest.min(away)));
        }
    }
    (alive, nearest)
}

fn traded_after(scene: &RoundScene<'_>, index: usize) -> Option<i32> {
    let kill = scene.kills.get(index)?;
    let team = team_of(scene.teams, kill.victim);
    let killer = kill
        .attacker
        .filter(|attacker| team_of(scene.teams, *attacker) != team)?;
    let later = scene.kills.get(index + 1..)?;
    let avenged = later.iter().find(|next| {
        next.victim == killer
            && next
                .attacker
                .is_some_and(|avenger| team_of(scene.teams, avenger) == team)
    })?;
    Some(avenged.tick.0 - kill.tick.0)
}

fn grenade_effects(facts: &MatchFacts, teams: &[Team]) -> Vec<GrenadeEffect> {
    let mut effects = Vec::new();
    let (mut round, mut order) = (0, 0);
    for grenade in &facts.events.grenades {
        if grenade.round != round {
            (round, order) = (grenade.round, 0);
        }
        let joined = Joined {
            facts,
            teams,
            order,
        };
        effects.extend(grenade_effect(grenade, &joined));
        order += 1;
    }
    effects
}

struct Joined<'a> {
    facts: &'a MatchFacts,
    teams: &'a [Team],
    order: u16,
}

fn grenade_effect(grenade: &GrenadeFact, joined: &Joined<'_>) -> Option<GrenadeEffect> {
    let has_an_effect_to_judge = matches!(grenade.kind, GrenadeKind::Flash | GrenadeKind::He);
    let (thrower, tick) = (grenade.thrower?, grenade.effect?);
    if !has_an_effect_to_judge {
        return None;
    }
    let thrown = Thrown { thrower, tick };
    let (enemy_damage, team_damage) = he_damage(&thrown, joined);
    let mut rounds = joined.facts.rounds.iter();
    let round = rounds.find(|round| round.number == grenade.round);
    Some(GrenadeEffect {
        round: grenade.round,
        order: joined.order,
        kind: grenade.kind,
        thrower,
        tick,
        blinded: blinded(&thrown, joined),
        enemy_damage,
        team_damage,
        after_the_end: round.is_some_and(|round| tick > round.end),
    })
}

struct Thrown {
    thrower: PlayerSlot,
    tick: Tick,
}

fn blinded(thrown: &Thrown, joined: &Joined<'_>) -> Vec<Blinded> {
    let team = team_of(joined.teams, thrown.thrower);
    blinds_at(&joined.facts.events.blinds, thrown.tick)
        .iter()
        .filter(|blind| blind.attacker == Some(thrown.thrower) && blind.victim != thrown.thrower)
        .map(|blind| Blinded {
            player: blind.victim,
            seconds: blind.seconds,
            teammate: team_of(joined.teams, blind.victim) == team,
        })
        .collect()
}

fn he_damage(thrown: &Thrown, joined: &Joined<'_>) -> (u16, u16) {
    let team = team_of(joined.teams, thrown.thrower);
    let hits = damages_at(&joined.facts.events.damages, thrown.tick)
        .iter()
        .filter(|hit| hit.attacker == Some(thrown.thrower) && hit.victim != thrown.thrower)
        .filter(|hit| hit.weapon == HE_DAMAGE_NAME);
    let (mut enemy, mut own_team) = (0, 0);
    for hit in hits {
        if team_of(joined.teams, hit.victim) == team {
            own_team += hit.health_damage;
        } else {
            enemy += hit.health_damage;
        }
    }
    (enemy, own_team)
}

const HE_DAMAGE_NAME: &str = "hegrenade";

fn blinds_at(blinds: &[BlindFact], tick: Tick) -> &[BlindFact] {
    let first = blinds.partition_point(|blind| blind.tick.0 < tick.0 - EFFECT_JOIN_TICKS);
    let end = blinds.partition_point(|blind| blind.tick.0 <= tick.0 + EFFECT_JOIN_TICKS);
    blinds.get(first..end).unwrap_or_default()
}

fn damages_at(damages: &[DamageFact], tick: Tick) -> &[DamageFact] {
    let first = damages.partition_point(|hit| hit.tick.0 < tick.0 - EFFECT_JOIN_TICKS);
    let end = damages.partition_point(|hit| hit.tick.0 <= tick.0 + EFFECT_JOIN_TICKS);
    damages.get(first..end).unwrap_or_default()
}
