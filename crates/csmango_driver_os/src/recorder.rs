//! The recorder: starts CS2 through HLAE with a run's config files in
//! place, waits for the game to close, and gathers what it recorded.
//! Windows only, since CS2 is. `docs/history/slice-8.md` lists what this
//! assumes about HLAE and the game.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use csmango_engine::{
    ArchiveFile, ClipOutcome, DriverError, GameEnded, GameWatch, RUN_TRANSCRIPT_MARK, Reason,
    RecorderDriver, RecorderFacts, RecordingJob, RunHead, RunJob, RunPlaces, RunTranscript,
    VideoDriver, WatchRequest, clip_file,
};

use crate::fill::fill_clip_on;
use crate::hlae_script::{
    HlaePlaces, RECORD_ENTRY, SCRIPT_FOLDER, ScriptFile, WATCH_ENTRY, hlae_arguments, hlae_script,
    hlae_watch_script, steam_environment, written_players,
};
use crate::pc::{Pc, Started, ThisPc, text};
use crate::transcript::{Noting, Replayed, difference, keep};
use crate::video::{FFMPEG_IN_TOOLS, FFMPEG_ON_PATH, open_video_driver};

const GAME_PROGRAM: &str = "cs2.exe";
const STEAM_PROGRAM: &str = "steam.exe";
const HLAE_PROGRAM: &str = "HLAE.exe";
/// Where Steam keeps CS2 inside one of its library folders.
const GAME_IN_LIBRARY: &str = "steamapps/common/Counter-Strike Global Offensive/game/bin/win64";
/// From the folder of `cs2.exe` to the folder the game executes config
/// files from.
const CFG_FROM_GAME: &str = "../../csgo/cfg";
/// From the folder of `cs2.exe` to the file that names the game's build.
const BUILD_FROM_GAME: &str = "../../csgo/steam.inf";
/// HLAE's installer puts it here unless told otherwise.
const HLAE_INSTALL_FOLDERS: &[&str] = &["C:/Program Files (x86)/HLAE", "C:/Program Files/HLAE"];
const STEAM_REGISTRY_KEY: &str = r"HKCU\Software\Valve\Steam";

/// How often the game is looked for while a run waits on it. Looking
/// starts a small program, so not more often than every two seconds.
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// What a transcript's first line says of a run made on the user's PC.
/// One a person wrote says so in the same place.
const MADE_HERE: &str = "by a run on a PC";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecorderPlaces {
    pub hlae: Option<PathBuf>,
    pub game: Option<PathBuf>,
    pub tools: Option<PathBuf>,
    /// Where each run is written down. `None` writes none down.
    pub notes: Option<RunNotes>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunNotes {
    /// The folder the runs are written in, beside the log.
    pub folder: PathBuf,
    /// The app's data folder, which a run's paths are written without.
    pub data: PathBuf,
}

pub fn open_recorder_driver(asked: RecorderPlaces) -> Box<dyn RecorderDriver> {
    Box::new(HlaeRecorder { asked })
}

/// A recorder whose PC is a run written down: `record` goes through the
/// run's code and gets the answers a real PC once gave. It fails unless
/// the run, written down again, is the transcript line for line. Give it
/// the job in the transcript's first line (`RunJob::given`).
pub fn replay_recorder_driver(transcript: &str) -> Result<Box<dyn RecorderDriver>, DriverError> {
    let not_a_run = |line: usize| format!("line {line} is not one of a recorder's run");
    let transcript =
        RunTranscript::read(transcript).map_err(|line| failed("replaying", &not_a_run(line)))?;
    Ok(Box::new(ReplayedRecorder { transcript }))
}

/// The FFmpeg a recorder at these places would use: the one beside the
/// HLAE it finds, which may be the user's own. A clip then plays wherever
/// it could be recorded.
pub fn open_recorder_video_driver(asked: RecorderPlaces) -> Box<dyn VideoDriver> {
    let hlae = hlae_on(&ThisPc::open(), &asked);
    let beside_hlae = hlae.and_then(|hlae| hlae.parent().map(Path::to_owned));
    let tools = beside_hlae.or(asked.tools).unwrap_or_default();
    open_video_driver(&tools)
}

struct HlaeRecorder {
    asked: RecorderPlaces,
}

struct ReplayedRecorder {
    transcript: RunTranscript,
}

/// HLAE and CS2 run on Windows alone.
pub fn clips_record_here() -> bool {
    cfg!(windows)
}

pub(crate) fn failed(what: &str, error: &dyn std::fmt::Display) -> DriverError {
    DriverError {
        reason: Reason::RecorderFailed(format!("{what}: {error}")),
    }
}

fn reason(reason: Reason) -> DriverError {
    DriverError { reason }
}

pub fn steam_folder_in(registry: &str) -> Option<PathBuf> {
    let line = registry.lines().find(|line| line.contains("SteamPath"))?;
    let (_, path) = line.split_once("REG_SZ")?;
    let path = path.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

pub fn steam_libraries_in(vdf: &str) -> Vec<PathBuf> {
    let path_of = |line: &str| {
        let rest = line.trim().strip_prefix("\"path\"")?;
        let path = rest.trim().trim_matches('"');
        Some(PathBuf::from(path.replace(r"\\", r"\")))
    };
    vdf.lines().filter_map(path_of).collect()
}

pub fn game_listed_in(tasklist: &str) -> bool {
    tasklist.to_lowercase().contains(GAME_PROGRAM)
}

pub fn steam_listed_in(tasklist: &str) -> bool {
    tasklist.to_lowercase().contains(STEAM_PROGRAM)
}

/// The number Windows gave the game's process: the second word of its
/// line in the task list.
fn game_process_in(tasklist: &str) -> Option<u32> {
    let line = tasklist.lines().find(|line| game_listed_in(line))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// The program in a folder, or the place itself when it is the program.
fn program_at(pc: &dyn Pc, place: &Path, program: &str) -> Option<PathBuf> {
    let is_a_file = |file: &PathBuf| pc.size_of(file).is_some();
    [place.join(program), place.to_owned()]
        .into_iter()
        .find(is_a_file)
}

/// What Windows' list of running programs says of one program. `None`
/// when the list cannot be asked for.
pub fn task_list_of(program: &str) -> Option<String> {
    task_list_on(&ThisPc::open(), program)
}

fn task_list_on(pc: &dyn Pc, program: &str) -> Option<String> {
    let filter = format!("IMAGENAME eq {program}");
    pc.said("tasklist", &["/FI", &filter, "/NH"])
}

fn game_running(pc: &dyn Pc) -> bool {
    task_list_on(pc, GAME_PROGRAM).is_some_and(|listed| game_listed_in(&listed))
}

fn steam_running(pc: &dyn Pc) -> bool {
    task_list_on(pc, STEAM_PROGRAM).is_some_and(|listed| steam_listed_in(&listed))
}

/// Stops the game this run saw start, by its process. By name would also
/// stop a game the user has started since. The name is asked for all the
/// same: Windows gives a process's number to a new program once the old
/// one has ended.
fn stop_the_game(pc: &dyn Pc, game: Option<u32>) {
    if let Some(process) = game {
        let only_the_game = format!("IMAGENAME eq {GAME_PROGRAM}");
        let words = ["/PID", &process.to_string(), "/FI", &only_the_game, "/F"];
        let _ = pc.said("taskkill", &words);
    }
}

pub(crate) fn found_game() -> Option<PathBuf> {
    found_game_on(&ThisPc::open())
}

fn found_game_on(pc: &dyn Pc) -> Option<PathBuf> {
    let steam = steam_folder(pc)?;
    let vdf = pc.lines_of(&steam.join("steamapps/libraryfolders.vdf"), "\"path\"");
    let mut libraries = vdf.map(|vdf| steam_libraries_in(&vdf)).unwrap_or_default();
    for (at, library) in libraries.iter().enumerate() {
        pc.names(&format!("<library {}>", at + 1), library);
    }
    libraries.push(steam);
    let in_library =
        |library: &PathBuf| program_at(pc, &library.join(GAME_IN_LIBRARY), GAME_PROGRAM);
    libraries.iter().find_map(in_library)
}

fn steam_folder(pc: &dyn Pc) -> Option<PathBuf> {
    let registry = pc.said("reg", &["query", STEAM_REGISTRY_KEY, "/v", "SteamPath"])?;
    let steam = steam_folder_in(&registry)?;
    pc.names("<steam>", &steam);
    Some(steam)
}

const SIGN_INS_IN_STEAM: &str = "config/loginusers.vdf";
const STEAM_FOLDER_VARIABLE: &str = "CSMANGO_STEAM_FOLDER";

/// The text of Steam's list of sign-ins on this PC. `None` without Steam,
/// or when the file cannot be read: the app then asks the user instead.
pub fn steam_sign_ins() -> Option<String> {
    let folder = std::env::var_os(STEAM_FOLDER_VARIABLE)
        .map(PathBuf::from)
        .or_else(|| steam_folder(&ThisPc::open()))?;
    fs::read_to_string(folder.join(SIGN_INS_IN_STEAM)).ok()
}

/// A transcript's name for the folder a program was found in, or for the
/// place the settings gave when it was not there. Either can be a folder
/// the user chose.
fn names_the_place(pc: &dyn Pc, name: &str, (found, asked): (Option<&Path>, Option<&PathBuf>)) {
    let place = found.and_then(Path::parent).or(asked.map(PathBuf::as_path));
    if let Some(place) = place {
        pc.names(name, place);
    }
}

fn game_on(pc: &dyn Pc, asked: &RecorderPlaces) -> Option<PathBuf> {
    let Some(place) = &asked.game else {
        return found_game_on(pc);
    };
    let game = program_at(pc, place, GAME_PROGRAM);
    names_the_place(pc, "<game>", (game.as_deref(), Some(place)));
    game
}

fn hlae_on(pc: &dyn Pc, asked: &RecorderPlaces) -> Option<PathBuf> {
    let hlae = hlae_at(pc, asked);
    names_the_place(pc, "<hlae>", (hlae.as_deref(), asked.hlae.as_ref()));
    hlae
}

fn hlae_at(pc: &dyn Pc, asked: &RecorderPlaces) -> Option<PathBuf> {
    if let Some(asked) = &asked.hlae {
        return program_at(pc, asked, HLAE_PROGRAM);
    }
    let set_up = asked.tools.as_deref();
    if let Some(program) = set_up.and_then(|tools| program_at(pc, tools, HLAE_PROGRAM)) {
        return Some(program);
    }
    let installed = |folder: &&str| program_at(pc, Path::new(folder), HLAE_PROGRAM);
    HLAE_INSTALL_FOLDERS.iter().find_map(installed)
}

fn places_on(pc: &dyn Pc, asked: &RecorderPlaces) -> Result<HlaePlaces, DriverError> {
    let places = HlaePlaces {
        hlae: hlae_on(pc, asked).ok_or(reason(Reason::RecorderNotFound))?,
        game: game_on(pc, asked).ok_or(reason(Reason::GameNotFound))?,
        steam: steam_folder(pc),
    };
    // CS2 stops at once without a running Steam to talk to.
    if !steam_running(pc) {
        return Err(reason(Reason::SteamNotRunning));
    }
    Ok(places)
}

fn beside_the_game(places: &HlaePlaces, file: &str) -> PathBuf {
    let beside = places.game.parent().unwrap_or(Path::new(""));
    beside.join(file)
}

fn write_script(pc: &dyn Pc, cfg: &Path, files: &[ScriptFile]) -> Result<(), DriverError> {
    for file in files {
        pc.write(&cfg.join(&file.name), &file.text)
            .map_err(|error| failed("writing a script file", &error))?;
    }
    Ok(())
}

fn start(pc: &dyn Pc, places: &HlaePlaces, entry: &str) -> Result<(), DriverError> {
    let (arguments, variables) = (hlae_arguments(places, entry), steam_environment(places));
    // HLAE starts the game and ends. The game is what a run waits on.
    pc.start(&places.hlae, (&arguments, &variables))
        .map_err(|error| failed("starting HLAE", &error))
}

/// The FFmpeg set up beside HLAE, or else whichever the PC finds by name.
fn ffmpeg_on(pc: &dyn Pc, tools: &Path) -> PathBuf {
    let set_up = tools.join(FFMPEG_IN_TOOLS);
    if pc.size_of(&set_up).is_some() {
        set_up
    } else {
        PathBuf::from(FFMPEG_ON_PATH)
    }
}

fn fill_each(pc: &dyn Pc, ffmpeg: &Path, (job, takes): (&RecordingJob<'_>, &mut [ClipOutcome])) {
    for (take, clip) in takes.iter_mut().zip(&job.plan.clips) {
        if let ClipOutcome::Recorded { bytes } = *take {
            let file = clip_file(job.clips, job.match_id, clip);
            *take = match fill_clip_on(pc, ffmpeg, &file) {
                Ok(filled) => ClipOutcome::Recorded { bytes: filled },
                Err(_) => ClipOutcome::NotFilled { bytes },
            };
        }
    }
}

/// Looks for the game every two seconds until `game_watch` says how the
/// wait ended. A PC that no longer tells the time has waited for ever.
fn wait_for_the_game(pc: &dyn Pc, limit: Duration) -> GameEnded {
    let began = pc.waited().unwrap_or_default();
    let (mut watch, mut game) = (GameWatch::default(), None);
    loop {
        pc.wait(LOOK_EVERY);
        let listed = task_list_on(pc, GAME_PROGRAM);
        game = listed.as_deref().and_then(game_process_in).or(game);
        watch = watch.after(listed.as_deref().map(game_listed_in));
        let waited = pc
            .waited()
            .map_or(Duration::MAX, |now| now.saturating_sub(began));
        let Some(ended) = watch.ended(waited, limit) else {
            continue;
        };
        if ended == GameEnded::TimedOut {
            stop_the_game(pc, game);
        }
        return ended;
    }
}

/// The clip of a take: the `.mp4` nearest the take's folder, and the
/// first by name where two lie as near. A path is taken apart at either
/// slash, so that a run written down on Windows picks the same file
/// when it is replayed elsewhere.
fn recorded_in(files: &[(PathBuf, u64)]) -> Option<&(PathBuf, u64)> {
    let is_clip =
        |(file, _): &&(PathBuf, u64)| file.extension().is_some_and(|ending| ending == "mp4");
    let nearest_first = |(file, _): &&(PathBuf, u64)| {
        let file = text(file);
        let parts: Vec<String> = file.split(['/', '\\']).map(str::to_owned).collect();
        (parts.len(), parts)
    };
    files.iter().filter(is_clip).min_by_key(nearest_first)
}

pub fn gather_take(take: &Path, kept: &Path) -> ClipOutcome {
    gather_take_on(&ThisPc::open(), take, kept)
}

fn gather_take_on(pc: &dyn Pc, take: &Path, kept: &Path) -> ClipOutcome {
    let outcome = match recorded_in(&pc.files_under(take)) {
        Some(recorded) => replaced_by(pc, recorded, kept),
        None => ClipOutcome::Missing,
    };
    // A take that could not replace the old clip stays where the user can find it.
    if outcome != ClipOutcome::NotReplaced {
        // What the game left beside the clip is not kept.
        pc.remove(take);
    }
    outcome
}

fn replaced_by(pc: &dyn Pc, (recorded, bytes): &(PathBuf, u64), kept: &Path) -> ClipOutcome {
    let bytes = *bytes;
    if bytes == 0 {
        return ClipOutcome::Missing;
    }
    // A rename replaces the old clip in one step, so one that fails (the old
    // clip is open in another program) leaves the old clip whole.
    match pc.rename(recorded, kept) {
        Ok(()) => ClipOutcome::Recorded { bytes },
        Err(_) => ClipOutcome::NotReplaced,
    }
}

fn gather(pc: &dyn Pc, job: &RecordingJob<'_>, takes: &[Option<PathBuf>]) -> Vec<ClipOutcome> {
    let take = |(folder, clip)| match folder {
        Some(folder) => gather_take_on(pc, folder, &clip_file(job.clips, job.match_id, clip)),
        None => ClipOutcome::Skipped,
    };
    let folders = takes.iter().map(Option::as_deref);
    folders.zip(&job.plan.clips).map(take).collect()
}

fn never_appeared(hlae: Started) -> String {
    match hlae {
        Started::Running => "cs2.exe never appeared, and HLAE is still open".to_owned(),
        Started::Ended(Some(code)) => {
            format!("cs2.exe never appeared, and HLAE ended with code {code}")
        }
        Started::Ended(None) | Started::Unknown => "cs2.exe never appeared".to_owned(),
    }
}

/// One run, start to end, on the PC it is given.
fn run(
    pc: &dyn Pc,
    asked: &RecorderPlaces,
    (job, limit): (&RecordingJob<'_>, Duration),
) -> Result<Vec<ClipOutcome>, DriverError> {
    let places = places_on(pc, asked)?;
    // Read for the transcript alone, which then says what build of the
    // game gave its answers.
    let _build = pc.lines_of(&beside_the_game(&places, BUILD_FROM_GAME), "Version");
    let script = hlae_script(job);
    let cfg = beside_the_game(&places, CFG_FROM_GAME);
    write_script(pc, &cfg, &script.files)?;
    pc.make_folder(job.clips)
        .map_err(|error| failed("making the clips folder", &error))?;
    // A take left by an earlier run would be gathered in place of this one's.
    for take in script.takes.iter().flatten() {
        pc.remove(take);
    }
    start(pc, &places, RECORD_ENTRY)?;
    let ended = wait_for_the_game(pc, limit);
    let hlae = pc.started();
    let mut takes = gather(pc, job, &script.takes);
    if job.settings.fill_wide {
        let ffmpeg = ffmpeg_on(pc, places.hlae.parent().unwrap_or(Path::new("")));
        fill_each(pc, &ffmpeg, (job, &mut takes));
    }
    pc.remove(&cfg.join(SCRIPT_FOLDER));
    let any_recorded = takes
        .iter()
        .any(|take| matches!(take, ClipOutcome::Recorded { .. }));
    match ended {
        GameEnded::Closed => Ok(takes),
        GameEnded::TimedOut if any_recorded => Ok(takes),
        GameEnded::TimedOut => Err(reason(Reason::RecorderTimedOut)),
        GameEnded::NeverStarted => Err(failed("starting the game", &never_appeared(hlae))),
    }
}

/// What a transcript's first line says of a run.
fn head(
    made: &str,
    asked: &RecorderPlaces,
    (job, limit): (&RecordingJob<'_>, Duration),
) -> RunHead {
    let place = |place: &Option<PathBuf>| place.as_deref().map(text);
    RunHead {
        transcript: RUN_TRANSCRIPT_MARK.to_owned(),
        made: made.to_owned(),
        asked: RunPlaces {
            hlae: place(&asked.hlae),
            game: place(&asked.game),
            tools: place(&asked.tools),
        },
        job: RunJob::of(job, written_players(job.players)),
        limit_ms: u64::try_from(limit.as_millis()).unwrap_or(u64::MAX),
    }
}

/// The places a transcript's first line names. Windows takes a forward
/// slash too, and with it every system takes the path apart alike.
fn asked_in(head: &RunHead) -> RecorderPlaces {
    let place =
        |place: &Option<String>| place.as_ref().map(|place| place.replace('\\', "/").into());
    RecorderPlaces {
        hlae: place(&head.asked.hlae),
        game: place(&head.asked.game),
        tools: place(&head.asked.tools),
        notes: None,
    }
}

impl RecorderDriver for HlaeRecorder {
    fn facts(&self) -> Result<RecorderFacts, DriverError> {
        if !clips_record_here() {
            return Err(reason(Reason::ClipsNeedWindows));
        }
        let pc = ThisPc::open();
        Ok(RecorderFacts {
            game_found: game_on(&pc, &self.asked).is_some(),
            recorder_found: hlae_on(&pc, &self.asked).is_some(),
            game_running: game_running(&pc),
            steam_running: steam_running(&pc),
        })
    }

    fn record(
        &self,
        job: &RecordingJob<'_>,
        limit: Duration,
    ) -> Result<Vec<ClipOutcome>, DriverError> {
        if !clips_record_here() {
            return Err(reason(Reason::ClipsNeedWindows));
        }
        let Some(notes) = &self.asked.notes else {
            return run(&ThisPc::open(), &self.asked, (job, limit));
        };
        let pc = Noting::over(ThisPc::open());
        pc.names("<data>", &notes.data);
        if let Some(home) = dirs::home_dir() {
            pc.names("<home>", &home);
        }
        let recorded = run(&pc, &self.asked, (job, limit));
        let head = head(MADE_HERE, &self.asked, (job, limit));
        keep(&notes.folder, &pc.written(head, job.players));
        recorded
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
        if !clips_record_here() {
            return Err(reason(Reason::ClipsNeedWindows));
        }
        let pc = ThisPc::open();
        let places = places_on(&pc, &self.asked)?;
        let files = hlae_watch_script(watch)
            .ok_or_else(|| failed("watching", &"the player's name cannot be given to the game"))?;
        write_script(&pc, &beside_the_game(&places, CFG_FROM_GAME), &files)?;
        start(&pc, &places, WATCH_ENTRY)
    }
}

/// A transcript holds a run and nothing else.
const ONLY_A_RUN: &str = "a transcript replays a run only";

impl RecorderDriver for ReplayedRecorder {
    fn facts(&self) -> Result<RecorderFacts, DriverError> {
        Err(failed("replaying", &ONLY_A_RUN))
    }

    fn record(
        &self,
        job: &RecordingJob<'_>,
        limit: Duration,
    ) -> Result<Vec<ClipOutcome>, DriverError> {
        let places = asked_in(&self.transcript.head);
        let pc = Noting::over(Replayed::of(&self.transcript.lines));
        let recorded = run(&pc, &places, (job, limit));
        let made = &self.transcript.head.made;
        let written = pc.written(head(made, &places, (job, limit)), job.players);
        match difference(&written, &self.transcript) {
            Some(differs) => Err(failed("replaying", &differs)),
            None => recorded,
        }
    }

    fn install(&self, _files: &[ArchiveFile]) -> Result<(), DriverError> {
        Err(failed("replaying", &ONLY_A_RUN))
    }

    fn watch(&self, _watch: &WatchRequest<'_>) -> Result<(), DriverError> {
        Err(failed("replaying", &ONLY_A_RUN))
    }
}

fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    let relative = Path::new(name);
    let plain = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    (plain && !name.is_empty()).then(|| folder.join(relative))
}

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
    command.spawn().map(|_| ()).map_err(|error| DriverError {
        reason: Reason::FileNotOpened(format!("starting {opener}: {error}")),
    })
}
