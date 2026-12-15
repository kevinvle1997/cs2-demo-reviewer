use std::path::{Path, PathBuf};

use crate::demo::{DemoHeader, DemoOutline};
use crate::facts::{DecodedDemo, MatchFacts, RoundTicks};
use crate::machine::MachineFacts;
use crate::problem::Problem;
use crate::types::{Bytes, MatchId};

/// The seam for demo files. A driver reports what the file says and fails one
/// way. The engine makes the decisions.
pub trait DemoDriver {
    fn build(&self) -> DriverBuild;
    fn header(&self, demo: &[u8]) -> Result<DemoHeader, DriverError>;
    fn outline(&self, demo: &[u8]) -> Result<DemoOutline, DriverError>;
    /// Everything the fact tables are built from.
    fn decode(&self, demo: &[u8]) -> Result<DecodedDemo, DriverError>;
}

/// The seam for a match's table files.
pub trait TableDriver {
    /// Writes every fact table into a folder that exists and is empty.
    fn write_facts(&self, bundle: &BundleWrite<'_>) -> Result<Vec<TableRows>, DriverError>;
    fn read_facts(&self, folder: &Path) -> Result<MatchFacts, DriverError>;
    /// One round's ticks, without reading the rest of the match.
    fn read_round(&self, folder: &Path, round: u16) -> Result<RoundTicks, DriverError>;
}

pub struct BundleWrite<'a> {
    pub match_id: MatchId,
    pub facts: &'a MatchFacts,
    pub folder: &'a Path,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TableRows {
    pub file: &'static str,
    pub rows: u64,
}

/// The seam for the library folder: stored demos and the bundles beside them.
pub trait LibraryDriver {
    fn match_id(&self, demo: &[u8]) -> MatchId;
    /// Compresses the demo into the library, unless it is there already, and
    /// reads it back to check.
    fn store_demo(&self, id: MatchId, demo: &[u8]) -> Result<StoredDemo, DriverError>;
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

/// The seam for the PC the app runs on.
pub trait MachineDriver {
    fn data_folder(&self) -> Result<PathBuf, DriverError>;
    /// `folder` names the disk whose free space is reported. It need not exist yet.
    fn facts(&self, folder: &Path) -> Result<MachineFacts, DriverError>;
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
        Reason::Unclaimed(text) => noted(text, Problem::Unexpected, diagnostics),
    }
}

fn noted(text: String, problem: Problem, diagnostics: &mut Vec<String>) -> Problem {
    diagnostics.push(text);
    problem
}
