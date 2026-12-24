// The engine's in-memory doubles, shared by path: a test helper is not
// something one crate may depend on another for.
#[path = "../../csmango_engine/tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use common::store::{MemoryStore, drivers_of, import, match_id};
use csmango_engine::{
    AimAsk, ArchiveFile, ClipAnchor, ClipOutcome, ClipView, DriverError, MatchAsk, PlayerSlot,
    Problem, RecorderDriver, RecorderFacts, RecordingJob, Settings, SteamId, Tick, UNTUNED,
    WatchRequest, open_match,
};
use csmango_feature_clips::{
    ClipLineKind, MatchClips, PlanClipsController, RecordClipsController, RecordRequest,
    WatchClipController, WatchInGame, clip_lines, clip_state, clips_summary, line_state,
    plan_request, recorded_sentence, unpacked_demo,
};

fn clips_of(steam_id: u64) -> MatchClips {
    let store = MemoryStore::default();
    import(&store, "1").expect("the demo is sound");
    let open = open_match(
        MatchAsk {
            match_id: match_id(&store),
            tuning: &UNTUNED,
        },
        drivers_of(&store),
    )
    .expect("the match is stored");
    let settings = Settings {
        my_steam_id: Some(SteamId(steam_id)),
        ..Settings::default()
    };
    let request = plan_request(&open, &settings).expect("I have said who I am");
    let controller = PlanClipsController {
        store: drivers_of(&store),
        tuning: &UNTUNED,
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
    assert_eq!(line.kind, ClipLineKind::Death, "the line is about my death");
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
        summary.starts_with("1 of 2 clips, "),
        "one file of the two is there: {summary}"
    );
    assert_eq!(
        clip_state(kept[0]),
        "recorded, 3.0 MB",
        "a file's size in megabytes"
    );
    assert_eq!(clip_state(kept[1]), "not recorded", "no file yet");
    let line = &clip_lines(&clips)[0];
    let length = &line.length;
    assert_eq!(
        line_state(line, &[None, None]),
        format!("{length}, not recorded"),
        "a moment with no file says so once"
    );
    assert_eq!(
        line_state(line, &kept),
        format!("{length}. Mine: recorded, 3.0 MB. Killer's: not recorded"),
        "once one is there, each view says where it stands"
    );
}

/// My death's clips, as if only a peek had asked for them.
fn peek_clips() -> MatchClips {
    let mut clips = clips_of(3);
    for clip in &mut clips.plan.clips {
        clip.anchor = ClipAnchor::Peek(0);
        clip.triggers = vec!["peek"];
    }
    clips
}

#[test]
fn a_peek_line_names_who_it_was_against_and_calls_the_second_view_theirs() {
    let clips = peek_clips();
    let line = &clip_lines(&clips)[0];
    assert_eq!(
        line.title, "Round 1, peek against player 2",
        "a peek is not a death, so nobody is called the killer"
    );
    assert_eq!(line.kind, ClipLineKind::Peek, "the line is about a peek");
    let length = &line.length;
    assert_eq!(
        line_state(line, &[Some(3 * 1024 * 1024), None]),
        format!("{length}. Mine: recorded, 3.0 MB. Theirs: not recorded"),
        "the opponent's view is theirs, not the killer's"
    );
}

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

    fn record(&self, job: &RecordingJob<'_>, _: Duration) -> Result<Vec<ClipOutcome>, DriverError> {
        let note = format!("record {} into {}", job.demo.display(), job.clips.display());
        self.note(note);
        let take = |place: usize| match place % 2 {
            0 => ClipOutcome::Recorded { bytes: 10 },
            _ => ClipOutcome::Missing,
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
        [ClipOutcome::Recorded { bytes: 10 }, ClipOutcome::Missing],
        "one take per planned clip"
    );
    assert_eq!(
        reply.sentences,
        ["Recorded 1 of 2 clips. 1 missing."],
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
    let takes = [ClipOutcome::Recorded { bytes: 1 }, ClipOutcome::Skipped];
    assert_eq!(
        recorded_sentence(&takes),
        "Recorded 1 of 2 clips. 1 skipped: player name not supported.",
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
