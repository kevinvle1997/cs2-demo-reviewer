//! The slice 5 budget: a library of 5,000 matches lists from the index in
//! under 50 ms, and the matches to catch up are found in under 100 ms.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use csmango_driver_sqlite::open_index;
use csmango_engine::{
    GameBuild, MatchId, MatchRow, PlayerLine, Score, SteamId, Team, UnixMillis, stale_in_index,
};

const MATCHES: u32 = 5_000;
const LIST_BUDGET: Duration = Duration::from_millis(50);
const STALE_SCAN_BUDGET: Duration = Duration::from_millis(100);
const OPEN_BUDGET: Duration = Duration::from_millis(100);

fn generated_row(number: u32) -> MatchRow {
    let mut id = [0_u8; 32];
    id[..4].copy_from_slice(&number.to_be_bytes());
    let line = |slot: u64| PlayerLine {
        steam_id: SteamId(76_561_198_000_000_000 + slot),
        team: if slot < 5 { Team::A } else { Team::B },
        kills: 20,
        deaths: 15,
        damage: 2_400,
        rounds: 24,
        flags: 3,
    };
    MatchRow {
        match_id: MatchId(id),
        map: ["de_mirage", "de_inferno", "de_nuke", "de_ancient"][number as usize % 4].to_owned(),
        game_build: GameBuild(14_169),
        rounds: 24,
        score: Score {
            team_a: 13,
            team_b: 11,
        },
        players: 10,
        kills: 200,
        lines: (0..10).map(line).collect(),
        manifest_digest: format!("digest {number}"),
        // One match in ten was made with older rules.
        analysis: if number.is_multiple_of(10) {
            "old"
        } else {
            "today"
        }
        .to_owned(),
        added: UnixMillis(1_700_000_000_000 + u64::from(number) * 60_000),
    }
}

fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
    let started = Instant::now();
    let done = work();
    (done, started.elapsed())
}

#[test]
#[ignore = "a timing check over 5,000 matches: held to its budget only in release"]
fn five_thousand_matches_list_and_scan_inside_their_budgets() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("big-index");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the scratch folder can be made");
    let file = folder.join("index.sqlite");
    let index = open_index(&file).expect("the index opens");
    for number in 0..MATCHES {
        index
            .put_match(&generated_row(number))
            .expect("the row is written");
    }
    drop(index);
    let (index, opened) = timed(|| open_index(&file).expect("the index opens again"));
    let (rows, listed) = timed(|| index.matches().expect("the rows read"));
    let (stale, scanned) = timed(|| stale_in_index(&rows, "today"));
    assert_eq!(rows.len(), 5_000, "every match is listed");
    assert_eq!(stale.len(), 500, "one in ten waits to catch up");
    // A debug build is many times slower: the budgets are for the app as
    // it ships, so only a release build is held to them.
    if cfg!(debug_assertions) {
        return;
    }
    assert!(opened < OPEN_BUDGET, "opened in {opened:?}");
    assert!(listed < LIST_BUDGET, "listed in {listed:?}");
    assert!(scanned < STALE_SCAN_BUDGET, "scanned in {scanned:?}");
}
