use std::path::{Path, PathBuf};

use crate::demo::{DemoHeader, DemoOutline};
use crate::machine::MachineFacts;
use crate::problem::Problem;

/// The seam for demo files. A driver reports what the file says and fails one
/// way. The engine makes the decisions.
pub trait DemoDriver {
    fn build(&self) -> DriverBuild;
    fn header(&self, demo: &[u8]) -> Result<DemoHeader, DriverError>;
    fn outline(&self, demo: &[u8]) -> Result<DemoOutline, DriverError>;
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
    /// A library failure no mapping claims, with the library's own text.
    Unclaimed(String),
}

/// An unclaimed failure is a bug: the user gets the generic sentence and the
/// library's text goes to `diagnostics`, which is kept beside the job and
/// never written to the log.
pub(crate) fn problem_from(error: DriverError, diagnostics: &mut Vec<String>) -> Problem {
    match error.reason {
        Reason::NotADemo => Problem::NotADemo,
        Reason::DemoTruncated { bytes_read } => Problem::DemoTruncated { bytes_read },
        Reason::DataFolderMissing => Problem::DataFolderMissing,
        Reason::DiskNotFound => Problem::DiskNotFound,
        Reason::Unclaimed(text) => unexpected(text, diagnostics),
    }
}

fn unexpected(text: String, diagnostics: &mut Vec<String>) -> Problem {
    diagnostics.push(text);
    Problem::Unexpected
}
