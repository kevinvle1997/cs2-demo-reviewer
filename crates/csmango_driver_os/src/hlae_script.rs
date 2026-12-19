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
    ClipRequest, ClipSettings, Pass, PlayerFact, RecordingJob, RecordingPlan, TakeSteps, Then,
    Tick, WatchRequest, clip_stem, recording_passes,
};

/// The folder under the game's `cfg` folder that holds a run's files.
pub const SCRIPT_FOLDER: &str = "csmango";
/// The file a recording run starts with, as `exec` names it.
pub const RECORD_ENTRY: &str = "csmango/record";
/// The file a "watch in CS2" run starts with.
pub const WATCH_ENTRY: &str = "csmango/watch";

/// The demo has to be loaded before a jump means anything, and loading
/// is not instant. The run's first command waits for the demo's own tick
/// 16, a quarter of a second in, which no clip starts before.
const DEMO_LOADED_TICK: i32 = 16;

/// The game is told to quit two seconds of demo after the last clip
/// stops, to give the encoder the time to finish that clip's file.
const QUIT_AFTER_TICKS: i32 = 128;

/// x264 at quality 18 in a pixel format every player reads. HLAE fills
/// in the take's folder and the quotes.
const FFMPEG_OPTIONS: &str =
    r"-c:v libx264 -preset fast -crf 18 -pix_fmt yuv420p {QUOTE}{AFX_STREAM_PATH}\video.mp4{QUOTE}";

/// Widens each frame to 16:9 at its own height, with square pixels, the
/// way a wide screen shows a stretched 4:3 game. A frame that is 16:9
/// already keeps its size. No comma or quote inside an expression, so
/// the game's console and FFmpeg read it as one piece.
const STRETCH_TO_WIDE: &str = "-vf scale=trunc(ih*16/9/2)*2:ih,setsar=1 ";

/// The encoder's options for a run, stretched when the settings say so.
fn ffmpeg_options(settings: &ClipSettings) -> String {
    let stretch = if settings.stretch_to_wide {
        STRETCH_TO_WIDE
    } else {
        ""
    };
    format!("{stretch}{FFMPEG_OPTIONS}")
}

/// One config file of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptFile {
    /// Under the game's `cfg` folder, with forward slashes.
    pub name: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HlaeScript {
    pub files: Vec<ScriptFile>,
    /// Per clip of the plan, the folder the game records it into. `None`
    /// for a clip whose viewer cannot be named in a config file.
    pub takes: Vec<Option<PathBuf>>,
}

/// A name the game can be given inside quotes. A quote, a semicolon or a
/// line break in it would end the command early.
fn nameable(name: &str) -> bool {
    !name.is_empty() && !name.chars().any(|c| c == '"' || c == ';' || c.is_control())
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

/// Everything one recording run executes.
pub fn hlae_script(job: &RecordingJob<'_>) -> HlaeScript {
    let take_folder = |clip: &ClipRequest| {
        viewer_name(clip, job.players).map(|_| job.clips.join(clip_stem(job.match_id, clip)))
    };
    let takes: Vec<Option<PathBuf>> = job.plan.clips.iter().map(take_folder).collect();
    // The passes are dealt from the clips that can be recorded, and name
    // them by their place in the whole plan.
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
            files.push(look_file(clip, job, takes[clip].as_deref()));
            files.push(stop_file(clip, take, number));
        }
    }
    HlaeScript { files, takes }
}

fn entry_file(job: &RecordingJob<'_>) -> ScriptFile {
    let lines = [
        format!("mirv_streams record fps {}", job.settings.frames_per_second),
        "mirv_streams record screen enabled 1".to_owned(),
        format!(
            "mirv_streams settings add ffmpeg csmango \"{}\"",
            ffmpeg_options(job.settings)
        ),
        "mirv_streams record screen settings csmango".to_owned(),
        "mirv_cmd clear".to_owned(),
        format!("mirv_cmd addAtTick {DEMO_LOADED_TICK} exec {SCRIPT_FOLDER}/pass_0"),
        format!("playdemo \"{}\"", job.demo.display()),
    ];
    file("record", &lines)
}

/// One pass: its takes' commands by tick, then the jump to its start.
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

/// Puts the view on the clip's viewer and names the take's folder.
fn look_file(clip: usize, job: &RecordingJob<'_>, folder: Option<&Path>) -> ScriptFile {
    let request = &job.plan.clips[clip];
    let name = viewer_name(request, job.players).unwrap_or_default();
    let folder = folder.unwrap_or(job.clips);
    let lines = [
        format!("spec_player \"{name}\""),
        format!("mirv_streams record name \"{}\"", folder.display()),
    ];
    file(&format!("take_{clip}_look"), &lines)
}

fn stop_file(clip: usize, take: &TakeSteps, pass: usize) -> ScriptFile {
    let then = match take.then {
        Then::PlayOn => None,
        Then::JumpTo(tick) => Some(format!("demo_gototick {}", tick.0)),
        Then::NextPass => Some(format!("exec {SCRIPT_FOLDER}/pass_{}", pass + 1)),
        Then::Quit => Some(format!(
            "mirv_cmd addAtTick {} quit",
            take.stop.0 + QUIT_AFTER_TICKS
        )),
    };
    let lines: Vec<String> = std::iter::once("mirv_streams record end".to_owned())
        .chain(then)
        .collect();
    file(&format!("take_{clip}_stop"), &lines)
}

/// The files of a "watch in CS2" run: the demo, the tick, the player.
/// `None` when the player cannot be named in a config file.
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

/// Where HLAE and the game are on this PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HlaePlaces {
    /// `HLAE.exe`.
    pub hlae: PathBuf,
    /// `cs2.exe`.
    pub game: PathBuf,
    /// Steam's own folder, when the registry names it.
    pub steam: Option<PathBuf>,
}

/// What Steam itself sets when it starts CS2, and what HLAE's own CS2
/// launcher sets in its place (`hlae/LaunchCs2.cs`). Without the app ID
/// the game cannot find the Steam client and stops at once with "Failed
/// to connect with local Steam Client process". HLAE passes its own
/// environment on to the game, so these are set on HLAE.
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
