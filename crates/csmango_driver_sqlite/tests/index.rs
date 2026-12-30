use std::path::{Path, PathBuf};

use csmango_driver_sqlite::{check_index, open_index, set_aside_index};
use csmango_engine::{
    FileSeen, Flag, FlagMark, GameBuild, ImportStage, IndexDriver, JobId, JobOrigin, JobRow,
    JobState, MatchId, MatchRow, MatchStats, MetricKind, PlayerLine, PlayerStat, Problem, Reason,
    RuleMade, Score, Side, StatTotal, SteamId, Team, Tick, UnixMillis,
};

fn index_file(test: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("index-tests");
    std::fs::create_dir_all(&folder).expect("the scratch folder can be made");
    let file = folder.join(format!("{test}.sqlite"));
    for suffix in ["", "-wal", "-shm"] {
        let leftover = PathBuf::from(format!("{}{suffix}", file.display()));
        if leftover.exists() {
            std::fs::remove_file(&leftover).expect("an old test file can be removed");
        }
    }
    file
}

fn open(file: &Path) -> Box<dyn IndexDriver> {
    open_index(file).expect("the index opens")
}

/// Two players a match apart, so that each match's lines are its own.
fn lines(id: u8) -> Vec<PlayerLine> {
    let line = |steam_id: u64, team: Team| PlayerLine {
        steam_id: SteamId(steam_id),
        team,
        kills: u16::from(id) + 20,
        deaths: 11,
        damage: 2_400,
        rounds: 30,
        flags: u16::from(id),
    };
    vec![
        line(76_561_198_000_000_000 + u64::from(id), Team::A),
        line(u64::MAX, Team::B),
    ]
}

fn row(id: u8, added: u64) -> MatchRow {
    MatchRow {
        match_id: MatchId([id; 32]),
        map: "de_mirage".to_owned(),
        game_build: GameBuild(14169),
        rounds: 30,
        score: Score {
            team_a: 16,
            team_b: 14,
        },
        players: 10,
        kills: 214,
        lines: lines(id),
        manifest_digest: format!("digest {id}"),
        analysis: format!("analysis {id}"),
        added: UnixMillis(added),
        played: None,
        file_name: None,
    }
}

#[test]
fn matches_are_listed_newest_first_and_outlive_the_connection() {
    let file = index_file("newest_first");
    let index = open(&file);
    index.put_match(&row(1, 100)).expect("the row is written");
    index.put_match(&row(2, 300)).expect("the row is written");
    index.put_match(&row(3, 200)).expect("the row is written");
    drop(index);
    let listed = open(&file).matches().expect("the rows are read");
    assert_eq!(
        listed,
        [row(2, 300), row(3, 200), row(1, 100)],
        "every field reads back, newest first"
    );
}

#[test]
fn a_match_put_again_is_replaced_and_keeps_the_time_it_was_added() {
    let index = open(&index_file("put_again"));
    index.put_match(&row(1, 100)).expect("the row is written");
    let redecoded = MatchRow {
        kills: 215,
        lines: lines(1).into_iter().take(1).collect(),
        manifest_digest: "a new digest".to_owned(),
        ..row(1, 999)
    };
    index.put_match(&redecoded).expect("the row is replaced");
    let expected = MatchRow {
        added: UnixMillis(100),
        ..redecoded
    };
    assert_eq!(
        index.matches(),
        Ok(vec![expected]),
        "one row, with the new facts, only the new lines and the first time"
    );
}

#[test]
fn an_index_of_another_version_is_emptied_to_be_filled_again_from_the_library() {
    let file = index_file("other_version");
    let index = open(&file);
    index.put_match(&row(1, 100)).expect("the row is written");
    drop(index);
    let old = rusqlite::Connection::open(&file).expect("the file opens");
    old.execute_batch("PRAGMA user_version = 3;")
        .expect("the index is marked as an older version");
    drop(old);
    let index = open(&file);
    assert_eq!(index.matches(), Ok(Vec::new()), "the old rows are gone");
    index
        .put_match(&row(1, 100))
        .expect("the new tables take a row");
    assert_eq!(
        index.matches(),
        Ok(vec![row(1, 100)]),
        "the emptied index is filled again"
    );
}

#[test]
fn a_found_job_and_the_files_taken_outlive_the_connection_and_each_file_is_kept_once() {
    let file = index_file("watch");
    let index = open(&file);
    let found = JobRow {
        id: JobId(1),
        demo: PathBuf::from("replays/match.dem"),
        state: JobState::Queued,
        origin: JobOrigin::Found,
    };
    index.put_job(&found).expect("written");
    let taken = FileSeen {
        path: PathBuf::from("replays/match.dem"),
        size: 40_000_000,
        changed_ms: 1_766_000_000_000,
    };
    index.put_taken_file(&taken).expect("written");
    index
        .put_taken_file(&taken)
        .expect("a second time is no error");
    drop(index);
    let index = open(&file);
    assert_eq!(index.jobs(), Ok(vec![found]), "the job is still found");
    assert_eq!(index.taken_files(), Ok(vec![taken]), "one taken file");
}

#[test]
fn a_removed_match_is_no_longer_listed() {
    let index = open(&index_file("removed"));
    index.put_match(&row(1, 100)).expect("the row is written");
    index.put_match(&row(2, 200)).expect("the row is written");
    index
        .remove_match(MatchId([1; 32]))
        .expect("the row is removed");
    assert_eq!(index.matches(), Ok(vec![row(2, 200)]), "match 2 is left");
}

#[test]
fn jobs_are_listed_oldest_first_with_their_state_and_a_job_put_again_is_replaced() {
    let file = index_file("jobs");
    let index = open(&file);
    let job = |id: u64, state: JobState| JobRow {
        id: JobId(id),
        demo: PathBuf::from(format!("demos/match {id}.dem")),
        state,
        origin: JobOrigin::Handed,
    };
    index.put_job(&job(2, JobState::Queued)).expect("written");
    index.put_job(&job(1, JobState::Queued)).expect("written");
    let failed = JobState::Failed {
        problem: Problem::DemoTruncated { bytes_read: 512 },
    };
    index.put_job(&job(1, failed.clone())).expect("replaced");
    let running = JobState::Running {
        stage: Some(ImportStage::Decode),
    };
    index.put_job(&job(3, running.clone())).expect("written");
    drop(index);
    let index = open(&file);
    assert_eq!(
        index.jobs(),
        Ok(vec![
            job(1, failed),
            job(2, JobState::Queued),
            job(3, running.clone())
        ]),
        "three jobs by id, each with its last state"
    );
    index.remove_job(JobId(1)).expect("removed");
    index.remove_job(JobId(2)).expect("removed");
    assert_eq!(index.jobs(), Ok(vec![job(3, running)]), "job 3 is left");
}

#[test]
fn a_file_that_is_not_an_index_is_reported_with_sqlites_own_text() {
    let file = index_file("not_an_index");
    std::fs::write(
        &file,
        "this is not a database, it is a sentence that is long enough",
    )
    .expect("the file is written");
    let Err(error) = open_index(&file) else {
        panic!("a text file is not an index");
    };
    assert!(
        matches!(&error.reason, Reason::IndexDamaged(text) if text.contains("file is not a database")),
        "the failure is the index's and carries SQLite's own text, got {error:?}"
    );
}

#[test]
fn a_damaged_index_is_found_by_the_check_and_set_aside_for_an_empty_one() {
    let file = index_file("damaged_pages");
    let index = open(&file);
    for id in 1..=40 {
        index
            .put_match(&row(id, u64::from(id)))
            .expect("the match is indexed");
    }
    drop(index);
    let mut bytes = std::fs::read(&file).expect("the index is on disk");
    let page = 4096;
    assert!(bytes.len() > 3 * page, "the index has pages past its first");
    bytes[page..3 * page].fill(0xA5);
    std::fs::write(&file, &bytes).expect("the damage is written");
    let Err(error) = check_index(&file) else {
        panic!("an index with damaged pages was checked as if whole");
    };
    assert!(
        matches!(error.reason, Reason::IndexDamaged(_)),
        "damage in the middle is found when every page is read, got {error:?}"
    );
    set_aside_index(&file).expect("the damaged index is moved aside");
    assert!(
        PathBuf::from(format!("{}.damaged", file.display())).exists(),
        "the damaged index is kept beside, for a look later"
    );
    let fresh = open(&file);
    assert_eq!(
        fresh.matches().expect("the new index lists").len(),
        0,
        "the index starts empty, to be filled again from the library"
    );
}

/// Enough marks a match that the matches written below fill the log
/// past the 1,000 pages at which SQLite copies it back into the file.
const MARKS_A_MATCH: u16 = 300;
const MATCHES_WRITTEN: u8 = 200;

#[test]
fn the_check_finds_no_damage_in_an_index_written_while_it_reads() {
    let file = index_file("checked_while_written");
    open(&file)
        .put_match(&row(0, 0))
        .expect("the first match is indexed");
    let written = file.clone();
    let writer = std::thread::spawn(move || {
        let index = open(&written);
        for id in 1..=MATCHES_WRITTEN {
            index
                .put_match(&row(id, u64::from(id)))
                .expect("the match is indexed");
            let marks: Vec<FlagMark> = (0..MARKS_A_MATCH)
                .map(|round| mark((id, u64::from(round)), Flag::WhiffedDuel, round))
                .collect();
            index
                .put_marks(MatchId([id; 32]), &marks)
                .expect("the marks are written");
        }
    });
    let mut checked_while_written = 0;
    while !writer.is_finished() {
        assert_eq!(
            check_index(&file),
            Ok(()),
            "a check beside the writes sees the index as of a commit"
        );
        checked_while_written += 1;
    }
    writer.join().expect("the writes end");
    assert!(
        checked_while_written > 1,
        "the index was checked while it was written, {checked_while_written} times"
    );
    assert_eq!(check_index(&file), Ok(()), "and once the writes ended");
    assert_eq!(
        open(&file).matches().map(|rows| rows.len()),
        Ok(usize::from(MATCHES_WRITTEN) + 1),
        "every match written is listed"
    );
}

/// A mark of one player in one match.
fn mark((id, steam_id): (u8, u64), flag: Flag, round: u16) -> FlagMark {
    FlagMark {
        match_id: MatchId([id; 32]),
        steam_id: SteamId(steam_id),
        flag,
        round,
        event: round + 1,
        tick: Tick(i32::from(round) * 6_400),
        side: if round.is_multiple_of(2) {
            Side::T
        } else {
            Side::Ct
        },
        place: format!("Spot {round}"),
    }
}

#[test]
fn flag_marks_read_back_by_player_and_go_with_their_match() {
    let file = index_file("flag_marks");
    let index = open(&file);
    index.put_match(&row(1, 100)).expect("the row is written");
    index.put_match(&row(2, 200)).expect("the row is written");
    let me = u64::MAX;
    let first = [
        mark((1, me), Flag::WhiffedDuel, 2),
        mark((1, 5), Flag::TeamFlash, 3),
    ];
    index.put_marks(MatchId([1; 32]), &first).expect("written");
    index
        .put_marks(MatchId([2; 32]), &[mark((2, me), Flag::SprayDrift, 7)])
        .expect("written");
    let again = [mark((1, me), Flag::DiedFlashed, 4)];
    index
        .put_marks(MatchId([1; 32]), &again)
        .expect("written over");
    drop(index);
    let index = open(&file);
    assert_eq!(
        index.marks_of(SteamId(me)),
        Ok(vec![again[0].clone(), mark((2, me), Flag::SprayDrift, 7)]),
        "every field reads back, and a match's marks put again replace its old ones"
    );
    assert_eq!(index.marks_of(SteamId(5)), Ok(Vec::new()));
    index.remove_match(MatchId([2; 32])).expect("removed");
    assert_eq!(index.marks_of(SteamId(me)), Ok(vec![again[0].clone()]));
}

/// What the file holds, read without the driver.
fn version_and_count(file: &Path, counted: &str) -> (i64, i64) {
    let raw = rusqlite::Connection::open(file).expect("the file opens");
    let version = raw.pragma_query_value(None, "user_version", |row| row.get(0));
    let count = raw.query_row(counted, [], |row| row.get(0));
    (
        version.expect("the version reads"),
        count.expect("the count reads"),
    )
}

#[test]
fn an_index_a_newer_build_wrote_is_not_opened_and_keeps_what_it_holds() {
    let file = index_file("newer");
    let index = open(&file);
    let waiting = JobRow {
        id: JobId(1),
        demo: PathBuf::from("replays/match.dem"),
        state: JobState::Queued,
        origin: JobOrigin::Found,
    };
    index.put_job(&waiting).expect("written");
    drop(index);
    let newer = rusqlite::Connection::open(&file).expect("the file opens");
    newer
        .execute_batch("PRAGMA user_version = 8;")
        .expect("made an index of the next version");
    drop(newer);
    let Err(error) = open_index(&file) else {
        panic!("an index of a version this build has never heard of is not opened");
    };
    assert_eq!(
        error.reason,
        Reason::IndexIsNewer,
        "the failure has a reason of its own"
    );
    assert_eq!(
        version_and_count(&file, "SELECT count(*) FROM jobs"),
        (8, 1),
        "the file keeps its version and its job"
    );
}

/// What version 6 lacked: when a match was played and its file's name.
const TABLES_OF_VERSION_6: &str = "
    ALTER TABLE matches DROP COLUMN played_ms;
    ALTER TABLE matches DROP COLUMN file_name;
    PRAGMA user_version = 6;
";

/// What version 5 lacked: the measures, and what version 6 lacked. Its
/// other tables are today's.
const TABLES_OF_VERSION_5: &str = "
    ALTER TABLE matches DROP COLUMN played_ms;
    ALTER TABLE matches DROP COLUMN file_name;
    DROP TABLE match_stats;
    DROP TABLE match_rules;
    PRAGMA user_version = 5;
";

/// What version 4 kept of a mark: no tick. It had no measures either, and
/// its other tables are today's.
const MARKS_OF_VERSION_4: &str = "
    ALTER TABLE matches DROP COLUMN played_ms;
    ALTER TABLE matches DROP COLUMN file_name;
    DROP TABLE match_stats;
    DROP TABLE match_rules;
    DROP TABLE flag_marks;
    CREATE TABLE flag_marks (
        match_id TEXT NOT NULL,
        steam_id INTEGER NOT NULL,
        flag TEXT NOT NULL,
        round INTEGER NOT NULL,
        event INTEGER NOT NULL,
        side INTEGER NOT NULL,
        place TEXT NOT NULL
    ) STRICT;
    INSERT INTO flag_marks VALUES ('01', 7, 'whiffed_duel', 2, 3, 0, 'Spot 2');
    PRAGMA user_version = 4;
";

fn waiting_job() -> JobRow {
    JobRow {
        id: JobId(1),
        demo: PathBuf::from("replays/match.dem"),
        state: JobState::Queued,
        origin: JobOrigin::Found,
    }
}

fn taken_file() -> FileSeen {
    FileSeen {
        path: PathBuf::from("replays/match.dem"),
        size: 40_000_000,
        changed_ms: 1_766_000_000_000,
    }
}

/// A match, a job, a taken file and a mark, as version 4 left them.
fn index_of_version_4() -> PathBuf {
    let file = index_file("version_4");
    let index = open(&file);
    index.put_match(&row(1, 100)).expect("the row is written");
    index.put_job(&waiting_job()).expect("written");
    index.put_taken_file(&taken_file()).expect("written");
    drop(index);
    let old = rusqlite::Connection::open(&file).expect("the file opens");
    old.execute_batch(MARKS_OF_VERSION_4)
        .expect("made an index as version 4 left it");
    file
}

#[test]
fn an_index_of_the_version_before_keeps_what_only_it_holds_and_has_every_match_indexed_again() {
    let file = index_of_version_4();
    let index = open(&file);
    let to_index_again = MatchRow {
        manifest_digest: String::new(),
        ..row(1, 100)
    };
    assert_eq!(
        index.matches(),
        Ok(vec![to_index_again]),
        "the match keeps the day it was added, and its blank digest has it indexed again"
    );
    assert_eq!(index.jobs(), Ok(vec![waiting_job()]), "the job still waits");
    assert_eq!(
        index.taken_files(),
        Ok(vec![taken_file()]),
        "the file is taken"
    );
    assert_eq!(
        index.marks_of(SteamId(7)),
        Ok(Vec::new()),
        "a mark with no tick is not kept: indexing the match again writes its marks"
    );
    let with_tick = mark((1, 7), Flag::WhiffedDuel, 2);
    index
        .put_marks(MatchId([1; 32]), std::slice::from_ref(&with_tick))
        .expect("the new table takes a mark with its tick");
    assert_eq!(index.marks_of(SteamId(7)), Ok(vec![with_tick]));
    index
        .put_stats(MatchId([1; 32]), &stats(7, "a stamp"))
        .expect("and the tables of the version after take the match's measures");
    assert_eq!(
        version_and_count(&file, "SELECT count(*) FROM matches"),
        (7, 1),
        "the file is of today's version"
    );
}

/// What one player's rule measured in one match, made under one stamp.
fn stats(steam_id: u64, stamp: &str) -> MatchStats {
    let stat = |kind, part| PlayerStat {
        steam_id: SteamId(steam_id),
        rule: "spray_control",
        kind,
        part,
        whole: 10,
    };
    MatchStats {
        measured: vec![
            stat(MetricKind::FirstBulletHits, 4),
            stat(MetricKind::SprayHits, 1),
        ],
        made_with: vec![RuleMade {
            rule: "spray_control".to_owned(),
            stamp: stamp.to_owned(),
        }],
    }
}

fn total(kind: MetricKind, stamp: &str, (part, matches): (u64, u32)) -> StatTotal {
    StatTotal {
        kind,
        stamp: stamp.to_owned(),
        part,
        whole: 10 * u64::from(matches),
        matches,
    }
}

/// Three matches. The user's measures are in 1 and 2, each put twice and
/// last under today's stamp. Match 3 was the user's and is another
/// player's now.
fn index_with_stats(file: &Path, me: u64) -> Box<dyn IndexDriver> {
    let index = open(file);
    let stamped = [
        (1, me, "older"),
        (1, me, "today"),
        (2, me, "today"),
        (3, me, "older"),
        (3, 5, "today"),
    ];
    for (id, player, stamp) in stamped {
        index.put_match(&row(id, 100)).expect("the row is written");
        index
            .put_stats(MatchId([id; 32]), &stats(player, stamp))
            .expect("written, over what the match had");
    }
    index
}

#[test]
fn a_players_measures_are_summed_over_matches_apart_by_the_stamp_of_their_rule() {
    let file = index_file("stats");
    let me = u64::MAX;
    drop(index_with_stats(&file, me));
    let index = open(&file);
    assert_eq!(
        index.stat_totals(SteamId(me)),
        Ok(vec![
            total(MetricKind::FirstBulletHits, "today", (8, 2)),
            total(MetricKind::SprayHits, "today", (2, 2)),
        ]),
        "matches 1 and 2, each counted once, under the stamp each was last put with"
    );
    index
        .put_stats(MatchId([2; 32]), &stats(me, "older"))
        .expect("written over");
    assert_eq!(
        index.stat_totals(SteamId(me)),
        Ok(vec![
            total(MetricKind::FirstBulletHits, "older", (4, 1)),
            total(MetricKind::FirstBulletHits, "today", (4, 1)),
            total(MetricKind::SprayHits, "older", (1, 1)),
            total(MetricKind::SprayHits, "today", (1, 1)),
        ]),
        "a sum for each stamp of the rule, so that a reader can leave the older one out"
    );
}

#[test]
fn a_matchs_measures_and_what_its_rules_were_made_with_go_with_the_match() {
    let file = index_file("stats_removed");
    let index = open(&file);
    for id in 1..=2 {
        index.put_match(&row(id, 100)).expect("the row is written");
        index
            .put_stats(MatchId([id; 32]), &stats(7, "today"))
            .expect("written");
    }
    index.remove_match(MatchId([1; 32])).expect("removed");
    assert_eq!(
        index.stat_totals(SteamId(7)),
        Ok(vec![
            total(MetricKind::FirstBulletHits, "today", (4, 1)),
            total(MetricKind::SprayHits, "today", (1, 1)),
        ]),
        "match 2 is left"
    );
    assert_eq!(
        version_and_count(&file, "SELECT count(*) FROM match_rules"),
        (7, 1),
        "and one match's rules"
    );
}

/// A match, a job, a taken file and a mark, as version 5 left them.
fn index_of_version_5() -> PathBuf {
    let file = index_file("version_5");
    let index = open(&file);
    index.put_match(&row(1, 100)).expect("the row is written");
    index.put_job(&waiting_job()).expect("written");
    index.put_taken_file(&taken_file()).expect("written");
    let marked = mark((1, 7), Flag::WhiffedDuel, 2);
    index
        .put_marks(MatchId([1; 32]), &[marked])
        .expect("written");
    drop(index);
    let old = rusqlite::Connection::open(&file).expect("the file opens");
    old.execute_batch(TABLES_OF_VERSION_5)
        .expect("made an index as version 5 left it");
    file
}

#[test]
fn an_index_of_version_5_keeps_all_it_holds_and_has_every_match_indexed_again_for_its_measures() {
    let file = index_of_version_5();
    let index = open(&file);
    let to_index_again = MatchRow {
        manifest_digest: String::new(),
        ..row(1, 100)
    };
    assert_eq!(
        index.matches(),
        Ok(vec![to_index_again]),
        "the match keeps the day it was added, and its blank digest has it indexed again"
    );
    assert_eq!(index.jobs(), Ok(vec![waiting_job()]), "the job still waits");
    assert_eq!(
        index.taken_files(),
        Ok(vec![taken_file()]),
        "the file is taken"
    );
    assert_eq!(
        index.marks_of(SteamId(7)),
        Ok(vec![mark((1, 7), Flag::WhiffedDuel, 2)]),
        "its marks have their ticks and are kept"
    );
    assert_eq!(
        index.stat_totals(SteamId(7)),
        Ok(Vec::new()),
        "there are no measures until the match is indexed again"
    );
    index
        .put_stats(MatchId([1; 32]), &stats(7, "a stamp"))
        .expect("the new tables take the match's measures");
    assert_eq!(
        version_and_count(&file, "SELECT count(*) FROM match_stats"),
        (7, 2),
        "the file is of today's version"
    );
}

#[test]
fn an_index_of_version_6_keeps_all_it_holds_and_has_every_match_indexed_again_for_its_source() {
    let file = index_file("version_6");
    let index = open(&file);
    index.put_match(&row(1, 100)).expect("the row is written");
    index.put_job(&waiting_job()).expect("written");
    drop(index);
    let old = rusqlite::Connection::open(&file).expect("the file opens");
    old.execute_batch(TABLES_OF_VERSION_6)
        .expect("made an index as version 6 left it");
    drop(old);
    let index = open(&file);
    let to_index_again = MatchRow {
        manifest_digest: String::new(),
        ..row(1, 100)
    };
    assert_eq!(
        index.matches(),
        Ok(vec![to_index_again]),
        "the match keeps the day it was added, and is indexed again for when it was played"
    );
    assert_eq!(index.jobs(), Ok(vec![waiting_job()]), "the job still waits");
    let (version, _) = version_and_count(&file, "SELECT count(*) FROM matches");
    assert_eq!(version, 7, "the file is of today's version");
}

#[test]
fn a_match_is_listed_by_when_it_was_played_and_keeps_its_file_name() {
    let index = open(&index_file("played"));
    let played_long_ago = MatchRow {
        played: Some(UnixMillis(50)),
        file_name: Some("faceit-de_mirage.dem".to_owned()),
        ..row(1, 400)
    };
    index
        .put_match(&played_long_ago)
        .expect("the row is written");
    index.put_match(&row(2, 300)).expect("the row is written");
    assert_eq!(
        index.matches(),
        Ok(vec![row(2, 300), played_long_ago]),
        "a demo of an old match added last is listed under the day it was played"
    );
}
