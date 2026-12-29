#![allow(
    dead_code,
    reason = "each test file uses its own share of these builders"
)]

pub(crate) mod duel;
pub(crate) mod store;

use std::path::PathBuf;

use csmango_engine::{
    BombMoment, Bullet, DecodedBlind, DecodedBombEvent, DecodedDamage, DecodedDemo, DecodedEvents,
    DecodedGrenadeEvent, DecodedKill, DecodedPlayer, DecodedPurchase, DecodedShot, DemoDriver,
    DemoHeader, DemoOutline, DriverBuild, DriverError, Failed, GameBuild, GrenadeKind,
    GrenadeMoment, JobId, JobOrigin, JobRow, JobState, MatchFacts, PcNow, Presence,
    ProjectileSamples, Reason, RoundEvent, RoundEventKind, RunConditions, ScreenPos, Side, SteamId,
    Tick, TickSample, TickSamples, ViewTransform, demo_facts,
};

/// A demo driver that hands over this demo, stamped with this driver version.
pub(crate) struct Scripted(pub(crate) DecodedDemo, pub(crate) &'static str);

impl DemoDriver for Scripted {
    fn build(&self) -> DriverBuild {
        DriverBuild {
            driver_version: self.1,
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

pub(crate) fn facts_of(decoded: DecodedDemo) -> Result<MatchFacts, Failed> {
    demo_facts(b"a demo", &Scripted(decoded, "test"))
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

pub(crate) fn round(start: i32, number: u16) -> Vec<RoundEvent> {
    vec![
        event(start, number - 1, RoundEventKind::Start),
        event(start + 10, number - 1, RoundEventKind::FreezeEnd),
        event(start + 40, number, end(Side::Ct)),
        event(start + 50, number, RoundEventKind::OfficiallyEnded),
    ]
}

pub(crate) fn samples(ticks: std::ops::RangeInclusive<i32>) -> TickSamples {
    let mut samples = TickSamples::default();
    for tick in ticks {
        for steam_id in 1..=4_u8 {
            samples.push(&sample_at(tick, steam_id));
        }
    }
    samples
}

pub(crate) fn sample_at(tick: i32, steam_id: u8) -> TickSample {
    let on_t = steam_id <= 2;
    let y = f32::from(i16::try_from(tick).expect("a small tick"));
    TickSample {
        tick: Tick(tick),
        steam_id: u64::from(steam_id),
        position: [f32::from(steam_id), y, 0.0],
        yaw: 90.0,
        health: 100,
        alive: true,
        presence: if on_t { Presence::T } else { Presence::Ct },
        ..TickSample::default()
    }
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
        victim: SteamId(4),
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
    demo.events.bomb.push(bomb(130, BombMoment::Planted, 1));
    add_a_flash(&mut demo);
    demo
}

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

pub(crate) fn add_a_flash(demo: &mut DecodedDemo) {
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

pub(crate) fn bomb(tick: i32, moment: BombMoment, player: u64) -> DecodedBombEvent {
    DecodedBombEvent {
        tick: Tick(tick),
        moment,
        player: Some(SteamId(player)),
    }
}

pub(crate) fn close(one: f32, other: f32) -> bool {
    (one - other).abs() < 0.01
}

pub(crate) const UNMOVED: ViewTransform = ViewTransform {
    scale: 1.0,
    shift: ScreenPos { x: 0.0, y: 0.0 },
};

pub(crate) fn job(id: u64, state: JobState) -> JobRow {
    JobRow {
        id: JobId(id),
        demo: PathBuf::from(format!("demo-{id}.dem")),
        state,
        origin: JobOrigin::Handed,
    }
}

/// A PC with CS2 closed, at a fixed time, in this version of the app.
pub(crate) const FREE: RunConditions<'static> = RunConditions {
    pc: PcNow {
        game_running: false,
        steam_running: false,
        idle: None,
        full_screen: false,
    },
    now_ms: 1_000_000,
    app_version: "0.1.0",
    import_while_playing: false,
};

/// The same PC with CS2 open.
pub(crate) const PLAYING: RunConditions<'static> = RunConditions {
    pc: PcNow {
        game_running: true,
        ..FREE.pc
    },
    ..FREE
};
