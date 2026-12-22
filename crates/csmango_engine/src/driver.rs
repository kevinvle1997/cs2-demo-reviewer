use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::decoded::DecodedDemo;
use crate::demo::{DemoHeader, DemoOutline};
use crate::flag_marks::FlagMark;
use crate::index::MatchRow;
use crate::jobs::{JobId, JobRow};
use crate::machine::MachineFacts;
use crate::problem::Problem;
use crate::table::{RowGroup, StoredTable, TableSpec};
use crate::types::{Bytes, MatchId, SteamId};
use crate::watch::FileSeen;

pub trait DemoDriver {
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
    fn store_demo(&self, id: MatchId, demo: &[u8]) -> Result<StoredDemo, DriverError>;
    fn unpack_demo(&self, id: MatchId, to: &Path) -> Result<(), DriverError>;
    fn stored_demo(&self, id: MatchId) -> Result<Vec<u8>, DriverError>;
    fn unpacked(&self, file: &[u8], limit: Bytes) -> Result<Vec<u8>, DriverError>;
    fn bundle_folder(&self, id: MatchId) -> PathBuf;
    fn manifest(&self, id: MatchId) -> Result<Option<String>, DriverError>;
    fn staging_folder(&self, id: MatchId) -> Result<PathBuf, DriverError>;
    fn file_facts(&self, file: &Path) -> Result<FileFacts, DriverError>;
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
    pub time_limit: Duration,
}

pub trait DownloadDriver {
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError>;
    fn file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError>;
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
}

pub trait MachineDriver {
    fn data_folder(&self) -> Result<PathBuf, DriverError>;
    fn facts(&self, folder: &Path) -> Result<MachineFacts, DriverError>;
}

pub trait SettingsDriver {
    fn read(&self) -> Result<Option<String>, DriverError>;
    fn write(&self, settings: &str) -> Result<(), DriverError>;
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
    DemoTruncated { bytes_read: u64 },
    DataFolderMissing,
    DiskNotFound,
    LibraryWriteFailed(String),
    LibraryReadFailed(String),
    StoredMatchDamaged(String),
    IndexFailed(String),
    WorkerNotStarted(String),
    DownloadFailed(String),
    SettingsFailed(String),
    AlreadyRunning,
    ClipsNeedWindows,
    GameNotFound,
    RecorderNotFound,
    SteamNotRunning,
    RecorderFailed(String),
    RecorderTimedOut,
    PackedDemoBroken(String),
    UpdaterNotStarted(String),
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
