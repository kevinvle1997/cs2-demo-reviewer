use serde::{Deserialize, Serialize};
use strum::EnumIter;

use crate::packed::Archive;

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
    LibraryFull,
    LibraryNotAllowed,
    LibraryNotAFolder,
    StoredDemoMissing,
    IndexDamaged,
    UserFileNotRead {
        file: UserFile,
    },
    UserFileSetAside {
        file: UserFile,
    },
    JudgmentChangesSetAside,
    StoredMatchBeingRemade,
    DemoInArchive {
        archive: Archive,
    },
    UpdaterMissing,
    FileNotOpened,
    SteamSignedOut,
    GameCoordinatorBusy,
    PremierHelperMissing,
    PremierHelperFailed,
    PremierSetupFailed,
    PremierListUnreadable,
    SteamKeyRefused,
    ShareCodeRefused,
    FaceitKeyRefused,
    FaceitPlayerNotFound,
    FaceitNotReached,
    FaceitAnswerUnread,
    DemoTooShort {
        rounds: u16,
        least_rounds: u16,
    },
    DemoWithoutMe,
    DemoOnSkippedMap {
        map: String,
    },
}

/// One of the user's files other than the settings, by what the user calls
/// what it holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserFile {
    #[default]
    #[serde(rename = "notes")]
    Notes,
    #[serde(rename = "verdicts")]
    Judgments,
    #[serde(rename = "focus")]
    Habits,
    #[serde(rename = "recording list")]
    ClipQueue,
    #[serde(rename = "Premier downloads")]
    PremierRecord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureClass {
    Transient,
    NotReady,
    NeedsUser,
    Unsupported,
    Corrupt,
    /// What was asked for is no longer there, so no later try finds it.
    /// A demo skipped as Settings asks is one: trying again skips it again.
    Expired,
    Bug,
}

pub(crate) fn failure_class(problem: &Problem) -> FailureClass {
    match problem {
        Problem::DownloadFailed | Problem::RadarImagesNotFetched => FailureClass::Transient,
        Problem::RecorderSetupFailed | Problem::FaceitNotReached => FailureClass::Transient,
        Problem::PremierHelperFailed | Problem::PremierSetupFailed => FailureClass::Transient,
        Problem::GameCoordinatorBusy | Problem::AlreadyRecording => FailureClass::NotReady,
        Problem::PremierListUnreadable => FailureClass::Unsupported,
        Problem::SteamSignedOut | Problem::PremierHelperMissing => FailureClass::NeedsUser,
        Problem::SteamKeyRefused | Problem::ShareCodeRefused => FailureClass::NeedsUser,
        Problem::GameIsOpen | Problem::SteamNotRunning => FailureClass::NotReady,
        Problem::DemoFailedChecks | Problem::ClipsNeedWindows => FailureClass::Unsupported,
        Problem::UpdaterMissing | Problem::FaceitAnswerUnread => FailureClass::Unsupported,
        Problem::RecorderDownloadUnexpected => FailureClass::Unsupported,
        Problem::InstanceNotLocked | Problem::DemoNotDecoded => FailureClass::Unsupported,
        Problem::NotADemo | Problem::DemoTruncated { .. } => FailureClass::Corrupt,
        Problem::DemoTooLarge { .. } | Problem::StoredMatchDamaged => FailureClass::Corrupt,
        Problem::StoredMatchBeingRemade => FailureClass::Corrupt,
        Problem::PackedDemoBroken | Problem::IndexDamaged => FailureClass::Corrupt,
        Problem::DemoUnreadable | Problem::LibraryWriteFailed => FailureClass::NeedsUser,
        Problem::LibraryReadFailed | Problem::IndexFailed => FailureClass::NeedsUser,
        Problem::SettingsNotKept | Problem::AlreadyRunning => FailureClass::NeedsUser,
        Problem::GameNotFound | Problem::RecorderNotFound => FailureClass::NeedsUser,
        Problem::UpdaterNotStarted | Problem::RecorderNotInstalled => FailureClass::NeedsUser,
        Problem::SettingsNotRead | Problem::IndexIsNewer => FailureClass::NeedsUser,
        Problem::UserFileNotRead { .. } | Problem::UserFileSetAside { .. } => {
            FailureClass::NeedsUser
        }
        Problem::WorkerOfAnotherBuild | Problem::DownloadNotAllowed => FailureClass::NeedsUser,
        Problem::LibraryFull | Problem::LibraryNotAllowed => FailureClass::NeedsUser,
        Problem::LibraryNotAFolder | Problem::DemoInArchive { .. } => FailureClass::NeedsUser,
        Problem::FileNotOpened | Problem::JudgmentChangesSetAside => FailureClass::NeedsUser,
        Problem::DownloadGone | Problem::StoredDemoMissing => FailureClass::Expired,
        Problem::DemoTooShort { .. } | Problem::DemoOnSkippedMap { .. } => FailureClass::Expired,
        Problem::DemoWithoutMe => FailureClass::Expired,
        Problem::FaceitKeyRefused | Problem::FaceitPlayerNotFound => FailureClass::NeedsUser,
        Problem::DataFolderMissing | Problem::DiskNotFound => FailureClass::Bug,
        Problem::Unexpected | Problem::StoredMatchDiffers => FailureClass::Bug,
        Problem::WorkerNotStarted | Problem::WorkerStopped => FailureClass::Bug,
        Problem::WorkerTimedOut | Problem::RecordingFailed => FailureClass::Bug,
        Problem::RecordingTimedOut | Problem::ClipsNotMade => FailureClass::Bug,
    }
}
