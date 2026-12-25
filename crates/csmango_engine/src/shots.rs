use crate::aim::{Aim, Body, Spot, angle_off_body, eye};
use crate::constants::{SPRAY_GAP_TICKS, TARGET_CONE_DEGREES};
use crate::event_facts::{DamageFact, ShotFact};
use crate::facts::{KillFact, RoundFact, RoundTicks};
use crate::scoreboard::team_of;
use crate::types::{PlayerSlot, Team, Tick};
use crate::weapons::{Gun, WeaponClass, WeaponTable};

#[derive(Clone, Copy)]
pub struct AimRound<'a> {
    pub guns: &'a WeaponTable,
    pub teams: &'a [Team],
    pub round: &'a RoundFact,
    pub kills: &'a [KillFact],
    pub shots: &'a [ShotFact],
    pub damages: &'a [DamageFact],
    pub ticks: &'a RoundTicks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub victim: PlayerSlot,
    pub head: bool,
    pub damage: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub round: u16,
    pub order: u16,
    pub tick: Tick,
    pub shooter: PlayerSlot,
    pub class: WeaponClass,
    pub eye: Spot,
    pub aim: Aim,
    pub speed: f32,
    pub top_speed: f32,
    pub airborne: bool,
    pub spray: u8,
    pub target: Option<PlayerSlot>,
    pub off: Option<f32>,
    pub hit: Option<Hit>,
}

impl Shot {
    pub fn moving(&self, accurate_share: f32) -> bool {
        self.airborne || self.speed > self.accurate_speed(accurate_share)
    }

    pub fn accurate_speed(&self, accurate_share: f32) -> f32 {
        self.top_speed * accurate_share
    }
}

pub(crate) fn round_shots(input: &AimRound<'_>) -> Vec<Shot> {
    let mut shots: Vec<Shot> = Vec::new();
    for (order, fact) in input.shots.iter().enumerate() {
        let Some(gun) = input.guns.gun(&fact.weapon) else {
            continue;
        };
        let fired = Fired {
            fact,
            gun,
            order: u16::try_from(order).unwrap_or(u16::MAX),
        };
        let spray = spray_index(&shots, fact);
        shots.extend(shot(input, &fired).map(|shot| Shot { spray, ..shot }));
    }
    shots
}

struct Fired<'a> {
    fact: &'a ShotFact,
    gun: &'a Gun,
    order: u16,
}

fn shot(input: &AimRound<'_>, fired: &Fired<'_>) -> Option<Shot> {
    let fact = fired.fact;
    let ticks = input.ticks;
    let row = ticks.row(fact.shooter, fact.tick)?;
    let (eye, aim) = eye_and_aim(ticks, row, fact);
    let hit = hit(input, fact);
    let meant = hit
        .map(|hit| hit.victim)
        .or_else(|| nearest_enemy(input, fact, (eye, aim)));
    let off = meant.and_then(|enemy| {
        let enemy_row = ticks.row(enemy, fact.tick)?;
        Some(angle_off_body(aim, eye, body_at(ticks, enemy_row)))
    });
    let target =
        meant.filter(|_| hit.is_some() || off.is_some_and(|off| off <= TARGET_CONE_DEGREES));
    Some(Shot {
        round: fact.round,
        order: fired.order,
        tick: fact.tick,
        shooter: fact.shooter,
        class: fired.gun.class,
        eye,
        aim,
        speed: ticks.velocity_x[row].hypot(ticks.velocity_y[row]),
        top_speed: fired.gun.top_speed(scoped(ticks, row)),
        airborne: ticks.airborne[row],
        spray: 0,
        target,
        off: off.filter(|_| target.is_some()),
        hit,
    })
}

fn eye_and_aim(ticks: &RoundTicks, row: usize, fact: &ShotFact) -> (Spot, Aim) {
    match fact.bullet {
        Some(bullet) => (
            Spot {
                x: bullet.x,
                y: bullet.y,
                z: bullet.z,
            },
            Aim {
                pitch: bullet.pitch,
                yaw: bullet.yaw,
            },
        ),
        None => (
            eye(spot_at(ticks, row), ticks.duck[row]),
            Aim {
                pitch: ticks.pitch[row],
                yaw: ticks.yaw[row],
            },
        ),
    }
}

fn scoped(ticks: &RoundTicks, row: usize) -> bool {
    let before = row
        .checked_sub(1)
        .filter(|_| !row.is_multiple_of(ticks.ticks.max(1) as usize));
    ticks.scoped[row] || before.is_some_and(|before| ticks.scoped[before])
}

pub(crate) fn spot_at(ticks: &RoundTicks, row: usize) -> Spot {
    Spot {
        x: ticks.x[row],
        y: ticks.y[row],
        z: ticks.z[row],
    }
}

fn body_at(ticks: &RoundTicks, row: usize) -> Body {
    Body {
        feet: spot_at(ticks, row),
        duck: ticks.duck[row],
    }
}

fn spray_index(earlier: &[Shot], fact: &ShotFact) -> u8 {
    let last = earlier
        .iter()
        .rev()
        .find(|shot| shot.shooter == fact.shooter);
    let in_the_same_spray = last.filter(|last| fact.tick.0 - last.tick.0 <= SPRAY_GAP_TICKS);
    in_the_same_spray.map_or(0, |last| last.spray.saturating_add(1))
}

fn hit(input: &AimRound<'_>, fact: &ShotFact) -> Option<Hit> {
    let team = team_of(input.teams, fact.shooter);
    let first = input.damages.partition_point(|hit| hit.tick < fact.tick);
    let same_tick = input.damages.get(first..)?.iter();
    let mut landed = same_tick
        .take_while(|hit| hit.tick == fact.tick)
        .filter(|hit| hit.attacker == Some(fact.shooter) && input.guns.gun(&hit.weapon).is_some())
        .filter(|hit| team_of(input.teams, hit.victim) != team);
    let first_hit = landed.next()?;
    let more = landed.filter(|hit| hit.victim == first_hit.victim);
    Some(Hit {
        victim: first_hit.victim,
        head: first_hit.hit_group == HEAD_HIT_GROUP,
        damage: first_hit.health_damage + more.map(|hit| hit.health_damage).sum::<u16>(),
    })
}

const HEAD_HIT_GROUP: &str = "head";

fn nearest_enemy(input: &AimRound<'_>, fact: &ShotFact, from: (Spot, Aim)) -> Option<PlayerSlot> {
    let ticks = input.ticks;
    let team = team_of(input.teams, fact.shooter);
    let (eye, aim) = from;
    let off = |enemy: PlayerSlot| {
        let row = ticks.row(enemy, fact.tick)?;
        let is_a_living_enemy = ticks.alive[row] && team_of(input.teams, enemy) != team;
        is_a_living_enemy.then(|| angle_off_body(aim, eye, body_at(ticks, row)))
    };
    let enemies = (0..ticks.players).map(PlayerSlot);
    enemies
        .filter_map(|enemy| Some((enemy, off(enemy)?)))
        .min_by(|one, other| one.1.total_cmp(&other.1))
        .map(|(enemy, _)| enemy)
}
