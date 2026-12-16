//! A small demo written out by hand, shared by the tests that need one.
#![allow(
    dead_code,
    reason = "each test file uses its own share of these builders"
)]

pub(crate) mod duel;
pub(crate) mod store;

use csmango_engine::{
    BombMoment, Bullet, DecodedBlind, DecodedBombEvent, DecodedDamage, DecodedDemo, DecodedEvents,
    DecodedGrenadeEvent, DecodedKill, DecodedPlayer, DecodedPurchase, DecodedShot, DemoDriver,
    DemoHeader, DemoOutline, DriverBuild, DriverError, GameBuild, GrenadeKind, GrenadeMoment,
    MatchFacts, Presence, Problem, ProjectileSamples, Reason, RoundEvent, RoundEventKind, Side,
    SteamId, Tick, TickSample, TickSamples, demo_facts,
};

/// A demo driver that hands over a demo written out in the test.
pub(crate) struct Scripted(pub(crate) DecodedDemo);

impl DemoDriver for Scripted {
    fn build(&self) -> DriverBuild {
        DriverBuild {
            driver_version: "test",
            parser_commit: "test",
        }
    }

    fn header(&self, _demo: &[u8]) -> Result<DemoHeader, DriverError> {
        Ok(self.0.header.clone())
    }

    fn outline(&self, _demo: &[u8]) -> Result<DemoOutline, DriverError> {
        Err(DriverError {
            reason: Reason::NotADemo,
        })
    }

    fn decode(&self, _demo: &[u8]) -> Result<DecodedDemo, DriverError> {
        Ok(self.0.clone())
    }
}

pub(crate) fn facts_of(decoded: DecodedDemo) -> (Result<MatchFacts, Problem>, Vec<String>) {
    let mut diagnostics = Vec::new();
    let facts = demo_facts(b"a demo", &Scripted(decoded), &mut diagnostics);
    (facts, diagnostics)
}

pub(crate) fn event(tick: i32, rounds_played: u16, kind: RoundEventKind) -> RoundEvent {
    RoundEvent {
        tick: Tick(tick),
        rounds_played,
        kind,
    }
}

pub(crate) fn end(winner: Side) -> RoundEventKind {
    RoundEventKind::End {
        winner: Some(winner),
        reason: "t_killed".to_owned(),
    }
}

/// One round: it starts at `start`, goes live 10 ticks later and ends 30
/// ticks after that, as round `number`.
pub(crate) fn round(start: i32, number: u16) -> Vec<RoundEvent> {
    vec![
        event(start, number - 1, RoundEventKind::Start),
        event(start + 10, number - 1, RoundEventKind::FreezeEnd),
        event(start + 40, number, end(Side::Ct)),
        event(start + 50, number, RoundEventKind::OfficiallyEnded),
    ]
}

/// Players 1 and 2 on T, 3 and 4 on CT, at every tick of `ticks`. A
/// player's x is its Steam ID and its y is the tick.
pub(crate) fn samples(ticks: std::ops::RangeInclusive<i32>) -> TickSamples {
    let mut samples = TickSamples::default();
    for tick in ticks {
        for steam_id in 1..=4_u8 {
            let on_t = steam_id <= 2;
            let y = f32::from(i16::try_from(tick).expect("a small tick"));
            samples.push(&TickSample {
                tick: Tick(tick),
                steam_id: u64::from(steam_id),
                position: [f32::from(steam_id), y, 0.0],
                yaw: 90.0,
                health: 100,
                alive: true,
                presence: if on_t { Presence::T } else { Presence::Ct },
                ..TickSample::default()
            });
        }
    }
    samples
}

pub(crate) fn two_round_demo() -> DecodedDemo {
    let mut round_events = round(100, 1);
    round_events.extend(round(150, 2));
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
        round_events,
        kills: vec![kill(50, 3), kill(120, 3), kill(170, 1)],
        samples: samples(1..=220),
        events: DecodedEvents::default(),
        projectiles: ProjectileSamples::default(),
    }
}

/// The two-round demo with one of everything else that can happen, all of
/// it in round 1, which is what the stores in these tests are filled with.
pub(crate) fn eventful_demo() -> DecodedDemo {
    let mut demo = two_round_demo();
    let at = |tick: i32| Tick(tick);
    demo.events.damages.push(DecodedDamage {
        tick: at(120),
        victim: SteamId(3),
        attacker: Some(SteamId(2)),
        weapon: "ak47".to_owned(),
        health_damage: 111,
        armor_damage: 0,
        hit_group: "head".to_owned(),
        health_left: 0,
    });
    demo.events.shots.push(an_ak_shot(at(119)));
    demo.events.blinds.push(DecodedBlind {
        tick: at(116),
        victim: SteamId(3),
        attacker: Some(SteamId(1)),
        seconds: 2.5,
    });
    demo.events.purchases.push(DecodedPurchase {
        tick: at(105),
        buyer: SteamId(2),
        item: "AK-47".to_owned(),
        cost: 2700,
        sold: false,
    });
    demo.events.bomb.push(DecodedBombEvent {
        tick: at(130),
        moment: BombMoment::Planted,
        player: Some(SteamId(1)),
    });
    add_a_flash(&mut demo);
    demo
}

/// A bullet from player 2's AK, as the demo tells where it left and how.
fn an_ak_shot(tick: Tick) -> DecodedShot {
    DecodedShot {
        tick,
        shooter: SteamId(2),
        weapon: "weapon_ak47".to_owned(),
        bullet: Some(Bullet {
            x: 10.0,
            y: 20.0,
            z: 64.0,
            pitch: 1.5,
            yaw: 90.0,
            inaccuracy: 0.01,
            recoil_index: 0.0,
        }),
    }
}

/// A flash seen for four ticks, which goes off at the last of them.
fn add_a_flash(demo: &mut DecodedDemo) {
    let at = |tick: i32| Tick(tick);
    for tick in 112..=115 {
        demo.projectiles.tick.push(at(tick));
        demo.projectiles.entity.push(7);
        demo.projectiles.kind.push(GrenadeKind::Flash);
        demo.projectiles.thrower.push(SteamId(1));
        demo.projectiles.x.push(10.0);
        demo.projectiles.y.push(20.0);
        demo.projectiles.z.push(30.0);
    }
    demo.events.grenades.push(DecodedGrenadeEvent {
        tick: at(115),
        kind: GrenadeKind::Flash,
        moment: GrenadeMoment::Effect,
        entity: 7,
        thrower: Some(SteamId(1)),
        x: 10.0,
        y: 20.0,
        z: 30.0,
    });
}

pub(crate) fn kill(tick: i32, victim: u64) -> DecodedKill {
    DecodedKill {
        tick: Tick(tick),
        victim: SteamId(victim),
        attacker: Some(SteamId(2)),
        assister: None,
        weapon: "ak47".to_owned(),
        headshot: true,
        flash_assist: false,
    }
}
