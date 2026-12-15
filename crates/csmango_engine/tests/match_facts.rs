mod common;

use common::{end, event, facts_of, kill, round, samples, two_round_demo};
use csmango_engine::{
    DecodedDemo, PlayerSlot, Presence, Problem, RoundEventKind, Score, Side, SteamId, Team, Tick,
    TickSample, TickSamples, score,
};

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

/// Round 2 is played with the sides swapped.
fn swap_sides_from_round_two(demo: &mut DecodedDemo) {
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
}

#[test]
fn a_round_knows_which_team_plays_t_and_the_score_follows_the_teams_through_the_swap() {
    let mut demo = two_round_demo();
    swap_sides_from_round_two(&mut demo);
    let facts = facts_of(demo).0.expect("the demo is sound");
    let t_teams: Vec<Team> = facts.rounds.iter().map(|round| round.t_team).collect();
    assert_eq!(
        t_teams,
        [Team::A, Team::B],
        "team A starts on T and team B plays it after the swap"
    );
    assert_eq!(
        facts.rounds[1].side_of(Team::A),
        Side::Ct,
        "team A is on CT in round 2"
    );
    let expected = Score {
        team_a: 1,
        team_b: 1,
    };
    assert_eq!(
        score(&facts.rounds),
        expected,
        "CT wins both rounds, and each team played CT once"
    );
}

#[test]
fn a_player_who_joins_after_the_half_swap_lands_on_the_right_team() {
    let mut demo = two_round_demo();
    // Steam ID 9 joins the CT side, which is team A's after the swap.
    swap_sides_from_round_two(&mut demo);
    let late = samples(170..=220);
    for row in (0..late.tick.len()).step_by(4) {
        demo.samples.push(&TickSample {
            tick: late.tick[row],
            steam_id: 9,
            position: [9.0, 0.0, 0.0],
            health: 100,
            alive: true,
            presence: Presence::Ct,
            ..TickSample::default()
        });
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
    let mut sorted = TickSamples {
        names: samples.names.clone(),
        ..TickSamples::default()
    };
    for row in order {
        sorted.push(&samples.sample(row));
    }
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
fn what_happens_in_a_round_that_is_played_again_belongs_to_no_round() {
    let mut demo = two_round_demo();
    demo.round_events = round(100, 1);
    // Round 2 starts at tick 150, is stopped, and starts again at 170.
    demo.round_events.push(event(150, 1, RoundEventKind::Start));
    demo.round_events.extend(round(170, 2));
    demo.kills = vec![kill(120, 3), kill(160, 3), kill(180, 1)];
    let facts = facts_of(demo).0.expect("the demo is sound");
    assert_eq!(
        (facts.rounds[0].last, facts.rounds[1].start),
        (Tick(149), Tick(170)),
        "round 1 stops where the stopped round began"
    );
    let kills: Vec<(u16, i32)> = facts
        .kills
        .iter()
        .map(|kill| (kill.round, kill.tick.0))
        .collect();
    assert_eq!(
        kills,
        [(1, 120), (2, 180)],
        "the kill in the stopped round is in neither round"
    );
    assert_eq!(
        facts.ticks[0].ticks, 50,
        "and round 1 holds none of the stopped round's ticks"
    );
}

#[test]
fn an_angle_that_is_not_a_number_fails_the_gate() {
    let mut demo = two_round_demo();
    demo.samples.yaw[500] = f32::NAN;
    let (facts, diagnostics) = facts_of(demo);
    assert_eq!(
        facts,
        Err(Problem::DemoFailedChecks),
        "an angle that is no number is a decoding error"
    );
    assert_eq!(
        diagnostics,
        ["the gate's check failed: NumberNotFinite"],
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
