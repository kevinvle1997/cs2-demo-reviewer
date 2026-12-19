//! The recorder's config files as HLAE and CS2 are given them, and the
//! small texts the recorder reads to find Steam, the game and whether it
//! runs. Nothing here starts a program.

use std::path::{Path, PathBuf};

use csmango_driver_os::{
    HlaePlaces, ScriptFile, game_listed_in, hlae_arguments, hlae_script, hlae_watch_script,
    steam_environment, steam_folder_in, steam_libraries_in, steam_listed_in,
};
use csmango_engine::{
    ClipAnchor, ClipRequest, ClipSettings, ClipView, MatchId, PlayerFact, PlayerSlot, RecordingJob,
    RecordingPlan, SteamId, Team, Tick, WatchRequest,
};

fn player(slot: u8, name: &str) -> PlayerFact {
    PlayerFact {
        slot: PlayerSlot(slot),
        steam_id: SteamId(u64::from(slot)),
        name: name.to_owned(),
        team: Team::A,
    }
}

/// My death in round 3 from ticks 4000 to 4400, through `viewer`'s eyes.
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
    script_with(players, &ClipSettings::default())
}

fn script_with(players: &[PlayerFact], settings: &ClipSettings) -> csmango_driver_os::HlaeScript {
    let plan = RecordingPlan {
        clips: vec![clip(ClipView::Own, 0), clip(ClipView::Killer, 7)],
    };
    let job = RecordingJob {
        match_id: MatchId([0xab; 32]),
        demo: Path::new("rec/match.dem"),
        clips: Path::new("clips"),
        players,
        plan: &plan,
        settings,
    };
    hlae_script(&job)
}

fn text<'a>(files: &'a [ScriptFile], name: &str) -> &'a str {
    let file = files.iter().find(|file| file.name == name);
    file.map_or("", |file| file.text.as_str())
}

#[test]
fn a_stretched_run_widens_each_frame_to_16_9_before_encoding() {
    let settings = ClipSettings {
        stretch_to_wide: true,
        ..ClipSettings::default()
    };
    let script = script_with(&[player(0, "me"), player(7, "the killer")], &settings);
    let entry = text(&script.files, "csmango/record.cfg");
    let encoder = entry
        .lines()
        .find(|line| line.contains("settings add ffmpeg"));
    assert_eq!(
        encoder,
        Some(
            r#"mirv_streams settings add ffmpeg csmango "-vf scale=trunc(ih*16/9/2)*2:ih,setsar=1 -c:v libx264 -preset fast -crf 18 -pix_fmt yuv420p {QUOTE}{AFX_STREAM_PATH}\video.mp4{QUOTE}""#
        ),
        "the frame is widened at its own height, then encoded as before"
    );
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
            "spec_player \"the killer\"\nmirv_streams record name \"{}\"\n",
            folder("killer").display()
        ),
        "the killer's view is recorded into the killer clip's own folder"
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
