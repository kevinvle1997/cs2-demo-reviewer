use std::fs;

use csmango_driver_demoparser::open_demo_driver;
use csmango_engine::{DemoDriver, GameBuild, Problem, demo_header, demo_outline};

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
