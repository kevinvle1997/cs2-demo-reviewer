//! The one thread that reads and writes the library and its index. The
//! window asks it for things and is told what happened, so nothing that
//! touches the disk runs on the UI thread, and the index has one writer.

mod recording;
mod tuning;
mod user_data;
mod watch;

pub(crate) use recording::RecorderShown;
pub(crate) use watch::{ActivityShown, Ended};

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use csmango_driver_download::open_download_driver;
use csmango_driver_library::open_library;
use csmango_driver_os::{
    InstanceLock, RecorderPlaces, hold_instance_lock, open_clip_queue_driver, open_habits_driver,
    open_judgments_driver, open_machine_driver, open_notes_driver, open_recorder_driver,
    open_settings_driver, open_worker_driver, settings_file, show_file,
};
use csmango_driver_parquet::open_table_driver;
use csmango_driver_sqlite::open_index;
use csmango_engine::{
    ClipQueue, DriverError, FileSeen, Finding, HabitChange, Habits, ImportStage, IndexDriver,
    IndexDrivers, IndexRequest, JobId, JobRow, JobState, Judgments, Language, LibraryDriver,
    LogEvent, MatchAsk, MatchFacts, MatchId, MatchRow, Metric, NoteChange, Notes, Problem,
    RadarImage, RoundRequest, RoundTicks, Settings, SettingsDriver, SteamId, StoreDrivers,
    TableDriver, Tick, Tuning, UnixMillis, WatchChange, WorkerPlaces, clip_file, problem_from,
    problem_message, radar_file_name, recorder_ready, words_in,
};
use csmango_feature_clips::{
    ClipSwitch, ClipSwitchController, MatchClips, PlanClipsController, PlanRequest,
    RecordClipsController, RecordRequest, WatchClipController, WatchInGame, unpacked_demo,
};
use csmango_feature_import::{
    ClearFailedImportsController, ImportDemosController, JobRun, jobs_at_start, record_job,
    run_import_job, start_next_job,
};
use csmango_feature_library::{ListMatchesController, list_match};
use csmango_feature_replay::{FetchRadarImagesController, OpenMatchController, Opened, load_round};
use csmango_feature_review::{
    JudgeController, JudgeRequest, SetMeController, Tune, kept_judgments, kept_settings,
};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::log_file::append_log;
use tuning::CatchUp;

const LIBRARY_FOLDER: &str = "library";
const INDEX_FILE: &str = "index.sqlite";
/// Radar images are kept here, one `<map>.png` per map: fetched once, or
/// put there by the user, whose files are never replaced.
const MAPS_FOLDER: &str = "maps";
/// Recorded clips are kept here, one MP4 file each.
const CLIPS_FOLDER: &str = "clips";
/// A match's demo is unpacked here for the game to play while its clips
/// are recorded. Emptied when the app starts.
const RECORDING_FOLDER: &str = "recording";
/// HLAE and FFmpeg, as setting up recording downloads them.
const TOOLS_FOLDER: &str = "tools/hlae";
/// Said once the game was started on a moment: it takes a while to show.
const WATCH_STARTED: &str = "CS2 is opening on that moment. Close it when you have seen it.";
/// The worker sits beside the app, in the same folder.
const WORKER_PROGRAM: &str = if cfg!(windows) {
    "csmango_worker.exe"
} else {
    "csmango_worker"
};

/// What the window asks of the store thread.
pub(crate) enum Ask {
    ListMatches,
    ImportDemos(Vec<PathBuf>),
    ClearFailedImports,
    OpenMatch(MatchId),
    LoadRound(RoundRequest),
    /// The user says which player they are.
    SetMe(Option<SteamId>),
    /// The user says a flag was right or wrong, or takes that back.
    Judge(Box<JudgeRequest>),
    /// Which clips the open match has for the user.
    PlanClips(Box<PlanRequest>),
    /// Record these clips in the game, now.
    RecordClips(Box<MatchClips>),
    /// Open the game on a moment of a match, without recording.
    WatchInGame(Box<WatchMoment>),
    /// Open a recorded clip in the user's video player.
    ShowClip(PathBuf),
    /// The user moves a threshold, or puts them all back.
    Tune(Tune),
    /// The user is done tuning for now: stored matches may catch up.
    CatchUpNow,
    /// The user marks a moment, writes about it, or takes it away.
    Note(NoteChange),
    /// The user starts a focus habit or ends one.
    Habit(HabitChange),
    /// Download HLAE and FFmpeg into the app's own folder.
    SetUpRecorder,
    /// The user turns a clip setting on or off.
    ClipSwitch(ClipSwitch, bool),
    /// The user asks for a failed import to be tried again now.
    TryAgain(JobId),
    /// The user changes which folders are watched for new demos.
    Watch(WatchChange),
}

/// A moment of a stored match to watch in the game.
pub(crate) struct WatchMoment {
    pub(crate) match_id: MatchId,
    pub(crate) tick: Tick,
    /// The name of the player whose eyes to look through.
    pub(crate) viewer: String,
}

/// A match's clips as the window lists them.
pub(crate) struct ClipsShown {
    pub(crate) clips: MatchClips,
    /// Each clip's file, in the plan's order.
    pub(crate) files: Vec<PathBuf>,
    /// The size of each file that is there.
    pub(crate) kept: Vec<Option<u64>>,
    /// The recorder is running, for this match or another.
    pub(crate) recording: bool,
    /// The HLAE folder the app sets up, whose FFmpeg reads clips back.
    pub(crate) tools: PathBuf,
}

/// What the store thread tells the window.
pub(crate) enum Told {
    /// Every match in the library, newest first, with the radar image of
    /// each map the list has not been given yet, as PNG files' bytes by map.
    Matches {
        matches: Vec<MatchRow>,
        art: Vec<(String, Vec<u8>)>,
    },
    /// Every import that is not done: waiting, running or failed.
    Imports(Vec<JobRow>),
    Opened(Box<OpenedMatch>),
    /// The ticks a replay asked for, with the ask they answer.
    Round {
        request: RoundRequest,
        ticks: Box<RoundTicks>,
    },
    /// A round's ticks could not be read. The reason follows as `Said`.
    RoundNotRead(RoundRequest),
    /// A radar image that arrived after its match was opened.
    Radar {
        map: String,
        png: Vec<u8>,
    },
    /// The settings as kept: once at the start, and after each change.
    Settings(Settings),
    /// Every judgment as kept: once at the start, and after each change.
    Judgments(Judgments),
    /// A match's clips: after they were asked for, and when a recording
    /// run starts or ends.
    Clips(Box<ClipsShown>),
    /// How recording or watching a clip went, said where the clips are.
    ClipsSaid(String),
    /// Something the user should read, in their language.
    Said(String),
    /// The open match's flags as the user's thresholds make them now.
    Retuned(Box<Retuned>),
    /// How the catch-up of stored matches is getting on.
    CatchUp(CatchUpShown),
    UserData(UserData),
    /// Whether recording is set up, and what the clip queue waits for.
    Recorder(RecorderShown),
    /// What the hands-off library is doing: after every look in the
    /// watched folders, and after every import.
    Activity(Box<ActivityShown>),
}

/// What the user wrote, as kept after the start and after each change.
pub(crate) enum UserData {
    Notes(Notes),
    Habits(Habits),
}

pub(crate) struct Retuned {
    pub(crate) match_id: MatchId,
    pub(crate) findings: Vec<Finding>,
    pub(crate) metrics: Vec<Metric>,
}

/// The catch-up as the Matches page tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CatchUpShown {
    /// Stored matches whose flags were made by other rules or thresholds,
    /// or whose tables an older version wrote, the one under way included.
    pub(crate) left: usize,
    /// What the one under way is doing, `None` before its worker says.
    pub(crate) stage: Option<ImportStage>,
}

pub(crate) struct OpenedMatch {
    pub(crate) opened: Opened,
    /// The map's radar image as a PNG file's bytes, if the maps folder has
    /// one. If not, it is fetched and follows as `Told::Radar`.
    pub(crate) radar_png: Option<Vec<u8>>,
}

/// Everything that reaches the store thread: asks from the window, and news
/// from the thread that runs a job.
enum Work {
    Ask(Ask),
    JobProgressed(JobRow),
    JobFinished(JobRow),
    RadarImagesFetched(RadarFetch),
    ClipsRecorded(Box<Recorded>),
    CatchUpProgressed(JobRow),
    CatchUpFinished(JobRow),
    RecorderSetUp(Result<(), Problem>),
    /// Time to look whether a waiting match may be recorded.
    RecordingTick,
}

/// How a recording run ended, with the clips it was for.
struct Recorded {
    clips: MatchClips,
    said: Result<Vec<String>, Problem>,
}

/// How asking the network for the radar images went.
struct RadarFetch {
    fetched: Result<Vec<RadarImage>, Problem>,
    took: Duration,
}

/// The window's end of the store thread.
#[derive(Clone)]
pub(crate) struct StoreHandle {
    work: Sender<Work>,
}

impl StoreHandle {
    pub(crate) fn ask(&self, ask: Ask) {
        // The thread ends only when the app does, and then nobody waits for an answer.
        let _ = self.work.send(Work::Ask(ask));
    }
}

pub(crate) fn start_store_thread() -> (StoreHandle, UnboundedReceiver<Told>) {
    let (work, work_in) = channel();
    let (told, told_in) = unbounded();
    let for_jobs = work.clone();
    thread::spawn(move || match Store::open(for_jobs, told.clone()) {
        Ok(mut store) => store.run(&work_in),
        Err(error) => {
            let problem = problem_from(error, &mut Vec::new());
            let _ = told.unbounded_send(Told::Said(sentence(&problem)));
        }
    });
    (StoreHandle { work }, told_in)
}

struct Store {
    data_folder: PathBuf,
    library_folder: PathBuf,
    library: Box<dyn LibraryDriver>,
    tables: Box<dyn TableDriver>,
    index: Box<dyn IndexDriver>,
    settings: Box<dyn SettingsDriver>,
    judgments: Box<dyn SettingsDriver>,
    notes: Box<dyn SettingsDriver>,
    habits: Box<dyn SettingsDriver>,
    job_running: bool,
    job_started: Instant,
    /// How many times the running import had failed before this run.
    running_tries: u32,
    /// Whether CS2 ran at the last tick. Work the app found by itself
    /// waits while it does.
    game_running: bool,
    /// What the watched folders held at the last look.
    watch_listed: Vec<FileSeen>,
    /// The folders looked in at the last look.
    watched: Vec<PathBuf>,
    /// CS2's replays folder, when CS2 was found at the last look.
    game_replays: Option<PathBuf>,
    /// The imports that ended since the app started, newest first.
    recent: std::collections::VecDeque<Ended>,
    started: Instant,
    /// One recording run at a time: the game cannot be open twice.
    recording: bool,
    /// HLAE and FFmpeg are being downloaded.
    setting_up: bool,
    /// Imported matches whose clips wait to be recorded by themselves.
    clip_queue: ClipQueue,
    clip_queue_file: Box<dyn SettingsDriver>,
    /// The map of the match on show, which is the one radar image the
    /// window is waiting for.
    open_map: Option<String>,
    /// Asked once per run of the app: a PC that is offline is not asked again
    /// for every match opened.
    radar_images_asked: bool,
    /// The maps whose radar image the list of matches already has.
    maps_told: std::collections::BTreeSet<String>,
    /// The thresholds as kept, which every match opens and imports with.
    tuning: Tuning,
    /// The match on show, and its facts once a threshold was moved: read
    /// once, so the rules can run again on every move. One match at most.
    open_match: Option<MatchId>,
    open_facts: Option<MatchFacts>,
    catch_up: CatchUp,
    work: Sender<Work>,
    told: UnboundedSender<Told>,
    /// This app has the data folder for as long as it runs.
    _instance: InstanceLock,
}

impl Store {
    fn open(work: Sender<Work>, told: UnboundedSender<Told>) -> Result<Self, DriverError> {
        let data_folder = open_machine_driver()?.data_folder()?;
        let instance = hold_instance_lock(&data_folder)?;
        let library_folder = data_folder.join(LIBRARY_FOLDER);
        let library = open_library(&library_folder)?;
        let index = open_index(&data_folder.join(INDEX_FILE))?;
        // A demo unpacked for a run that the last session did not finish.
        let _ = std::fs::remove_dir_all(data_folder.join(RECORDING_FOLDER));
        Ok(Self {
            settings: open_settings_driver(&data_folder),
            judgments: open_judgments_driver(&data_folder),
            notes: open_notes_driver(&data_folder),
            habits: open_habits_driver(&data_folder),
            clip_queue_file: open_clip_queue_driver(&data_folder),
            data_folder,
            library_folder,
            library,
            tables: open_table_driver(),
            index,
            job_running: false,
            job_started: Instant::now(),
            running_tries: 0,
            game_running: false,
            watch_listed: Vec::new(),
            watched: Vec::new(),
            game_replays: None,
            recent: std::collections::VecDeque::new(),
            started: Instant::now(),
            recording: false,
            setting_up: false,
            clip_queue: ClipQueue::default(),
            open_map: None,
            radar_images_asked: false,
            maps_told: std::collections::BTreeSet::new(),
            tuning: Tuning::default(),
            open_match: None,
            open_facts: None,
            catch_up: CatchUp::default(),
            work,
            told,
            _instance: instance,
        })
    }

    fn run(&mut self, work: &Receiver<Work>) {
        // The list shows what the index holds at once; the window's ask
        // to list the matches then brings the index in line with the
        // library, which lists every bundle folder.
        if let Ok(rows) = self.index.matches() {
            self.tell_matches(rows);
        }
        match jobs_at_start(self.index.as_ref()) {
            Ok(_) => self.tell_imports(),
            Err(problem) => self.say(&problem),
        }
        match kept_settings(self.settings.as_ref()) {
            Ok(settings) => self.settings_changed(settings),
            Err(problem) => self.say(&problem),
        }
        match kept_judgments(self.judgments.as_ref()) {
            Ok(judgments) => self.tell(Told::Judgments(judgments)),
            Err(problem) => self.say(&problem),
        }
        self.tell_user_data();
        self.read_the_clip_queue();
        recording::start_the_clock(self.work.clone());
        // The clock's first tick is the first look in the watched
        // folders; what settled is taken on the next, 30 seconds later.
        self.start_a_job_if_none_runs();
        for work in work {
            match work {
                Work::Ask(ask) => self.answer(ask),
                Work::JobProgressed(job) => self.keep_job(&job),
                Work::JobFinished(job) => self.job_finished(&job),
                Work::RadarImagesFetched(fetch) => self.radar_images_fetched(fetch),
                Work::ClipsRecorded(recorded) => self.clips_recorded(*recorded),
                Work::CatchUpProgressed(job) => self.catch_up_progressed(&job),
                Work::CatchUpFinished(job) => self.catch_up_finished(&job),
                Work::RecorderSetUp(done) => self.recorder_set_up(done),
                Work::RecordingTick => {
                    self.recording_tick();
                    self.watch_tick();
                }
            }
        }
    }

    fn answer(&mut self, ask: Ask) {
        match ask {
            Ask::ListMatches => self.list_matches(),
            Ask::ImportDemos(demos) => self.import_demos(demos),
            Ask::ClearFailedImports => self.clear_failed_imports(),
            Ask::OpenMatch(match_id) => self.open_match(match_id),
            Ask::SetMe(me) => self.set_me(me),
            Ask::Judge(request) => self.judge(&request),
            Ask::PlanClips(request) => self.plan_clips(&request),
            Ask::RecordClips(clips) => self.record_clips(*clips),
            Ask::WatchInGame(moment) => self.watch_in_game(&moment),
            Ask::Tune(tune) => self.tune(tune),
            Ask::CatchUpNow => self.catch_up_now(),
            Ask::Note(change) => self.note(change),
            Ask::Habit(change) => self.change_habit(change),
            Ask::SetUpRecorder => self.set_up_recorder(),
            Ask::ClipSwitch(switch, on) => self.clip_switch(switch, on),
            Ask::TryAgain(id) => self.try_again(id),
            Ask::Watch(change) => self.change_watch(change),
            Ask::ShowClip(file) => {
                if let Err(error) = show_file(&file) {
                    self.say(&problem_from(error, &mut Vec::new()));
                }
            }
            Ask::LoadRound(request) => match load_round(request, self.store()) {
                Ok(ticks) => self.tell(Told::Round {
                    request,
                    ticks: Box::new(ticks),
                }),
                Err(problem) => {
                    self.tell(Told::RoundNotRead(request));
                    self.say(&problem);
                }
            },
        }
    }

    fn set_me(&mut self, me: Option<SteamId>) {
        let controller = SetMeController {
            settings: self.settings.as_ref(),
        };
        match controller.set(me) {
            Ok(reply) => self.settings_changed(reply.value),
            Err(problem) => self.say(&problem),
        }
    }

    fn clip_switch(&mut self, switch: ClipSwitch, on: bool) {
        let controller = ClipSwitchController {
            settings: self.settings.as_ref(),
        };
        match controller.set(switch, on) {
            Ok(reply) => self.settings_changed(reply.value),
            Err(problem) => self.say(&problem),
        }
    }

    fn judge(&self, request: &JudgeRequest) {
        let controller = JudgeController {
            judgments: self.judgments.as_ref(),
        };
        match controller.judge(request) {
            Ok(reply) => self.tell(Told::Judgments(reply.value)),
            Err(problem) => self.say(&problem),
        }
        self.back_up();
    }

    fn plan_clips(&self, request: &PlanRequest) {
        let controller = PlanClipsController {
            store: self.store(),
        };
        match controller.plan(request) {
            Ok(reply) => self.tell_clips(reply.value),
            Err(problem) => self.say(&problem),
        }
    }

    /// The clips with which of their files are there now.
    fn tell_clips(&self, clips: MatchClips) {
        let folder = self.data_folder.join(CLIPS_FOLDER);
        let file = |clip| clip_file(&folder, clips.match_id, clip);
        let files: Vec<PathBuf> = clips.plan.clips.iter().map(file).collect();
        let size = |file: &PathBuf| std::fs::metadata(file).ok().map(|facts| facts.len());
        self.tell(Told::Clips(Box::new(ClipsShown {
            kept: files.iter().map(size).collect(),
            files,
            clips,
            recording: self.recording,
            tools: self.data_folder.join(TOOLS_FOLDER),
        })));
    }

    /// The demo is unpacked here, and the run itself waits on the game on
    /// a thread of its own, which reports back when the game has closed.
    fn record_clips(&mut self, clips: MatchClips) {
        if self.recording {
            return;
        }
        let (settings, demo) = match self.ready_to_record(clips.match_id) {
            Ok(ready) => ready,
            Err(problem) => return self.say_of_clips(&problem),
        };
        let request = RecordRequest {
            clips: clips.clone(),
            demo,
            clips_folder: self.data_folder.join(CLIPS_FOLDER),
            settings: settings.clips.clone(),
        };
        self.recording = true;
        self.tell_clips(clips);
        let (work, places) = (
            self.work.clone(),
            recorder_places(&settings, &self.data_folder),
        );
        thread::spawn(move || record_and_report(request, places, &work));
    }

    /// The settings and the unpacked demo of a run. The recorder is asked
    /// first whether it can start, so a refusal unpacks nothing.
    fn ready_to_record(&self, match_id: MatchId) -> Result<(Settings, PathBuf), Problem> {
        let settings = kept_settings(self.settings.as_ref())?;
        let recorder = open_recorder_driver(recorder_places(&settings, &self.data_folder));
        recorder_ready(recorder.as_ref(), &mut Vec::new())?;
        let work_folder = self.data_folder.join(RECORDING_FOLDER);
        let demo = unpacked_demo(match_id, self.library.as_ref(), &work_folder)?;
        Ok((settings, demo))
    }

    fn clips_recorded(&mut self, recorded: Recorded) {
        self.recording = false;
        self.clips_done_for(recorded.clips.match_id);
        self.tell_clips(recorded.clips);
        match recorded.said {
            Ok(sentences) => sentences
                .into_iter()
                .for_each(|said| self.tell(Told::ClipsSaid(said))),
            Err(problem) => self.say_of_clips(&problem),
        }
    }

    fn say_of_clips(&self, problem: &Problem) {
        self.tell(Told::ClipsSaid(sentence(problem)));
    }

    fn watch_in_game(&self, moment: &WatchMoment) {
        if self.recording {
            return self.say_of_clips(&Problem::GameIsOpen);
        }
        let watched = kept_settings(self.settings.as_ref()).and_then(|settings| {
            let recorder = open_recorder_driver(recorder_places(&settings, &self.data_folder));
            let controller = WatchClipController {
                recorder: recorder.as_ref(),
                library: self.library.as_ref(),
            };
            controller.watch(&WatchInGame {
                match_id: moment.match_id,
                work_folder: self.data_folder.join(RECORDING_FOLDER),
                tick: moment.tick,
                viewer: moment.viewer.clone(),
            })
        });
        match watched {
            Ok(_) => self.tell(Told::ClipsSaid(WATCH_STARTED.to_owned())),
            Err(problem) => self.say_of_clips(&problem),
        }
    }

    fn store(&self) -> StoreDrivers<'_> {
        StoreDrivers {
            library: self.library.as_ref(),
            tables: self.tables.as_ref(),
        }
    }

    fn index_drivers(&self) -> IndexDrivers<'_> {
        IndexDrivers {
            store: self.store(),
            index: self.index.as_ref(),
        }
    }

    fn tell(&self, told: Told) {
        // The window is gone only when the app is closing.
        let _ = self.told.unbounded_send(told);
    }

    fn say(&self, problem: &Problem) {
        self.tell(Told::Said(sentence(problem)));
    }

    fn list_matches(&mut self) {
        let controller = ListMatchesController {
            drivers: self.index_drivers(),
        };
        match controller.list(now()) {
            Ok(reply) => {
                self.tell_matches(reply.value);
                for said in reply.sentences {
                    self.tell(Told::Said(said));
                }
            }
            Err(problem) => self.say(&problem),
        }
    }

    fn import_demos(&mut self, demos: Vec<PathBuf>) {
        let controller = ImportDemosController {
            index: self.index.as_ref(),
        };
        match controller.import(demos) {
            Ok(_) => self.tell_imports(),
            Err(problem) => self.say(&problem),
        }
        self.start_a_job_if_none_runs();
    }

    fn clear_failed_imports(&self) {
        let controller = ClearFailedImportsController {
            index: self.index.as_ref(),
        };
        match controller.clear() {
            Ok(reply) => self.tell(Told::Imports(reply.value)),
            Err(problem) => self.say(&problem),
        }
    }

    fn open_match(&mut self, match_id: MatchId) {
        let controller = OpenMatchController {
            store: self.store(),
        };
        let started = Instant::now();
        let ask = MatchAsk {
            match_id,
            tuning: &self.tuning,
        };
        match controller.open(ask) {
            Ok(reply) => {
                self.open_match = Some(match_id);
                self.open_facts = None;
                self.log_opened(&reply.value, started.elapsed());
                let map = reply.value.open.header.map.clone();
                let radar_png = self.radar_png(&map);
                if radar_png.is_none() {
                    self.fetch_radar_images_once();
                }
                self.open_map = Some(map);
                self.tell(Told::Opened(Box::new(OpenedMatch {
                    opened: reply.value,
                    radar_png,
                })));
            }
            Err(problem) => self.say(&problem),
        }
    }

    fn radar_file(&self, map: &str) -> Option<PathBuf> {
        let name = radar_file_name(map)?;
        Some(self.data_folder.join(MAPS_FOLDER).join(name))
    }

    /// A map without an image file is drawn on the stand-in grid.
    fn tell_matches(&mut self, matches: Vec<MatchRow>) {
        let art = self.new_map_art(&matches);
        self.tell(Told::Matches { matches, art });
    }

    /// Each map's radar image once, the first time a listed match is on it.
    fn new_map_art(&mut self, matches: &[MatchRow]) -> Vec<(String, Vec<u8>)> {
        let mut art = Vec::new();
        for row in matches {
            if self.maps_told.contains(&row.map) {
                continue;
            }
            if let Some(png) = self.radar_png(&row.map) {
                self.maps_told.insert(row.map.clone());
                art.push((row.map.clone(), png));
            }
        }
        art
    }

    fn radar_png(&self, map: &str) -> Option<Vec<u8>> {
        std::fs::read(self.radar_file(map)?).ok()
    }

    /// The download runs on a thread of its own and reports back here, so
    /// opening the match does not wait for it.
    fn fetch_radar_images_once(&mut self) {
        if self.radar_images_asked {
            return;
        }
        self.radar_images_asked = true;
        let work = self.work.clone();
        thread::spawn(move || {
            let started = Instant::now();
            let download = open_download_driver();
            let controller = FetchRadarImagesController {
                download: download.as_ref(),
            };
            let fetch = RadarFetch {
                fetched: controller.fetch().map(|reply| reply.value),
                took: started.elapsed(),
            };
            let _ = work.send(Work::RadarImagesFetched(fetch));
        });
    }

    fn radar_images_fetched(&mut self, fetch: RadarFetch) {
        let images = fetch.fetched.as_ref().map_or(0, Vec::len);
        append_log(
            &self.data_folder,
            &LogEvent::RadarImagesFetched {
                images: u16::try_from(images).unwrap_or(u16::MAX),
                took_ms: u32::try_from(fetch.took.as_millis()).unwrap_or(u32::MAX),
                problem: fetch.fetched.as_ref().err().cloned(),
            },
        );
        match fetch.fetched {
            Ok(images) => {
                self.keep_radar_images(&images);
                // The list of matches shows the maps it had no image for.
                self.list_matches();
            }
            Err(problem) => self.say(&problem),
        }
    }

    /// Writes the images the maps folder does not have yet, and shows the
    /// one the open match was waiting for.
    fn keep_radar_images(&self, images: &[RadarImage]) {
        // A folder that cannot be made shows up as the images not being kept.
        let _ = std::fs::create_dir_all(self.data_folder.join(MAPS_FOLDER));
        for image in images {
            let Some(file) = self.radar_file(&image.map) else {
                continue;
            };
            if !file.exists() {
                // An image that cannot be kept is fetched again on the next run.
                let _ = std::fs::write(file, &image.png);
            }
        }
        let Some(map) = &self.open_map else {
            return;
        };
        if let Some(png) = self.radar_png(map) {
            self.tell(Told::Radar {
                map: map.clone(),
                png,
            });
        }
    }

    fn log_opened(&self, opened: &Opened, read_in: Duration) {
        let event = LogEvent::MatchOpened {
            rounds: u16::try_from(opened.open.rounds.len()).unwrap_or(u16::MAX),
            players: u8::try_from(opened.open.players.len()).unwrap_or(u8::MAX),
            read_micros: u32::try_from(read_in.as_micros()).unwrap_or(u32::MAX),
        };
        append_log(&self.data_folder, &event);
    }

    /// The window shows every import the index holds: a done one has left it.
    fn tell_imports(&self) {
        match self.index.jobs() {
            Ok(jobs) => self.tell(Told::Imports(jobs)),
            Err(error) => self.say(&problem_from(error, &mut Vec::new())),
        }
    }

    fn keep_job(&self, job: &JobRow) {
        if let Err(problem) = record_job(job, self.index.as_ref()) {
            self.say(&problem);
        }
        self.tell_imports();
    }

    fn job_finished(&mut self, job: &JobRow) {
        self.job_running = false;
        self.log_job_ended(job);
        let job = &self.after_its_failure(job.clone());
        self.keep_job(job);
        self.remember_ended(job);
        self.tell_activity();
        if let JobState::Done { match_id } = job.state {
            self.queue_clips_of(match_id);
            let request = IndexRequest {
                match_id,
                now: now(),
            };
            match list_match(request, self.index_drivers()) {
                Ok(rows) => self.tell_matches(rows),
                Err(problem) => self.say(&problem),
            }
        }
        self.start_a_job_if_none_runs();
    }

    fn log_job_ended(&self, job: &JobRow) {
        let problem = match &job.state {
            JobState::Failed { problem } => Some(problem.clone()),
            JobState::Queued
            | JobState::Running { .. }
            | JobState::Done { .. }
            | JobState::Waiting { .. } => None,
        };
        let ran_ms = u32::try_from(self.job_started.elapsed().as_millis()).unwrap_or(u32::MAX);
        append_log(
            &self.data_folder,
            &LogEvent::ImportJobEnded { ran_ms, problem },
        );
    }

    /// One worker at a time for now. The job runs on a thread of its own,
    /// which only waits on the worker process and reports back here.
    fn start_a_job_if_none_runs(&mut self) {
        if self.job_running {
            return;
        }
        let started = match start_next_job(self.index.as_ref(), &self.run_conditions()) {
            Ok(Some(started)) => started,
            // Imports come first: a catch-up only runs when none waits.
            Ok(None) => return self.start_a_catch_up(),
            Err(problem) => return self.say(&problem),
        };
        let job = started.job;
        self.running_tries = started.tries;
        self.job_running = true;
        self.job_started = Instant::now();
        self.tell_imports();
        let (work, places, started) = (self.work.clone(), self.worker_places(), self.started);
        thread::spawn(move || run_job_and_report(job, &places, started, &work));
    }

    fn worker_places(&self) -> PlacesForWorker {
        PlacesForWorker {
            library: self.library_folder.clone(),
            settings: settings_file(&self.data_folder),
        }
    }
}

/// `WorkerPlaces` as a thread of its own holds them.
struct PlacesForWorker {
    library: PathBuf,
    settings: PathBuf,
}

impl PlacesForWorker {
    fn places(&self) -> WorkerPlaces<'_> {
        WorkerPlaces {
            library: &self.library,
            settings: &self.settings,
        }
    }
}

fn run_job_and_report(
    job: JobRow,
    places: &PlacesForWorker,
    started: Instant,
    work: &Sender<Work>,
) {
    let worker = open_worker_driver(&worker_program());
    let run = JobRun {
        worker: worker.as_ref(),
        places: places.places(),
        now: &|| started.elapsed(),
    };
    let finished = run_import_job(job, &run, &mut |job| {
        let _ = work.send(Work::JobProgressed(job.clone()));
    });
    let _ = work.send(Work::JobFinished(finished));
}

/// The settings name where the recorder's programs are when they are not
/// where their installers put them.
fn recorder_places(settings: &Settings, data_folder: &Path) -> RecorderPlaces {
    let place = |asked: &Option<String>| asked.as_ref().map(PathBuf::from);
    RecorderPlaces {
        hlae: place(&settings.clips.hlae_folder),
        game: place(&settings.clips.game_folder),
        tools: Some(data_folder.join(TOOLS_FOLDER)),
    }
}

fn record_and_report(request: RecordRequest, places: RecorderPlaces, work: &Sender<Work>) {
    let recorder = open_recorder_driver(places);
    let controller = RecordClipsController {
        recorder: recorder.as_ref(),
    };
    let said = controller.record(&request).map(|reply| reply.sentences);
    // The unpacked demo is as large as the match and of no use after the run.
    let _ = std::fs::remove_file(&request.demo);
    let recorded = Recorded {
        clips: request.clips,
        said,
    };
    let _ = work.send(Work::ClipsRecorded(Box::new(recorded)));
}

fn worker_program() -> PathBuf {
    let beside_the_app = std::env::current_exe()
        .ok()
        .and_then(|app| Some(app.parent()?.join(WORKER_PROGRAM)));
    // Without a path of its own the app's, the system looks the name up.
    beside_the_app.unwrap_or_else(|| PathBuf::from(WORKER_PROGRAM))
}

pub(crate) fn sentence(problem: &Problem) -> String {
    words_in(Language::English).sentence(&problem_message(problem))
}

fn now() -> UnixMillis {
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    UnixMillis(u64::try_from(since_1970.as_millis()).unwrap_or(u64::MAX))
}
