use serde::{Deserialize, Serialize};
use strum::EnumIter;

/// A failure the user is told about. The serde tag is the stable key stored
/// with a failed job and looked up in the words file: never rename one.
/// Facts are numbers or our enums, never text, so a Problem may be logged.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, EnumIter)]
#[serde(tag = "key", rename_all = "snake_case")]
pub enum Problem {
    DemoUnreadable,
    NotADemo,
    DemoTruncated {
        bytes_read: u64,
    },
    DemoTooLarge {
        megabytes: u64,
        limit_megabytes: u64,
    },
    DataFolderMissing,
    DiskNotFound,
    #[default]
    Unexpected,
    DemoFailedChecks,
    LibraryWriteFailed,
    LibraryReadFailed,
    StoredMatchDamaged,
    StoredMatchDiffers,
    IndexFailed,
    WorkerNotStarted,
    WorkerStopped,
    WorkerTimedOut,
    DownloadFailed,
    RadarImagesNotFetched,
    SettingsNotKept,
    AlreadyRunning,
    ClipsNeedWindows,
    GameNotFound,
    RecorderNotFound,
    GameIsOpen,
    RecordingFailed,
    RecordingTimedOut,
    RecorderSetupFailed,
    /// CS2 needs Steam open and signed in to start, even through HLAE.
    SteamNotRunning,
    PackedDemoBroken,
    UpdaterNotStarted,
}

/// What to do next about a failure. The job scheduler reads only this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    Transient,
    NotReady,
    NeedsUser,
    Unsupported,
    Corrupt,
    Expired,
    Bug,
}

pub fn failure_class(problem: &Problem) -> FailureClass {
    match problem {
        Problem::DemoUnreadable => FailureClass::NeedsUser,
        Problem::NotADemo => FailureClass::Corrupt,
        Problem::DemoTruncated { .. } => FailureClass::Corrupt,
        Problem::DemoTooLarge { .. } => FailureClass::Corrupt,
        Problem::DataFolderMissing => FailureClass::Bug,
        Problem::DiskNotFound => FailureClass::Bug,
        Problem::Unexpected => FailureClass::Bug,
        Problem::DemoFailedChecks => FailureClass::Unsupported,
        Problem::LibraryWriteFailed => FailureClass::NeedsUser,
        Problem::LibraryReadFailed => FailureClass::NeedsUser,
        Problem::StoredMatchDamaged => FailureClass::Corrupt,
        Problem::StoredMatchDiffers => FailureClass::Bug,
        Problem::IndexFailed => FailureClass::NeedsUser,
        Problem::WorkerNotStarted => FailureClass::Bug,
        Problem::WorkerStopped => FailureClass::Bug,
        Problem::WorkerTimedOut => FailureClass::Bug,
        Problem::DownloadFailed => FailureClass::Transient,
        Problem::RadarImagesNotFetched => FailureClass::Transient,
        Problem::SettingsNotKept => FailureClass::NeedsUser,
        Problem::AlreadyRunning => FailureClass::NeedsUser,
        Problem::ClipsNeedWindows => FailureClass::Unsupported,
        Problem::GameNotFound => FailureClass::NeedsUser,
        Problem::RecorderNotFound => FailureClass::NeedsUser,
        Problem::RecorderSetupFailed => FailureClass::Transient,
        Problem::GameIsOpen => FailureClass::NotReady,
        Problem::RecordingFailed => FailureClass::Bug,
        Problem::RecordingTimedOut => FailureClass::Bug,
        Problem::SteamNotRunning => FailureClass::NotReady,
        Problem::PackedDemoBroken => FailureClass::Corrupt,
        Problem::UpdaterNotStarted => FailureClass::NeedsUser,
    }
}
