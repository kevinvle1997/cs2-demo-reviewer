//! The store's own sequences, on a store opened in a folder of the test's
//! own: what it says, in which order, and what it starts. The store is the
//! real one, with its files and its index. A test calls `start` and
//! `handle` as the store's loop does, and hands on what a job sends back.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use csmango_driver_os::settings_file;
use csmango_engine::{
    ImportDrivers, JobRow, JobState, Judgments, MatchId, Problem, RULES, Settings, SettingsChange,
    SteamId, ThresholdOf, UNTUNED, Verdict, catch_up_job, import_demo, radar_file_name, read_kept,
    threshold_rows,
};
use csmango_feature_review::JudgeRequest;
use futures_channel::mpsc::{UnboundedReceiver, unbounded};

use super::radar::PNG_END;
use super::{
    CLIPS_FOLDER, MAPS_FOLDER, Store, StoreEvent, StoreMessage, StorePlaces, StoreRequest,
    UserData, sentence,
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
                StoreMessage::JobFinished(_) | StoreMessage::CatchUpFinished(_)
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
    let folder = std::env::temp_dir().join(format!("csmango-store-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the temp folder is writable");
    // Told not to guess who the user is, the store does not read who is
    // signed in to Steam on the PC that runs the test.
    let no_guess = r#"{"me_guess_off":true}"#;
    std::fs::write(settings_file(&folder), no_guess).expect("the temp folder is writable");
    let (work, from_jobs) = channel();
    let (tell, told) = unbounded();
    let places = StorePlaces {
        data_folder: folder.clone(),
        worker: folder.join("no worker here"),
    };
    let mut store = Store::open(places, work, tell).expect("a store opens in an empty folder");
    store.start();
    let mut started = Started {
        store,
        from_jobs,
        told,
        at_start: Vec::new(),
        folder: OwnFolder(folder),
    };
    started.at_start = names(&started.told());
    started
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
        StoreEvent::Judgments(_) => "judgments",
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
        StoreEvent::Recorder(_) => "recorder",
        StoreEvent::Activity(_) => "activity",
    }
}

/// Stores the hand-written match of the engine's tests as the worker
/// stores an import, with the limits the store has, and lists it.
fn store_a_match(started: &mut Started) -> MatchId {
    let demo = Scripted(eventful_demo(), "1");
    let drivers = ImportDrivers {
        demo: &demo,
        store: started.store.store(),
        now: &|| Duration::ZERO,
        stage: &|_| {},
        tuning: &started.store.tuning,
    };
    let imported = import_demo(b"a demo", &drivers).expect("the demo is sound");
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
            if matches!(sent, StoreMessage::CatchUpFinished(_)) {
                break;
            }
        }
        let done = JobRow {
            state: JobState::Done { match_id },
            ..catch_up_job(match_id)
        };
        self.store.handle(StoreMessage::CatchUpFinished(done));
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

#[test]
fn a_verdict_is_told_back_and_is_in_its_file() {
    let mut started = a_store("verdict");
    let flagged = opened();
    let request = JudgeRequest {
        match_id: flagged.match_id,
        player: SteamId(1),
        finding: flagged.findings[0].clone(),
        verdict: Some(Verdict::Right),
        reason: None,
    };
    started.ask(StoreRequest::Judge(Box::new(request)));
    let told = started.told();
    let [StoreEvent::Judgments(told_back)] = told.as_slice() else {
        panic!(
            "a verdict is answered with the judgments, and it was: {:?}",
            names(&told)
        );
    };
    assert_eq!(told_back.judged.len(), 1, "the one verdict is told back");
    let kept = read_kept::<Judgments>(started.store.files.judgments.as_ref());
    assert_eq!(
        kept.as_ref(),
        Ok(told_back),
        "what is told back is what the file holds"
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
        kept, &as_kept,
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
