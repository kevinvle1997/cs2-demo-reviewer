use std::fs;

use csmango_driver_demoparser::open_demo_driver;
use csmango_engine::{
    BombMoment, Flag, GameBuild, GrenadeKind, MatchFacts, PlayerSlot, Presence, Problem, RULES,
    RuleRun, SAME_MOMENT_TICKS, ScoreFacts, ScoreLine, Side, Site, Team, UNTUNED, demo_facts,
    demo_header, demo_outline, run_rules, scoreboard,
};

mod pinned;

use pinned::{Pinned, assert_the_rules_find_what_is_pinned};

const VALVE_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cache/valve-de_mirage-472514809.dem"
);

const VALVE_FIXTURE_RULES: &str = "fixtures/pinned/valve-de_mirage-472514809.rules.txt";

fn valve_fixture() -> Vec<u8> {
    fs::read(VALVE_FIXTURE).expect("the fixture is in fixtures/cache: run cargo xtask fixtures")
}

#[test]
fn the_parser_copy_is_of_the_commit_the_driver_stamps_a_decode_with() {
    let readme = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../third_party/demoparser/README.md"
    );
    let readme = fs::read_to_string(readme).expect("the parser copy says where it is from");
    let commit = open_demo_driver().build().parser_commit;
    assert!(
        readme.contains(&format!("Upstream commit: `{commit}`")),
        "the copy in third_party is of another commit than {commit}, which the driver writes \
         into every manifest. Change both together, and ask whether DECODE_VERSION has to rise"
    );
}

#[test]
fn a_file_that_is_not_a_demo_is_reported_as_not_a_demo() {
    let driver = open_demo_driver();
    for not_a_demo in [&b""[..], b"hello", b"HL2DEMO\0 and then some more bytes"] {
        assert_eq!(
            demo_header(not_a_demo, driver.as_ref()),
            Err(Problem::NotADemo.into()),
            "{} bytes without the CS2 demo magic are not a demo",
            not_a_demo.len()
        );
    }
}

#[test]
fn a_demo_cut_inside_its_first_bytes_is_reported_as_truncated() {
    let driver = open_demo_driver();
    let ten_bytes = b"PBDEMS2\0\x01\x02";
    assert_eq!(
        demo_outline(ten_bytes, driver.as_ref()),
        Err(Problem::DemoTruncated { bytes_read: 10 }.into()),
        "the magic alone is a demo cut after ten bytes"
    );
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_valve_matchmaking_demo_reports_its_map_build_rounds_and_players() {
    let driver = open_demo_driver();
    let demo = valve_fixture();
    let header = demo_header(&demo, driver.as_ref()).expect("the fixture's header reads");
    assert_eq!(header.map, "de_mirage", "the fixture was played on Mirage");
    assert_eq!(
        header.game_build,
        GameBuild(14169),
        "the CS2 build that wrote the fixture"
    );
    let outline = demo_outline(&demo, driver.as_ref()).expect("the fixture's outline reads");
    assert_eq!(outline.rounds, 13, "the match ended 13-0");
    assert_eq!(outline.players.len(), 10, "five players a side");
    assert!(
        outline
            .players
            .iter()
            .any(|player| player.name == "bargota22"),
        "a player the fixture's scoreboard lists, got {:?}",
        outline.players
    );
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_demo_cut_to_its_first_megabyte_is_reported_as_truncated() {
    let driver = open_demo_driver();
    let demo = valve_fixture();
    let first_megabyte = &demo[..1024 * 1024];
    let cut_after_a_megabyte = Err(Problem::DemoTruncated {
        bytes_read: 1024 * 1024,
    }
    .into());
    assert_eq!(
        demo_header(first_megabyte, driver.as_ref()).map(|_| ()),
        cut_after_a_megabyte,
        "the header pass says the download was cut and does not crash"
    );
    assert_eq!(
        demo_outline(first_megabyte, driver.as_ref()).map(|_| ()),
        cut_after_a_megabyte,
        "the outline pass says the download was cut and does not crash"
    );
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_valve_matchmaking_demo_decodes_into_facts_that_pass_every_check() {
    let driver = open_demo_driver();
    let demo = valve_fixture();
    let facts = demo_facts(&demo, driver.as_ref())
        .unwrap_or_else(|failed| panic!("the fixture decodes, got {failed:?}"));
    assert_eq!(facts.rounds.len(), 13, "the match ended 13-0");
    let won_as_t = facts.rounds.iter().filter(|round| round.winner == Side::T);
    assert_eq!(
        won_as_t.count(),
        12,
        "the winners took the first half as T and the thirteenth round as CT"
    );
    assert_eq!(facts.players.len(), 10, "five players a side");
    for team in [Team::A, Team::B] {
        let on_team = facts.players.iter().filter(|player| player.team == team);
        assert_eq!(on_team.count(), 5, "five players on team {team:?}");
    }
    let named = facts
        .players
        .iter()
        .filter(|player| !player.name.is_empty());
    assert_eq!(named.count(), 10, "every player has a name");
    assert!(
        facts.kills.len() > 60,
        "thirteen rounds have more than sixty kills, got {}",
        facts.kills.len()
    );
    assert_everyone_is_alive_when_round_one_goes_live(&facts);
    assert_the_events_of_the_match_are_all_there(&facts);
    assert_the_scoreboard_matches_the_known_one(&facts);
    assert_the_aim_facts_are_there(&facts);
    assert_the_rules_flag_what_they_flagged_before(&facts);
}

fn assert_the_aim_facts_are_there(facts: &MatchFacts) {
    let shots = &facts.events.shots;
    let with_a_bullet = shots.iter().filter(|shot| shot.bullet.is_some()).count();
    assert!(
        with_a_bullet * 2 > shots.len(),
        "most shots are from guns and each of those has its bullet: {with_a_bullet} of {}",
        shots.len()
    );
    let in_every_round =
        |held: fn(&csmango_engine::RoundTicks) -> bool| facts.ticks.iter().all(held);
    assert!(
        in_every_round(|round| round.keys.iter().any(|keys| *keys != 0)),
        "someone holds a key in every round"
    );
    let spotted_in =
        |round: &&csmango_engine::RoundTicks| round.spotted_by.iter().any(|by| *by != 0);
    let rounds_with_a_sighting = facts.ticks.iter().filter(spotted_in).count();
    assert!(
        rounds_with_a_sighting * 2 > facts.ticks.len(),
        "someone is on an enemy's radar in most rounds: {rounds_with_a_sighting} of {}",
        facts.ticks.len()
    );
    assert!(
        facts.ticks.iter().any(|round| round.duck.contains(&255)),
        "someone crouches all the way down in the match"
    );
    assert!(
        facts
            .ticks
            .iter()
            .any(|round| round.airborne.contains(&true)),
        "someone jumps in the match"
    );
}

fn assert_the_rules_flag_what_they_flagged_before(facts: &MatchFacts) {
    let found = run_rules(RULES, facts, &UNTUNED);
    assert_eq!(
        found.failed,
        Vec::<&str>::new(),
        "no rule breaks on a real match"
    );
    let pinned = Pinned {
        found: &found,
        facts,
    };
    assert_the_rules_find_what_is_pinned(VALVE_FIXTURE_RULES, &pinned);
    assert_no_verdict_could_name_two_flags(&found);
    assert_eq!(
        found,
        run_rules(RULES, facts, &UNTUNED),
        "a second run finds the same, in the same order"
    );
}

/// A verdict names the flag of its kind, player and round that lies within
/// `SAME_MOMENT_TICKS` of it, so two such flags have to lie more than
/// twice that apart.
fn assert_no_verdict_could_name_two_flags(found: &RuleRun) {
    let flagged = found.findings.iter().chain(&found.highlights);
    let mut moments: Vec<(Flag, PlayerSlot, u16, i32)> = flagged
        .map(|flag| (flag.flag, flag.player, flag.round, flag.tick.0))
        .collect();
    moments.sort_unstable();
    let within_reach_of_one = |pair: &&[(Flag, PlayerSlot, u16, i32)]| {
        let (one, other) = (pair[0], pair[1]);
        let of_one_kind = (one.0, one.1, one.2) == (other.0, other.1, other.2);
        of_one_kind && one.3.abs_diff(other.3) <= 2 * SAME_MOMENT_TICKS
    };
    let too_close: Vec<_> = moments.windows(2).filter(within_reach_of_one).collect();
    assert!(
        too_close.is_empty(),
        "one verdict could name both flags of each pair: {too_close:?}"
    );
}

fn assert_the_scoreboard_matches_the_known_one(facts: &MatchFacts) {
    let lines = scoreboard(ScoreFacts {
        players: &facts.players,
        rounds: &facts.rounds,
        kills: &facts.kills,
        damages: &facts.events.damages,
    });
    let line_of = |name: &str| {
        let player = facts.players.iter().find(|player| player.name == name);
        let player = player.unwrap_or_else(|| panic!("{name} played the match"));
        &lines[usize::from(player.slot.0)]
    };
    let top = line_of("organner.pl free trial");
    assert_eq!(
        counts(top),
        (27, 0, 2, 11),
        "the top scorer's line, as csstats has it: leaving the server once the match was won is no death"
    );
    let adr = format!("{:.1}", top.adr());
    assert_eq!(adr, "183.2", "the top scorer's damage a round");
    let bottom = line_of("bargota22");
    assert_eq!(counts(bottom), (4, 13, 0, 1), "a losing player's line");
    assert_eq!(bottom.kast_rounds, 3, "three of thirteen rounds: 23.1%");
}

fn counts(line: &ScoreLine) -> (u16, u16, u16, u16) {
    (line.kills, line.deaths, line.assists, line.headshots)
}

fn assert_the_events_of_the_match_are_all_there(facts: &MatchFacts) {
    let events = &facts.events;
    let went_off = |kind: GrenadeKind| {
        let of_kind = events
            .grenades
            .iter()
            .filter(|grenade| grenade.kind == kind);
        of_kind.filter(|grenade| grenade.effect.is_some()).count()
    };
    assert_eq!(
        [
            GrenadeKind::Flash,
            GrenadeKind::He,
            GrenadeKind::Smoke,
            GrenadeKind::Fire
        ]
        .map(went_off),
        [9, 31, 5, 17],
        "every grenade the demo reports going off is one grenade with a flight"
    );
    let with_a_flight = events
        .grenades
        .iter()
        .filter(|grenade| grenade.path_rows > 1);
    assert_eq!(
        with_a_flight.count(),
        events.grenades.len(),
        "each was seen in the air"
    );
    let thrown_by_someone = events
        .grenades
        .iter()
        .all(|grenade| grenade.thrower.is_some());
    assert!(thrown_by_someone, "and each has its thrower");
    assert_the_other_events_are_all_there(facts);
    assert_every_round_has_purchases(facts);
}

fn assert_the_other_events_are_all_there(facts: &MatchFacts) {
    let events = &facts.events;
    assert_eq!(
        (
            events.damages.len(),
            events.shots.len(),
            events.blinds.len()
        ),
        (209, 393, 17),
        "hits, uses of a weapon and blinds inside the thirteen rounds"
    );
    let planted_at_a = events
        .bomb
        .iter()
        .filter(|event| event.moment == BombMoment::Planted && event.site == Some(Site::A));
    assert_eq!(
        planted_at_a.count(),
        2,
        "both plants of the match were on A"
    );
    let full_lineups = facts
        .rounds
        .iter()
        .all(|round| round.lineup == 0b11_1111_1111);
    assert!(full_lineups, "all ten play every round");
    let ak = facts.names.iter().any(|name| name == "AK-47");
    let site = facts.names.iter().any(|name| name == "BombsiteA");
    assert!(
        ak && site,
        "weapon and place names are kept: {:?}",
        facts.names
    );
}

fn assert_every_round_has_purchases(facts: &MatchFacts) {
    let events = &facts.events;
    for round in &facts.rounds {
        let bought = events
            .purchases
            .iter()
            .filter(|purchase| purchase.round == round.number);
        assert!(
            bought.count() > 0,
            "something is bought in round {}",
            round.number
        );
    }
}

fn assert_everyone_is_alive_when_round_one_goes_live(facts: &MatchFacts) {
    let first = &facts.ticks[0];
    let freeze_end = facts.rounds[0].freeze_end;
    for slot in 0..10 {
        let row = first
            .row(PlayerSlot(slot), freeze_end)
            .expect("round 1 holds its own freeze end");
        assert_ne!(
            first.presence[row],
            Presence::Absent,
            "player {slot} is in the game when round 1 goes live"
        );
        assert!(first.alive[row], "player {slot} is alive at freeze end");
        assert_eq!(first.health[row], 100, "player {slot} has full health");
    }
}
