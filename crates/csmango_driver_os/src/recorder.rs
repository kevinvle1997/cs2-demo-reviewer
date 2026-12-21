//! The recorder: starts CS2 through HLAE with a run's config files in
//! place, waits for the game to close, and gathers what it recorded.
//! Windows only, since CS2 is. `docs/history/slice-8.md` lists what this
//! assumes about HLAE and the game.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use csmango_engine::{
    ArchiveFile, ClipOutcome, DriverError, Reason, RecorderDriver, RecorderFacts, RecordingJob,
    WatchRequest, clip_file,
};

use crate::fill::fill_clip;
use crate::hlae_script::{
    HlaePlaces, RECORD_ENTRY, SCRIPT_FOLDER, ScriptFile, WATCH_ENTRY, hlae_arguments, hlae_script,
    hlae_watch_script, steam_environment,
};
use crate::video::ffmpeg_in;
use crate::worker::without_a_console_window;

const GAME_PROGRAM: &str = "cs2.exe";
const STEAM_PROGRAM: &str = "steam.exe";
const HLAE_PROGRAM: &str = "HLAE.exe";
/// Where Steam keeps CS2 inside one of its library folders.
const GAME_IN_LIBRARY: &str = "steamapps/common/Counter-Strike Global Offensive/game/bin/win64";
/// From the folder of `cs2.exe` to the folder the game executes config
/// files from.
const CFG_FROM_GAME: &str = "../../csgo/cfg";
/// HLAE's installer puts it here unless told otherwise.
const HLAE_INSTALL_FOLDERS: &[&str] = &["C:/Program Files (x86)/HLAE", "C:/Program Files/HLAE"];
const STEAM_REGISTRY_KEY: &str = r"HKCU\Software\Valve\Steam";

/// How often the game is looked for while a run waits on it. Looking
/// starts a small program, so not more often than every two seconds.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// HLAE starts the game within seconds. A minute without `cs2.exe` is a
/// game that did not start.
const GAME_APPEARS_WITHIN: Duration = Duration::from_secs(60);
/// A recorded clip sits at most this many folders below its take's
/// folder: HLAE adds one per take.
const TAKE_DEPTH: u8 = 3;

/// Where the user says HLAE and the game are, when they are not where
/// their installers put them. A folder or the program itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecorderPlaces {
    pub hlae: Option<PathBuf>,
    pub game: Option<PathBuf>,
    /// The app's own folder for the HLAE it set up. Looked in after the
    /// place the user named and before HLAE's installer's.
    pub tools: Option<PathBuf>,
}

pub fn open_recorder_driver(asked: RecorderPlaces) -> Box<dyn RecorderDriver> {
    Box::new(HlaeRecorder { asked })
}

struct HlaeRecorder {
    asked: RecorderPlaces,
}

fn failed(what: &str, error: &dyn std::fmt::Display) -> DriverError {
    DriverError {
        reason: Reason::RecorderFailed(format!("{what}: {error}")),
    }
}

fn reason(reason: Reason) -> DriverError {
    DriverError { reason }
}

/// A program's output as text. `None` if it could not be run.
fn said(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments);
    without_a_console_window(&mut command);
    let output = command.output().ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Steam's folder, from what `reg query` prints for its `SteamPath`.
pub fn steam_folder_in(registry: &str) -> Option<PathBuf> {
    let line = registry.lines().find(|line| line.contains("SteamPath"))?;
    let (_, path) = line.split_once("REG_SZ")?;
    let path = path.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Every library folder Steam's `libraryfolders.vdf` lists.
pub fn steam_libraries_in(vdf: &str) -> Vec<PathBuf> {
    let path_of = |line: &str| {
        let rest = line.trim().strip_prefix("\"path\"")?;
        let path = rest.trim().trim_matches('"');
        Some(PathBuf::from(path.replace(r"\\", r"\")))
    };
    vdf.lines().filter_map(path_of).collect()
}

/// Whether `tasklist` lists the game.
pub fn game_listed_in(tasklist: &str) -> bool {
    tasklist.to_lowercase().contains(GAME_PROGRAM)
}

/// Whether `tasklist` lists Steam.
pub fn steam_listed_in(tasklist: &str) -> bool {
    tasklist.to_lowercase().contains(STEAM_PROGRAM)
}

/// The program itself, whether the user named it or its folder.
fn program_at(place: &Path, program: &str) -> Option<PathBuf> {
    let file = if place.is_dir() {
        place.join(program)
    } else {
        place.to_owned()
    };
    file.is_file().then_some(file)
}

fn game_running() -> bool {
    let filter = format!("IMAGENAME eq {GAME_PROGRAM}");
    said("tasklist", &["/FI", &filter, "/NH"]).is_some_and(|listed| game_listed_in(&listed))
}

fn steam_running() -> bool {
    let filter = format!("IMAGENAME eq {STEAM_PROGRAM}");
    said("tasklist", &["/FI", &filter, "/NH"]).is_some_and(|listed| steam_listed_in(&listed))
}

fn stop_the_game() {
    // A game that is already gone is what was wanted.
    let _ = said("taskkill", &["/IM", GAME_PROGRAM, "/F"]);
}

/// `cs2.exe` where Steam installed it, in whichever of its libraries.
pub(crate) fn found_game() -> Option<PathBuf> {
    let steam = steam_folder()?;
    let vdf = fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).ok();
    let mut libraries = vdf.map(|vdf| steam_libraries_in(&vdf)).unwrap_or_default();
    libraries.push(steam);
    let in_library = |library: &PathBuf| program_at(&library.join(GAME_IN_LIBRARY), GAME_PROGRAM);
    libraries.iter().find_map(in_library)
}

fn steam_folder() -> Option<PathBuf> {
    let registry = said("reg", &["query", STEAM_REGISTRY_KEY, "/v", "SteamPath"])?;
    steam_folder_in(&registry)
}

/// Where Steam lists the accounts that signed in on this PC.
const SIGN_INS_IN_STEAM: &str = "config/loginusers.vdf";
/// Names another Steam folder to read sign-ins from, for a PC without
/// Steam: a test run, or a screenshot.
const STEAM_FOLDER_VARIABLE: &str = "CSMANGO_STEAM_FOLDER";

/// The text of Steam's list of sign-ins on this PC. `None` without Steam,
/// or when the file cannot be read: the app then asks the user instead.
pub fn steam_sign_ins() -> Option<String> {
    let folder = std::env::var_os(STEAM_FOLDER_VARIABLE)
        .map(PathBuf::from)
        .or_else(steam_folder)?;
    fs::read_to_string(folder.join(SIGN_INS_IN_STEAM)).ok()
}

impl HlaeRecorder {
    fn game(&self) -> Option<PathBuf> {
        if let Some(asked) = &self.asked.game {
            return program_at(asked, GAME_PROGRAM);
        }
        found_game()
    }

    fn hlae(&self) -> Option<PathBuf> {
        if let Some(asked) = &self.asked.hlae {
            return program_at(asked, HLAE_PROGRAM);
        }
        let set_up = self.asked.tools.as_deref();
        if let Some(program) = set_up.and_then(|tools| program_at(tools, HLAE_PROGRAM)) {
            return Some(program);
        }
        let installed = |folder: &&str| program_at(Path::new(folder), HLAE_PROGRAM);
        HLAE_INSTALL_FOLDERS.iter().find_map(installed)
    }

    fn places(&self) -> Result<HlaePlaces, DriverError> {
        if !cfg!(windows) {
            return Err(reason(Reason::ClipsNeedWindows));
        }
        let places = HlaePlaces {
            hlae: self.hlae().ok_or(reason(Reason::RecorderNotFound))?,
            game: self.game().ok_or(reason(Reason::GameNotFound))?,
            steam: steam_folder(),
        };
        // CS2 stops at once without a running Steam to talk to.
        if !steam_running() {
            return Err(reason(Reason::SteamNotRunning));
        }
        Ok(places)
    }
}

fn cfg_folder(places: &HlaePlaces) -> PathBuf {
    let beside = places.game.parent().unwrap_or(Path::new(""));
    beside.join(CFG_FROM_GAME)
}

fn write_script(cfg: &Path, files: &[ScriptFile]) -> Result<(), DriverError> {
    let folder = cfg.join(SCRIPT_FOLDER);
    fs::create_dir_all(&folder).map_err(|error| failed("making the script folder", &error))?;
    for file in files {
        fs::write(cfg.join(&file.name), &file.text)
            .map_err(|error| failed("writing a script file", &error))?;
    }
    Ok(())
}

fn start(places: &HlaePlaces, entry: &str) -> Result<(), DriverError> {
    let mut command = Command::new(&places.hlae);
    command.args(hlae_arguments(places, entry));
    command.envs(steam_environment(places));
    // HLAE starts the game and ends. The game is what a run waits on.
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| failed("starting HLAE", &error))
}

/// Makes every recorded clip fill 16:9. A clip that cannot be filled is
/// kept as the game recorded it.
fn fill_each(ffmpeg: &Path, job: &RecordingJob<'_>, takes: &mut [ClipOutcome]) {
    for (take, clip) in takes.iter_mut().zip(&job.plan.clips) {
        if let ClipOutcome::Recorded { bytes } = take {
            let file = clip_file(job.clips, job.match_id, clip);
            if let Ok(filled) = fill_clip(ffmpeg, &file) {
                *bytes = filled;
            }
        }
    }
}

/// How a wait on the game ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    Closed,
    NeverStarted,
    Stopped,
}

/// Waits for the game to come up and close again, and stops it if it is
/// still there at the limit.
fn wait_for_the_game(limit: Duration) -> Ended {
    let started = Instant::now();
    let mut seen = false;
    loop {
        thread::sleep(LOOK_EVERY);
        let running = game_running();
        seen |= running;
        if seen && !running {
            return Ended::Closed;
        }
        if !seen && started.elapsed() > GAME_APPEARS_WITHIN {
            return Ended::NeverStarted;
        }
        if started.elapsed() > limit {
            stop_the_game();
            return Ended::Stopped;
        }
    }
}

/// The first MP4 file in a folder or the folders below it.
fn recorded_in(folder: &Path, depth: u8) -> Option<PathBuf> {
    let entries: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect();
    let is_clip =
        |file: &&PathBuf| file.is_file() && file.extension().is_some_and(|ending| ending == "mp4");
    if let Some(clip) = entries.iter().find(is_clip) {
        return Some(clip.clone());
    }
    let deeper = depth.checked_sub(1)?;
    let below = |folder: &PathBuf| recorded_in(folder, deeper);
    entries
        .iter()
        .filter(|entry| entry.is_dir())
        .find_map(below)
}

/// Moves a take's recording to the clip's own file and removes the
/// take's folder.
fn gather(take: &Path, kept: &Path) -> ClipOutcome {
    let moved = recorded_in(take, TAKE_DEPTH).and_then(|recorded| {
        let bytes = fs::metadata(&recorded).ok()?.len();
        // A clip recorded again replaces the one kept before.
        let _ = fs::remove_file(kept);
        fs::rename(&recorded, kept).ok()?;
        Some(bytes)
    });
    // What the game left beside the clip is not kept.
    let _ = fs::remove_dir_all(take);
    match moved {
        Some(bytes) if bytes > 0 => ClipOutcome::Recorded { bytes },
        Some(_) | None => ClipOutcome::Missing,
    }
}

impl RecorderDriver for HlaeRecorder {
    fn facts(&self) -> Result<RecorderFacts, DriverError> {
        if !cfg!(windows) {
            return Err(reason(Reason::ClipsNeedWindows));
        }
        Ok(RecorderFacts {
            game_found: self.game().is_some(),
            recorder_found: self.hlae().is_some(),
            game_running: game_running(),
        })
    }

    fn record(
        &self,
        job: &RecordingJob<'_>,
        limit: Duration,
    ) -> Result<Vec<ClipOutcome>, DriverError> {
        let places = self.places()?;
        let script = hlae_script(job);
        let cfg = cfg_folder(&places);
        write_script(&cfg, &script.files)?;
        fs::create_dir_all(job.clips).map_err(|error| failed("making the clips folder", &error))?;
        start(&places, RECORD_ENTRY)?;
        let ended = wait_for_the_game(limit);
        let take = |(folder, clip)| match folder {
            Some(folder) => gather(folder, &clip_file(job.clips, job.match_id, clip)),
            None => ClipOutcome::Skipped,
        };
        let folders = script.takes.iter().map(Option::as_deref);
        let mut takes: Vec<ClipOutcome> = folders.zip(&job.plan.clips).map(take).collect();
        if job.settings.fill_wide {
            let ffmpeg = ffmpeg_in(places.hlae.parent().unwrap_or(Path::new("")));
            fill_each(&ffmpeg, job, &mut takes);
        }
        // The run's files are of no use to the next one.
        let _ = fs::remove_dir_all(cfg.join(SCRIPT_FOLDER));
        let any_recorded = takes
            .iter()
            .any(|take| matches!(take, ClipOutcome::Recorded { .. }));
        match ended {
            Ended::Closed => Ok(takes),
            Ended::Stopped if any_recorded => Ok(takes),
            Ended::Stopped => Err(reason(Reason::RecorderTimedOut)),
            Ended::NeverStarted => Err(failed("starting the game", &"cs2.exe never appeared")),
        }
    }

    fn install(&self, files: &[ArchiveFile]) -> Result<(), DriverError> {
        let tools = self
            .asked
            .tools
            .as_deref()
            .ok_or_else(|| failed("setting up", &"the app has no folder for HLAE"))?;
        install_tools(tools, files)
    }

    fn watch(&self, watch: &WatchRequest<'_>) -> Result<(), DriverError> {
        let places = self.places()?;
        let files = hlae_watch_script(watch)
            .ok_or_else(|| failed("watching", &"the player's name cannot be given to the game"))?;
        write_script(&cfg_folder(&places), &files)?;
        start(&places, WATCH_ENTRY)
    }
}

/// A file's name inside the tools folder, when it names one: no root,
/// no drive, no `..`.
fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    let relative = Path::new(name);
    let plain = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    (plain && !name.is_empty()).then(|| folder.join(relative))
}

/// Writes the files into a new folder beside `tools` and swaps it in
/// whole, so a failed setup leaves the last good one as it was.
pub fn install_tools(tools: &Path, files: &[ArchiveFile]) -> Result<(), DriverError> {
    let fresh = tools.with_extension("new");
    let old = tools.with_extension("old");
    let _ = fs::remove_dir_all(&fresh);
    for file in files {
        let Some(path) = inside(&fresh, &file.name) else {
            continue;
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| failed("making a folder", &error))?;
        }
        fs::write(&path, &file.contents).map_err(|error| failed("writing HLAE", &error))?;
    }
    let _ = fs::remove_dir_all(&old);
    if tools.exists() {
        fs::rename(tools, &old).map_err(|error| failed("moving the old HLAE", &error))?;
    }
    fs::rename(&fresh, tools).map_err(|error| failed("keeping HLAE", &error))?;
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Opens a file with whatever this PC opens its kind with: a clip in the
/// user's video player.
pub fn show_file(file: &Path) -> Result<(), DriverError> {
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut command = Command::new(opener);
    command.arg(file);
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| failed("opening a clip", &error))
}
