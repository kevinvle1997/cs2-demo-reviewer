use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::decoded::DecodedDemo;
use crate::demo::{DemoHeader, DemoOutline};
use crate::index::MatchRow;
use crate::jobs::{JobId, JobRow};
use crate::machine::MachineFacts;
use crate::problem::Problem;
use crate::table::{RowGroup, StoredTable, TableSpec};
use crate::types::{Bytes, MatchId};
use crate::watch::FileSeen;

/// The seam for demo files. A driver reports what the file says and fails one
/// way. The engine makes the decisions.
pub trait DemoDriver {
    fn build(&self) -> DriverBuild;
    fn header(&self, demo: &[u8]) -> Result<DemoHeader, DriverError>;
    fn outline(&self, demo: &[u8]) -> Result<DemoOutline, DriverError>;
    /// Everything the fact tables are built from.
    fn decode(&self, demo: &[u8]) -> Result<DecodedDemo, DriverError>;
}

/// The seam for table files. The driver knows columns and row groups and
/// nothing of what a table means.
pub trait TableDriver {
    /// Writes one table as one file, a row group for each of its groups, and
    /// a column naming the match in front of the declared ones.
    fn write_table(&self, write: &TableWrite<'_>) -> Result<(), DriverError>;
    /// The groups asked for, each with the declared columns in order and
    /// every column as long as the group.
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
    /// One group by its place in the file, counted from 0.
    One(usize),
}

/// The seam for the library folder: stored demos and the bundles beside them.
pub trait LibraryDriver {
    fn match_id(&self, demo: &[u8]) -> MatchId;
    /// BLAKE3 of any bytes, in hex.
    fn digest(&self, bytes: &[u8]) -> String;
    /// Every match with a committed bundle.
    fn stored_matches(&self) -> Result<Vec<MatchId>, DriverError>;
    /// Compresses the demo into the library, unless it is there already, and
    /// reads it back to check.
    fn store_demo(&self, id: MatchId, demo: &[u8]) -> Result<StoredDemo, DriverError>;
    /// Writes a stored demo out as the plain file the game plays.
    fn unpack_demo(&self, id: MatchId, to: &Path) -> Result<(), DriverError>;
    /// A stored demo as it was imported, read back in whole.
    fn stored_demo(&self, id: MatchId) -> Result<Vec<u8>, DriverError>;
    /// A packed demo file unpacked, stopping a byte past `limit`. Which
    /// packing it is comes from `packing_of`.
    fn unpacked(&self, file: &[u8], limit: Bytes) -> Result<Vec<u8>, DriverError>;
    /// Where a match's bundle is kept, whether or not it has one yet.
    fn bundle_folder(&self, id: MatchId) -> PathBuf;
    /// The manifest of a stored match, or `None` if the match has no bundle.
    fn manifest(&self, id: MatchId) -> Result<Option<String>, DriverError>;
    /// A new, empty folder to write a bundle into before it is committed.
    fn staging_folder(&self, id: MatchId) -> Result<PathBuf, DriverError>;
    fn file_facts(&self, file: &Path) -> Result<FileFacts, DriverError>;
    /// Writes the manifest into the staged bundle and moves the bundle into
    /// place, replacing an older one.
    fn commit_bundle(&self, id: MatchId, manifest: &str) -> Result<PathBuf, DriverError>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct StoredDemo {
    pub size: Bytes,
    pub already_stored: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileFacts {
    pub bytes: u64,
    /// BLAKE3 of the file, in hex.
    pub digest: String,
}

/// The seam for the index: the list of matches and the job queue, kept where
/// the app can read them without opening a bundle. Only the app holds one.
pub trait IndexDriver {
    /// Adds the match or replaces its row. A replaced row keeps the time it
    /// was first added.
    fn put_match(&self, row: &MatchRow) -> Result<(), DriverError>;
    fn remove_match(&self, id: MatchId) -> Result<(), DriverError>;
    /// Newest first.
    fn matches(&self) -> Result<Vec<MatchRow>, DriverError>;
    fn put_job(&self, job: &JobRow) -> Result<(), DriverError>;
    fn remove_job(&self, id: JobId) -> Result<(), DriverError>;
    /// Oldest first.
    fn jobs(&self) -> Result<Vec<JobRow>, DriverError>;
    /// Every file a watched folder ever handed over.
    fn taken_files(&self) -> Result<Vec<FileSeen>, DriverError>;
    fn put_taken_file(&self, file: &FileSeen) -> Result<(), DriverError>;
}

/// One file out of a fetched archive, under the name the archive gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveFile {
    pub name: String,
    pub contents: Vec<u8>,
}

/// Which archive to fetch, and the most the app will take: of the archive,
/// and of each file in it.
#[derive(Clone, Copy, Debug)]
pub struct ArchiveRequest<'a> {
    pub url: &'a str,
    pub limit: Bytes,
    /// The whole download may take this long.
    pub time_limit: Duration,
}

/// The seam for the network: one zip archive, fetched whole and unpacked
/// in memory. It blocks, so it is never called on the UI thread.
pub trait DownloadDriver {
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError>;
    /// One file as it is served, not unpacked: a release's description.
    fn file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError>;
}

/// The seam for the worker program: started as its own process, heard
/// through the lines it prints, and stopped from outside if it must be.
pub trait WorkerDriver {
    fn start(&self, arguments: &[OsString]) -> Result<Box<dyn RunningWorker>, DriverError>;
}

/// `Send`, so that the thread that waits on a worker need not be the one
/// that started it.
pub trait RunningWorker: Send {
    /// Waits up to `wait` for the worker to say something or to end.
    fn next_event(&mut self, wait: Duration) -> WorkerEvent;
    /// Stops the worker now. `Exited` follows.
    fn kill(&mut self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerEvent {
    Line(String),
    /// Nothing was heard for the whole wait.
    Quiet,
    Exited,
}

/// The seam for the PC the app runs on.
/// The seam for folders the app watches for new demos.
pub trait FolderDriver {
    /// The files in a folder, not looking into folders inside it.
    fn files_in(&self, folder: &Path) -> Result<Vec<FileSeen>, DriverError>;
    /// Where CS2 keeps the matches it downloads, when CS2 is found.
    fn game_replays(&self) -> Option<PathBuf>;
}

pub trait MachineDriver {
    fn data_folder(&self) -> Result<PathBuf, DriverError>;
    /// `folder` names the disk whose free space is reported. It need not exist yet.
    fn facts(&self, folder: &Path) -> Result<MachineFacts, DriverError>;
}

/// The seam for a small file of the user's own: the settings, or their
/// judgments. One text, read and replaced whole.
pub trait SettingsDriver {
    /// `None` when no settings were ever kept.
    fn read(&self) -> Result<Option<String>, DriverError>;
    fn write(&self, settings: &str) -> Result<(), DriverError>;
}

/// Stamps everything a decode writes: the driver crate's version and the
/// parser commit it pins.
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
    /// The three library failures carry the system's own text for the
    /// diagnostics. The user's sentence does not show it.
    LibraryWriteFailed(String),
    LibraryReadFailed(String),
    /// A stored file that is not what its driver wrote.
    StoredMatchDamaged(String),
    IndexFailed(String),
    WorkerNotStarted(String),
    /// The network's or the archive's own text, for the diagnostics.
    DownloadFailed(String),
    /// The settings file could not be read or replaced.
    SettingsFailed(String),
    /// Another running app holds this data folder.
    AlreadyRunning,
    /// Clips are recorded in CS2, which runs on Windows only.
    ClipsNeedWindows,
    GameNotFound,
    RecorderNotFound,
    /// Steam is not open, so CS2 would stop at once.
    SteamNotRunning,
    /// The recorder or the game could not be started, with the system's text.
    RecorderFailed(String),
    /// The game ran past its limit and was stopped.
    RecorderTimedOut,
    /// A packed demo that does not unpack, with the system's text.
    PackedDemoBroken(String),
    /// The update script could not be started, with the system's text.
    UpdaterNotStarted(String),
    /// A library failure no mapping claims, with the library's own text.
    Unclaimed(String),
}

/// An unclaimed failure is a bug: the user gets the generic sentence and the
/// library's text goes to `diagnostics`, which is kept beside the job and
/// never written to the log.
pub fn problem_from(error: DriverError, diagnostics: &mut Vec<String>) -> Problem {
    match error.reason {
        Reason::NotADemo => Problem::NotADemo,
        Reason::DemoTruncated { bytes_read } => Problem::DemoTruncated { bytes_read },
        Reason::DataFolderMissing => Problem::DataFolderMissing,
        Reason::DiskNotFound => Problem::DiskNotFound,
        Reason::LibraryWriteFailed(text) => noted(text, Problem::LibraryWriteFailed, diagnostics),
        Reason::LibraryReadFailed(text) => noted(text, Problem::LibraryReadFailed, diagnostics),
        Reason::StoredMatchDamaged(text) => noted(text, Problem::StoredMatchDamaged, diagnostics),
        Reason::IndexFailed(text) => noted(text, Problem::IndexFailed, diagnostics),
        Reason::WorkerNotStarted(text) => noted(text, Problem::WorkerNotStarted, diagnostics),
        Reason::DownloadFailed(text) => noted(text, Problem::DownloadFailed, diagnostics),
        Reason::SettingsFailed(text) => noted(text, Problem::SettingsNotKept, diagnostics),
        Reason::AlreadyRunning => Problem::AlreadyRunning,
        Reason::ClipsNeedWindows => Problem::ClipsNeedWindows,
        Reason::GameNotFound => Problem::GameNotFound,
        Reason::RecorderNotFound => Problem::RecorderNotFound,
        Reason::SteamNotRunning => Problem::SteamNotRunning,
        Reason::RecorderFailed(text) => noted(text, Problem::RecordingFailed, diagnostics),
        Reason::RecorderTimedOut => Problem::RecordingTimedOut,
        Reason::PackedDemoBroken(text) => noted(text, Problem::PackedDemoBroken, diagnostics),
        Reason::UpdaterNotStarted(text) => noted(text, Problem::UpdaterNotStarted, diagnostics),
        Reason::Unclaimed(text) => noted(text, Problem::Unexpected, diagnostics),
    }
}

fn noted(text: String, problem: Problem, diagnostics: &mut Vec<String>) -> Problem {
    diagnostics.push(text);
    problem
}
