//! The aim view: one fight seen from one of its two players, tick by
//! tick. It gives the five readings of a duel: how far the crosshair was
//! from the enemy, how fast the player moved at each shot, where each
//! bullet of a spray went, which keys were held, and how long the first
//! shot took. Built from one round's stored facts and never stored.

use crate::aim::{Aim, angle_off, eye};
use crate::constants::{
    ACCURATE_SPEED_SHARE, AIM_VIEW_LEAD_TICKS, AIM_VIEW_TAIL_TICKS, ENGAGEMENT_GAP_TICKS,
};
use crate::engagements::{Engagement, round_engagements};
use crate::facts::RoundTicks;
use crate::finding::{EvidenceKind, Finding, Flag, Measure};
use crate::shots::{AimRound, Shot, round_shots, spot_at};
use crate::types::{PlayerSlot, Tick};

/// Whose fight to show, and which one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimAsk {
    pub player: PlayerSlot,
    /// The fight at this tick, or else the nearest to it.
    pub tick: Tick,
    /// Whom the fight was with, when that is known.
    pub opponent: Option<PlayerSlot>,
}

/// The fight a finding is about, for the flags that are about one: the
/// mechanics flags, and a death nobody traded. `None` for the others.
pub fn aim_ask(finding: &Finding) -> Option<AimAsk> {
    let is_about_a_fight = match finding.flag {
        Flag::ShotWhileMoving
        | Flag::SprayDrift
        | Flag::CrosshairFar
        | Flag::WhiffedDuel
        | Flag::UntradedDeathIsolated
        | Flag::UntradedDeathTeammateClose => true,
        Flag::TeamFlash
        | Flag::TeamFlashDeath
        | Flag::FlashNoEffect
        | Flag::HeNoEffect
        | Flag::RepeatedDeathSpot
        | Flag::DiedFlashed
        | Flag::DiedWithUtility
        | Flag::ForcedAlone
        | Flag::RifleWithoutArmor
        | Flag::DefuseTooLate
        | Flag::LostOnTime
        | Flag::DiedGrenadeOut => false,
    };
    let opponent = finding.evidence.iter().find_map(|evidence| {
        let names_them = matches!(evidence.what, EvidenceKind::Killer | EvidenceKind::Target);
        match &evidence.value {
            Measure::Player(slot) if names_them => Some(*slot),
            Measure::Player(_)
            | Measure::Millis(_)
            | Measure::Units(_)
            | Measure::Count(_)
            | Measure::Health(_)
            | Measure::Text(_)
            | Measure::Rounds(_)
            | Measure::Degrees(_) => None,
        }
    });
    is_about_a_fight.then_some(AimAsk {
        player: finding.player,
        tick: finding.tick,
        opponent,
    })
}

/// One tick of the player in the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimMoment {
    pub tick: Tick,
    /// How far the crosshair was from the middle of the opponent's head,
    /// in degrees. `None` while either of the two was dead.
    pub error: Option<f32>,
    /// Over the ground, in units a second.
    pub speed: f32,
    /// The keys held, as the bits of `Keys`.
    pub keys: u8,
    pub airborne: bool,
}

/// One of the player's bullets in the view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimShot {
    pub tick: Tick,
    pub speed: f32,
    /// The speed under which the gun was accurate.
    pub accurate_speed: f32,
    pub moving: bool,
    /// Whether it was meant for the opponent, and not for someone else
    /// or for nobody.
    pub at_opponent: bool,
    pub hit: bool,
    pub head: bool,
    /// Its place in its spray: 0 for a first bullet.
    pub spray: u8,
    /// Where the bullet left against its spray's first bullet, in degrees
    /// to the right and up.
    pub right: f32,
    pub up: f32,
}

/// One of the opponent's bullets meant for the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimAnswer {
    pub tick: Tick,
    pub hit: bool,
}

/// How the fight ended for the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FightEnd {
    Won,
    Lost,
    /// Neither killed the other.
    Open,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AimView {
    pub round: u16,
    pub player: PlayerSlot,
    pub opponent: PlayerSlot,
    /// The first and the last tick shown.
    pub first: Tick,
    pub last: Tick,
    /// The fight's first bullet, and its last bullet or its death.
    pub fight: (Tick, Tick),
    /// Since when the player had the opponent on their radar before the
    /// fight: the game's own rough check, so an estimate of first sight.
    pub seen: Option<Tick>,
    /// The player's first bullet meant for the opponent.
    pub first_shot: Option<Tick>,
    pub end: FightEnd,
    /// One for each tick shown at which the player was in the round.
    pub moments: Vec<AimMoment>,
    /// Every bullet the player fired from a gun while the view runs.
    pub shots: Vec<AimShot>,
    pub answers: Vec<AimAnswer>,
}

impl AimView {
    /// Ticks from the first sight of the opponent to the first bullet at
    /// them. `None` when the radar never showed the opponent before the
    /// bullet, which is most of the time, or when the player never shot.
    pub fn reaction_ticks(&self) -> Option<i32> {
        let (seen, shot) = (self.seen?, self.first_shot?);
        (shot >= seen).then_some(shot.0 - seen.0)
    }
}

/// The view of the player's fight at or nearest the asked tick. `None`
/// when the player was in no fight within reach of it.
pub fn aim_view(input: &AimRound<'_>, ask: &AimAsk) -> Option<AimView> {
    let shots = round_shots(input);
    let engagements = round_engagements(input, &shots);
    let fight = nearest_fight(&engagements, ask)?;
    let (own, other) = fight.sides(ask.player)?;
    let held = input.ticks;
    let last_held = held.first.0 + i32::try_from(held.ticks).unwrap_or(i32::MAX) - 1;
    let first = Tick((fight.begins().0 - AIM_VIEW_LEAD_TICKS).max(held.first.0));
    let last = Tick((fight.last.0 + AIM_VIEW_TAIL_TICKS).min(last_held));
    let shown = |shot: &&Shot| (first..=last).contains(&shot.tick);
    let pair = (own.player, other.player);
    let answers = shots.iter().filter(shown).filter_map(|shot| {
        let is_an_answer = shot.shooter == pair.1 && shot.target == Some(pair.0);
        is_an_answer.then_some(AimAnswer {
            tick: shot.tick,
            hit: shot.hit.is_some(),
        })
    });
    Some(AimView {
        round: fight.round,
        player: pair.0,
        opponent: pair.1,
        first,
        last,
        fight: (fight.first, fight.last),
        seen: own.seen,
        first_shot: own.first_shot,
        end: fight_end(fight, ask.player),
        moments: moments(held, pair, (first, last)),
        answers: answers.collect(),
        shots: own_shots(shots.iter().filter(shown), pair),
    })
}

fn fight_end(fight: &Engagement, player: PlayerSlot) -> FightEnd {
    match (fight.died, fight.lost_by(player)) {
        (None, _) => FightEnd::Open,
        (Some(_), true) => FightEnd::Lost,
        (Some(_), false) => FightEnd::Won,
    }
}

/// The player's fight that holds the asked tick or lies nearest to it.
/// Of two as near, the one the player lost comes first: a flag hangs on
/// the death that ended it.
fn nearest_fight<'a>(engagements: &'a [Engagement], ask: &AimAsk) -> Option<&'a Engagement> {
    let away = |fight: &Engagement| {
        let before = (fight.first.0 - ask.tick.0).max(0);
        let after = (ask.tick.0 - fight.last.0).max(0);
        before + after
    };
    let is_asked = |fight: &&Engagement| {
        let other = fight.sides(ask.player).map(|(_, other)| other.player);
        other.is_some() && (ask.opponent.is_none() || other == ask.opponent)
    };
    engagements
        .iter()
        .filter(is_asked)
        .filter(|fight| away(fight) <= ENGAGEMENT_GAP_TICKS)
        .min_by_key(|fight| (away(fight), !fight.lost_by(ask.player), fight.order))
}

fn moments(
    ticks: &RoundTicks,
    pair: (PlayerSlot, PlayerSlot),
    shown: (Tick, Tick),
) -> Vec<AimMoment> {
    let moment = |at: i32| {
        let tick = Tick(at);
        let row = ticks.row(pair.0, tick)?;
        Some(AimMoment {
            tick,
            error: crosshair_error(ticks, pair, tick),
            speed: ticks.velocity_x[row].hypot(ticks.velocity_y[row]),
            keys: ticks.keys[row],
            airborne: ticks.airborne[row],
        })
    };
    (shown.0.0..=shown.1.0).filter_map(moment).collect()
}

fn crosshair_error(ticks: &RoundTicks, pair: (PlayerSlot, PlayerSlot), tick: Tick) -> Option<f32> {
    let (own, other) = (ticks.row(pair.0, tick)?, ticks.row(pair.1, tick)?);
    let view = Aim {
        pitch: ticks.pitch[own],
        yaw: ticks.yaw[own],
    };
    let from = eye(spot_at(ticks, own), ticks.duck[own]);
    let head = eye(spot_at(ticks, other), ticks.duck[other]);
    (ticks.alive[own] && ticks.alive[other]).then(|| angle_off(view, from, head))
}

/// The player's bullets, each placed against the first bullet of its
/// spray.
fn own_shots<'a>(
    shots: impl Iterator<Item = &'a Shot>,
    pair: (PlayerSlot, PlayerSlot),
) -> Vec<AimShot> {
    let mut first_of_spray = Aim::default();
    let own = shots.filter(|shot| shot.shooter == pair.0);
    own.map(|shot| {
        if shot.spray == 0 {
            first_of_spray = shot.aim;
        }
        AimShot {
            tick: shot.tick,
            speed: shot.speed,
            accurate_speed: shot.accurate_speed(ACCURATE_SPEED_SHARE),
            moving: shot.moving(ACCURATE_SPEED_SHARE),
            at_opponent: shot.target == Some(pair.1),
            hit: shot.hit.is_some(),
            head: shot.hit.is_some_and(|hit| hit.head),
            spray: shot.spray,
            right: turn(first_of_spray.yaw - shot.aim.yaw),
            up: first_of_spray.pitch - shot.aim.pitch,
        }
    })
    .collect()
}

/// An angle brought into the half turn either side of 0, so that a spray
/// across the seam of the compass does not jump a full turn.
fn turn(degrees: f32) -> f32 {
    (degrees + 180.0).rem_euclid(360.0) - 180.0
}
