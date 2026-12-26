use serde::{Deserialize, Serialize};
use strum::EnumIter;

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
    SteamNotRunning,
    PackedDemoBroken,
    UpdaterNotStarted,
    RecorderNotInstalled,
    RecorderDownloadUnexpected,
    SettingsNotRead,
    AlreadyRecording,
    InstanceNotLocked,
    IndexIsNewer,
    DemoNotDecoded,
    WorkerOfAnotherBuild,
    ClipsNotMade,
    DownloadNotAllowed,
    DownloadGone,
    FaceitKeyRefused,
    FaceitPlayerNotFound,
    FaceitNotReached,
    FaceitAnswerUnread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureClass {
    Transient,
    NotReady,
    NeedsUser,
    Unsupported,
    Corrupt,
    /// What was asked for is no longer there, so no later try finds it.
    Expired,
    Bug,
}

pub(crate) fn failure_class(problem: &Problem) -> FailureClass {
    match problem {
        Problem::DownloadFailed | Problem::RadarImagesNotFetched => FailureClass::Transient,
        Problem::RecorderSetupFailed => FailureClass::Transient,
        Problem::GameIsOpen | Problem::SteamNotRunning => FailureClass::NotReady,
        Problem::AlreadyRecording => FailureClass::NotReady,
        Problem::DemoFailedChecks | Problem::ClipsNeedWindows => FailureClass::Unsupported,
        Problem::RecorderDownloadUnexpected => FailureClass::Unsupported,
        Problem::InstanceNotLocked | Problem::DemoNotDecoded => FailureClass::Unsupported,
        Problem::NotADemo | Problem::DemoTruncated { .. } => FailureClass::Corrupt,
        Problem::DemoTooLarge { .. } | Problem::StoredMatchDamaged => FailureClass::Corrupt,
        Problem::PackedDemoBroken => FailureClass::Corrupt,
        Problem::DemoUnreadable | Problem::LibraryWriteFailed => FailureClass::NeedsUser,
        Problem::LibraryReadFailed | Problem::IndexFailed => FailureClass::NeedsUser,
        Problem::SettingsNotKept | Problem::AlreadyRunning => FailureClass::NeedsUser,
        Problem::GameNotFound | Problem::RecorderNotFound => FailureClass::NeedsUser,
        Problem::UpdaterNotStarted | Problem::RecorderNotInstalled => FailureClass::NeedsUser,
        Problem::SettingsNotRead | Problem::IndexIsNewer => FailureClass::NeedsUser,
        Problem::WorkerOfAnotherBuild | Problem::DownloadNotAllowed => FailureClass::NeedsUser,
        Problem::DownloadGone => FailureClass::Expired,
        Problem::FaceitNotReached => FailureClass::Transient,
        Problem::FaceitKeyRefused | Problem::FaceitPlayerNotFound => FailureClass::NeedsUser,
        Problem::FaceitAnswerUnread => FailureClass::Unsupported,
        Problem::DataFolderMissing | Problem::DiskNotFound => FailureClass::Bug,
        Problem::Unexpected | Problem::StoredMatchDiffers => FailureClass::Bug,
        Problem::WorkerNotStarted | Problem::WorkerStopped => FailureClass::Bug,
        Problem::WorkerTimedOut | Problem::RecordingFailed => FailureClass::Bug,
        Problem::RecordingTimedOut | Problem::ClipsNotMade => FailureClass::Bug,
    }
}
