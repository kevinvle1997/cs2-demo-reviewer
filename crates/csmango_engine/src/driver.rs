use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::decoded::DecodedDemo;
use crate::demo::{DemoHeader, DemoOutline};
use crate::flag_marks::FlagMark;
use crate::index::MatchRow;
use crate::jobs::{JobId, JobRow};
use crate::machine::MachineFacts;
use crate::match_stats::{MatchStats, StatTotal};
use crate::problem::Problem;
use crate::share_code::MatchCode;
use crate::table::{RowGroup, StoredTable, TableSpec};
use crate::timings::ProgramUse;
use crate::types::{Bytes, MatchId, SteamId};
use crate::watch::FileSeen;

/// `Sync`: a demo is decoded on a thread of its own while it is packed.
pub trait DemoDriver: Sync {
    fn build(&self) -> DriverBuild;
    fn header(&self, demo: &[u8]) -> Result<DemoHeader, DriverError>;
    fn outline(&self, demo: &[u8]) -> Result<DemoOutline, DriverError>;
    fn decode(&self, demo: &[u8]) -> Result<DecodedDemo, DriverError>;
}

pub trait TableDriver {
    fn write_table(&self, write: &TableWrite<'_>) -> Result<(), DriverError>;
    fn read_table(&self, read: &TableRead<'_>) -> Result<Vec<RowGroup>, DriverError>;
}

pub struct TableWrite<'a> {
    pub file: &'a Path,
    pub match_id: MatchId,
    pub table: &'a StoredTable,
}

pub struct TableRead<'a> {
    pub file: &'a Path,
    pub spec: &'a TableSpec,
    pub groups: Groups,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Groups {
    All,
    One(usize),
}

pub trait LibraryDriver {
    fn match_id(&self, demo: &[u8]) -> MatchId;
    fn digest(&self, bytes: &[u8]) -> String;
    fn stored_matches(&self) -> Result<Vec<MatchId>, DriverError>;
    /// Every demo the library keeps, whether or not a match was made of it.
    fn stored_demos(&self) -> Result<Vec<MatchId>, DriverError>;
    fn store_demo(&self, id: MatchId, demo: &[u8]) -> Result<StoredDemo, DriverError>;
    /// Keeps a record beside a stored demo, unless it has one: what a
    /// record holds cannot be worked out again, so it is written once.
    fn keep_demo_record(&self, id: MatchId, record: &str) -> Result<(), DriverError>;
    fn demo_record(&self, id: MatchId) -> Result<Option<String>, DriverError>;
    /// Removes a stored demo and its record.
    fn remove_demo(&self, id: MatchId) -> Result<(), DriverError>;
    /// Removes what other processes left in staging and have not touched
    /// for a minute. The app calls it when its worker has ended, so a
    /// worker that was stopped midway does not hold the disk for long.
    fn remove_left_staging(&self);
    fn demos_without_a_record(&self) -> Result<Vec<MatchId>, DriverError>;
    fn unpack_demo(&self, id: MatchId, to: &Path) -> Result<(), DriverError>;
    fn stored_demo(&self, id: MatchId) -> Result<Vec<u8>, DriverError>;
    fn unpacked(&self, file: &[u8], limit: Bytes) -> Result<Vec<u8>, DriverError>;
    fn bundle_folder(&self, id: MatchId) -> PathBuf;
    fn manifest(&self, id: MatchId) -> Result<Option<String>, DriverError>;
    fn staging_folder(&self, id: MatchId) -> Result<PathBuf, DriverError>;
    fn file_facts(&self, file: &Path) -> Result<FileFacts, DriverError>;
    fn commit_bundle(&self, id: MatchId, manifest: &str) -> Result<PathBuf, DriverError>;
    /// Puts a manifest in the place of a stored match's in one step:
    /// whoever reads the folder finds the old one or the new one, whole.
    fn replace_manifest(&self, id: MatchId, manifest: &str) -> Result<(), DriverError>;
    /// Removes from a stored match's folder every file its manifest does
    /// not name: tables a newer pair took the place of, and what a pass
    /// that was cut short left. What cannot be removed now is left for the
    /// next time.
    fn remove_unnamed(&self, id: MatchId, named: &[String]);
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredDemo {
    pub size: Bytes,
    pub already_stored: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileFacts {
    pub bytes: u64,
    pub digest: String,
}

pub trait IndexDriver {
    fn put_match(&self, row: &MatchRow) -> Result<(), DriverError>;
    fn remove_match(&self, id: MatchId) -> Result<(), DriverError>;
    fn matches(&self) -> Result<Vec<MatchRow>, DriverError>;
    /// Writes over the marks the match had. Removing the match removes
    /// them too.
    fn put_marks(&self, id: MatchId, marks: &[FlagMark]) -> Result<(), DriverError>;
    /// Every mark of one player, in every match.
    fn marks_of(&self, player: SteamId) -> Result<Vec<FlagMark>, DriverError>;
    /// Writes over what the match's rules measured and what each rule's
    /// part of it was made with. Removing the match removes both.
    fn put_stats(&self, id: MatchId, stats: &MatchStats) -> Result<(), DriverError>;
    /// One player's measures summed over every match, a sum for each kind
    /// and each stamp of the rule that measured it. A kind this build
    /// does not know is left out.
    fn stat_totals(&self, player: SteamId) -> Result<Vec<StatTotal>, DriverError>;
    fn put_job(&self, job: &JobRow) -> Result<(), DriverError>;
    fn remove_job(&self, id: JobId) -> Result<(), DriverError>;
    fn jobs(&self) -> Result<Vec<JobRow>, DriverError>;
    fn taken_files(&self) -> Result<Vec<FileSeen>, DriverError>;
    fn put_taken_file(&self, file: &FileSeen) -> Result<(), DriverError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveFile {
    pub name: String,
    pub contents: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct ArchiveRequest<'a> {
    pub url: &'a str,
    pub limit: Bytes,
    /// The most the whole download may take, every try after a break
    /// included. A line that goes quiet ends a try long before it.
    pub time_limit: Duration,
}

/// A GET of a web API that answers in text, with the user's own key.
#[derive(Clone, Copy)]
pub struct ApiRequest<'a> {
    pub url: &'a str,
    pub bearer: &'a str,
    pub limit: Bytes,
    pub time_limit: Duration,
}

impl std::fmt::Debug for ApiRequest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The key is the user's own, and stays out of a report.
        f.debug_struct("ApiRequest")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

pub trait DownloadDriver {
    /// A zip, or a tar packed with gzip, unpacked: which one the bytes say.
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError>;
    fn file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError>;
    fn api_text(&self, request: ApiRequest<'_>) -> Result<String, DriverError>;
    /// A file from a server that serves plain http, as Valve's replay
    /// servers do. Asked only for an address the engine has checked.
    fn plain_http_file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError>;
}

/// The Steam helper: a program that asks CS2's game coordinator, through
/// the Steam client running on this PC, which matches the signed-in player
/// played. The app never holds a Steam password.
pub trait SteamMatchDriver: Send {
    /// The helper's build for this system, as its package names it, or
    /// `None` where it has none.
    fn platform(&self) -> Option<&'static str>;
    fn is_installed(&self) -> bool;
    fn install(&self, files: &[ArchiveFile]) -> Result<(), DriverError>;
    /// The player's last eight matches.
    fn recent_matches(&self) -> Result<GcAnswer, DriverError>;
    /// The one match a share code names.
    fn one_match(&self, code: MatchCode) -> Result<GcAnswer, DriverError>;
}

/// What the helper wrote: the account it asked for, and the match list
/// message, empty when the game coordinator listed no match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GcAnswer {
    pub steam_id: Option<SteamId>,
    pub list: Vec<u8>,
}

pub trait WorkerDriver {
    fn start(&self, arguments: &[OsString]) -> Result<Box<dyn RunningWorker>, DriverError>;
}

/// `Send`, so that the thread that waits on a worker need not be the one
/// that started it.
pub trait RunningWorker: Send {
    fn next_event(&mut self, wait: Duration) -> WorkerEvent;
    fn kill(&mut self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerEvent {
    Line(String),
    Quiet,
    Exited,
}

pub trait FolderDriver {
    fn files_in(&self, folder: &Path) -> Result<Vec<FileSeen>, DriverError>;
    fn game_replays(&self) -> Option<PathBuf>;
    /// Writes a whole file, making its folder if need be. A file of that
    /// name is only there once it is all written.
    fn put_file(&self, file: &Path, contents: &[u8]) -> Result<(), DriverError>;
    fn remove_file(&self, file: &Path) -> Result<(), DriverError>;
}

pub trait MachineDriver {
    fn data_folder(&self) -> Result<PathBuf, DriverError>;
    fn facts(&self, folder: &Path) -> Result<MachineFacts, DriverError>;
    fn program_use(&self) -> Result<ProgramUse, DriverError>;
}

pub trait SettingsDriver {
    fn read(&self) -> Result<Option<String>, DriverError>;
    fn write(&self, settings: &str) -> Result<(), DriverError>;
    /// Moves the file out of the way, kept whole beside where it was, so
    /// that the next read finds none.
    fn set_aside(&self) -> Result<(), DriverError>;
    /// Adds text to the end of the file, on the disk before it returns. A
    /// file that keeps one change per line grows by that line alone, where
    /// `write` would put down the whole file again.
    fn append(&self, text: &str) -> Result<(), DriverError> {
        let mut whole = self.read()?.unwrap_or_default();
        whole.push_str(text);
        self.write(&whole)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DriverBuild {
    pub driver_version: &'static str,
    pub parser_commit: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DriverError {
    pub reason: Reason,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    NotADemo,
    DemoTruncated {
        bytes_read: u64,
    },
    DataFolderMissing,
    DiskNotFound,
    LibraryWriteFailed(String),
    LibraryReadFailed(String),
    /// The disk holding the library has no room left.
    LibraryFull(String),
    /// The OS refused the library's folder: no permission, or a disk that
    /// is read-only.
    LibraryNotAllowed(String),
    /// Where a folder of the library should be, there is a file.
    LibraryNotAFolder(String),
    /// The library's own copy of a demo is not where its match says.
    StoredDemoMissing(String),
    StoredMatchDamaged(String),
    IndexFailed(String),
    /// SQLite found the index file is not one, or has damaged pages.
    IndexDamaged(String),
    IndexIsNewer,
    WorkerNotStarted(String),
    DownloadFailed(String),
    /// The server refused: 401 or 403.
    DownloadNotAllowed,
    /// The address has no file: 404 or 410.
    DownloadGone,
    /// The server refused what was asked of it: 412. Steam's Web API says
    /// so of a share code that is not the player's.
    DownloadAskRefused,
    SettingsFailed(String),
    AlreadyRunning,
    ClipsNeedWindows,
    GameNotFound,
    RecorderNotFound,
    SteamNotRunning,
    /// Steam is open but signed out, or offline.
    SteamSignedOut,
    /// The game coordinator did not answer: CS2 is open, or it is down.
    GameCoordinatorBusy,
    SteamHelperMissing,
    SteamHelperFailed(String),
    RecorderFailed(String),
    RecorderTimedOut,
    PackedDemoBroken(String),
    UpdaterNotStarted(String),
    /// No updater script sits beside the program, as in a copy built on
    /// this PC.
    UpdaterMissing,
    /// The program that opens a file or folder didn't start.
    FileNotOpened(String),
    Unclaimed(String),
}

/// What the OS's refusal to write a file of the library means. Every
/// driver that keeps files there reads it the same way, so the user is
/// sent to the fix that the cause asks for.
pub fn library_write_reason(error: &io::Error, said: String) -> Reason {
    let kind = error.kind();
    if is_disk_full(kind) {
        return Reason::LibraryFull(said);
    }
    if is_refused(kind) {
        return Reason::LibraryNotAllowed(said);
    }
    // Making a folder where a file is fails with "already exists".
    let is_a_file = matches!(
        kind,
        io::ErrorKind::NotADirectory | io::ErrorKind::AlreadyExists
    );
    if is_a_file {
        return Reason::LibraryNotAFolder(said);
    }
    Reason::LibraryWriteFailed(said)
}

pub fn library_read_reason(error: &io::Error, said: String) -> Reason {
    let kind = error.kind();
    if is_refused(kind) {
        return Reason::LibraryNotAllowed(said);
    }
    if kind == io::ErrorKind::NotADirectory {
        return Reason::LibraryNotAFolder(said);
    }
    Reason::LibraryReadFailed(said)
}

fn is_disk_full(kind: io::ErrorKind) -> bool {
    matches!(
        kind,
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    )
}

fn is_refused(kind: io::ErrorKind) -> bool {
    matches!(
        kind,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
    )
}

/// A problem with the system's own text beside it. The text is kept beside
/// a job for a bug report, never shown to the user and never logged. Where
/// nothing keeps it, `?` turns a failure into its problem and the text stops
/// there.
#[derive(Clone, Debug, PartialEq)]
pub struct Failed {
    pub problem: Problem,
    pub said: Option<String>,
}

impl Failed {
    pub fn said(problem: Problem, said: String) -> Self {
        Self {
            problem,
            said: Some(said),
        }
    }
}

impl From<Problem> for Failed {
    fn from(problem: Problem) -> Self {
        Self {
            problem,
            said: None,
        }
    }
}

impl From<Failed> for Problem {
    fn from(failure: Failed) -> Self {
        failure.problem
    }
}

impl From<DriverError> for Problem {
    fn from(error: DriverError) -> Self {
        Failed::from(error).problem
    }
}

/// What a refused ask adds to the download sentence's report.
const ANSWERED_412: &str = "the server answered 412";

// An unclaimed failure is a bug: the user gets the generic sentence and the
// library's text rides along for the report.
impl From<DriverError> for Failed {
    fn from(error: DriverError) -> Self {
        match error.reason {
            Reason::NotADemo => Problem::NotADemo.into(),
            Reason::DemoTruncated { bytes_read } => Problem::DemoTruncated { bytes_read }.into(),
            Reason::DataFolderMissing => Problem::DataFolderMissing.into(),
            Reason::DiskNotFound => Problem::DiskNotFound.into(),
            Reason::LibraryWriteFailed(text) => Self::said(Problem::LibraryWriteFailed, text),
            Reason::LibraryReadFailed(text) => Self::said(Problem::LibraryReadFailed, text),
            Reason::LibraryFull(text) => Self::said(Problem::LibraryFull, text),
            Reason::LibraryNotAllowed(text) => Self::said(Problem::LibraryNotAllowed, text),
            Reason::LibraryNotAFolder(text) => Self::said(Problem::LibraryNotAFolder, text),
            Reason::StoredDemoMissing(text) => Self::said(Problem::StoredDemoMissing, text),
            Reason::StoredMatchDamaged(text) => Self::said(Problem::StoredMatchDamaged, text),
            Reason::IndexFailed(text) => Self::said(Problem::IndexFailed, text),
            Reason::IndexDamaged(text) => Self::said(Problem::IndexDamaged, text),
            Reason::IndexIsNewer => Problem::IndexIsNewer.into(),
            Reason::WorkerNotStarted(text) => Self::said(Problem::WorkerNotStarted, text),
            Reason::DownloadFailed(text) => Self::said(Problem::DownloadFailed, text),
            Reason::DownloadNotAllowed => Problem::DownloadNotAllowed.into(),
            Reason::DownloadGone => Problem::DownloadGone.into(),
            Reason::DownloadAskRefused => Self::said(Problem::DownloadFailed, ANSWERED_412.into()),
            Reason::SettingsFailed(text) => Self::said(Problem::SettingsNotKept, text),
            Reason::AlreadyRunning => Problem::AlreadyRunning.into(),
            Reason::ClipsNeedWindows => Problem::ClipsNeedWindows.into(),
            Reason::GameNotFound => Problem::GameNotFound.into(),
            Reason::RecorderNotFound => Problem::RecorderNotFound.into(),
            Reason::SteamNotRunning => Problem::SteamNotRunning.into(),
            Reason::SteamSignedOut => Problem::SteamSignedOut.into(),
            Reason::GameCoordinatorBusy => Problem::GameCoordinatorBusy.into(),
            Reason::SteamHelperMissing => Problem::PremierHelperMissing.into(),
            Reason::SteamHelperFailed(text) => Self::said(Problem::PremierHelperFailed, text),
            Reason::RecorderFailed(text) => Self::said(Problem::RecordingFailed, text),
            Reason::RecorderTimedOut => Problem::RecordingTimedOut.into(),
            Reason::PackedDemoBroken(text) => Self::said(Problem::PackedDemoBroken, text),
            Reason::UpdaterNotStarted(text) => Self::said(Problem::UpdaterNotStarted, text),
            Reason::UpdaterMissing => Problem::UpdaterMissing.into(),
            Reason::FileNotOpened(text) => Self::said(Problem::FileNotOpened, text),
            Reason::Unclaimed(text) => Self::said(Problem::Unexpected, text),
        }
    }
}
