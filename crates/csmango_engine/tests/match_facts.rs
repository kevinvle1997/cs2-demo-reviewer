use csmango_engine::{
    DecodedDemo, DecodedKill, DecodedPlayer, DemoDriver, DemoHeader, DemoOutline, DriverBuild,
    DriverError, GameBuild, MatchFacts, PlayerSlot, Presence, Problem, Reason, RoundEvent,
    RoundEventKind, Side, SteamId, Team, Tick, TickSamples, demo_facts,
};

/// A demo driver that hands over a demo written out in the test.
struct Scripted(DecodedDemo);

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

fn facts_of(decoded: DecodedDemo) -> (Result<MatchFacts, Problem>, Vec<String>) {
    let mut diagnostics = Vec::new();
    let facts = demo_facts(b"a demo", &Scripted(decoded), &mut diagnostics);
    (facts, diagnostics)
}

fn event(tick: i32, rounds_played: u16, kind: RoundEventKind) -> RoundEvent {
    RoundEvent {
        tick: Tick(tick),
        rounds_played,
        kind,
    }
}

fn end(winner: Side) -> RoundEventKind {
    RoundEventKind::End {
        winner: Some(winner),
        reason: "t_killed".to_owned(),
    }
}

/// One round: it starts at `start`, goes live 10 ticks later and ends 30
/// ticks after that, as round `number`.
fn round(start: i32, number: u16) -> Vec<RoundEvent> {
    vec![
        event(start, number - 1, RoundEventKind::Start),
        event(start + 10, number - 1, RoundEventKind::FreezeEnd),
        event(start + 40, number, end(Side::Ct)),
        event(start + 50, number, RoundEventKind::OfficiallyEnded),
    ]
}

/// Players 1 and 2 on T, 3 and 4 on CT, at every tick of `ticks`. A
/// player's x is its Steam ID and its y is the tick.
fn samples(ticks: std::ops::RangeInclusive<i32>) -> TickSamples {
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

fn two_round_demo() -> DecodedDemo {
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

fn kill(tick: i32, victim: u64) -> DecodedKill {
    DecodedKill {
        tick: Tick(tick),
        victim: SteamId(victim),
        attacker: Some(SteamId(2)),
        assister: None,
        weapon: "ak47".to_owned(),
        headshot: true,
    }
}

#[test]
fn rounds_run_from_their_start_to_the_tick_before_the_next_one() {
    let facts = facts_of(two_round_demo()).0.expect("the demo is sound");
    let spans: Vec<(u16, i32, i32, i32, i32)> = facts
        .rounds
        .iter()
        .map(|round| {
            (
                round.number,
                round.start.0,
                round.freeze_end.0,
                round.end.0,
                round.last.0,
            )
        })
        .collect();
    assert_eq!(
        spans,
        [(1, 100, 110, 140, 149), (2, 150, 160, 190, 200)],
        "round 1 lasts until round 2 starts, and the final round until it officially ends"
    );
}

#[test]
fn the_side_that_starts_on_t_is_team_a_and_slots_follow_team_then_steam_id() {
    let facts = facts_of(two_round_demo()).0.expect("the demo is sound");
    let roster: Vec<(u8, u64, Team, &str)> = facts
        .players
        .iter()
        .map(|player| {
            (
                player.slot.0,
                player.steam_id.0,
                player.team,
                player.name.as_str(),
            )
        })
        .collect();
    assert_eq!(
        roster,
        [
            (0, 1, Team::A, "player 1"),
            (1, 2, Team::A, "player 2"),
            (2, 3, Team::B, "player 3"),
            (3, 4, Team::B, "player 4"),
        ],
        "players 1 and 2 start on T"
    );
}

#[test]
fn a_sample_is_found_by_its_slot_and_tick_alone() {
    let facts = facts_of(two_round_demo()).0.expect("the demo is sound");
    let round_two = &facts.ticks[1];
    assert_eq!(
        (round_two.first, round_two.ticks, round_two.players),
        (Tick(150), 51, 4),
        "round 2 holds ticks 150 to 200 for four players"
    );
    let row = round_two
        .row(PlayerSlot(2), Tick(175))
        .expect("tick 175 is in round 2");
    assert_eq!(
        (round_two.x[row], round_two.y[row], round_two.presence[row]),
        (3.0, 175.0, Presence::Ct),
        "slot 2 is Steam ID 3, on CT, at tick 175"
    );
    assert_eq!(
        round_two.row(PlayerSlot(0), Tick(149)),
        None,
        "tick 149 belongs to round 1"
    );
}

#[test]
fn a_kill_carries_its_round_and_slots_and_a_warm_up_kill_is_left_out() {
    let facts = facts_of(two_round_demo()).0.expect("the demo is sound");
    let kills: Vec<(u16, i32, u8, Option<u8>)> = facts
        .kills
        .iter()
        .map(|kill| {
            (
                kill.round,
                kill.tick.0,
                kill.victim.0,
                kill.attacker.map(|slot| slot.0),
            )
        })
        .collect();
    assert_eq!(
        kills,
        [(1, 120, 2, Some(1)), (2, 170, 0, Some(1))],
        "the kill at tick 50 was before round 1"
    );
}

#[test]
fn a_restart_replays_a_round_and_the_later_one_counts() {
    let mut demo = two_round_demo();
    demo.round_events = round(10, 1);
    demo.round_events.extend(round(100, 1));
    demo.round_events.extend(round(150, 2));
    let facts = facts_of(demo).0.expect("the demo is sound");
    let starts: Vec<i32> = facts.rounds.iter().map(|round| round.start.0).collect();
    assert_eq!(
        starts,
        [100, 150],
        "the first round 1 was wiped by the restart"
    );
}

#[test]
fn a_knife_round_and_a_repeated_round_end_are_not_rounds() {
    let mut demo = two_round_demo();
    let mut events = vec![
        event(20, 0, RoundEventKind::Start),
        event(30, 0, RoundEventKind::FreezeEnd),
        event(60, 0, end(Side::T)),
    ];
    events.extend(round(100, 1));
    events.push(event(145, 1, end(Side::Ct)));
    events.extend(round(150, 2));
    demo.round_events = events;
    let facts = facts_of(demo).0.expect("the demo is sound");
    let numbers: Vec<u16> = facts.rounds.iter().map(|round| round.number).collect();
    assert_eq!(numbers, [1, 2], "two scored rounds");
}

#[test]
fn a_player_who_joins_after_the_half_swap_lands_on_the_right_team() {
    let mut demo = two_round_demo();
    // Round 2 is played with sides swapped, and Steam ID 9 joins the CT side,
    // which is now team A's.
    for row in 0..demo.samples.tick.len() {
        let swapped = demo.samples.tick[row] >= Tick(150);
        if swapped {
            demo.samples.presence[row] = match demo.samples.presence[row] {
                Presence::T => Presence::Ct,
                Presence::Ct => Presence::T,
                Presence::Absent => Presence::Absent,
            };
        }
    }
    let late = samples(170..=220);
    for row in (0..late.tick.len()).step_by(4) {
        demo.samples.tick.push(late.tick[row]);
        demo.samples.steam_id.push(SteamId(9));
        demo.samples.x.push(9.0);
        demo.samples.y.push(0.0);
        demo.samples.z.push(0.0);
        demo.samples.yaw.push(0.0);
        demo.samples.health.push(100);
        demo.samples.alive.push(true);
        demo.samples.presence.push(Presence::Ct);
    }
    sort_by_tick(&mut demo.samples);
    let facts = facts_of(demo).0.expect("the demo is sound");
    let joined = facts
        .players
        .iter()
        .find(|player| player.steam_id == SteamId(9))
        .expect("Steam ID 9 played");
    assert_eq!(
        joined.team,
        Team::A,
        "team A is on CT after the swap, and that is the side the player joined"
    );
}

fn sort_by_tick(samples: &mut TickSamples) {
    let mut order: Vec<usize> = (0..samples.tick.len()).collect();
    order.sort_by_key(|row| samples.tick[*row]);
    let sorted = TickSamples {
        tick: order.iter().map(|row| samples.tick[*row]).collect(),
        steam_id: order.iter().map(|row| samples.steam_id[*row]).collect(),
        x: order.iter().map(|row| samples.x[*row]).collect(),
        y: order.iter().map(|row| samples.y[*row]).collect(),
        z: order.iter().map(|row| samples.z[*row]).collect(),
        yaw: order.iter().map(|row| samples.yaw[*row]).collect(),
        health: order.iter().map(|row| samples.health[*row]).collect(),
        alive: order.iter().map(|row| samples.alive[*row]).collect(),
        presence: order.iter().map(|row| samples.presence[*row]).collect(),
    };
    *samples = sorted;
}

#[test]
fn a_demo_with_no_scored_round_fails_the_gate_and_says_which_check() {
    let mut demo = two_round_demo();
    demo.round_events.clear();
    let (facts, diagnostics) = facts_of(demo);
    assert_eq!(
        facts,
        Err(Problem::DemoFailedChecks),
        "nothing is stored for a demo with no rounds"
    );
    assert_eq!(
        diagnostics,
        ["the gate's check failed: NoScoredRounds"],
        "the failed check is kept beside the job"
    );
}

#[test]
fn a_position_outside_any_map_fails_the_gate() {
    let mut demo = two_round_demo();
    demo.samples.x[500] = 1.0e9;
    let (facts, diagnostics) = facts_of(demo);
    assert_eq!(
        facts,
        Err(Problem::DemoFailedChecks),
        "a wild coordinate is a decoding error"
    );
    assert_eq!(
        diagnostics,
        ["the gate's check failed: PositionOutsideWorld"],
        "the failed check is kept beside the job"
    );
}

#[test]
fn six_players_on_one_team_fail_the_gate() {
    let mut demo = two_round_demo();
    for steam_id in 10..=13_u64 {
        demo.samples.tick.push(Tick(220));
        demo.samples.steam_id.push(SteamId(steam_id));
        demo.samples.x.push(0.0);
        demo.samples.y.push(0.0);
        demo.samples.z.push(0.0);
        demo.samples.yaw.push(0.0);
        demo.samples.health.push(100);
        demo.samples.alive.push(true);
        demo.samples.presence.push(Presence::T);
    }
    let (facts, diagnostics) = facts_of(demo);
    assert_eq!(
        facts,
        Err(Problem::DemoFailedChecks),
        "two starters and four more on T is six"
    );
    assert_eq!(
        diagnostics,
        ["the gate's check failed: RosterDoesNotFit"],
        "the failed check is kept beside the job"
    );
}
