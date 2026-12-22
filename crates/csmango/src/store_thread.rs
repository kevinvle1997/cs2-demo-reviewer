mod clips;
mod imports;
mod me;
mod radar;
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

use csmango_driver_library::open_library;
use csmango_driver_os::{
    InstanceLock, RecorderPlaces, hold_instance_lock, open_clip_queue_driver, open_habits_driver,
    open_judgments_driver, open_machine_driver, open_notes_driver, open_settings_driver, show_file,
};
use csmango_driver_parquet::open_table_driver;
use csmango_driver_sqlite::open_index;
use csmango_engine::{
    ClipQueue, DriverError, FileSeen, Finding, FlagMark, HabitChange, Habits, ImportStage,
    IndexDriver, IndexDrivers, JobId, JobRow, Judgments, Language, LibraryDriver, LogEvent,
    MatchAsk, MatchFacts, MatchId, MatchRow, Metric, NoteChange, Notes, Problem, RadarImage,
    RoundRequest, RoundTicks, Settings, SettingsDriver, SteamId, StoreDrivers, TableDriver, Tick,
    Tuning, UnixMillis, WatchChange, problem_from, problem_message, words_in,
};
use csmango_feature_clips::{ClipSwitch, ClipSwitchController, MatchClips, PlanRequest};
use csmango_feature_habits::kept_marks;
use csmango_feature_import::jobs_at_start;
use csmango_feature_library::ListMatchesController;
use csmango_feature_replay::{OpenMatchController, Opened, load_round};
use csmango_feature_review::{
    JudgeController, JudgeRequest, SetMeController, Tune, kept_judgments, kept_settings,
};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::log_file::append_log;
use tuning::CatchUp;

const LIBRARY_FOLDER: &str = "library";
const INDEX_FILE: &str = "index.sqlite";
const MAPS_FOLDER: &str = "maps";
/// Recorded clips are kept here, one MP4 file each.
const CLIPS_FOLDER: &str = "clips";
/// A match's demo is unpacked here for the game to play while its clips
/// are recorded. Emptied when the app starts.
const RECORDING_FOLDER: &str = "recording";
const TOOLS_FOLDER: &str = "tools/hlae";
/// Said once the game was started on a moment: it takes a while to show.
const WATCH_STARTED: &str = "Opening CS2 at that moment.";
const WORKER_PROGRAM: &str = if cfg!(windows) {
    "csmango_worker.exe"
} else {
    "csmango_worker"
};

pub(crate) enum StoreRequest {
    ListMatches,
    ImportDemos(Vec<PathBuf>),
    ClearFailedImports,
    OpenMatch(MatchId),
    LoadRound(RoundRequest),
    SetMe(Option<SteamId>),
    NotMe,
    Judge(Box<JudgeRequest>),
    PlanClips(Box<PlanRequest>),
    RecordClips(Box<MatchClips>),
    WatchInGame(Box<WatchMoment>),
    ShowClip(PathBuf),
    Tune(Tune),
    CatchUpNow,
    Note(NoteChange),
    Habit(HabitChange),
    SetUpRecorder,
    ClipSwitch(ClipSwitch, bool),
    TryAgain(JobId),
    Watch(WatchChange),
}

pub(crate) struct WatchMoment {
    pub(crate) match_id: MatchId,
    pub(crate) tick: Tick,
    pub(crate) viewer: String,
}

pub(crate) struct ClipsShown {
    pub(crate) clips: MatchClips,
    pub(crate) files: Vec<PathBuf>,
    pub(crate) kept: Vec<Option<u64>>,
    pub(crate) recording: bool,
    pub(crate) tools: PathBuf,
}

pub(crate) enum StoreEvent {
    Matches {
        matches: Vec<MatchRow>,
        art: Vec<(String, Vec<u8>)>,
    },
    Imports(Vec<JobRow>),
    Opened(Box<OpenedMatch>),
    Round {
        request: RoundRequest,
        ticks: Box<RoundTicks>,
    },
    RoundNotRead(RoundRequest),
    Radar {
        map: String,
        png: Vec<u8>,
    },
    Settings(Settings),
    Judgments(Judgments),
    /// Where each of the user's flags happened, in every match.
    Marks(Vec<FlagMark>),
    Clips(Box<ClipsShown>),
    ClipsSaid(String),
    Said(String),
    RetunedFindings(Box<RetunedFindings>),
    CatchUp(CatchUpShown),
    UserData(UserData),
    Recorder(RecorderShown),
    Activity(Box<ActivityShown>),
}

pub(crate) enum UserData {
    Notes(Notes),
    Habits(Habits),
}

pub(crate) struct RetunedFindings {
    pub(crate) match_id: MatchId,
    pub(crate) findings: Vec<Finding>,
    pub(crate) metrics: Vec<Metric>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CatchUpShown {
    pub(crate) left: usize,
    pub(crate) stage: Option<ImportStage>,
}

pub(crate) struct OpenedMatch {
    pub(crate) opened: Opened,
    pub(crate) radar_png: Option<Vec<u8>>,
}

enum StoreMessage {
    Request(StoreRequest),
    JobProgressed(JobRow),
    JobFinished(JobRow),
    RadarImagesFetched(RadarFetch),
    ClipsRecorded(Box<Recorded>),
    CatchUpProgressed(JobRow),
    CatchUpFinished(JobRow),
    RecorderSetUp(Result<(), Problem>),
    RecordingTick,
}

struct Recorded {
    clips: MatchClips,
    said: Result<Vec<String>, Problem>,
}

struct RadarFetch {
    fetched: Result<Vec<RadarImage>, Problem>,
    took: Duration,
}

#[derive(Clone)]
pub(crate) struct StoreHandle {
    work: Sender<StoreMessage>,
}

impl StoreHandle {
    pub(crate) fn ask(&self, ask: StoreRequest) {
        let _ = self.work.send(StoreMessage::Request(ask));
    }
}

pub(crate) fn start_store_thread() -> (StoreHandle, UnboundedReceiver<StoreEvent>) {
    let (work, work_in) = channel();
    let (told, told_in) = unbounded();
    let for_jobs = work.clone();
    thread::spawn(move || match Store::open(for_jobs, told.clone()) {
        Ok(mut store) => store.run(&work_in),
        Err(error) => {
            let problem = problem_from(error, &mut Vec::new());
            let _ = told.unbounded_send(StoreEvent::Said(sentence(&problem)));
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
    running_tries: u32,
    game_running: bool,
    watch_listed: Vec<FileSeen>,
    watched: Vec<PathBuf>,
    game_replays: Option<PathBuf>,
    /// The imports that ended since the app started, newest first.
    recent: std::collections::VecDeque<Ended>,
    started: Instant,
    recording: bool,
    setting_up: bool,
    clip_queue: ClipQueue,
    clip_queue_file: Box<dyn SettingsDriver>,
    open_map: Option<String>,
    radar_images_asked: bool,
    maps_told: std::collections::BTreeSet<String>,
    tuning: Tuning,
    me: Option<SteamId>,
    open_match: Option<MatchId>,
    open_facts: Option<MatchFacts>,
    catch_up: CatchUp,
    work: Sender<StoreMessage>,
    told: UnboundedSender<StoreEvent>,
    _instance: InstanceLock,
}

impl Store {
    fn open(
        work: Sender<StoreMessage>,
        told: UnboundedSender<StoreEvent>,
    ) -> Result<Self, DriverError> {
        let data_folder = open_machine_driver()?.data_folder()?;
        let instance = hold_instance_lock(&data_folder)?;
        let library_folder = data_folder.join(LIBRARY_FOLDER);
        let library = open_library(&library_folder)?;
        let index = open_index(&data_folder.join(INDEX_FILE))?;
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
            me: None,
            open_match: None,
            open_facts: None,
            catch_up: CatchUp::default(),
            work,
            told,
            _instance: instance,
        })
    }

    fn run(&mut self, work: &Receiver<StoreMessage>) {
        // A recording left by a run that ended midway is never finished.
        let _ = std::fs::remove_dir_all(self.data_folder.join(RECORDING_FOLDER));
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
            Ok(judgments) => self.tell(StoreEvent::Judgments(judgments)),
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
                StoreMessage::Request(request) => self.answer(request),
                StoreMessage::JobProgressed(job) => self.keep_job(&job),
                StoreMessage::JobFinished(job) => self.job_finished(&job),
                StoreMessage::RadarImagesFetched(fetch) => self.radar_images_fetched(fetch),
                StoreMessage::ClipsRecorded(recorded) => self.clips_recorded(*recorded),
                StoreMessage::CatchUpProgressed(job) => self.catch_up_progressed(&job),
                StoreMessage::CatchUpFinished(job) => self.catch_up_finished(&job),
                StoreMessage::RecorderSetUp(done) => self.recorder_set_up(done),
                StoreMessage::RecordingTick => {
                    self.recording_tick();
                    self.watch_tick();
                }
            }
        }
    }

    fn answer(&mut self, ask: StoreRequest) {
        match ask {
            StoreRequest::ListMatches => self.list_matches(),
            StoreRequest::ImportDemos(demos) => self.import_demos(demos),
            StoreRequest::ClearFailedImports => self.clear_failed_imports(),
            StoreRequest::OpenMatch(match_id) => self.open_match(match_id),
            StoreRequest::SetMe(me) => self.set_me(me),
            StoreRequest::NotMe => self.not_me(),
            StoreRequest::Judge(request) => self.judge(&request),
            StoreRequest::PlanClips(request) => self.plan_clips(&request),
            StoreRequest::RecordClips(clips) => self.record_clips(*clips),
            StoreRequest::WatchInGame(moment) => self.watch_in_game(&moment),
            StoreRequest::Tune(tune) => self.tune(tune),
            StoreRequest::CatchUpNow => self.catch_up_now(),
            StoreRequest::Note(change) => self.note(change),
            StoreRequest::Habit(change) => self.change_habit(change),
            StoreRequest::SetUpRecorder => self.set_up_recorder(),
            StoreRequest::ClipSwitch(switch, on) => self.clip_switch(switch, on),
            StoreRequest::TryAgain(id) => self.try_again(id),
            StoreRequest::Watch(change) => self.change_watch(change),
            StoreRequest::ShowClip(file) => {
                if let Err(error) = show_file(&file) {
                    self.say(&problem_from(error, &mut Vec::new()));
                }
            }
            StoreRequest::LoadRound(request) => match load_round(request, self.store()) {
                Ok(ticks) => self.tell(StoreEvent::Round {
                    request,
                    ticks: Box::new(ticks),
                }),
                Err(problem) => {
                    self.tell(StoreEvent::RoundNotRead(request));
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
            Ok(reply) => self.tell(StoreEvent::Judgments(reply.value)),
            Err(problem) => self.say(&problem),
        }
        self.back_up();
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

    fn tell(&self, told: StoreEvent) {
        let _ = self.told.unbounded_send(told);
    }

    fn say(&self, problem: &Problem) {
        self.tell(StoreEvent::Said(sentence(problem)));
    }

    fn list_matches(&mut self) {
        let controller = ListMatchesController {
            drivers: self.index_drivers(),
        };
        match controller.list(now()) {
            Ok(reply) => {
                self.tell_matches(reply.value);
                for said in reply.sentences {
                    self.tell(StoreEvent::Said(said));
                }
            }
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
                self.tell(StoreEvent::Opened(Box::new(OpenedMatch {
                    opened: reply.value,
                    radar_png,
                })));
            }
            Err(problem) => self.say(&problem),
        }
    }

    fn tell_matches(&mut self, matches: Vec<MatchRow>) {
        self.guess_me(&matches);
        let art = self.new_map_art(&matches);
        self.tell(StoreEvent::Matches { matches, art });
        self.tell_marks();
    }

    fn tell_marks(&self) {
        let Some(me) = self.me else {
            return self.tell(StoreEvent::Marks(Vec::new()));
        };
        match kept_marks(self.index.as_ref(), me) {
            Ok(marks) => self.tell(StoreEvent::Marks(marks)),
            Err(problem) => self.say(&problem),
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
}

fn recorder_places(settings: &Settings, data_folder: &Path) -> RecorderPlaces {
    let place = |asked: &Option<String>| asked.as_ref().map(PathBuf::from);
    RecorderPlaces {
        hlae: place(&settings.clips.hlae_folder),
        game: place(&settings.clips.game_folder),
        tools: Some(data_folder.join(TOOLS_FOLDER)),
    }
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
