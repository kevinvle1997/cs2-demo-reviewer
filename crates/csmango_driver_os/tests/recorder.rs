use std::path::{Path, PathBuf};
use std::time::Duration;

use csmango_driver_os::{
    Crop, HlaePlaces, ScriptFile, crop_in, fill_filter, frame_size_in, game_listed_in,
    hlae_arguments, hlae_script, hlae_watch_script, replay_recorder_driver, steam_environment,
    steam_folder_in, steam_libraries_in, steam_listed_in,
};
use csmango_engine::{
    ClipAnchor, ClipOutcome, ClipRequest, ClipSettings, ClipView, MatchId, PlayerFact, PlayerSlot,
    Reason, RecordingJob, RecordingPlan, RunAnswer, RunJob, RunLine, RunTranscript, SteamId, Team,
    Tick, WatchRequest,
};

fn player(slot: u8, name: &str) -> PlayerFact {
    PlayerFact {
        slot: PlayerSlot(slot),
        steam_id: SteamId(u64::from(slot)),
        name: name.to_owned(),
        team: Team::A,
    }
}

fn clip(view: ClipView, viewer: u8) -> ClipRequest {
    ClipRequest {
        round: 3,
        anchor: ClipAnchor::Kill(4),
        subject: PlayerSlot(0),
        view,
        viewer: PlayerSlot(viewer),
        first: Tick(4_000),
        last: Tick(4_400),
        moment: Tick(4_272),
        triggers: vec!["death"],
    }
}

fn script_of(players: &[PlayerFact]) -> csmango_driver_os::HlaeScript {
    let plan = RecordingPlan {
        clips: vec![clip(ClipView::Own, 0), clip(ClipView::Killer, 7)],
    };
    let job = RecordingJob {
        match_id: MatchId([0xab; 32]),
        demo: Path::new("rec/match.dem"),
        clips: Path::new("clips"),
        players,
        plan: &plan,
        settings: &ClipSettings::default(),
    };
    hlae_script(&job)
}

fn text<'a>(files: &'a [ScriptFile], name: &str) -> &'a str {
    let file = files.iter().find(|file| file.name == name);
    file.map_or("", |file| file.text.as_str())
}

#[test]
fn a_run_sets_up_the_recording_and_starts_its_first_pass_once_the_demo_plays() {
    let script = script_of(&[player(0, "me"), player(7, "the killer")]);
    let entry = text(&script.files, "csmango/record.cfg");
    let lines: Vec<&str> = entry.lines().collect();
    assert_eq!(
        lines,
        [
            "mirv_streams record fps 120",
            "mirv_streams record screen enabled 1",
            r#"mirv_streams settings add ffmpeg csmango "-c:v libx264 -preset fast -crf 18 -pix_fmt yuv420p {QUOTE}{AFX_STREAM_PATH}\video.mp4{QUOTE}""#,
            "mirv_streams record screen settings csmango",
            "mirv_cmd clear",
            "mirv_cmd addAtTick 16 exec csmango/pass_0",
            r#"playdemo "rec/match.dem""#,
        ],
        "frame rate, encoder, the first pass at the demo's tick 16, then the demo"
    );
}

#[test]
fn each_view_of_a_death_is_a_pass_of_its_own_over_the_same_ticks() {
    let script = script_of(&[player(0, "me"), player(7, "the killer")]);
    let pass = |number: u8, clip: u8| {
        format!(
            "mirv_cmd clear\n\
             mirv_cmd addAtTick 3936 exec csmango/take_{clip}_look\n\
             mirv_cmd addAtTick 4000 mirv_streams record start\n\
             mirv_cmd addAtTick 4400 exec csmango/take_{clip}_stop\n\
             demo_gototick 3920\n\
             demo_resume\n\
             pass {number}"
        )
    };
    for (number, clip) in [(0, 0), (1, 1)] {
        let name = format!("csmango/pass_{number}.cfg");
        let written = format!("{}pass {number}", text(&script.files, &name));
        assert_eq!(written, pass(number, clip), "{name}");
    }
}

#[test]
fn a_take_looks_through_its_viewer_and_the_last_one_closes_the_game() {
    let script = script_of(&[player(0, "me"), player(7, "the killer")]);
    let stem = "abababababababab_p0_r03_k4";
    let folder = |view: &str| Path::new("clips").join(format!("{stem}_{view}"));
    assert_eq!(
        text(&script.files, "csmango/take_1_look.cfg"),
        format!(
            "spec_player \"the killer\"\nmirv_panorama panelStyle panelId=HudDemoController opacity=0\nmirv_streams record name \"{}\"\n",
            folder("killer").display()
        ),
        "the killer's view, without the demo bar, is recorded into the killer clip's own folder"
    );
    assert_eq!(
        text(&script.files, "csmango/take_0_stop.cfg"),
        "mirv_streams record end\nexec csmango/pass_1\n",
        "after my view the demo is gone through again"
    );
    assert_eq!(
        text(&script.files, "csmango/take_1_stop.cfg"),
        "mirv_streams record end\nmirv_cmd addAtTick 4528 quit\n",
        "the game quits two seconds after the last clip stops"
    );
    assert_eq!(
        script.takes,
        [Some(folder("own")), Some(folder("killer"))],
        "one folder per clip, in the plan's order"
    );
}

#[test]
fn a_viewer_whose_name_would_break_a_command_is_left_out_of_the_run() {
    let script = script_of(&[player(0, "me"), player(7, "x\"; quit")]);
    assert_eq!(script.takes[1], None, "the killer's clip has no folder");
    let names: Vec<&str> = script.files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "csmango/record.cfg",
            "csmango/pass_0.cfg",
            "csmango/take_0_look.cfg",
            "csmango/take_0_stop.cfg"
        ],
        "only my own view is recorded, in one pass"
    );
    assert_eq!(
        text(&script.files, "csmango/take_0_stop.cfg"),
        "mirv_streams record end\nmirv_cmd addAtTick 4528 quit\n",
        "and that take is now the last"
    );
}

#[test]
fn watching_a_moment_jumps_to_its_tick_and_looks_through_the_player() {
    let watch = WatchRequest {
        demo: Path::new("rec/match.dem"),
        tick: Tick(4_000),
        viewer: "me",
    };
    let files = hlae_watch_script(&watch).expect("a plain name can be watched");
    assert_eq!(
        text(&files, "csmango/watch_go.cfg"),
        "mirv_cmd clear\ndemo_gototick 4000\nspec_player \"me\"\ndemo_resume\n",
        "the jump, the player, and play"
    );
    let unnameable = WatchRequest {
        viewer: "a;b",
        ..watch
    };
    assert_eq!(
        hlae_watch_script(&unnameable),
        None,
        "a name with a semicolon is never written into a config file"
    );
}

#[test]
fn hlae_is_told_to_start_the_game_off_secured_servers_with_the_runs_first_file() {
    let places = HlaePlaces {
        hlae: Path::new("hlae").join("HLAE.exe"),
        game: Path::new("game").join("cs2.exe"),
        steam: None,
    };
    let arguments: Vec<String> = hlae_arguments(&places, "csmango/record")
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let hook = Path::new("hlae").join("x64").join("AfxHookSource2.dll");
    assert_eq!(
        arguments,
        [
            "-customLoader",
            "-noGui",
            "-autoStart",
            "-hookDllPath",
            &hook.to_string_lossy(),
            "-programPath",
            &places.game.to_string_lossy(),
            "-cmdLine",
            "-steam -insecure -novid -console +exec csmango/record",
        ],
        "the hook beside HLAE, the game, and a command line with -insecure"
    );
}

#[test]
fn steam_and_its_libraries_are_read_from_what_windows_and_steam_print() {
    let registry = "\r\nHKEY_CURRENT_USER\\Software\\Valve\\Steam\r\n    SteamPath    REG_SZ    c:/program files (x86)/steam\r\n\r\n";
    assert_eq!(
        steam_folder_in(registry),
        Some(PathBuf::from("c:/program files (x86)/steam")),
        "the value after REG_SZ, spaces and all"
    );
    assert_eq!(
        steam_folder_in("ERROR: not found"),
        None,
        "no Steam, no folder"
    );
    let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}\n";
    assert_eq!(
        steam_libraries_in(vdf),
        [
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"D:\SteamLibrary")
        ],
        "every path line, with its doubled backslashes undone"
    );
}

#[test]
fn the_game_counts_as_open_when_the_task_list_names_it() {
    let open = "cs2.exe                      12345 Console                    1  3,456,789 K";
    let closed = "INFO: No tasks are running which match the specified criteria.";
    assert!(game_listed_in(open), "a listed cs2.exe is an open game");
    assert!(!game_listed_in(closed), "no line for it, no game");
}

#[test]
fn steam_counts_as_open_when_the_task_list_names_it() {
    let open = "steam.exe                     4321 Console                    1    123,456 K";
    let closed = "INFO: No tasks are running which match the specified criteria.";
    assert!(steam_listed_in(open), "a listed steam.exe is an open Steam");
    assert!(!steam_listed_in(closed), "no line for it, no Steam");
}

#[test]
fn hlae_gets_what_steam_sets_when_it_starts_cs2_so_the_game_finds_the_steam_client() {
    let mut places = HlaePlaces {
        hlae: Path::new("hlae").join("HLAE.exe"),
        game: Path::new("game").join("cs2.exe"),
        steam: Some(PathBuf::from(r"C:\Program Files (x86)\Steam")),
    };
    let named = |places: &HlaePlaces| -> Vec<(String, String)> {
        steam_environment(places)
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.to_string_lossy().into_owned()))
            .collect()
    };
    let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    };
    assert_eq!(
        named(&places),
        pairs(&[
            ("SteamPath", r"C:\Program Files (x86)\Steam"),
            ("SteamClientLaunch", "1"),
            ("SteamGameId", "730"),
            ("SteamAppId", "730"),
            ("SteamOverlayGameId", "730"),
        ]),
        "the same variables HLAE's own CS2 launcher sets"
    );
    places.steam = None;
    assert_eq!(
        named(&places),
        pairs(&[
            ("SteamClientLaunch", "1"),
            ("SteamGameId", "730"),
            ("SteamAppId", "730"),
            ("SteamOverlayGameId", "730"),
        ]),
        "without Steam's folder the app ID is still given"
    );
}

// The transcripts in `transcripts/` were written by a person: no PC has
// given these answers. They test the run's own steps. One made by a real
// run (it is written beside the log, as `recorder-run-*.jsonl`) can take
// their place, and then also says what the real programs answer.
const START: &str = include_str!("transcripts/start.jsonl");
const CLOSED: &str = include_str!("transcripts/closed.jsonl");
const TIMED_OUT: &str = include_str!("transcripts/timed-out.jsonl");
const NEVER_STARTED: &str = include_str!("transcripts/never-started.jsonl");
/// A whole run, in the letters a Windows PC writes: it joins paths with
/// a backslash.
const NO_STEAM: &str = include_str!("transcripts/no-steam.jsonl");

fn whole(ending: &str) -> String {
    format!("{START}{ending}")
}

/// A run replayed from a transcript, with the job in its first line.
fn replayed(transcript: &str) -> Result<Vec<ClipOutcome>, Reason> {
    let recorder = replay_recorder_driver(transcript).expect("this is of a recorder's run");
    let head = RunTranscript::read(transcript).map(|run| run.head);
    let head = head.expect("the engine reads what the driver replays");
    let limit = Duration::from_millis(head.limit_ms);
    let recorded = head.job.given(|job| recorder.record(job, limit));
    recorded.map_err(|error| error.reason)
}

fn said_of(failed: &Result<Vec<ClipOutcome>, Reason>) -> &str {
    if let Err(Reason::RecorderFailed(said)) = failed {
        return said;
    }
    ""
}

#[test]
fn a_run_goes_on_past_one_look_that_misses_the_game_and_gathers_once_it_has_closed() {
    let takes = replayed(&whole(CLOSED));
    assert_eq!(
        takes,
        Ok(vec![
            ClipOutcome::Recorded { bytes: 4_200_000 },
            ClipOutcome::Missing
        ]),
        "the game is missed once and one look gets no answer while it runs; the run still \
         waits for it to close, then moves and fills the take that left a clip"
    );
}

#[test]
fn a_game_still_open_at_the_runs_limit_is_stopped_by_its_own_process() {
    assert_eq!(
        replayed(&whole(TIMED_OUT)),
        Err(Reason::RecorderTimedOut),
        "a run that reached its limit with no clip says that it timed out"
    );
    let by_process = r#""taskkill","/PID","4321","/FI","IMAGENAME eq cs2.exe","/F""#;
    assert!(
        TIMED_OUT.contains(by_process) && !TIMED_OUT.contains("/IM"),
        "the run asked for every line of its transcript, which stops the process the task \
         list named, and only while it is still the game: one the user started since is \
         not this run's to stop"
    );
}

#[test]
fn a_game_that_never_appears_is_told_with_how_hlae_ended() {
    let failed = replayed(&whole(NEVER_STARTED));
    let said = said_of(&failed);
    assert!(
        said.contains("cs2.exe never appeared") && said.contains("HLAE ended with code 1"),
        "a minute without the game ends the run, and HLAE's own end is part of why: {failed:?}"
    );
}

#[test]
fn a_run_with_hlae_from_its_own_installer_and_no_steam_open_ends_before_it_starts_anything() {
    assert_eq!(
        replayed(NO_STEAM),
        Err(Reason::SteamNotRunning),
        "HLAE is found where its installer puts it, a folder the transcript has a name for \
         only once the run has asked for it, and CS2 stops at once without Steam"
    );
}

/// The run with a backslash wherever a path is joined, which is how a
/// Windows PC writes one down.
fn as_windows_writes(run: RunTranscript) -> RunTranscript {
    let joined = |word: &String| match word.strip_prefix('<') {
        Some(path) => format!("<{}", path.replace('/', "\\")),
        None => word.clone(),
    };
    let line = |line: &RunLine| RunLine {
        call: line.call.clone(),
        with: line.with.iter().map(joined).collect(),
        answer: match &line.answer {
            RunAnswer::Answer(words) => RunAnswer::Answer(words.iter().map(joined).collect()),
            RunAnswer::Failed(why) => RunAnswer::Failed(why.clone()),
        },
    };
    RunTranscript {
        lines: run.lines.iter().map(line).collect(),
        head: run.head,
    }
}

#[test]
fn a_run_written_down_on_windows_is_replayed_the_same_on_any_system() {
    let run = RunTranscript::read(&whole(CLOSED)).expect("this is of a recorder's run");
    let on_windows = as_windows_writes(run).text();
    assert!(
        on_windows.contains(r"take0000\\video.mp4"),
        "the files the PC lists are spelled its way: {on_windows}"
    );
    assert_eq!(
        replayed(&on_windows),
        Ok(vec![
            ClipOutcome::Recorded { bytes: 4_200_000 },
            ClipOutcome::Missing
        ]),
        "the take's clip is found and moved whichever slash its path has"
    );
}

#[test]
fn a_run_that_asks_another_thing_than_its_transcript_holds_fails_at_that_line() {
    let looks_for_ffmpeg =
        |line: &&str| line.starts_with(r#"{"call":"SizeOf","with":["<hlae>/ffmpeg"#);
    let lines: Vec<&str> = CLOSED
        .lines()
        .filter(|line| !looks_for_ffmpeg(line))
        .collect();
    let failed = replayed(&whole(&lines.join("\n")));
    let said = said_of(&failed);
    assert!(
        said.contains(r#"the run asked SizeOf "<hlae>/ffmpeg/bin/ffmpeg.exe""#)
            && said.contains(r#"the transcript holds Ffmpeg "300000""#),
        "this transcript has lost the line where the run looks for FFmpeg: {failed:?}"
    );
}

#[test]
fn a_script_that_is_no_longer_the_transcripts_fails_at_its_first_other_line() {
    let of_an_older_script = whole(CLOSED).replace("record fps 120", "record fps 60");
    let failed = replayed(&of_an_older_script);
    let said = said_of(&failed);
    assert!(
        said.contains(r#"the run asked Write "mirv_streams record fps 120""#)
            && said.contains(r#"the transcript holds Write "mirv_streams record fps 60""#),
        "the game met another script when this transcript was made, and the line that \
         is not the same is shown, not the whole file: {failed:?}"
    );
}

#[test]
fn a_run_given_another_job_than_its_transcript_holds_is_not_that_run() {
    let transcript = whole(CLOSED);
    let recorder = replay_recorder_driver(&transcript).expect("this is of a recorder's run");
    let head = RunTranscript::read(&transcript).map(|run| run.head);
    let job = RunJob {
        frames_per_second: 60,
        ..head.expect("the engine reads what the driver replays").job
    };
    let failed = job.given(|job| recorder.record(job, Duration::from_secs(600)));
    let failed = failed.map_err(|error| error.reason);
    assert!(
        said_of(&failed).contains("line 1"),
        "the first line holds the job, and a run of another job is another run: {failed:?}"
    );
}

#[test]
fn a_file_that_is_no_transcript_is_not_replayed() {
    let refused = replay_recorder_driver("{\"at_ms\":1,\"event\":\"started\"}\n");
    assert!(
        refused.is_err(),
        "a line of the log is not the first line of a recorder's run"
    );
}

#[cfg(not(windows))]
#[test]
fn off_windows_the_recorder_says_that_clips_need_windows() {
    // Named here and not at the top: on Windows this test is not built.
    use csmango_driver_os::{RecorderPlaces, open_recorder_driver};
    use csmango_engine::Reason;

    let recorder = open_recorder_driver(RecorderPlaces::default());
    let facts = recorder.facts().map_err(|error| error.reason);
    assert_eq!(
        facts,
        Err(Reason::ClipsNeedWindows),
        "CS2 runs on Windows only, and so does its recorder"
    );
}

#[cfg(windows)]
#[test]
fn on_windows_the_recorder_looks_and_finds_nothing_in_an_empty_folder() {
    // Named here and not at the top: off Windows this test is not built.
    use csmango_driver_os::{RecorderPlaces, open_recorder_driver};

    let empty = std::env::temp_dir().join(format!("csmango-no-game-{}", std::process::id()));
    std::fs::create_dir_all(&empty).expect("the temp folder is writable");
    let recorder = open_recorder_driver(RecorderPlaces {
        hlae: Some(empty.clone()),
        game: Some(empty.clone()),
        ..RecorderPlaces::default()
    });
    let facts = recorder.facts().expect("on Windows the recorder can look");
    assert!(
        !facts.game_found && !facts.recorder_found,
        "an empty folder holds neither the game nor its recorder"
    );
    let _ = std::fs::remove_dir_all(&empty);
}

/// Seven runs with no HLAE to find, written down under `data`. Each ends
/// before anything is started.
#[cfg(windows)]
fn seven_runs_written_down(data: &Path) -> Vec<PathBuf> {
    use csmango_driver_os::{RecorderPlaces, RunNotes, open_recorder_driver};

    let notes = RunNotes {
        folder: data.join("logs"),
        data: data.to_owned(),
    };
    let recorder = open_recorder_driver(RecorderPlaces {
        hlae: Some(data.join("no-hlae-here")),
        notes: Some(notes.clone()),
        ..RecorderPlaces::default()
    });
    let run = RunTranscript::read(START).expect("the start of a run is a transcript");
    // The clips would go under the data folder, as the app has them.
    let job = RunJob {
        clips_folder: data.join("clips").to_string_lossy().into_owned(),
        ..run.head.job
    };
    for _ in 0..7 {
        let refused = job.given(|job| recorder.record(job, Duration::from_secs(600)));
        assert_eq!(
            refused.map_err(|error| error.reason),
            Err(Reason::RecorderNotFound),
            "a folder with no HLAE in it ends the run"
        );
        // A run's file is named by the millisecond it ended in.
        std::thread::sleep(Duration::from_millis(5));
    }
    let written = std::fs::read_dir(&notes.folder).expect("the runs were written down");
    written.flatten().map(|entry| entry.path()).collect()
}

#[cfg(windows)]
#[test]
fn on_windows_a_run_is_written_down_without_its_folders_and_the_newest_five_are_kept() {
    let data = std::env::temp_dir().join(format!("csmango-run-notes-{}", std::process::id()));
    let written = seven_runs_written_down(&data);
    assert_eq!(written.len(), 5, "seven tries leave the newest five");
    let text = written
        .first()
        .and_then(|file| std::fs::read_to_string(file).ok());
    let text = text.unwrap_or_default().to_lowercase();
    let folder = data.to_string_lossy().to_lowercase();
    // The job reaches the recorder with forward slashes (`RunJob::given`),
    // and Windows joins `HLAE.exe` on with a backslash.
    assert!(
        text.contains(r"<hlae>\\hlae.exe") && text.contains("<data>/clips"),
        "the folder asked for HLAE and the data folder are written by name: {text}"
    );
    let spelled = [
        folder.replace('\\', r"\\"),
        folder.replace('\\', "/"),
        folder,
    ];
    assert!(
        !spelled.iter().any(|path| text.contains(path)),
        "the temp folder's path holds the user's name, and no spelling of it is written: {text}"
    );
    let _ = std::fs::remove_dir_all(&data);
}

#[cfg(windows)]
#[test]
fn on_windows_the_task_list_names_a_program_that_runs_and_none_that_does_not() {
    use std::process::{Command, Stdio};

    use csmango_driver_os::task_list_of;

    // A program every Windows has, left running while the list is asked.
    let mut ping = Command::new("ping")
        .args(["-n", "30", "127.0.0.1"])
        .stdout(Stdio::null())
        .spawn()
        .expect("Windows has ping");
    let running = task_list_of("ping.exe");
    let _ = ping.kill();
    let _ = ping.wait();
    assert!(
        running.is_some_and(|listed| listed.to_lowercase().contains("ping.exe")),
        "a program that runs is in the list, as CS2 is when it runs"
    );
    let absent = task_list_of("csmango-no-such-program.exe");
    assert!(
        absent.is_some_and(|listed| !listed.to_lowercase().contains("csmango")),
        "the list is given for a program that does not run, and does not name it"
    );
}

#[test]
fn the_frame_size_and_the_bars_are_read_from_what_ffmpeg_prints() {
    let said = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'clip.mp4':\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 4096 kb/s, 60 fps\n[Parsed_cropdetect_0 @ 0x1] x1:240 x2:1679 y1:0 y2:1079 w:1440 h:1072 x:240 y:4 pts:1 t:0.1 limit:0.094 crop=1440:1072:240:4\n[Parsed_cropdetect_0 @ 0x1] x1:240 x2:1679 y1:0 y2:1079 w:1440 h:1080 x:240 y:0 pts:2 t:0.2 limit:0.094 crop=1440:1080:240:0\n";
    assert_eq!(frame_size_in(said), Some((1920, 1080)));
    assert_eq!(
        crop_in(said),
        Some(Crop {
            width: 1440,
            height: 1080,
            x: 240,
            y: 0
        }),
        "the last box, which covers every frame read"
    );
    assert_eq!(crop_in("no box here"), None);
}

fn crop([width, height, x, y]: [u32; 4]) -> Option<Crop> {
    Some(Crop {
        width,
        height,
        x,
        y,
    })
}

#[test]
fn a_clip_is_cut_free_of_bars_and_widened_only_when_it_needs_to_be() {
    assert_eq!(
        fill_filter((1920, 1080), crop([1440, 1080, 240, 0])).as_deref(),
        Some("crop=1440:1080:240:0,scale=1920:1080,setsar=1"),
        "4:3 between bars: cut, then widened"
    );
    assert_eq!(
        fill_filter((1280, 960), crop([1280, 960, 0, 0])).as_deref(),
        Some("scale=1706:960,setsar=1"),
        "a 4:3 frame: widened at its own height"
    );
    let full = crop([1920, 1080, 0, 0]);
    assert_eq!(fill_filter((1920, 1080), full), None, "16:9 already");
    assert_eq!(
        fill_filter((1920, 1080), None),
        None,
        "nothing found, nothing done"
    );
    let dark_edge = crop([1904, 1080, 8, 0]);
    assert_eq!(
        fill_filter((1920, 1080), dark_edge),
        None,
        "a thin dark edge is the map, not a bar"
    );
    let ultrawide = crop([2560, 1080, 0, 0]);
    assert_eq!(fill_filter((2560, 1080), ultrawide), None, "never squeezed");
}
