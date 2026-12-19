// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use common::store::{MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    AimAsk, ArchiveFile, ClipView, DriverError, MatchAsk, PlayerSlot, Problem, RecorderDriver,
    RecorderFacts, RecordingJob, Settings, SettingsDriver, SteamId, Take, Tick, UNTUNED,
    WatchRequest, open_match, read_settings,
};
use csmango_feature_clips::{
    ClipSwitch, ClipSwitchController, MatchClips, PlanClipsController, RecordClipsController,
    RecordRequest, WatchClipController, WatchInGame, clip_lines, clip_state, clips_summary,
    line_state, plan_request, recorded_sentence, unpacked_demo,
};

/// The clips of the hand-written demo for the player with this Steam ID.
/// Player 3 is killed by player 2 at tick 120 of round 1, which starts at
/// tick 100.
fn clips_of(steam_id: u64) -> MatchClips {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let open = open_match(
        MatchAsk {
            match_id: match_id(&store),
            tuning: &UNTUNED,
        },
        drivers_of(&store),
        &mut Vec::new(),
    )
    .expect("the match is stored");
    let settings = Settings {
        my_steam_id: Some(SteamId(steam_id)),
        ..Settings::default()
    };
    let request = plan_request(&open, &settings).expect("I have said who I am");
    let controller = PlanClipsController {
        store: drivers_of(&store),
    };
    controller.plan(&request).expect("the match reads").value
}

#[test]
fn my_death_is_planned_as_two_clips_and_listed_as_one_line() {
    let clips = clips_of(3);
    let views: Vec<ClipView> = clips.plan.clips.iter().map(|clip| clip.view).collect();
    assert_eq!(
        views,
        [ClipView::Own, ClipView::Killer],
        "my one death in the rounds, from both players' eyes"
    );
    let lines = clip_lines(&clips);
    assert_eq!(lines.len(), 1, "one line for the one death");
    let line = &lines[0];
    assert_eq!(line.title, "Round 1, killed by player 2", "who and when");
    assert_eq!(
        (line.own, line.killer),
        (0, Some(1)),
        "the line's two clips"
    );
    assert_eq!(
        (line.round, line.from),
        (1, Tick(100)),
        "the replay of the moment starts where the clips do: at the round's first tick"
    );
    assert_eq!(
        line.fight,
        AimAsk {
            player: PlayerSlot(2),
            tick: Tick(120),
            opponent: Some(PlayerSlot(1)),
        },
        "the Aim view shows my fight with the killer at the death"
    );
}

#[test]
fn nothing_is_planned_until_i_say_who_i_am_or_when_i_did_not_play() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let open = open_match(
        MatchAsk {
            match_id: match_id(&store),
            tuning: &UNTUNED,
        },
        drivers_of(&store),
        &mut Vec::new(),
    )
    .expect("the match is stored");
    assert_eq!(
        plan_request(&open, &Settings::default()),
        None,
        "no request without a player to plan for"
    );
    let stranger = clips_of(99);
    assert_eq!(
        (stranger.subject, stranger.plan.clips.len()),
        (None, 0),
        "a match I did not play in has no clips of mine"
    );
}

#[test]
fn the_list_says_what_is_recorded_and_how_much_there_is() {
    let clips = clips_of(3);
    let kept = [Some(3 * 1024 * 1024), None];
    let summary = clips_summary(&clips, &kept);
    assert!(
        summary.starts_with("1 of 2 clips recorded, "),
        "one file of the two is there: {summary}"
    );
    assert_eq!(
        clip_state(kept[0]),
        "recorded, 3.0 MB",
        "a file's size in megabytes"
    );
    assert_eq!(clip_state(kept[1]), "not recorded yet", "no file yet");
    let line = &clip_lines(&clips)[0];
    let length = &line.length;
    assert_eq!(
        line_state(line, &[None, None]),
        format!("{length}, not recorded yet"),
        "a moment with no file says so once"
    );
    assert_eq!(
        line_state(line, &kept),
        format!("{length}. Mine: recorded, 3.0 MB. Killer's: not recorded yet"),
        "once one is there, each view says where it stands"
    );
}

/// A recorder that notes what it was asked and records every other clip.
struct Recorder {
    facts: RecorderFacts,
    asked: Mutex<Vec<String>>,
}

fn recorder(game_running: bool) -> Recorder {
    Recorder {
        facts: RecorderFacts {
            game_found: true,
            recorder_found: true,
            game_running,
        },
        asked: Mutex::new(Vec::new()),
    }
}

impl Recorder {
    fn note(&self, note: String) {
        self.asked
            .lock()
            .expect("no test panics while noting")
            .push(note);
    }

    fn noted(&self) -> Vec<String> {
        self.asked
            .lock()
            .expect("no test panics while noting")
            .clone()
    }
}

impl RecorderDriver for Recorder {
    fn facts(&self) -> Result<RecorderFacts, DriverError> {
        Ok(self.facts)
    }

    fn record(&self, job: &RecordingJob<'_>, _: Duration) -> Result<Vec<Take>, DriverError> {
        let note = format!("record {} into {}", job.demo.display(), job.clips.display());
        self.note(note);
        let take = |place: usize| match place % 2 {
            0 => Take::Recorded { bytes: 10 },
            _ => Take::Missing,
        };
        Ok((0..job.plan.clips.len()).map(take).collect())
    }

    fn watch(&self, watch: &WatchRequest<'_>) -> Result<(), DriverError> {
        let note = format!("watch {} at {}", watch.viewer, watch.tick.0);
        self.note(note);
        Ok(())
    }

    fn install(&self, files: &[ArchiveFile]) -> Result<(), DriverError> {
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        self.note(format!("install {}", names.join(", ")));
        Ok(())
    }
}

#[test]
fn a_run_hands_the_recorder_the_demo_and_the_clips_folder_and_says_how_it_went() {
    let recorder = recorder(false);
    let request = RecordRequest {
        clips: clips_of(3),
        demo: PathBuf::from("recording/match.dem"),
        clips_folder: PathBuf::from("clips"),
        settings: Settings::default().clips,
    };
    let controller = RecordClipsController {
        recorder: &recorder,
    };
    let reply = controller.record(&request).expect("the recorder is ready");
    assert_eq!(
        reply.value,
        [Take::Recorded { bytes: 10 }, Take::Missing],
        "one take per planned clip"
    );
    assert_eq!(
        reply.sentences,
        ["Recorded 1 of 2 clips. The game left no file for 1."],
        "the user is told what came of the run"
    );
    assert_eq!(
        recorder.noted(),
        ["record recording/match.dem into clips"],
        "one run for the whole match"
    );
}

#[test]
fn nothing_is_recorded_or_watched_while_the_game_is_open() {
    let recorder = recorder(true);
    let request = RecordRequest {
        clips: clips_of(3),
        demo: PathBuf::from("recording/match.dem"),
        clips_folder: PathBuf::from("clips"),
        settings: Settings::default().clips,
    };
    let record = RecordClipsController {
        recorder: &recorder,
    };
    let store = MemoryStore::default();
    let watch = WatchClipController {
        recorder: &recorder,
        library: &store,
    };
    assert_eq!(
        record.record(&request),
        Err(Problem::GameIsOpen),
        "no run beside a game"
    );
    assert_eq!(
        watch.watch(&moment(&store)).map(|reply| reply.value),
        Err(Problem::GameIsOpen),
        "and no second game beside it"
    );
    assert!(
        recorder.noted().is_empty(),
        "the recorder was never started"
    );
    assert!(
        store.unpacked.borrow().is_empty(),
        "and a refusal unpacks no demo"
    );
}

/// The hand-written match's round 1, watched through player 3's eyes.
fn moment(store: &MemoryStore) -> WatchInGame {
    import(store, "1").expect("the demo is sound");
    WatchInGame {
        match_id: match_id(store),
        work_folder: PathBuf::from("recording"),
        tick: Tick(100),
        viewer: "player 3".to_owned(),
    }
}

#[test]
fn watching_a_moment_names_the_player_and_the_tick_to_the_recorder() {
    let (recorder, store) = (recorder(false), MemoryStore::default());
    let controller = WatchClipController {
        recorder: &recorder,
        library: &store,
    };
    controller
        .watch(&moment(&store))
        .expect("the game is closed");
    assert_eq!(
        recorder.noted(),
        ["watch player 3 at 100"],
        "the game opens on that tick through that player's eyes"
    );
    assert_eq!(
        store.unpacked.borrow().len(),
        1,
        "with the match's demo unpacked for it to play"
    );
}

#[test]
fn a_skipped_clip_is_said_with_its_reason() {
    let takes = [Take::Recorded { bytes: 1 }, Take::Skipped];
    assert_eq!(
        recorded_sentence(&takes),
        "Recorded 1 of 2 clips. 1 were skipped: the player's name cannot be given to the game.",
        "a name the game cannot be given is not a silent gap"
    );
}

#[test]
fn the_demo_is_unpacked_under_a_short_name_in_the_recording_folder() {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let id = match_id(&store);
    let demo = unpacked_demo(id, &store, Path::new("recording")).expect("the demo unpacks");
    let hex = id.hex();
    assert_eq!(
        demo,
        Path::new("recording").join(format!("{}.dem", &hex[..16])),
        "sixteen digits of the match and the ending the game expects"
    );
}

/// A settings file kept in memory.
#[derive(Default)]
struct KeptSettings {
    text: Mutex<Option<String>>,
}

impl SettingsDriver for KeptSettings {
    fn read(&self) -> Result<Option<String>, DriverError> {
        Ok(self.text.lock().expect("one test at a time").clone())
    }

    fn write(&self, settings: &str) -> Result<(), DriverError> {
        *self.text.lock().expect("one test at a time") = Some(settings.to_owned());
        Ok(())
    }
}

#[test]
fn recording_by_itself_is_on_at_first_and_turning_it_off_is_kept_for_the_next_run() {
    let kept = KeptSettings::default();
    let first = read_settings(&kept, &mut Vec::new()).expect("no file reads as the defaults");
    assert!(first.clips.record_by_itself, "on until the user says no");
    let controller = ClipSwitchController { settings: &kept };
    let reply = controller
        .set(ClipSwitch::RecordByItself, false)
        .expect("the settings are kept");
    assert!(
        !reply.value.clips.record_by_itself,
        "the reply holds the choice"
    );
    let next = read_settings(&kept, &mut Vec::new()).expect("the file reads back");
    assert!(!next.clips.record_by_itself, "the next run reads it");
    assert_eq!(
        next.clips.idle_minutes, first.clips.idle_minutes,
        "nothing else changes"
    );
    controller
        .set(ClipSwitch::RecordByItself, true)
        .expect("the settings are kept");
    let again = read_settings(&kept, &mut Vec::new()).expect("the file reads back");
    assert!(again.clips.record_by_itself, "and it can be turned back on");
}

#[test]
fn stretching_clips_to_wide_is_off_at_first_and_kept_once_turned_on() {
    let kept = KeptSettings::default();
    let first = read_settings(&kept, &mut Vec::new()).expect("no file reads as the defaults");
    assert!(
        !first.clips.stretch_to_wide,
        "clips keep the game's own shape until asked"
    );
    let controller = ClipSwitchController { settings: &kept };
    let reply = controller
        .set(ClipSwitch::StretchToWide, true)
        .expect("the settings are kept");
    assert!(
        reply.value.clips.stretch_to_wide,
        "the reply holds the choice"
    );
    let next = read_settings(&kept, &mut Vec::new()).expect("the file reads back");
    assert!(next.clips.stretch_to_wide, "the next run reads it");
    assert!(
        next.clips.record_by_itself,
        "the other switch is left alone"
    );
}
