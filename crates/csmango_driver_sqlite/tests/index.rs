use std::path::{Path, PathBuf};

use csmango_driver_sqlite::open_index;
use csmango_engine::{
    FileSeen, Flag, FlagMark, GameBuild, ImportStage, IndexDriver, JobId, JobOrigin, JobRow,
    JobState, MatchId, MatchRow, PlayerLine, Problem, Reason, Score, Side, SteamId, Team,
    UnixMillis,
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
fn an_index_of_version_1_keeps_its_matches_and_reads_them_again() {
    let file = index_file("version_1");
    let old = rusqlite::Connection::open(&file).expect("a file can be made");
    old.execute_batch(
        "CREATE TABLE matches (
            match_id TEXT PRIMARY KEY, map TEXT NOT NULL, game_build INTEGER NOT NULL,
            rounds INTEGER NOT NULL, score_a INTEGER NOT NULL, score_b INTEGER NOT NULL,
            players INTEGER NOT NULL, kills INTEGER NOT NULL, manifest_digest TEXT NOT NULL,
            added_ms INTEGER NOT NULL
        ) STRICT;
        CREATE TABLE jobs (id INTEGER PRIMARY KEY, demo TEXT NOT NULL, state TEXT NOT NULL) STRICT;
        INSERT INTO matches VALUES (
            '0101010101010101010101010101010101010101010101010101010101010101',
            'de_mirage', 14169, 30, 16, 14, 10, 214, 'digest 1', 100
        );
        PRAGMA user_version = 1;",
    )
    .expect("a version 1 index is written");
    drop(old);
    let expected = MatchRow {
        lines: Vec::new(),
        manifest_digest: String::new(),
        analysis: String::new(),
        ..row(1, 100)
    };
    assert_eq!(
        open(&file).matches(),
        Ok(vec![expected]),
        "the match keeps the time it was added, with no lines and no digest, so it is read again"
    );
}

#[test]
fn an_index_of_version_2_keeps_its_jobs_as_the_user_s_own() {
    let file = index_file("version_2");
    let old = rusqlite::Connection::open(&file).expect("a file can be made");
    old.execute_batch(
        "CREATE TABLE matches (
            match_id TEXT PRIMARY KEY, map TEXT NOT NULL, game_build INTEGER NOT NULL,
            rounds INTEGER NOT NULL, score_a INTEGER NOT NULL, score_b INTEGER NOT NULL,
            players INTEGER NOT NULL, kills INTEGER NOT NULL, manifest_digest TEXT NOT NULL,
            added_ms INTEGER NOT NULL
        ) STRICT;
        CREATE TABLE jobs (id INTEGER PRIMARY KEY, demo TEXT NOT NULL, state TEXT NOT NULL) STRICT;
        INSERT INTO jobs VALUES (4, 'old.dem', '{\"state\":\"queued\"}');
        PRAGMA user_version = 2;",
    )
    .expect("a version 2 index is written");
    drop(old);
    let index = open(&file);
    let kept = JobRow {
        id: JobId(4),
        demo: PathBuf::from("old.dem"),
        state: JobState::Queued,
        origin: JobOrigin::Handed,
    };
    assert_eq!(
        index.jobs(),
        Ok(vec![kept]),
        "the queued job is kept, as handed over"
    );
    assert_eq!(index.taken_files(), Ok(Vec::new()), "no file was taken yet");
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
        matches!(&error.reason, Reason::IndexFailed(text) if text.contains("index")),
        "the failure is the index's and says what was being done, got {error:?}"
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

#[test]
fn an_index_of_version_3_keeps_its_matches_and_reads_them_again_for_their_marks() {
    let file = index_file("version_3");
    let index = open(&file);
    index.put_match(&row(1, 100)).expect("the row is written");
    drop(index);
    let old = rusqlite::Connection::open(&file).expect("the file opens");
    old.execute_batch("DROP TABLE flag_marks; PRAGMA user_version = 3;")
        .expect("made a version 3 index");
    drop(old);
    let index = open(&file);
    let expected = MatchRow {
        manifest_digest: String::new(),
        ..row(1, 100)
    };
    assert_eq!(
        index.matches(),
        Ok(vec![expected]),
        "the match is kept with no digest, so it is read again"
    );
    assert_eq!(index.marks_of(SteamId(u64::MAX)), Ok(Vec::new()));
}
