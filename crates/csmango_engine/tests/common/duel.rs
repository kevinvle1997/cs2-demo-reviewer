//! One round with one fight in it, written out by hand: player 1 sprays
//! three AK bullets at player 3, lands the second, and dies to their AWP.
//!
//! Player 1 stands at the origin and player 3 stands 500 units along the
//! x axis, looking back. Players 2 and 4 stand far off and look away.
//! Player 1 looks 30 degrees to the side until tick 140, has player 3 on
//! the radar from then on, and runs at 100 units a second until tick 152.

use csmango_engine::{
    Bullet, DecodedDamage, DecodedDemo, DecodedEvents, DecodedKill, DecodedPlayer, DecodedShot,
    DemoHeader, GameBuild, Keys, Presence, ProjectileSamples, RoundEventKind, Side, SteamId, Tick,
    TickSample, TickSamples,
};

use super::{end, event};

pub(crate) const SEEN_FROM: i32 = 140;
pub(crate) const FIRST_SHOT: i32 = 150;
pub(crate) const DEATH: i32 = 170;

fn sample(tick: i32, steam_id: u8) -> TickSample {
    let (position, yaw) = match steam_id {
        1 => ([0.0, 0.0, 0.0], if tick < SEEN_FROM { 30.0 } else { 0.0 }),
        2 => ([0.0, 2000.0, 0.0], 90.0),
        3 => ([500.0, 0.0, 0.0], 180.0),
        _ => ([500.0, -2000.0, 0.0], 270.0),
    };
    let runs = steam_id == 1 && tick < FIRST_SHOT + 2;
    TickSample {
        tick: Tick(tick),
        steam_id: u64::from(steam_id),
        position,
        yaw,
        velocity: if runs { [100.0, 0.0, 0.0] } else { [0.0; 3] },
        health: 100,
        alive: steam_id != 1 || tick < DEATH,
        presence: if steam_id <= 2 {
            Presence::T
        } else {
            Presence::Ct
        },
        // The AWP's scope drops in the tick of its shot.
        scoped: steam_id == 3 && (160..DEATH).contains(&tick),
        keys: if runs { Keys::FORWARD } else { 0 },
        spotted_by: u32::from(steam_id == 3 && tick >= SEEN_FROM),
        ..TickSample::default()
    }
}

fn samples() -> TickSamples {
    let mut samples = TickSamples {
        spotters: vec![SteamId(1)],
        ..TickSamples::default()
    };
    for tick in 1..=220 {
        for steam_id in 1..=4 {
            samples.push(&sample(tick, steam_id));
        }
    }
    samples
}

fn shot(tick: i32, shooter: u64, weapon: &str) -> DecodedShot {
    DecodedShot {
        tick: Tick(tick),
        shooter: SteamId(shooter),
        weapon: weapon.to_owned(),
        bullet: None,
    }
}

fn damage(tick: i32, pair: (u64, u64), weapon: &str) -> DecodedDamage {
    DecodedDamage {
        tick: Tick(tick),
        victim: SteamId(pair.1),
        attacker: Some(SteamId(pair.0)),
        weapon: weapon.to_owned(),
        health_damage: 27,
        armor_damage: 0,
        hit_group: "chest".to_owned(),
        health_left: 73,
    }
}

/// The third AK bullet leaves 2 degrees to the right of the first and 1
/// degree below it, as the demo tells it.
fn third_bullet() -> DecodedShot {
    DecodedShot {
        bullet: Some(Bullet {
            x: 0.0,
            y: 0.0,
            z: 64.06,
            pitch: 1.0,
            yaw: -2.0,
            inaccuracy: 0.0,
            recoil_index: 2.0,
        }),
        ..shot(FIRST_SHOT + 8, 1, "weapon_ak47")
    }
}

fn events() -> DecodedEvents {
    DecodedEvents {
        shots: vec![
            shot(FIRST_SHOT, 1, "weapon_ak47"),
            shot(FIRST_SHOT + 4, 1, "weapon_ak47"),
            third_bullet(),
            shot(DEATH, 3, "weapon_awp"),
        ],
        damages: vec![
            damage(FIRST_SHOT + 4, (1, 3), "ak47"),
            damage(DEATH, (3, 1), "awp"),
        ],
        ..DecodedEvents::default()
    }
}

pub(crate) fn duel_demo() -> DecodedDemo {
    DecodedDemo {
        header: DemoHeader {
            map: "de_mirage".to_owned(),
            game_build: GameBuild(14169),
        },
        players: (1..=4)
            .map(|steam_id| DecodedPlayer {
                steam_id: SteamId(steam_id),
                name: format!("player {steam_id}"),
            })
            .collect(),
        round_events: vec![
            event(10, 0, RoundEventKind::Start),
            event(20, 0, RoundEventKind::FreezeEnd),
            event(190, 1, end(Side::Ct)),
            event(200, 1, RoundEventKind::OfficiallyEnded),
        ],
        kills: vec![DecodedKill {
            tick: Tick(DEATH),
            victim: SteamId(1),
            attacker: Some(SteamId(3)),
            assister: None,
            weapon: "awp".to_owned(),
            headshot: false,
            flash_assist: false,
        }],
        samples: samples(),
        events: events(),
        projectiles: ProjectileSamples::default(),
    }
}
