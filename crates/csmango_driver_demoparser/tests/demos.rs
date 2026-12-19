use std::fs;

use csmango_driver_demoparser::open_demo_driver;
use csmango_engine::{
    BombMoment, DemoDriver, Flag, GameBuild, GrenadeKind, MatchFacts, PlayerSlot, Presence,
    Problem, RULES, ScoreFacts, ScoreLine, Side, Site, Team, UNTUNED, demo_facts, demo_header,
    demo_outline, run_rules, scoreboard,
};

const VALVE_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cache/valve-de_mirage-472514809.dem"
);

fn driver() -> Box<dyn DemoDriver> {
    open_demo_driver().expect("the demo driver opens without a file")
}

fn valve_fixture() -> Vec<u8> {
    fs::read(VALVE_FIXTURE).expect("the fixture is in fixtures/cache: run cargo xtask fixtures")
}

#[test]
fn a_file_that_is_not_a_demo_is_reported_as_not_a_demo() {
    let driver = driver();
    for not_a_demo in [&b""[..], b"hello", b"HL2DEMO\0 and then some more bytes"] {
        assert_eq!(
            demo_header(not_a_demo, driver.as_ref(), &mut Vec::new()),
            Err(Problem::NotADemo),
            "{} bytes without the CS2 demo magic are not a demo",
            not_a_demo.len()
        );
    }
}

#[test]
fn a_demo_cut_inside_its_first_bytes_is_reported_as_truncated() {
    let driver = driver();
    let ten_bytes = b"PBDEMS2\0\x01\x02";
    assert_eq!(
        demo_outline(ten_bytes, driver.as_ref(), &mut Vec::new()),
        Err(Problem::DemoTruncated { bytes_read: 10 }),
        "the magic alone is a demo cut after ten bytes"
    );
}

#[test]
fn the_driver_build_names_the_vendored_parser_commit() {
    let build = driver().build();
    assert_eq!(
        build.parser_commit.len(),
        40,
        "a full git commit hash, got {}",
        build.parser_commit
    );
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_valve_matchmaking_demo_reports_its_map_build_rounds_and_players() {
    let driver = driver();
    let demo = valve_fixture();
    let mut diagnostics = Vec::new();
    let header =
        demo_header(&demo, driver.as_ref(), &mut diagnostics).expect("the fixture's header reads");
    assert_eq!(header.map, "de_mirage", "the fixture was played on Mirage");
    assert_eq!(
        header.game_build,
        GameBuild(14169),
        "the CS2 build that wrote the fixture"
    );
    let outline = demo_outline(&demo, driver.as_ref(), &mut diagnostics)
        .expect("the fixture's outline reads");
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
    assert!(diagnostics.is_empty(), "nothing unexpected happened");
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_demo_cut_to_its_first_megabyte_is_reported_as_truncated() {
    let driver = driver();
    let demo = valve_fixture();
    let first_megabyte = &demo[..1024 * 1024];
    let cut_after_a_megabyte = Err(Problem::DemoTruncated {
        bytes_read: 1024 * 1024,
    });
    assert_eq!(
        demo_header(first_megabyte, driver.as_ref(), &mut Vec::new()).map(|_| ()),
        cut_after_a_megabyte,
        "the header pass says the download was cut and does not crash"
    );
    assert_eq!(
        demo_outline(first_megabyte, driver.as_ref(), &mut Vec::new()).map(|_| ()),
        cut_after_a_megabyte,
        "the outline pass says the download was cut and does not crash"
    );
}

#[test]
#[ignore = "needs fixture demos: run cargo xtask fixtures"]
fn a_valve_matchmaking_demo_decodes_into_facts_that_pass_every_check() {
    let driver = driver();
    let demo = valve_fixture();
    let mut diagnostics = Vec::new();
    let facts = demo_facts(&demo, driver.as_ref(), &mut diagnostics)
        .unwrap_or_else(|problem| panic!("the fixture decodes, got {problem:?} {diagnostics:?}"));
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

/// What the aim view is built from: where each bullet left and how, the
/// keys held, who crouched, and who had whom on the radar.
fn assert_the_aim_facts_are_there(facts: &MatchFacts) {
    let shots = &facts.events.shots;
    let with_a_bullet = shots.iter().filter(|shot| shot.bullet.is_some()).count();
    assert!(
        with_a_bullet * 2 > shots.len(),
        "most shots are from guns and each of those has its bullet: {with_a_bullet} of {}",
        shots.len()
    );
    let any = |held: fn(&csmango_engine::RoundTicks) -> bool| facts.ticks.iter().all(held);
    assert!(
        any(|round| round.keys.iter().any(|keys| *keys != 0)),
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

/// Not ground truth: what the rules flag in this match at their
/// default thresholds, pinned so that a change to a rule, to the model or
/// to the decode that moves a flag has to say so here.
fn assert_the_rules_flag_what_they_flagged_before(facts: &MatchFacts) {
    let found = run_rules(RULES, facts, &UNTUNED);
    assert_eq!(
        found.failed,
        Vec::<&str>::new(),
        "no rule breaks on a real match"
    );
    let count = |flag: Flag| {
        let of_kind = found.findings.iter().filter(|finding| finding.flag == flag);
        of_kind.count()
    };
    assert_eq!(
        [
            count(Flag::UntradedDeathIsolated),
            count(Flag::UntradedDeathTeammateClose),
            count(Flag::TeamFlash),
            count(Flag::TeamFlashDeath),
            count(Flag::FlashNoEffect),
            count(Flag::HeNoEffect),
            count(Flag::RepeatedDeathSpot),
            count(Flag::ShotWhileMoving),
            count(Flag::SprayDrift),
            count(Flag::CrosshairFar),
            count(Flag::WhiffedDuel),
            count(Flag::DiedFlashed),
            count(Flag::DiedWithUtility),
            count(Flag::ForcedAlone),
            count(Flag::RifleWithoutArmor),
            count(Flag::DefuseTooLate),
            count(Flag::LostOnTime),
            count(Flag::DiedGrenadeOut),
        ],
        [14, 34, 3, 0, 5, 11, 5, 4, 2, 19, 2, 4, 9, 10, 7, 0, 0, 3],
        "the flags of the match, by kind"
    );
    assert_eq!(
        found,
        run_rules(RULES, facts, &UNTUNED),
        "a second run finds the same, in the same order"
    );
}

/// The numbers the awpy fixtures list for this match, from csstats.gg.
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
    assert_eq!(counts(top), (27, 1, 2, 11), "the top scorer's line");
    let adr = format!("{:.1}", top.adr());
    assert_eq!(adr, "183.2", "the top scorer's damage a round");
    let bottom = line_of("bargota22");
    assert_eq!(counts(bottom), (4, 13, 0, 1), "a losing player's line");
    assert_eq!(bottom.kast_rounds, 3, "three of thirteen rounds: 23.1%");
}

/// Kills, deaths, assists and headshots.
fn counts(line: &ScoreLine) -> (u16, u16, u16, u16) {
    (line.kills, line.deaths, line.assists, line.headshots)
}

/// Counted once in the demo's own events with a separate reading of it.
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
