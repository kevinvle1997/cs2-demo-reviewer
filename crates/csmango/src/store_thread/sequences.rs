//! The store's own sequences, on a store opened in a folder of the test's
//! own: what it says, in which order, and what it starts. The store is the
//! real one, with its files and its index. A test calls `start` and
//! `handle` as the store's loop does, and hands on what a job sends back.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use csmango_driver_os::settings_file;
use csmango_engine::{
    ClipOutcome, ClipQueue, DriverError, Finding, ImportDrivers, ImportFilter, JobRow, JobState,
    Judgments, MatchId, NotOnMe, Problem, RULES, Reason, RecordingPlan, Reply, Settings,
    SettingsChange, SteamId, ThresholdOf, Tick, UNTUNED, Verdict, catch_up_job, demo_record,
    import_demo, radar_file_name, read_kept, save_kept, threshold_rows, tries_of,
};
use csmango_feature_clips::MatchClips;
use csmango_feature_import::CaughtUp;
use csmango_feature_review::{JudgeRequest, judge, read_judgments};
use futures_channel::mpsc::{UnboundedReceiver, unbounded};

use super::index_check::IndexChecked;
use super::radar::PNG_END;
use super::{
    CLIPS_FOLDER, MAPS_FOLDER, Recorded, Store, StoreEvent, StoreMessage, StorePlaces,
    StoreRequest, UserData, WATCH_STARTED, WatchMoment, sentence,
};
use crate::engine_doubles::store::opened;
use crate::engine_doubles::{Scripted, eventful_demo};
use crate::log_file::log_file_of;

/// A job that has not ended by now never will.
const SOON: Duration = Duration::from_secs(10);

/// The folder of one test, removed once the store in it is closed: a
/// field is dropped after those written above it.
struct OwnFolder(PathBuf);

impl Drop for OwnFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Started {
    store: Store,
    /// What the store's jobs send back to it.
    from_jobs: Receiver<StoreMessage>,
    told: UnboundedReceiver<StoreEvent>,
    /// What the store said before it was asked anything.
    at_start: Vec<&'static str>,
    /// The sentences among them.
    said_at_start: Vec<String>,
    folder: OwnFolder,
}

impl Started {
    fn ask(&mut self, ask: StoreRequest) {
        self.store
            .handle(StoreMessage::Request(ask, Instant::now()));
    }

    /// What the store said since this was last read, in order.
    fn told(&mut self) -> Vec<StoreEvent> {
        let mut told = Vec::new();
        while let Ok(event) = self.told.try_recv() {
            told.push(event);
        }
        told
    }

    /// Waits for the job the store started, and hands the store what the
    /// job sends, as the store's loop does.
    fn let_the_job_end(&mut self) {
        loop {
            let sent = self.from_jobs.recv_timeout(SOON);
            let sent = sent.expect("a job the store started ends");
            let ended = matches!(
                sent,
                StoreMessage::JobFinished(_)
                    | StoreMessage::CatchUpsEnded
                    | StoreMessage::CatchUpsPanicked
            );
            self.store.handle(sent);
            if ended {
                return;
            }
        }
    }
}

/// A store started in an empty folder, with no worker program where it
/// was told one is.
fn a_store(name: &str) -> Started {
    a_store_after(name, |_| {})
}

/// A store started in a folder that held what `before` left in it.
fn a_store_after(name: &str, before: impl FnOnce(&std::path::Path)) -> Started {
    let folder = std::env::temp_dir().join(format!("csmango-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the temp folder is writable");
    // Told not to guess who the user is, the store does not read who is
    // signed in to Steam on the PC that runs the test.
    let no_guess = r#"{"me_guess_off":true}"#;
    std::fs::write(settings_file(&folder), no_guess).expect("the temp folder is writable");
    before(&folder);
    started_in(OwnFolder(folder))
}

fn started_in(folder: OwnFolder) -> Started {
    let (work, from_jobs) = channel();
    let (tell, told) = unbounded();
    let places = StorePlaces {
        data_folder: folder.0.clone(),
        worker: folder.0.join("no worker here"),
    };
    let mut store = Store::open(places, work, tell).expect("a store opens in its folder");
    store.start();
    let mut started = Started {
        store,
        from_jobs,
        told,
        at_start: Vec::new(),
        said_at_start: Vec::new(),
        folder,
    };
    let told = started.told();
    started.at_start = names(&told);
    started.said_at_start = told
        .into_iter()
        .filter_map(|told| {
            let StoreEvent::Said(said) = told else {
                return None;
            };
            Some(said)
        })
        .collect();
    started
}

/// The app closed and started again on the same folder.
fn started_again(started: Started) -> Started {
    let Started { store, folder, .. } = started;
    drop(store);
    started_in(folder)
}

fn names(told: &[StoreEvent]) -> Vec<&'static str> {
    told.iter().map(name_of).collect()
}

fn name_of(event: &StoreEvent) -> &'static str {
    match event {
        StoreEvent::Matches { .. } => "matches",
        StoreEvent::Imports(_) => "imports",
        StoreEvent::Opened(_) => "opened",
        StoreEvent::Round { .. } => "round",
        StoreEvent::RoundNotRead(_) => "round not read",
        StoreEvent::Radar { .. } => "radar",
        StoreEvent::Settings(_) => "settings",
        StoreEvent::Premier(_) => "premier",
        StoreEvent::Judgments(_) => "judgments",
        StoreEvent::Judged(_) => "judged",
        StoreEvent::Marks(_) => "marks",
        StoreEvent::Clips(_) => "clips",
        StoreEvent::ClipsSaid(_) => "clips said",
        StoreEvent::ClipSpace(_) => "clip space",
        StoreEvent::ClipsDeleted(_) => "clips deleted",
        StoreEvent::Said(_) => "said",
        StoreEvent::Stopped(_) => "stopped",
        StoreEvent::RetunedFindings(_) => "retuned findings",
        StoreEvent::CatchUp(_) => "catch-up",
        StoreEvent::UserData(UserData::Notes(_)) => "notes",
        StoreEvent::UserData(UserData::Habits(_)) => "habits",
        StoreEvent::UserData(UserData::SettingsNotRead) => "settings not read",
        StoreEvent::Recorder(_) => "recorder",
        StoreEvent::Activity(_) => "activity",
        StoreEvent::Faceit(_) => "faceit",
    }
}

/// Stores the hand-written match of the engine's tests as the worker
/// stores an import, with the limits the store has, and lists it.
fn store_a_match(started: &mut Started) -> MatchId {
    store_a_match_of(started, b"a demo")
}

/// The same, under the match ID of other demo bytes.
fn store_a_match_of(started: &mut Started, bytes: &[u8]) -> MatchId {
    let demo = Scripted(eventful_demo(), "1");
    let drivers = ImportDrivers {
        demo: &demo,
        store: started.store.store(),
        now: &|| Duration::ZERO,
        stage: &|_| {},
        tuning: &started.store.tuning,
        filter: ImportFilter::default(),
        record: None,
    };
    let imported = import_demo(bytes, &drivers).expect("the demo is sound");
    // A match opened with no picture of its map has one fetched from the
    // internet. A test fetches nothing, so the picture is there already:
    // one that ends as a PNG does is taken for whole.
    let maps = started.folder.0.join(MAPS_FOLDER);
    let picture = radar_file_name("de_mirage").expect("a map with a plain name");
    std::fs::create_dir_all(&maps).expect("the temp folder is writable");
    std::fs::write(maps.join(picture), PNG_END).expect("the temp folder is writable");
    started.ask(StoreRequest::ListMatches);
    imported.match_id
}

/// The first limit of the first rule, moved to an end of its range.
fn a_moved_limit() -> SettingsChange {
    moved_limit(0)
}

/// One of the rules' limits, moved to an end of its range.
fn moved_limit(place: usize) -> SettingsChange {
    let rows = threshold_rows(RULES, &UNTUNED);
    let row = rows.get(place).expect("the rules have this many limits");
    let value = if row.spec.default < row.spec.max {
        row.spec.max
    } else {
        row.spec.min
    };
    SettingsChange::Threshold {
        threshold: ThresholdOf {
            rule: row.rule,
            spec: row.spec,
        },
        value,
    }
}

#[test]
fn a_store_says_what_the_window_shows_before_it_is_asked_anything() {
    let started = a_store("start");
    assert_eq!(
        started.at_start,
        [
            "matches",
            "marks",
            "imports",
            "premier",
            "settings",
            "judgments",
            "notes",
            "habits",
            "clip space",
            "catch-up"
        ],
        "what a store in an empty folder says at its start, in order"
    );
    assert!(
        !started.store.job.running,
        "nothing waits in an empty folder, so no job runs"
    );
}

#[test]
fn a_damaged_index_is_set_aside_and_the_store_starts_and_says_so() {
    let junk = "this is not a database, it is a sentence that is long enough";
    let mut started = a_store_after("damaged-index", |folder| {
        std::fs::write(folder.join(super::INDEX_FILE), junk).expect("the folder is writable");
    });
    assert_eq!(
        started.at_start.first(),
        Some(&"said"),
        "the store starts, and first says why the match list is made again"
    );
    let kept_aside = started.folder.0.join("index.sqlite.damaged");
    assert_eq!(
        std::fs::read_to_string(kept_aside).ok().as_deref(),
        Some(junk),
        "the damaged index is kept beside, as it was"
    );
    let id = store_a_match(&mut started);
    let told = started.told();
    let listed = told.iter().any(|event| {
        let StoreEvent::Matches { matches, .. } = event else {
            return false;
        };
        matches.iter().any(|row| row.match_id == id)
    });
    assert!(listed, "the new index is filled from the library");
}

#[test]
fn the_first_list_of_a_run_tells_again_only_what_changed_since_the_start() {
    let mut started = a_store("first-list");
    let first = store_a_match(&mut started);
    let mut started = started_again(started);
    assert_eq!(
        started.at_start[..2],
        ["matches", "marks"],
        "the start tells what the index holds"
    );
    started.ask(StoreRequest::ListMatches);
    let told = names(&started.told());
    assert!(
        !told.contains(&"matches") && !told.contains(&"marks"),
        "a library in line with the index is not told again, got {told:?}"
    );
    let mut started = started_again(started);
    let bundles = started.folder.0.join(super::LIBRARY_FOLDER).join("bundles");
    for shard in std::fs::read_dir(bundles).expect("the library has its bundles") {
        let shard = shard.expect("the bundles folder reads").path();
        std::fs::remove_dir_all(shard).expect("the match's bundle is removed");
    }
    started.ask(StoreRequest::ListMatches);
    let listed = started.told().into_iter().find_map(|event| {
        let StoreEvent::Matches { matches, .. } = event else {
            return None;
        };
        Some(matches.iter().map(|row| row.match_id).collect::<Vec<_>>())
    });
    assert_eq!(
        listed,
        Some(Vec::new()),
        "a match removed from the library since the start, {first:?}, is told gone"
    );
}

#[test]
fn an_index_the_check_finds_damaged_is_set_aside_and_filled_again_from_the_library() {
    let mut started = a_store("checked-damaged");
    let id = store_a_match(&mut started);
    started.told();
    let damaged = DriverError {
        reason: Reason::IndexDamaged("database disk image is malformed".to_owned()),
    };
    started
        .store
        .handle(StoreMessage::IndexChecked(IndexChecked {
            checked: Err(damaged),
            ran: Duration::from_millis(5),
            of_index: 0,
        }));
    let told = started.told();
    assert_eq!(
        names(&told)[..2],
        ["said", "imports"],
        "the store says the list is made again, got {:?}",
        names(&told)
    );
    let listed = told.iter().any(|event| {
        let StoreEvent::Matches { matches, .. } = event else {
            return false;
        };
        matches.iter().any(|row| row.match_id == id)
    });
    assert!(listed, "the new index is filled from the library");
    assert!(
        started.folder.0.join("index.sqlite.damaged").exists(),
        "the damaged index is kept beside, for a look later"
    );
    let log = std::fs::read_to_string(log_file_of(&started.folder.0));
    assert!(
        log.expect("the store keeps a log")
            .contains(r#""event":"index_checked","ran_ms":5,"problem":{"key":"index_damaged"}"#),
        "the log has the check and what it found"
    );
}

#[test]
fn damage_a_query_runs_into_sets_the_index_aside_once_a_run() {
    let mut started = a_store("damaged-twice");
    store_a_match(&mut started);
    started.told();
    // What the store sends itself when a query of its index meets damage.
    started.store.handle(StoreMessage::IndexDamaged(0));
    let told = names(&started.told());
    assert_eq!(
        told.get(..3),
        Some(&["said", "imports", "matches"][..]),
        "the index is set aside and filled again, got {told:?}"
    );
    started.store.handle(StoreMessage::IndexDamaged(0));
    assert_eq!(
        names(&started.told()),
        Vec::<&str>::new(),
        "damage found in the index set aside says nothing of the new one"
    );
    started.store.handle(StoreMessage::IndexDamaged(1));
    assert_eq!(
        names(&started.told()),
        ["said"],
        "damage in the new index is said, and it is not set aside again"
    );
}

#[test]
fn settings_that_do_not_read_are_told_kept_from_and_started_over_only_when_asked() {
    let broken = r#"{"me_guess_off": true, "watch": {"folders": ["#;
    let mut started = a_store_after("settings-not-read", |folder| {
        std::fs::write(settings_file(folder), broken).expect("the folder is writable");
    });
    let told_at_start = started.at_start.clone();
    assert!(
        told_at_start.contains(&"settings not read"),
        "the window is told the settings do not read, got {told_at_start:?}"
    );
    started.ask(StoreRequest::ChangeSettings(SettingsChange::Me(Some(
        SteamId(7),
    ))));
    let told = names(&started.told());
    assert_eq!(
        told,
        ["said", "settings not read"],
        "a change is refused, and the window shows the defaults again"
    );
    let file = settings_file(&started.folder.0);
    assert_eq!(
        std::fs::read_to_string(&file).ok().as_deref(),
        Some(broken),
        "the file is not written over"
    );
    started.ask(StoreRequest::StartSettingsOver);
    let told = started.told();
    assert!(
        told.iter().any(
            |event| matches!(event, StoreEvent::Settings(kept) if **kept == Settings::default())
        ),
        "starting over tells the defaults, now read from no file"
    );
    let mut aside = file.into_os_string();
    aside.push(".damaged");
    assert_eq!(
        std::fs::read_to_string(aside).ok().as_deref(),
        Some(broken),
        "the file that did not read is kept beside"
    );
}

/// Changes one byte of each table of a stored match, as a bad sector would.
fn damage_the_tables_of(started: &Started, match_id: MatchId) {
    let folder = started.store.library.bundle_folder(match_id);
    let tables = std::fs::read_dir(&folder).expect("the match has a folder");
    for table in tables.flatten() {
        let file = table.path();
        if file.extension().is_some_and(|ending| ending == "parquet") {
            let mut bytes = std::fs::read(&file).expect("the table reads");
            let middle = bytes.len() / 2;
            bytes[middle] ^= 0xFF;
            std::fs::write(&file, bytes).expect("the table is written");
        }
    }
}

#[test]
fn a_damaged_match_is_made_again_from_the_librarys_copy_and_said_once() {
    let mut started = a_store("damaged-match");
    let match_id = store_a_match(&mut started);
    let _listed = started.told();
    damage_the_tables_of(&started, match_id);
    started.ask(StoreRequest::OpenMatch(match_id));
    let told = started.told();
    let said: Vec<&String> = told
        .iter()
        .filter_map(|event| {
            let StoreEvent::Said(said) = event else {
                return None;
            };
            Some(said)
        })
        .collect();
    assert_eq!(
        said,
        [&sentence(&Problem::StoredMatchBeingRemade)],
        "the user is told the match is being made again, with nothing to do"
    );
    assert!(
        started.store.job.running,
        "the match is made again from the library's copy of the demo"
    );
    started.ask(StoreRequest::OpenMatch(match_id));
    assert!(
        !names(&started.told()).contains(&"said"),
        "a second click on the match says nothing more"
    );
}

#[test]
fn a_moved_limit_makes_the_open_matchs_flags_again_and_the_rest_wait() {
    let mut started = a_store("limit");
    let match_id = store_a_match(&mut started);
    started.ask(StoreRequest::OpenMatch(match_id));
    assert_eq!(
        names(&started.told()),
        ["matches", "marks", "opened"],
        "the match is listed, then opened"
    );

    started.ask(StoreRequest::ChangeSettings(a_moved_limit()));
    assert_eq!(
        names(&started.told()),
        ["settings", "retuned findings"],
        "the limit is told back, then the open match's flags under it"
    );
    // The stored match was made with the limits from before, so it waits
    // to catch up. The store looks for work, as it does every 30 seconds.
    started.store.start_a_job_if_none_runs();
    assert!(
        !started.store.job.running,
        "a catch-up started while the limits were still being moved"
    );
}

#[test]
fn leaving_settings_starts_the_catch_up_and_with_no_worker_program_it_ends_and_is_said() {
    let mut started = a_store("catch-up");
    let match_id = store_a_match(&mut started);
    started.ask(StoreRequest::OpenMatch(match_id));
    started.ask(StoreRequest::ChangeSettings(a_moved_limit()));
    let _said_so_far = started.told();

    started.ask(StoreRequest::CatchUpNow);
    assert!(
        started.store.job.running,
        "leaving Settings lets the stored match catch up"
    );
    assert_eq!(names(&started.told()), ["catch-up"], "one match catches up");

    started.let_the_job_end();
    assert!(
        !started.store.job.running,
        "the store still waits for a job that could not start"
    );
    assert_eq!(
        names(&started.told()),
        ["said", "catch-up"],
        "the failure is said, then that nothing is catching up"
    );
    // A match that failed is not tried again until the app starts anew.
    started.store.start_a_job_if_none_runs();
    assert!(
        !started.store.job.running,
        "the match that just failed was started again at once"
    );
}

impl Started {
    /// Waits for the catch-up the store started, which cannot run with no
    /// worker here, and tells the store in its place what a worker says
    /// that ended well.
    fn end_the_catch_up_well(&mut self, match_id: MatchId) {
        loop {
            let sent = self.from_jobs.recv_timeout(SOON);
            let sent = sent.expect("a job the store started ends");
            if matches!(sent, StoreMessage::CatchUpsEnded) {
                break;
            }
        }
        let done = JobRow {
            state: JobState::Done {
                match_id,
                already_there: false,
            },
            ..catch_up_job(match_id)
        };
        let caught_up = CaughtUp {
            match_id,
            job: done,
            ran: Duration::ZERO,
        };
        self.store
            .handle(StoreMessage::CatchUpFinished(Box::new(caught_up)));
        self.store.handle(StoreMessage::CatchUpsEnded);
    }
}

#[test]
fn a_catch_up_that_ends_well_and_leaves_its_match_behind_is_not_started_again() {
    let mut started = a_store("catch-up-changed-nothing");
    let match_id = store_a_match(&mut started);
    started.ask(StoreRequest::ChangeSettings(a_moved_limit()));
    started.ask(StoreRequest::CatchUpNow);
    assert!(started.store.job.running, "the stored match catches up");

    // The match is as it was: no worker made its flags again.
    started.end_the_catch_up_well(match_id);
    assert!(
        !started.store.job.running,
        "a match its catch-up left behind was started again at once"
    );
    assert!(
        started.store.catch_up.is_left(match_id),
        "it is left until the app starts anew"
    );
    let log = std::fs::read_to_string(log_file_of(&started.folder.0));
    assert!(
        log.expect("the store keeps a log")
            .contains("catch_up_changed_nothing"),
        "and the log has that a catch-up went nowhere"
    );
}

#[test]
fn a_limit_moved_while_a_match_caught_up_has_it_wait_its_turn_again() {
    let mut started = a_store("catch-up-limit-moved");
    let match_id = store_a_match(&mut started);
    started.ask(StoreRequest::ChangeSettings(a_moved_limit()));
    started.ask(StoreRequest::CatchUpNow);
    assert!(started.store.job.running, "the stored match catches up");

    started.ask(StoreRequest::ChangeSettings(moved_limit(1)));
    started.end_the_catch_up_well(match_id);
    assert!(
        !started.store.job.running,
        "a catch-up started while the limits were still being moved"
    );
    started.ask(StoreRequest::CatchUpNow);
    assert!(
        started.store.job.running && !started.store.catch_up.is_left(match_id),
        "the match is behind limits that moved after its catch-up began: that is no failure"
    );
    started.let_the_job_end();
}

impl Started {
    /// Two stored matches behind moved limits, with their catch-up begun.
    /// No worker is here, so what its thread sends back is dropped, and
    /// the store is told by hand.
    fn two_matches_catching_up(&mut self) -> [MatchId; 2] {
        let matches = [b"one demo", b"two demo"].map(|bytes| store_a_match_of(self, bytes));
        self.ask(StoreRequest::ChangeSettings(a_moved_limit()));
        self.ask(StoreRequest::CatchUpNow);
        assert!(self.store.job.running, "the stored matches catch up");
        loop {
            let sent = self.from_jobs.recv_timeout(SOON);
            if matches!(sent, Ok(StoreMessage::CatchUpsEnded)) {
                break;
            }
            assert!(sent.is_ok(), "the catch-up's thread ends");
        }
        let _so_far = self.told();
        matches
    }

    fn caught_up_well(&mut self, match_id: MatchId) {
        let job = JobRow {
            state: JobState::Done {
                match_id,
                already_there: false,
            },
            ..catch_up_job(match_id)
        };
        let caught_up = CaughtUp {
            match_id,
            job,
            ran: Duration::ZERO,
        };
        self.store
            .handle(StoreMessage::CatchUpFinished(Box::new(caught_up)));
    }
}

#[test]
fn one_catch_up_takes_many_matches_and_lists_them_once_at_first_and_once_at_the_end() {
    let mut started = a_store("catch-up-listed");
    let [first, second] = started.two_matches_catching_up();
    started.caught_up_well(first);
    assert_eq!(
        names(&started.told()),
        ["matches", "marks"],
        "the first match to end is listed at once"
    );
    started.caught_up_well(second);
    assert!(
        started.told().is_empty(),
        "the next, within two seconds, waits for the list after it"
    );
    started.store.handle(StoreMessage::CatchUpsEnded);
    assert_eq!(
        names(&started.told()),
        ["matches", "marks", "catch-up"],
        "the list is told once more when nothing is left to catch up"
    );
}

#[test]
fn an_import_during_a_catch_up_stops_it_after_the_match_on_hand_and_runs_first() {
    let mut started = a_store("catch-up-import");
    let [first, second] = started.two_matches_catching_up();
    let demo = started.folder.0.join("handed.dem");
    started.ask(StoreRequest::ImportDemos(vec![demo]));
    assert!(
        started.store.catch_up.is_stopping(),
        "the catch-up's workers are told to stop after the match each is on"
    );
    started.caught_up_well(first);
    started.store.handle(StoreMessage::CatchUpsEnded);
    let jobs = jobs_told(&started.told());
    assert_eq!(
        jobs.iter().map(is_running).collect::<Vec<bool>>(),
        [true],
        "the import runs before the match the catch-up did not reach"
    );
    assert_eq!(
        started.store.catch_up.waiting(),
        [second],
        "which waits its turn, and has not failed"
    );
    started.let_the_job_end();
    assert!(
        started.store.job.running && started.store.catch_up.running() == [second],
        "once the import has ended, the match catches up"
    );
    started.let_the_job_end();
}

#[test]
fn a_demo_stored_with_no_record_gets_one_at_the_first_list_of_a_run() {
    let mut started = a_store("demo-records");
    // The import is told of no record, as one by a build from before
    // records were kept, and the match is then listed.
    let match_id = store_a_match(&mut started);
    let rows = started.store.index.matches().expect("the index reads");
    let added = rows.first().map(|row| row.added);
    assert!(added.is_some(), "the match is listed");
    let kept = demo_record(match_id, started.store.library.as_ref());
    let arrived = kept
        .expect("the library reads")
        .map(|record| record.arrived);
    assert_eq!(arrived, added, "the record holds the day the index holds");
    let log = std::fs::read_to_string(log_file_of(&started.folder.0));
    assert!(
        log.expect("the store keeps a log")
            .contains(r#""event":"demo_records_kept","kept":1"#),
        "and the log has how many demos got one"
    );
}

fn verdict_on(flag: usize, verdict: Option<Verdict>, reason: Option<NotOnMe>) -> JudgeRequest {
    let flagged = opened();
    let first = flagged.findings[0].clone();
    // A second flag of the same kind, a round on.
    let offset = u16::try_from(flag).expect("a test judges a few flags");
    let finding = Finding {
        round: first.round + offset,
        tick: Tick(first.tick.0 + i32::from(offset) * 10_000),
        ..first
    };
    JudgeRequest {
        match_id: flagged.match_id,
        player: SteamId(1),
        finding,
        verdict,
        reason,
    }
}

/// The judgments the next start reads, lines and all.
fn read_at_the_next_start(started: &Started) -> Judgments {
    let files = &started.store.files;
    let read = read_judgments(files.judgments.as_ref(), files.judgment_changes.as_ref());
    read.expect("the judgments read").judgments
}

/// The judgments a build that reads no lines finds.
fn read_by_an_older_build(started: &Started) -> Judgments {
    read_kept::<Judgments>(started.store.files.judgments.as_ref()).expect("the file reads")
}

fn changes_file(folder: &std::path::Path) -> PathBuf {
    folder.join("judgments.changes.jsonl")
}

/// The whole write the store makes on a thread when it has a moment,
/// handed back as its loop does.
fn write_whole_beside(started: &mut Started) {
    started.store.write_judgments_whole_beside();
    let written = started.from_jobs.recv_timeout(SOON);
    let written = written.expect("the whole write ends");
    assert!(
        matches!(written, StoreMessage::JudgmentsWritten(Ok(()))),
        "the whole write ends well"
    );
    started.store.handle(written);
}

/// Gives each verdict as the window would ask, and gives the window's own
/// copy what the store told it.
fn judge_all(started: &mut Started, window: &mut Judgments, verdicts: &[JudgeRequest]) {
    for request in verdicts {
        started.ask(StoreRequest::Judge(Box::new(request.clone())));
        for told in started.told() {
            if let StoreEvent::Judgments(judgments) = &told {
                window.clone_from(judgments);
                continue;
            }
            let StoreEvent::Judged(request) = &told else {
                panic!(
                    "a verdict is answered with it alone, not {}",
                    name_of(&told)
                );
            };
            judge(window, request);
        }
    }
}

#[test]
fn a_verdict_is_told_back_and_is_in_its_file() {
    let mut started = a_store("verdict");
    let request = verdict_on(0, Some(Verdict::Right), None);
    started.ask(StoreRequest::Judge(Box::new(request.clone())));
    let told = started.told();
    let [StoreEvent::Judged(told_back)] = told.as_slice() else {
        panic!(
            "a verdict is answered with the verdict, and it was: {:?}",
            names(&told)
        );
    };
    assert_eq!(**told_back, request, "the verdict is told back as asked");
    let kept = read_at_the_next_start(&started);
    assert_eq!(kept.judged.len(), 1, "the next start reads the one verdict");
    assert_eq!(kept.judged[0].verdict, Verdict::Right, "as it was given");
}

/// Verdicts as the review gives them: changed, given a reason, undone.
fn verdicts_changed_and_undone() -> [JudgeRequest; 7] {
    let wrong = verdict_on(0, Some(Verdict::Wrong), None);
    [
        wrong.clone(),
        verdict_on(0, Some(Verdict::Wrong), Some(NotOnMe::TeammatesJob)),
        verdict_on(1, Some(Verdict::Right), None),
        verdict_on(2, Some(Verdict::Wrong), None),
        // Undo of "not on me" on the third flag, and a word changed on
        // the second.
        verdict_on(2, None, None),
        verdict_on(1, Some(Verdict::Wrong), Some(NotOnMe::SaveRound)),
        // Undo of the reason on the first, which gives the verdict back
        // without it.
        wrong,
    ]
}

#[test]
fn verdicts_undone_and_given_reasons_read_back_after_a_crash_as_the_window_holds_them() {
    let mut started = a_store("verdict-crash");
    let mut window = Judgments::default();
    judge_all(&mut started, &mut window, &verdicts_changed_and_undone());
    assert_eq!(window.judged.len(), 2, "two flags hold a verdict");
    assert!(
        window
            .judged
            .iter()
            .all(|judgment| judgment.verdict == Verdict::Wrong),
        "both not on me"
    );
    let mut again = started_again(started);
    let read = read_at_the_next_start(&again);
    assert_eq!(
        read.judged, window.judged,
        "the start gives every line again, in order"
    );
    assert!(
        again.store.judgments.whole_write_in().is_some(),
        "and writes them whole into the file once it has a moment"
    );
    write_whole_beside(&mut again);
    assert_eq!(
        read_by_an_older_build(&again).judged,
        window.judged,
        "where an older build reads them"
    );
    let mut window_again = read.clone();
    judge_all(
        &mut again,
        &mut window_again,
        &[verdict_on(3, Some(Verdict::Right), None)],
    );
    let again = started_again(again);
    assert_eq!(
        read_at_the_next_start(&again).judged,
        window_again.judged,
        "a verdict after that start reads back at the next"
    );
}

#[test]
fn a_last_line_a_crash_cut_short_is_passed_over_and_the_next_verdict_still_reads() {
    let mut started = a_store("verdict-torn");
    let mut window = Judgments::default();
    judge_all(
        &mut started,
        &mut window,
        &[verdict_on(0, Some(Verdict::Right), None)],
    );
    let changes = changes_file(&started.folder.0);
    let mut text = std::fs::read_to_string(&changes).expect("the line was written");
    let torn = text.clone();
    // Half of a second line, then zeros, as a power cut can leave.
    text.push_str(&torn[..torn.len() / 2]);
    text.push_str("\0\0\0\0");
    std::fs::write(&changes, text).expect("the temp folder is writable");
    let mut again = started_again(started);
    assert!(
        !again.at_start.contains(&"said"),
        "a line cut short is nothing to say: {:?}",
        again.at_start
    );
    assert_eq!(
        read_at_the_next_start(&again).judged,
        window.judged,
        "the whole line reads, and the cut one is passed over"
    );
    // The start wrote the file whole: put the cut line back after it, as
    // when that write failed, and give one more verdict after it.
    let line_and_tail = std::fs::read_to_string(&changes).unwrap_or_default() + &torn[..9];
    std::fs::write(&changes, line_and_tail).expect("the temp folder is writable");
    judge_all(
        &mut again,
        &mut window,
        &[verdict_on(1, Some(Verdict::Wrong), None)],
    );
    let again = started_again(again);
    assert_eq!(
        read_at_the_next_start(&again).judged,
        window.judged,
        "a verdict kept after a cut line is a line of its own"
    );
}

#[test]
fn lines_left_from_before_a_whole_write_give_nothing_again() {
    let mut started = a_store("verdict-between");
    let mut window = Judgments::default();
    judge_all(
        &mut started,
        &mut window,
        &[verdict_on(0, Some(Verdict::Right), None)],
    );
    let changes = changes_file(&started.folder.0);
    let before = std::fs::read_to_string(&changes).expect("the line was written");
    // A later word on the flag, then a whole write that the app did not
    // live to empty the lines after: the old line is still there.
    judge_all(
        &mut started,
        &mut window,
        &[verdict_on(0, Some(Verdict::Wrong), None)],
    );
    started.ask(StoreRequest::SumTimes);
    std::fs::write(&changes, before).expect("the temp folder is writable");
    let again = started_again(started);
    let read = read_at_the_next_start(&again);
    assert_eq!(
        read.judged, window.judged,
        "the old line does not undo the later word"
    );
    assert_eq!(
        read.judged[0].verdict,
        Verdict::Wrong,
        "which was not on me"
    );
}

#[test]
fn lines_after_a_file_an_older_build_wrote_are_set_aside_and_said() {
    let mut started = a_store("verdict-older");
    let mut window = Judgments::default();
    judge_all(
        &mut started,
        &mut window,
        &[verdict_on(0, Some(Verdict::Right), None)],
    );
    // An older build writes the file whole, with no number, and with a
    // word of its own on another flag.
    let mut older_word = Judgments::default();
    judge(&mut older_word, &verdict_on(1, Some(Verdict::Wrong), None));
    save_kept(&older_word, started.store.files.judgments.as_ref()).expect("the file is written");
    let folder = started.folder.0.clone();
    let again = started_again(started);
    assert_eq!(
        again.said_at_start,
        [sentence(&Problem::JudgmentChangesSetAside)],
        "the start says the lines were set aside"
    );
    assert_eq!(
        read_at_the_next_start(&again).judged,
        older_word.judged,
        "the judgments are what the older build left"
    );
    let mut aside = changes_file(&folder).into_os_string();
    aside.push(".damaged");
    assert!(
        std::fs::read_to_string(aside).is_ok_and(|text| text.contains("\"follows\"")),
        "the lines are kept beside, whole"
    );
}

#[test]
fn the_whole_file_is_written_beside_the_store_and_a_verdict_meanwhile_is_kept() {
    let mut started = a_store("verdict-beside");
    let mut window = Judgments::default();
    let [first, meanwhile] = [0, 1].map(|flag| verdict_on(flag, Some(Verdict::Right), None));
    judge_all(&mut started, &mut window, &[first]);
    let is_due = |started: &Started| started.store.judgments.whole_write_in().is_some();
    assert!(
        is_due(&started),
        "the whole file is due once verdicts have come"
    );
    started.store.write_judgments_whole_beside();
    assert!(!is_due(&started), "and not again while it is written");
    judge_all(&mut started, &mut window, &[meanwhile]);
    let written = started.from_jobs.recv_timeout(SOON);
    started.store.handle(written.expect("the write ends"));
    let lines = std::fs::read_to_string(changes_file(&started.folder.0)).unwrap_or_default();
    assert!(
        !lines.is_empty(),
        "the line given meanwhile is still after the file"
    );
    assert_eq!(
        read_by_an_older_build(&started).judged.len(),
        1,
        "the file holds the verdict given before the copy"
    );
    assert!(
        is_due(&started),
        "the one given while it was written is due"
    );
    let again = started_again(started);
    assert_eq!(
        read_at_the_next_start(&again).judged,
        window.judged,
        "and reads back with the other"
    );
}

#[test]
fn quitting_leaves_the_whole_file_holding_every_verdict_for_an_older_build() {
    let mut started = a_store("verdict-quit");
    let mut window = Judgments::default();
    let verdicts: Vec<JudgeRequest> = (0..5)
        .map(|flag| verdict_on(flag, Some(Verdict::Right), None))
        .collect();
    judge_all(&mut started, &mut window, &verdicts);
    started.ask(StoreRequest::SumTimes);
    assert_eq!(
        read_by_an_older_build(&started).judged,
        window.judged,
        "the file holds them all"
    );
    let lines = std::fs::read_to_string(changes_file(&started.folder.0));
    assert_eq!(
        lines.ok().as_deref(),
        Some(""),
        "and no line is left after it"
    );
}

#[test]
fn a_setting_that_cannot_be_kept_is_said_and_the_kept_one_told_again() {
    let mut started = a_store("unkept");
    // A kept file is written beside itself first, under this name. A
    // folder there makes the write fail on every system.
    let mut written_first = settings_file(&started.folder.0).into_os_string();
    written_first.push(".new");
    std::fs::create_dir_all(&written_first).expect("the temp folder is writable");

    let me = SettingsChange::Me(Some(SteamId(7)));
    started.ask(StoreRequest::ChangeSettings(me));
    let told = started.told();
    let [StoreEvent::Said(said), StoreEvent::Settings(kept)] = told.as_slice() else {
        panic!(
            "a setting that is not kept is said, and it was: {:?}",
            names(&told)
        );
    };
    assert_eq!(
        said,
        &sentence(&Problem::SettingsNotKept),
        "the user is told the setting was not kept"
    );
    let as_kept = Settings {
        me_guess_off: true,
        ..Settings::default()
    };
    assert_eq!(
        kept.as_ref(),
        &as_kept,
        "the window, which showed the change at once, is told what is kept"
    );
}

#[test]
fn no_clip_is_deleted_while_a_recording_runs() {
    let mut started = a_store("delete");
    let clips = started.folder.0.join(CLIPS_FOLDER);
    std::fs::create_dir_all(&clips).expect("the temp folder is writable");
    let clip = clips.join("a.mp4");
    std::fs::write(&clip, b"a clip").expect("the temp folder is writable");

    started.store.recorder.recording = true;
    started.ask(StoreRequest::DeleteClips(vec![clip.clone()]));
    assert_eq!(
        names(&started.told()),
        ["clips deleted"],
        "the delete is answered with why it did nothing"
    );
    assert!(clip.exists(), "a clip was removed under a recording");

    started.store.recorder.recording = false;
    started.ask(StoreRequest::DeleteClips(vec![clip.clone()]));
    assert_eq!(
        names(&started.told()),
        ["clips deleted", "clip space"],
        "what was freed is said, then how much the clips take now"
    );
    assert!(!clip.exists(), "the clip is still there after its delete");
}

/// Off Windows the setup would fetch HLAE and FFmpeg for Windows, 1 GB.
#[cfg(not(windows))]
#[test]
fn off_windows_setting_up_recording_says_clips_need_windows_and_downloads_nothing() {
    let mut started = a_store("setup");
    started.ask(StoreRequest::SetUpRecorder);
    let told = started.told();
    let shown = told.iter().find_map(|event| {
        let StoreEvent::Recorder(shown) = event else {
            return None;
        };
        Some(shown.tools)
    });
    assert_eq!(
        shown,
        Some(csmango_engine::RecordingTools::NeedsWindows),
        "Settings says what recording needs here, not that it can be set up"
    );
    let sent = started.from_jobs.recv_timeout(SOON);
    let StoreMessage::RecorderSetUp(done) = sent.expect("the setup ends") else {
        panic!("the setup's thread sends what it did");
    };
    assert_eq!(
        done,
        Err(Problem::ClipsNeedWindows),
        "the setup stops before any download"
    );
}

#[test]
fn a_watch_in_the_game_that_fails_is_said_and_logged() {
    let mut started = a_store("watch");
    let moment = WatchMoment {
        match_id: MatchId([7; 32]),
        tick: Tick(0),
        viewer: "a player".to_owned(),
    };
    started.ask(StoreRequest::WatchInGame(Box::new(moment)));
    let ends = Instant::now() + SOON;
    let said = loop {
        if let Ok(StoreEvent::ClipsSaid(said)) = started.told.try_recv() {
            break said;
        }
        assert!(Instant::now() < ends, "a watch the PC can't start is said");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_ne!(said, WATCH_STARTED, "no game starts on the test's PC");
    let log = std::fs::read_to_string(log_file_of(&started.folder.0));
    assert!(
        log.expect("the store keeps a log").contains("problem_said"),
        "the log has what the user was told, as with every problem said"
    );
}

/// What a recording of this match hands the store when it ends.
fn a_run_of(match_id: MatchId, takes: Result<Vec<ClipOutcome>, Problem>) -> StoreMessage {
    let clips = MatchClips {
        match_id,
        subject: None,
        players: Vec::new(),
        rounds: Vec::new(),
        plan: RecordingPlan::default(),
        peeks: Vec::new(),
    };
    StoreMessage::ClipsRecorded(Box::new(Recorded {
        clips,
        takes: takes.map(Reply::of),
        ran: Duration::ZERO,
    }))
}

/// A store with two matches waiting to be recorded by themselves.
fn a_store_with_two_to_record(name: &str) -> (Started, [MatchId; 2]) {
    let mut started = a_store(name);
    let waiting = [MatchId([1; 32]), MatchId([2; 32])];
    for match_id in waiting {
        started.store.queue_clips_of(match_id);
    }
    started.told();
    (started, waiting)
}

fn queue_kept(started: &Started) -> ClipQueue {
    read_kept(started.store.files.clip_queue.as_ref()).expect("the queue file is read")
}

/// Why recording by itself gave the match up, as its clips screen was
/// last told.
fn gave_up_told(told: &[StoreEvent]) -> Option<String> {
    let clips = |event: &StoreEvent| {
        if let StoreEvent::Clips(shown) = event {
            return Some(shown.gave_up.clone());
        }
        None
    };
    let last = told.iter().rev().find_map(clips);
    last.expect("the clips screen is told after a run")
}

#[test]
fn a_run_that_made_no_clip_keeps_its_match_and_the_queue_waits_for_the_user() {
    let (mut started, [first, second]) = a_store_with_two_to_record("no-clips");

    started
        .store
        .handle(a_run_of(first, Ok(vec![ClipOutcome::Missing])));

    assert!(
        started.store.recorder.paused,
        "the game is not started again for the next match by itself"
    );
    let queue = queue_kept(&started);
    assert_eq!(queue.matches, [first, second], "the match keeps its place");
    assert_eq!(tries_of(queue.state_of(first)), 1, "with its one try noted");
    assert_eq!(
        gave_up_told(&started.told()),
        None,
        "it has a second try, so its clips screen does not call it given up"
    );
}

#[test]
fn a_run_the_pc_was_not_ready_for_leaves_the_queue_going() {
    let (mut started, [first, _]) = a_store_with_two_to_record("not-ready");

    started
        .store
        .handle(a_run_of(first, Err(Problem::SteamNotRunning)));

    assert!(
        !started.store.recorder.paused,
        "a closed Steam says nothing about the recorder"
    );
    assert_eq!(
        tries_of(queue_kept(&started).state_of(first)),
        1,
        "the match waits its minute, as an import the PC was not ready for"
    );
}

#[test]
fn a_match_given_up_says_why_on_its_clips_screen_until_it_is_recorded() {
    let (mut started, [first, second]) = a_store_with_two_to_record("gave-up");
    for _ in 0..2 {
        started
            .store
            .handle(a_run_of(first, Err(Problem::RecordingTimedOut)));
    }

    assert_eq!(
        gave_up_told(&started.told()),
        Some(sentence(&Problem::RecordingTimedOut)),
        "after the second failed run the reason stays with the match"
    );
    assert_eq!(queue_kept(&started).to_record(), 1, "one is left to record");

    let recorded = ClipOutcome::Recorded { bytes: 1 };
    started.store.handle(a_run_of(first, Ok(vec![recorded])));

    assert_eq!(
        gave_up_told(&started.told()),
        None,
        "recorded, it says so no more"
    );
    let queue = queue_kept(&started);
    assert_eq!(queue.matches, [second], "and has left the queue");
    assert_eq!(queue.tried, [], "with its state");
}

/// The jobs as the window was last told them.
fn jobs_told(told: &[StoreEvent]) -> Vec<JobRow> {
    let mut jobs = Vec::new();
    for event in told {
        if let StoreEvent::Imports(told) = event {
            jobs.clone_from(told);
        }
    }
    jobs
}

fn is_running(job: &JobRow) -> bool {
    matches!(job.state, JobState::Running { .. })
}

#[test]
fn an_import_that_ends_lets_the_next_one_start() {
    let mut started = a_store("imports");
    let demos = ["one.dem", "two.dem"].map(|name| started.folder.0.join(name));
    started.ask(StoreRequest::ImportDemos(demos.to_vec()));
    let jobs = jobs_told(&started.told());
    assert_eq!(
        jobs.iter().map(is_running).collect::<Vec<bool>>(),
        [true, false],
        "one import runs at a time, the first one first"
    );

    // No worker program is there to run it, so the first ends at once.
    started.let_the_job_end();
    let told = started.told();
    assert_eq!(
        names(&told),
        ["imports", "activity", "imports"],
        "the ended import is told and shown as recent, then the next as running"
    );
    let jobs = jobs_told(&told);
    assert_eq!(
        jobs.iter().map(is_running).collect::<Vec<bool>>(),
        [false, true],
        "the second import runs once the first has ended"
    );

    started.let_the_job_end();
    assert!(
        !started.store.job.running,
        "the store still waits for an import that could not start"
    );
}
