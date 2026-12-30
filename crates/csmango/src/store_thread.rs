mod clips;
mod faceit;
mod handed;
mod imports;
mod index_check;
mod judgments;
mod me;
mod premier;
mod radar;
mod recording;
#[cfg(test)]
mod sequences;
mod tuning;
mod user_data;
mod watch;

pub(crate) use faceit::FaceitShown;
pub(crate) use premier::PremierShown;
pub(crate) use recording::{LOOK_EVERY, RecorderShown};
pub(crate) use watch::{ActivityShown, Ended};

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use csmango_driver_library::open_library;
use csmango_driver_os::{
    InstanceLock, RecorderPlaces, RunNotes, hold_instance_lock, open_clip_queue_driver,
    open_habits_driver, open_judgment_changes_driver, open_judgments_before_ticks_driver,
    open_judgments_driver, open_machine_driver, open_notes_driver, open_settings_driver,
    settings_file, show_file, write_failure_down,
};
use csmango_driver_parquet::open_table_driver;
use csmango_driver_sqlite::{open_index, set_aside_index};
use csmango_engine::{
    ClipOutcome, ClipQueue, DriverError, Failed, FileSeen, Finding, FlagMark, HabitChange, Habits,
    ImportStage, IndexDriver, IndexDrivers, JobId, JobRow, Judgments, Language, LibraryDriver,
    LogEvent, MatchAsk, MatchFacts, MatchId, MatchRow, Message, Metric, NoteChange, Notes, PcNow,
    Problem, RadarImage, Reason, Reply, RoundRequest, RoundTicks, Settings, SettingsChange,
    SettingsDriver, SteamId, StoreDrivers, TableDriver, Tick, TimeTaken, TimeTally, Timed, Tuning,
    VideoDriver, problem_message, stored_round, times_measured, words_in,
};
use csmango_feature_clips::{ClipSpace, MatchClips, PlanRequest};
use csmango_feature_import::{CaughtUp, jobs_at_start};
use csmango_feature_library::ListMatchesController;
use csmango_feature_replay::{OpenMatchController, Opened};
use csmango_feature_review::JudgeRequest;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::build_identity::APP_VERSION;
use crate::log_file::{append_log, failures_file_of, log_folder_of, now};
use crate::panics::{JOB_THREADS, STORE_THREAD};
use crate::perf_watch::TIMES_SUMMED_EVERY;
use index_check::{IndexChecked, IndexDamage, IndexOpened};
use judgments::HeldJudgments;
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
    ChangeSettings(SettingsChange),
    Judge(Box<JudgeRequest>),
    PlanClips(Box<PlanRequest>),
    RecordClips(Box<MatchClips>),
    WatchInGame(Box<WatchMoment>),
    ShowClip(PathBuf),
    /// Recorded clips to remove, as the panel that asked listed them.
    DeleteClips(Vec<PathBuf>),
    /// How much disk the clips take: asked when Settings opens.
    MeasureClips,
    CatchUpNow,
    Note(NoteChange),
    Habit(HabitChange),
    SetUpRecorder,
    SetUpPremier,
    LookForPremierNow,
    TryAgain(JobId),
    /// Looks at the user's FACEIT matches now, not at the next look.
    CheckFaceit,
    /// Logs the times measured so far: the app is quitting.
    SumTimes,
    ShowSettingsFile,
    /// Sets aside a settings file that does not read, for the defaults.
    StartSettingsOver,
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
    /// The FFmpeg the recorder would use, so that a clip plays wherever
    /// it could be recorded.
    pub(crate) video: Arc<dyn VideoDriver>,
    /// Why recording by itself gave this match up, if it did.
    pub(crate) gave_up: Option<String>,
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
    Settings(Box<Settings>),
    Judgments(Judgments),
    /// One verdict the store kept, for the window to give its own copy of
    /// the judgments: a copy of them all is megabytes at every verdict.
    Judged(Box<JudgeRequest>),
    /// Where each of the user's flags happened, in every match.
    Marks(Vec<FlagMark>),
    Clips(Box<ClipsShown>),
    ClipsSaid(String),
    ClipSpace(Box<ClipSpace>),
    /// What a delete did, as one sentence.
    ClipsDeleted(String),
    Said(String),
    /// The store has ended, and nothing asked of it from here on is
    /// answered.
    Stopped(Stopped),
    RetunedFindings(Box<RetunedFindings>),
    CatchUp(CatchUpShown),
    UserData(UserData),
    Recorder(RecorderShown),
    Activity(Box<ActivityShown>),
    Premier(PremierShown),
    Faceit(Box<FaceitShown>),
}

pub(crate) enum UserData {
    Notes(Notes),
    Habits(Habits),
    /// The settings file is there but does not read, so the defaults are
    /// in use and no change is kept.
    SettingsNotRead,
}

pub(crate) struct Stopped {
    /// It never opened, as when another copy holds the library.
    pub(crate) at_start: bool,
    pub(crate) said: String,
    /// The file that holds what went wrong in the system's own words, when
    /// there were any to keep.
    pub(crate) written_in: Option<PathBuf>,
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
    /// A request, and when the window asked it.
    Request(StoreRequest, Instant),
    JobProgressed(JobRow),
    JobFinished(JobRow),
    RadarImagesFetched(RadarFetch),
    ClipsRecorded(Box<Recorded>),
    RecordingNotStarted(Box<(MatchClips, Problem)>),
    CatchUpProgressed(JobRow),
    CatchUpFinished(Box<CaughtUp>),
    /// Every worker of a catch-up has ended.
    CatchUpsEnded,
    /// The thread that followed a catch-up's workers panicked.
    CatchUpsPanicked,
    RecorderSetUp(Result<(), Problem>),
    RecordingTick(Option<Box<recording::Looked>>),
    PremierSetUp(Result<(), Failed>),
    PremierLooked(Box<premier::PremierLookEnded>),
    FaceitLooked(Box<faceit::FaceitLook>),
    JudgmentsWritten(Result<(), Problem>),
    IndexChecked(IndexChecked),
    /// A query of the index that SQLite found damaged.
    IndexDamaged(IndexOpened),
}

struct Recorded {
    clips: MatchClips,
    takes: Result<Reply<Vec<ClipOutcome>>, Problem>,
    ran: Duration,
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
        let _ = self.work.send(StoreMessage::Request(ask, Instant::now()));
    }
}

/// Where the store keeps the user's files and finds its helper program.
/// The app gives this PC's; a test gives a folder of its own.
struct StorePlaces {
    data_folder: PathBuf,
    worker: PathBuf,
}

impl StorePlaces {
    fn on_this_pc() -> Result<Self, DriverError> {
        Ok(Self {
            data_folder: open_machine_driver()?.data_folder()?,
            worker: imports::worker_program(),
        })
    }
}

pub(crate) fn start_store_thread() -> (StoreHandle, UnboundedReceiver<StoreEvent>) {
    let (work, work_in) = channel();
    let (told, told_in) = unbounded();
    let for_jobs = work.clone();
    let open_and_run = move || {
        let said = told.clone();
        let ran = catch_unwind(AssertUnwindSafe(|| {
            let places = StorePlaces::on_this_pc()?;
            Store::open(places, for_jobs, told).map(|mut store| store.run(&work_in))
        }));
        // After a panic the store is not carried on with: what it was in
        // the middle of changing is left half changed.
        let (failed, panicked) = match ran {
            Ok(Ok(())) => return,
            Ok(Err(not_opened)) => (Failed::from(not_opened), false),
            Err(_panic) => (Failed::from(Problem::Unexpected), true),
        };
        let written_in = write_stopped_down(&failed);
        let _ = said.unbounded_send(StoreEvent::Stopped(Stopped {
            at_start: !panicked,
            said: stopped_sentence(&failed.problem, &work_in),
            // The panic hook wrote a panic down before this ran.
            written_in: written_in.filter(|_| panicked || failed.said.is_some()),
        }));
    };
    thread::Builder::new()
        .name(STORE_THREAD.to_owned())
        .spawn(open_and_run)
        .expect("the PC can start one more thread");
    (StoreHandle { work }, told_in)
}

/// What the window says when the store did not start. A second app on an
/// open one's library hands the demos it was given to that one.
fn stopped_sentence(problem: &Problem, asked: &Receiver<StoreMessage>) -> String {
    let data_folder = open_machine_driver().and_then(|machine| machine.data_folder());
    let handed = match (problem, data_folder) {
        (Problem::AlreadyRunning, Ok(data_folder)) => handed::hand_over(&data_folder, asked),
        _ => 0,
    };
    if handed == 0 {
        return sentence(problem);
    }
    let words = words_in(Language::English);
    words.sentence(&Message {
        key: "demos_handed_over".to_owned(),
        facts: BTreeMap::from([("count".to_owned(), handed.to_string())]),
    })
}

/// Stands in for the store thread in a window test: it keeps what the
/// window asked for, and the test says through it what the store would.
#[cfg(test)]
pub(crate) struct StoreDouble {
    asked: Receiver<StoreMessage>,
    pub(crate) tell: UnboundedSender<StoreEvent>,
}

#[cfg(test)]
impl StoreDouble {
    /// What the window asked for since this was last read.
    pub(crate) fn asked(&self) -> Vec<StoreRequest> {
        let mut asked = Vec::new();
        for message in self.asked.try_iter() {
            if let StoreMessage::Request(request, _) = message {
                asked.push(request);
            }
        }
        asked
    }
}

#[cfg(test)]
pub(crate) fn store_double() -> (StoreHandle, UnboundedReceiver<StoreEvent>, StoreDouble) {
    let (work, asked) = channel();
    let (tell, told) = unbounded();
    (StoreHandle { work }, told, StoreDouble { asked, tell })
}

/// Long work the store hands to a thread of its own.
struct Job {
    /// Names the thread, for the failures file.
    name: &'static str,
    /// What the work would have ended with had it failed.
    if_it_panics: StoreMessage,
}

/// A panic in a job takes that job and not the app: the store is sent the
/// job's own failed ending, so that whatever waits for it is let go and the
/// user is told.
fn start_job(
    job: Job,
    to_the_store: Sender<StoreMessage>,
    work: impl FnOnce(&Sender<StoreMessage>) + Send + 'static,
) {
    let Job { name, if_it_panics } = job;
    let contained = move || {
        let ended = catch_unwind(AssertUnwindSafe(|| work(&to_the_store)));
        if ended.is_err() {
            let _ = to_the_store.send(if_it_panics);
        }
    };
    thread::Builder::new()
        .name(format!("{JOB_THREADS}{name}"))
        .spawn(contained)
        .expect("the PC can start one more thread");
}

/// Returns the failures file, where there is a data folder to hold one.
/// The index is a copy of what the library holds, so one SQLite finds
/// damaged is set aside and made again, and the app starts. What it said of
/// the damage is kept, for the store to say once it runs.
fn open_or_set_aside_index(
    file: &Path,
) -> Result<(Box<dyn IndexDriver>, Option<Failed>), DriverError> {
    match open_index(file) {
        Ok(index) => Ok((index, None)),
        Err(DriverError {
            reason: Reason::IndexDamaged(said),
        }) => {
            set_aside_index(file)?;
            let index = open_index(file)?;
            Ok((index, Some(Failed::said(Problem::IndexDamaged, said))))
        }
        Err(other) => Err(other),
    }
}

fn write_stopped_down(failed: &Failed) -> Option<PathBuf> {
    let machine = open_machine_driver().ok()?;
    let data_folder = machine.data_folder().ok()?;
    keep_its_words(failed, &data_folder);
    let problem = failed.problem.clone();
    append_log(&data_folder, &LogEvent::StoreStopped { problem });
    Some(failures_file_of(&data_folder))
}

/// The system's own words about a failure may name a file, so they go to
/// the failures file, and the log gets the problem alone.
fn keep_its_words(failed: &Failed, data_folder: &Path) {
    if let Some(words) = &failed.said {
        let from = format!(
            "the store, build {APP_VERSION}: {}",
            sentence(&failed.problem)
        );
        write_failure_down(&failures_file_of(data_folder), &from, words);
    }
}

/// For a failure said outside the store: its line in the log, and its
/// words in the failures file.
pub(crate) fn note_said(failed: &Failed, data_folder: &Path) {
    keep_its_words(failed, data_folder);
    let problem = failed.problem.clone();
    append_log(data_folder, &LogEvent::ProblemSaid { problem });
}

struct Store {
    data_folder: PathBuf,
    library_folder: PathBuf,
    worker: PathBuf,
    library: Box<dyn LibraryDriver>,
    tables: Box<dyn TableDriver>,
    index: Box<dyn IndexDriver>,
    files: UserFiles,
    judgments: HeldJudgments,
    job: RunningJob,
    activity: Activity,
    recorder: Recorder,
    radar: Radar,
    open: OpenMatchState,
    started: Instant,
    tuning: Tuning,
    me: Option<SteamId>,
    /// The settings did not read and the user was told: the clock's ticks
    /// skip their work without saying it every 30 seconds.
    settings_unread_said: bool,
    index_damage: IndexDamage,
    /// A judgment read at the start names its flag by a place in a list,
    /// as builds before ticks wrote it.
    judgments_to_name: bool,
    /// Whether this run has yet to look for stored demos with no record.
    demo_records_to_keep: bool,
    /// The rows told at the start, until the first list or another tell:
    /// a list that finds the same rows is not told again, nor are the
    /// user's marks read again.
    told_at_start: Option<Vec<MatchRow>>,
    catch_up: CatchUp,
    faceit: faceit::Faceit,
    times: StoreTimes,
    work: Sender<StoreMessage>,
    told: UnboundedSender<StoreEvent>,
    instance: InstanceLock,
}

/// The user's own files, each read and written whole but the judgment
/// changes, which a verdict adds a line to.
struct UserFiles {
    settings: Box<dyn SettingsDriver>,
    judgments: Box<dyn SettingsDriver>,
    judgment_changes: Box<dyn SettingsDriver>,
    judgments_before_ticks: Box<dyn SettingsDriver>,
    notes: Box<dyn SettingsDriver>,
    habits: Box<dyn SettingsDriver>,
    clip_queue: Box<dyn SettingsDriver>,
}

impl UserFiles {
    fn open(data_folder: &Path) -> Self {
        Self {
            settings: open_settings_driver(data_folder),
            judgments: open_judgments_driver(data_folder),
            judgment_changes: open_judgment_changes_driver(data_folder),
            judgments_before_ticks: open_judgments_before_ticks_driver(data_folder),
            notes: open_notes_driver(data_folder),
            habits: open_habits_driver(data_folder),
            clip_queue: open_clip_queue_driver(data_folder),
        }
    }
}

/// The one worker job at a time: an import or a catch-up.
struct RunningJob {
    running: bool,
    started: Instant,
    tries: u32,
}

impl RunningJob {
    /// No job running yet, as at the store's start.
    fn none() -> Self {
        Self {
            running: false,
            started: Instant::now(),
            tries: 0,
        }
    }
}

#[derive(Default)]
struct Activity {
    pc: PcNow,
    listed: Vec<FileSeen>,
    watched: Vec<PathBuf>,
    game_replays: Option<PathBuf>,
    // The look repeats every 30 s, so a folder that can't be listed is said
    // once, not every time.
    unlisted_said: Vec<String>,
    /// The imports that ended since the app started, newest first.
    recent: VecDeque<Ended>,
    premier: premier::Premier,
    /// Settings > This PC lets found demos import while CS2 runs.
    import_while_playing: bool,
}

#[derive(Default)]
struct Recorder {
    recording: bool,
    setting_up: bool,
    /// The last run made no clip, so the queue waits for the user.
    paused: bool,
    queue: ClipQueue,
    looked: Option<Box<recording::Looked>>,
}

#[derive(Default)]
struct Radar {
    open_map: Option<String>,
    asked: bool,
    maps_told: BTreeSet<String>,
}

/// How long the store took over each kind of work, since `since`.
struct StoreTimes {
    tally: TimeTally,
    since: Instant,
}

impl StoreTimes {
    fn from_now() -> Self {
        Self {
            tally: TimeTally::default(),
            since: Instant::now(),
        }
    }
}

impl StoreMessage {
    /// The work's name on a log line.
    fn log_name(&self) -> &'static str {
        match self {
            Self::Request(request, _) => request.log_name(),
            Self::JobProgressed(_) => "job_progressed",
            Self::JobFinished(_) => "job_finished",
            Self::RadarImagesFetched(_) => "radar_images_fetched",
            Self::ClipsRecorded(_) => "clips_recorded",
            Self::RecordingNotStarted(_) => "recording_not_started",
            Self::CatchUpProgressed(_) => "catch_up_progressed",
            Self::CatchUpFinished(_) => "catch_up_finished",
            Self::CatchUpsEnded => "catch_ups_ended",
            Self::CatchUpsPanicked => "catch_ups_panicked",
            Self::RecorderSetUp(_) => "recorder_set_up",
            Self::RecordingTick(_) => "recording_tick",
            Self::PremierSetUp(_) => "premier_set_up",
            Self::PremierLooked(_) => "premier_looked",
            Self::FaceitLooked(_) => "faceit_looked",
            Self::JudgmentsWritten(_) => "judgments_written",
            Self::IndexChecked(_) => "index_checked",
            Self::IndexDamaged(_) => "index_damaged",
        }
    }
}

impl StoreRequest {
    fn log_name(&self) -> &'static str {
        match self {
            Self::ListMatches => "list_matches",
            Self::ImportDemos(_) => "import_demos",
            Self::ClearFailedImports => "clear_failed_imports",
            Self::OpenMatch(_) => "open_match",
            Self::LoadRound(_) => "load_round",
            Self::ChangeSettings(_) => "change_settings",
            Self::Judge(_) => "judge",
            Self::PlanClips(_) => "plan_clips",
            Self::RecordClips(_) => "record_clips",
            Self::WatchInGame(_) => "watch_in_game",
            Self::ShowClip(_) => "show_clip",
            Self::DeleteClips(_) => "delete_clips",
            Self::MeasureClips => "measure_clips",
            Self::CatchUpNow => "catch_up_now",
            Self::Note(_) => "note",
            Self::Habit(_) => "habit",
            Self::SetUpRecorder => "set_up_recorder",
            Self::SetUpPremier => "set_up_premier",
            Self::LookForPremierNow => "look_for_premier_now",
            Self::TryAgain(_) => "try_again",
            Self::CheckFaceit => "check_faceit",
            Self::SumTimes => "sum_times",
            Self::ShowSettingsFile => "show_settings_file",
            Self::StartSettingsOver => "start_settings_over",
        }
    }
}

#[derive(Default)]
struct OpenMatchState {
    match_id: Option<MatchId>,
    facts: Option<MatchFacts>,
}

impl Store {
    fn open(
        places: StorePlaces,
        work: Sender<StoreMessage>,
        told: UnboundedSender<StoreEvent>,
    ) -> Result<Self, DriverError> {
        let StorePlaces {
            data_folder,
            worker,
        } = places;
        let instance = hold_instance_lock(&data_folder)?;
        let library_folder = data_folder.join(LIBRARY_FOLDER);
        let library = open_library(&library_folder)?;
        let (index, index_set_aside) = open_or_set_aside_index(&data_folder.join(INDEX_FILE))?;
        Ok(Self {
            files: UserFiles::open(&data_folder),
            judgments: HeldJudgments::default(),
            data_folder,
            library_folder,
            worker,
            library,
            tables: open_table_driver(),
            index,
            job: RunningJob::none(),
            activity: Activity::default(),
            recorder: Recorder::default(),
            radar: Radar::default(),
            open: OpenMatchState::default(),
            started: Instant::now(),
            tuning: Tuning::default(),
            me: None,
            settings_unread_said: false,
            index_damage: IndexDamage::found_at_open(index_set_aside),
            judgments_to_name: false,
            demo_records_to_keep: true,
            told_at_start: None,
            catch_up: CatchUp::default(),
            faceit: faceit::Faceit::default(),
            times: StoreTimes::from_now(),
            work,
            told,
            instance,
        })
    }

    fn run(&mut self, work: &Receiver<StoreMessage>) {
        self.start();
        self.check_the_index_soon();
        // The clock's first tick is the first look in the watched
        // folders; what settled is taken on the next, 30 seconds later.
        recording::start_the_clock(self.work.clone(), self.data_folder.clone());
        handed::look_for_handed_demos(self.work.clone(), self.data_folder.clone());
        while let Some(work) = self.next_work(work) {
            let (name, started) = (work.log_name(), Instant::now());
            if let StoreMessage::Request(_, asked) = &work {
                self.times.tally.note(TimeTaken {
                    what: Timed::StoreWait,
                    of: name,
                    took: started.duration_since(*asked),
                });
            }
            self.handle(work);
            self.times.tally.note(TimeTaken {
                what: Timed::StoreRequest,
                of: name,
                took: started.elapsed(),
            });
            self.sum_times_when_due();
        }
    }

    /// What is asked next, with the judgments written whole meanwhile once
    /// they are due. `None` once nothing can ask anything again.
    fn next_work(&mut self, work: &Receiver<StoreMessage>) -> Option<StoreMessage> {
        while let Some(due_in) = self.judgments.whole_write_in() {
            match work.recv_timeout(due_in) {
                Ok(asked) => return Some(asked),
                Err(RecvTimeoutError::Timeout) => self.write_judgments_whole_beside(),
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
        work.recv().ok()
    }

    /// What the store says and does before it is asked anything.
    fn start(&mut self) {
        // A recording left by a run that ended midway is never finished.
        let _ = std::fs::remove_dir_all(self.data_folder.join(RECORDING_FOLDER));
        if !self.instance.is_held() {
            self.say(&Problem::InstanceNotLocked);
        }
        if let Some(damage) = self.index_damage.at_open.take() {
            keep_its_words(&damage, &self.data_folder);
            self.tell_said(&damage.problem);
        }
        // The list shows what the index holds at once; the window's ask
        // to list the matches then brings the index in line with the
        // library, which lists every bundle folder.
        if let Ok(rows) = self.index.matches() {
            let told = rows.clone();
            self.tell_matches(rows);
            self.told_at_start = Some(told);
        }
        match jobs_at_start(self.index.as_ref()) {
            Ok(_) => self.tell_imports(),
            Err(problem) => self.say(&problem),
        }
        if let Some(settings) = self.settings_or_say() {
            self.settings_changed(settings);
        }
        self.tell_user_data();
        self.read_the_clip_queue();
        self.tidy_clips();
        self.measure_clips();
        self.start_a_job_if_none_runs();
    }

    fn handle(&mut self, work: StoreMessage) {
        match work {
            StoreMessage::Request(request, _) => self.answer(request),
            StoreMessage::JobProgressed(job) => self.keep_job(&job),
            StoreMessage::JobFinished(job) => self.job_finished(&job),
            StoreMessage::RadarImagesFetched(fetch) => self.radar_images_fetched(fetch),
            StoreMessage::ClipsRecorded(recorded) => self.clips_recorded(*recorded),
            StoreMessage::RecordingNotStarted(not) => self.recording_not_started(*not),
            StoreMessage::CatchUpProgressed(job) => self.catch_up_progressed(&job),
            StoreMessage::CatchUpFinished(caught_up) => self.catch_up_finished(*caught_up),
            StoreMessage::CatchUpsEnded => self.catch_ups_ended(false),
            StoreMessage::CatchUpsPanicked => self.catch_ups_ended(true),
            StoreMessage::RecorderSetUp(done) => self.recorder_set_up(done),
            StoreMessage::PremierSetUp(done) => self.premier_set_up(done),
            StoreMessage::PremierLooked(ended) => self.premier_looked(*ended),
            StoreMessage::FaceitLooked(look) => self.faceit_looked(*look),
            StoreMessage::JudgmentsWritten(written) => self.judgments_written(written),
            StoreMessage::IndexChecked(check) => self.index_checked(check),
            StoreMessage::IndexDamaged(of_index) => self.index_found_damaged(of_index),
            StoreMessage::RecordingTick(looked) => {
                self.looked_at_the_pc(looked);
                self.recording_tick();
                self.watch_tick();
            }
        }
    }

    fn sum_times_when_due(&mut self) {
        if self.times.since.elapsed() >= TIMES_SUMMED_EVERY {
            self.sum_times();
        }
    }

    fn sum_times(&mut self) {
        let period = self.times.since.elapsed();
        self.times.since = Instant::now();
        for summary in self.times.tally.take_summaries() {
            append_log(&self.data_folder, &times_measured(&summary, period));
        }
    }

    fn answer(&mut self, ask: StoreRequest) {
        match ask {
            StoreRequest::ListMatches => self.list_matches(),
            StoreRequest::ImportDemos(demos) => self.import_demos(demos),
            StoreRequest::ClearFailedImports => self.clear_failed_imports(),
            StoreRequest::OpenMatch(match_id) => self.open_match(match_id),
            StoreRequest::ChangeSettings(change) => self.change_settings(change),
            StoreRequest::Judge(request) => self.judge(&request),
            StoreRequest::PlanClips(request) => self.plan_clips(&request),
            StoreRequest::RecordClips(clips) => self.record_clips_as_asked(*clips),
            StoreRequest::DeleteClips(files) => self.delete_clips(&files),
            StoreRequest::MeasureClips => self.measure_clips(),
            StoreRequest::WatchInGame(moment) => self.watch_in_game(&moment),
            StoreRequest::CatchUpNow => self.catch_up_now(),
            StoreRequest::Note(change) => self.note(change),
            StoreRequest::Habit(change) => self.change_habit(change),
            StoreRequest::SetUpRecorder => self.set_up_recorder(),
            StoreRequest::SetUpPremier => self.set_up_premier(),
            StoreRequest::LookForPremierNow => self.look_for_premier_now(),
            StoreRequest::TryAgain(id) => self.try_again(id),
            StoreRequest::CheckFaceit => self.check_faceit_now(),
            StoreRequest::SumTimes => {
                self.write_judgments_before_quitting();
                self.sum_times();
            }
            StoreRequest::ShowSettingsFile => self.show(&settings_file(&self.data_folder)),
            StoreRequest::StartSettingsOver => self.start_settings_over(),
            StoreRequest::ShowClip(file) => self.show(&file),
            StoreRequest::LoadRound(request) => self.load_round(request),
        }
    }

    fn show(&self, file: &Path) {
        if let Err(error) = show_file(file) {
            self.say_failed(error);
        }
    }

    fn load_round(&mut self, request: RoundRequest) {
        match stored_round(request, self.store()) {
            Ok(ticks) => self.tell(StoreEvent::Round {
                request,
                ticks: Box::new(ticks),
            }),
            Err(failed) => {
                self.tell(StoreEvent::RoundNotRead(request));
                keep_its_words(&failed, &self.data_folder);
                if failed.problem == Problem::StoredMatchDamaged {
                    return self.repair_match(request.match_id);
                }
                self.say(&failed.problem);
            }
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

    fn tell(&self, told: StoreEvent) {
        let _ = self.told.unbounded_send(told);
    }

    fn say(&self, problem: &Problem) {
        if *problem == Problem::IndexDamaged {
            // Said once the index is set aside, after what the store does
            // now, which may still read it.
            let _ = self
                .work
                .send(StoreMessage::IndexDamaged(self.index_damage.remade));
            return;
        }
        self.tell_said(problem);
    }

    fn tell_said(&self, problem: &Problem) {
        self.log_said(problem);
        self.tell(StoreEvent::Said(sentence(problem)));
    }

    /// Says a failure, and keeps what the system said about it.
    fn say_failed(&self, failed: impl Into<Failed>) {
        let failed = failed.into();
        keep_its_words(&failed, &self.data_folder);
        self.say(&failed.problem);
    }

    fn log_said(&self, problem: &Problem) {
        let problem = problem.clone();
        append_log(&self.data_folder, &LogEvent::ProblemSaid { problem });
    }

    fn on_a_thread(
        &self,
        name: &'static str,
        if_it_panics: StoreMessage,
        work: impl FnOnce(&Sender<StoreMessage>) + Send + 'static,
    ) {
        let job = Job { name, if_it_panics };
        start_job(job, self.work.clone(), work);
    }

    fn list_matches(&mut self) {
        let told_at_start = self.told_at_start.take();
        let controller = ListMatchesController {
            drivers: self.index_drivers(),
        };
        match controller.list(now()) {
            Ok(reply) => {
                self.keep_missing_demo_records(&reply.value);
                // The usual first list of a run: the index was in line
                // with the library, and the window has its rows already.
                if told_at_start.as_ref() != Some(&reply.value) {
                    self.tell_matches(reply.value);
                }
                for said in reply.sentences {
                    self.tell(StoreEvent::Said(said));
                }
                self.name_judgments_by_tick();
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
                self.open.match_id = Some(match_id);
                self.open.facts = None;
                self.log_opened(&reply.value, started.elapsed());
                let map = reply.value.open.header.map.clone();
                let radar_png = self.radar_png(&map);
                if radar_png.is_none() {
                    self.fetch_radar_images_once();
                }
                self.radar.open_map = Some(map);
                self.tell(StoreEvent::Opened(Box::new(OpenedMatch {
                    opened: reply.value,
                    radar_png,
                })));
            }
            Err(Problem::StoredMatchDamaged) => self.repair_match(match_id),
            Err(problem) => self.say(&problem),
        }
    }

    fn tell_matches(&mut self, matches: Vec<MatchRow>) {
        self.told_at_start = None;
        self.guess_me(&matches);
        let art = self.new_map_art(&matches);
        self.tell_faceit_when_listed(&matches);
        self.tell(StoreEvent::Matches { matches, art });
        self.tell_marks();
    }

    fn tell_marks(&self) {
        let Some(me) = self.me else {
            return self.tell(StoreEvent::Marks(Vec::new()));
        };
        match self.index.marks_of(me).map_err(Problem::from) {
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
        notes: Some(RunNotes {
            folder: log_folder_of(data_folder),
            data: data_folder.to_owned(),
        }),
    }
}

pub(crate) fn sentence(problem: &Problem) -> String {
    words_in(Language::English).sentence(&problem_message(problem))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use csmango_engine::Problem;

    use super::{Job, StoreMessage, start_job};

    const SOON: Duration = Duration::from_secs(10);

    fn job() -> Job {
        Job {
            name: "test",
            if_it_panics: StoreMessage::RecorderSetUp(Err(Problem::Unexpected)),
        }
    }

    #[test]
    fn a_job_that_panics_ends_with_its_failed_message_and_takes_nothing_else_with_it() {
        let (to_the_store, store) = channel();
        start_job(job(), to_the_store, |_| {
            panic!("a job panicked, as this test means it to")
        });
        let ended = store.recv_timeout(SOON);
        assert!(
            matches!(
                ended,
                Ok(StoreMessage::RecorderSetUp(Err(Problem::Unexpected)))
            ),
            "the store hears that the job failed, so it stops waiting for it"
        );
    }

    #[test]
    fn a_job_that_ends_by_itself_sends_only_its_own_message() {
        let (to_the_store, store) = channel();
        start_job(job(), to_the_store, |work| {
            let _ = work.send(StoreMessage::RecorderSetUp(Ok(())));
        });
        assert!(
            matches!(
                store.recv_timeout(SOON),
                Ok(StoreMessage::RecorderSetUp(Ok(())))
            ),
            "the job's own ending arrives"
        );
        assert!(
            store.recv_timeout(SOON).is_err(),
            "and nothing after it: the thread is gone and sent no failure"
        );
    }
}
