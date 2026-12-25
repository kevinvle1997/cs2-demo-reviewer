//! The recorder's commands as HLAE and CS2 spell them: small config files
//! the game executes, and the arguments HLAE is started with. Pure text;
//! `recorder.rs` writes the files and starts the program.
//!
//! Every command the game runs at a tick is a bare `exec` of one of these
//! files, so that no player name or path is ever quoted inside another
//! command's quotes.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use csmango_engine::{
    ClipRequest, Pass, PlayerFact, RecorderStep, RecordingJob, RecordingPlan, RunPlayer, TakeSteps,
    Tick, WatchRequest, clip_stem, recording_passes,
};

/// The folder under the game's `cfg` folder that holds a run's files.
pub(crate) const SCRIPT_FOLDER: &str = "csmango";
pub(crate) const RECORD_ENTRY: &str = "csmango/record";
/// The file a "watch in CS2" run starts with.
pub(crate) const WATCH_ENTRY: &str = "csmango/watch";

/// The demo has to be loaded before a jump means anything, and loading
/// is not instant. The run's first command waits for the demo's own tick
/// 16, a quarter of a second in, which no clip starts before.
const DEMO_LOADED_TICK: i32 = 16;

const QUIT_AFTER_TICKS: i32 = 128;

/// x264 at quality 18 in a pixel format every player reads. HLAE fills
/// in the take's folder and the quotes.
const FFMPEG_OPTIONS: &str =
    r"-c:v libx264 -preset fast -crf 18 -pix_fmt yuv420p {QUOTE}{AFX_STREAM_PATH}\video.mp4{QUOTE}";

/// Hides CS2's demo playback bar from the picture: HLAE's
/// `mirv_panorama` (in HLAE since 0.37.6) sets the bar's panel see-through.
/// The panel is there once a demo plays, so each take sets it again.
const HIDE_DEMO_BAR: &str = "mirv_panorama panelStyle panelId=HudDemoController opacity=0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptFile {
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HlaeScript {
    pub files: Vec<ScriptFile>,
    pub takes: Vec<Option<PathBuf>>,
}

fn nameable(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|c| c == '"' || c == ';' || c.is_control())
}

/// The line of a script that gives the game a player by name.
fn spectate(name: &str) -> String {
    format!("spec_player \"{name}\"")
}

/// The players whose names can be given to the game, each under the name
/// a transcript holds in place of its own: the slot of the first player
/// so named. The game is given a name and not a slot, so two players
/// with one name are one to it, and a transcript says so.
pub(crate) fn written_players(players: &[PlayerFact]) -> Vec<RunPlayer> {
    let first_so_named = |name: &str| players.iter().find(|player| player.name == name);
    let written = |player: &PlayerFact| {
        let slot = first_so_named(&player.name).map_or(player.slot, |first| first.slot);
        RunPlayer {
            slot: player.slot,
            name: format!("<player {}>", slot.0),
        }
    };
    let nameable = |player: &&PlayerFact| nameable(&player.name);
    players.iter().filter(nameable).map(written).collect()
}

/// Each script line that names a player, after the line a transcript
/// holds in its place.
pub(crate) fn player_lines(players: &[PlayerFact]) -> Vec<(String, String)> {
    let name_of = |slot| players.iter().find(|player| player.slot == slot);
    let line = |written: RunPlayer| {
        let player = name_of(written.slot)?;
        Some((spectate(&written.name), spectate(&player.name)))
    };
    written_players(players)
        .into_iter()
        .filter_map(line)
        .collect()
}

fn viewer_name<'a>(clip: &ClipRequest, players: &'a [PlayerFact]) -> Option<&'a str> {
    let player = players.iter().find(|player| player.slot == clip.viewer)?;
    nameable(&player.name).then_some(player.name.as_str())
}

fn file(name: &str, lines: &[String]) -> ScriptFile {
    ScriptFile {
        name: format!("{SCRIPT_FOLDER}/{name}.cfg"),
        text: lines.join("\n") + "\n",
    }
}

pub fn hlae_script(job: &RecordingJob<'_>) -> HlaeScript {
    let take_folder = |clip: &ClipRequest| {
        viewer_name(clip, job.players).map(|_| job.clips.join(clip_stem(job.match_id, clip)))
    };
    let takes: Vec<Option<PathBuf>> = job.plan.clips.iter().map(take_folder).collect();
    let kept: Vec<usize> = (0..takes.len())
        .filter(|&clip| takes[clip].is_some())
        .collect();
    let recordable = RecordingPlan {
        clips: kept
            .iter()
            .map(|&clip| job.plan.clips[clip].clone())
            .collect(),
    };
    let passes = recording_passes(&recordable);
    let mut files = vec![entry_file(job)];
    for (number, pass) in passes.iter().enumerate() {
        files.push(pass_file(number, pass, &kept));
        for take in &pass.takes {
            let clip = kept[take.clip];
            let folder = takes[clip]
                .as_deref()
                .expect("a kept clip is one with a take folder");
            files.push(look_file(clip, job, folder));
            files.push(stop_file(clip, take, number));
        }
    }
    HlaeScript { files, takes }
}

fn entry_file(job: &RecordingJob<'_>) -> ScriptFile {
    let lines = [
        format!("mirv_streams record fps {}", job.settings.frames_per_second),
        "mirv_streams record screen enabled 1".to_owned(),
        format!("mirv_streams settings add ffmpeg csmango \"{FFMPEG_OPTIONS}\""),
        "mirv_streams record screen settings csmango".to_owned(),
        "mirv_cmd clear".to_owned(),
        format!("mirv_cmd addAtTick {DEMO_LOADED_TICK} exec {SCRIPT_FOLDER}/pass_0"),
        format!("playdemo \"{}\"", job.demo.display()),
    ];
    file("record", &lines)
}

fn pass_file(number: usize, pass: &Pass, kept: &[usize]) -> ScriptFile {
    let mut lines = vec!["mirv_cmd clear".to_owned()];
    for take in &pass.takes {
        let clip = kept[take.clip];
        let at = |tick: Tick, command: String| format!("mirv_cmd addAtTick {} {command}", tick.0);
        lines.push(at(
            take.look,
            format!("exec {SCRIPT_FOLDER}/take_{clip}_look"),
        ));
        lines.push(at(take.start, "mirv_streams record start".to_owned()));
        lines.push(at(
            take.stop,
            format!("exec {SCRIPT_FOLDER}/take_{clip}_stop"),
        ));
    }
    lines.push(format!("demo_gototick {}", pass.enter.0.max(0)));
    lines.push("demo_resume".to_owned());
    file(&format!("pass_{number}"), &lines)
}

fn look_file(clip: usize, job: &RecordingJob<'_>, folder: &Path) -> ScriptFile {
    let request = &job.plan.clips[clip];
    let name = viewer_name(request, job.players).expect("a clip with a take folder has a viewer");
    let lines = [
        spectate(name),
        HIDE_DEMO_BAR.to_owned(),
        format!("mirv_streams record name \"{}\"", folder.display()),
    ];
    file(&format!("take_{clip}_look"), &lines)
}

fn stop_file(clip: usize, take: &TakeSteps, pass: usize) -> ScriptFile {
    let then = match take.then {
        RecorderStep::PlayOn => None,
        RecorderStep::JumpTo(tick) => Some(format!("demo_gototick {}", tick.0)),
        RecorderStep::NextPass => Some(format!("exec {SCRIPT_FOLDER}/pass_{}", pass + 1)),
        RecorderStep::Quit => Some(format!(
            "mirv_cmd addAtTick {} quit",
            take.stop.0 + QUIT_AFTER_TICKS
        )),
    };
    let lines: Vec<String> = std::iter::once("mirv_streams record end".to_owned())
        .chain(then)
        .collect();
    file(&format!("take_{clip}_stop"), &lines)
}

pub fn hlae_watch_script(watch: &WatchRequest<'_>) -> Option<Vec<ScriptFile>> {
    if !nameable(watch.viewer) {
        return None;
    }
    let entry = [
        "mirv_cmd clear".to_owned(),
        format!("mirv_cmd addAtTick {DEMO_LOADED_TICK} exec {SCRIPT_FOLDER}/watch_go"),
        format!("playdemo \"{}\"", watch.demo.display()),
    ];
    let go = [
        "mirv_cmd clear".to_owned(),
        format!("demo_gototick {}", watch.tick.0.max(0)),
        format!("spec_player \"{}\"", watch.viewer),
        "demo_resume".to_owned(),
    ];
    Some(vec![file("watch", &entry), file("watch_go", &go)])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HlaePlaces {
    pub hlae: PathBuf,
    pub game: PathBuf,
    pub steam: Option<PathBuf>,
}

pub fn steam_environment(places: &HlaePlaces) -> Vec<(&'static str, OsString)> {
    let mut variables = vec![
        ("SteamClientLaunch", OsString::from("1")),
        ("SteamGameId", OsString::from(CS2_APP_ID)),
        ("SteamAppId", OsString::from(CS2_APP_ID)),
        ("SteamOverlayGameId", OsString::from(CS2_APP_ID)),
    ];
    if let Some(steam) = &places.steam {
        variables.insert(0, ("SteamPath", steam.clone().into_os_string()));
    }
    variables
}

/// CS2's app ID on Steam.
const CS2_APP_ID: &str = "730";

/// The arguments HLAE is started with so that it starts CS2 with its hook
/// loaded, off Valve's secured servers, and runs `entry`.
pub fn hlae_arguments(places: &HlaePlaces, entry: &str) -> Vec<OsString> {
    let hook = places
        .hlae
        .parent()
        .unwrap_or(Path::new(""))
        .join("x64")
        .join("AfxHookSource2.dll");
    let game_line = format!("-steam -insecure -novid -console +exec {entry}");
    vec![
        "-customLoader".into(),
        "-noGui".into(),
        "-autoStart".into(),
        "-hookDllPath".into(),
        hook.into_os_string(),
        "-programPath".into(),
        places.game.clone().into_os_string(),
        "-cmdLine".into(),
        game_line.into(),
    ]
}
