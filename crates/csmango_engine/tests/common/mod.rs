//! A small demo written out by hand, shared by the tests that need one.
#![allow(
    dead_code,
    reason = "each test file uses its own share of these builders"
)]

pub(crate) mod store;

use csmango_engine::{
    DecodedDemo, DecodedKill, DecodedPlayer, DemoDriver, DemoHeader, DemoOutline, DriverBuild,
    DriverError, GameBuild, MatchFacts, Presence, Problem, Reason, RoundEvent, RoundEventKind,
    Side, SteamId, Tick, TickSamples, demo_facts,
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
            samples.tick.push(Tick(tick));
            samples.steam_id.push(SteamId(u64::from(steam_id)));
            samples.x.push(f32::from(steam_id));
            samples
                .y
                .push(f32::from(i16::try_from(tick).expect("a small tick")));
            samples.z.push(0.0);
            samples.yaw.push(90.0);
            samples.health.push(100);
            samples.alive.push(true);
            let on_t = steam_id <= 2;
            samples
                .presence
                .push(if on_t { Presence::T } else { Presence::Ct });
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
    }
}

pub(crate) fn kill(tick: i32, victim: u64) -> DecodedKill {
    DecodedKill {
        tick: Tick(tick),
        victim: SteamId(victim),
        attacker: Some(SteamId(2)),
        assister: None,
        weapon: "ak47".to_owned(),
        headshot: true,
    }
}
