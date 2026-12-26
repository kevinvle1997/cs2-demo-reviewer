use std::cell::RefCell;
use std::sync::Mutex;
use std::time::Duration;

use csmango_engine::{
    ApiRequest, ArchiveFile, ArchiveRequest, ClipOutcome, DownloadDriver, DriverError,
    FFMPEG_ARCHIVE_URL, FFMPEG_IN_HLAE, HLAE_RELEASE_URL, Problem, Reason, RecorderDriver,
    RecorderFacts, RecordingJob, SetupDrivers, WatchRequest, ffmpeg_file, hlae_archive_url,
    hlae_files, set_up_recorder,
};

const HLAE_ZIP: &str = "https://example.org/hlae_2_190_0.zip";

const RELEASE: &str = r#"{"tag_name": "v2.190.0", "assets": [
    {"name": "HLAE_Setup.exe", "browser_download_url": "https://example.org/setup.exe"},
    {"name": "hlae_2_190_0_source.zip", "browser_download_url": "https://example.org/source.zip"},
    {"name": "hlae_2_190_0.zip", "browser_download_url": "https://example.org/hlae_2_190_0.zip"}
]}"#;

fn files(names: &[&str]) -> Vec<ArchiveFile> {
    names
        .iter()
        .map(|name| ArchiveFile {
            name: (*name).to_owned(),
            contents: name.as_bytes().to_vec(),
        })
        .collect()
}

fn names(files: &[ArchiveFile]) -> Vec<&str> {
    files.iter().map(|file| file.name.as_str()).collect()
}

#[test]
fn a_release_without_a_zip_or_not_json_gives_no_address() {
    let installer_only = r#"{"assets": [{"name": "HLAE_Setup.exe",
        "browser_download_url": "https://example.org/setup.exe"}]}"#;

    assert_eq!(
        hlae_archive_url(installer_only.as_bytes()),
        None,
        "an installer alone is not the portable zip"
    );
    assert_eq!(
        hlae_archive_url(b"<html>rate limited</html>"),
        None,
        "a page that is not a release names no zip"
    );
}

#[test]
fn hlae_files_are_named_from_the_folder_of_its_program() {
    let archive = files(&[
        "hlae/HLAE.exe",
        "hlae/x64/AfxHookSource2.dll",
        "hlae/",
        "readme.txt",
    ]);

    let kept = hlae_files(archive).expect("HLAE is in the archive");

    assert_eq!(
        names(&kept),
        ["HLAE.exe", "x64/AfxHookSource2.dll"],
        "named from HLAE's folder, without the folder entry or the readme"
    );
}

#[test]
fn an_archive_of_the_folder_contents_is_kept_as_it_is() {
    let kept = hlae_files(files(&["HLAE.exe", "x64/AfxHookSource2.dll"])).expect("HLAE");

    assert_eq!(
        names(&kept),
        ["HLAE.exe", "x64/AfxHookSource2.dll"],
        "the names are kept as they are"
    );
}

#[test]
fn an_archive_without_hlae_is_refused() {
    assert!(
        hlae_files(files(&["something/else.exe"])).is_none(),
        "no HLAE.exe, nothing to install"
    );
}

#[test]
fn ffmpeg_is_taken_alone_and_put_where_hlae_looks() {
    let archive = files(&[
        "ffmpeg-master-latest-win64-gpl/bin/ffprobe.exe",
        "ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe",
        "ffmpeg-master-latest-win64-gpl/doc/ffmpeg.html",
    ]);

    let program = ffmpeg_file(archive).expect("FFmpeg is in the archive");

    assert_eq!(program.name, FFMPEG_IN_HLAE, "put where HLAE looks for it");
    assert_eq!(
        program.contents, b"ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe",
        "ffmpeg.exe alone, not ffprobe or the docs"
    );
}

struct Downloads {
    failing: Option<&'static str>,
    reason: Reason,
    asked: RefCell<Vec<String>>,
}

impl Downloads {
    fn serving() -> Self {
        Self::failing_with(None, Reason::DownloadFailed("timed out".to_owned()))
    }

    fn failing_with(failing: Option<&'static str>, reason: Reason) -> Self {
        Self {
            failing,
            reason,
            asked: RefCell::new(Vec::new()),
        }
    }

    fn note(&self, request: ArchiveRequest<'_>) -> Result<(), DriverError> {
        self.asked.borrow_mut().push(request.url.to_owned());
        if self.failing == Some(request.url) {
            return Err(DriverError {
                reason: self.reason.clone(),
            });
        }
        Ok(())
    }
}

impl DownloadDriver for Downloads {
    fn archive(&self, request: ArchiveRequest<'_>) -> Result<Vec<ArchiveFile>, DriverError> {
        self.note(request)?;
        if request.url == FFMPEG_ARCHIVE_URL {
            return Ok(files(&["ffmpeg/bin/ffmpeg.exe"]));
        }
        Ok(files(&["hlae/HLAE.exe", "hlae/AfxHookSource2.dll"]))
    }

    fn file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        self.note(request)?;
        Ok(RELEASE.as_bytes().to_vec())
    }

    fn api_text(&self, _request: ApiRequest<'_>) -> Result<String, DriverError> {
        Err(DriverError {
            reason: Reason::DownloadGone,
        })
    }

    fn plain_http_file(&self, request: ArchiveRequest<'_>) -> Result<Vec<u8>, DriverError> {
        self.file(request)
    }
}

#[derive(Default)]
struct Recorder {
    installed: Mutex<Vec<String>>,
    disk_full: bool,
    not_on_windows: bool,
}

impl RecorderDriver for Recorder {
    fn facts(&self) -> Result<RecorderFacts, DriverError> {
        if self.not_on_windows {
            return Err(DriverError {
                reason: Reason::ClipsNeedWindows,
            });
        }
        Ok(RecorderFacts {
            game_found: true,
            recorder_found: false,
            game_running: false,
            steam_running: false,
        })
    }

    fn record(&self, _: &RecordingJob<'_>, _: Duration) -> Result<Vec<ClipOutcome>, DriverError> {
        Ok(Vec::new())
    }

    fn watch(&self, _: &WatchRequest<'_>) -> Result<(), DriverError> {
        Ok(())
    }

    fn install(&self, files: &[ArchiveFile]) -> Result<(), DriverError> {
        if self.disk_full {
            return Err(DriverError {
                reason: Reason::RecorderFailed("disk full".to_owned()),
            });
        }
        let mut installed = self.installed.lock().expect("not poisoned");
        installed.extend(files.iter().map(|file| file.name.clone()));
        Ok(())
    }
}

#[test]
fn setting_up_downloads_both_and_installs_them_together() {
    let download = Downloads::serving();
    let recorder = Recorder::default();
    let drivers = SetupDrivers {
        download: &download,
        recorder: &recorder,
    };

    set_up_recorder(drivers).expect("set up");

    assert_eq!(
        download.asked.take(),
        [HLAE_RELEASE_URL, HLAE_ZIP, FFMPEG_ARCHIVE_URL],
        "the release, its portable zip over the installer and the sources, then FFmpeg"
    );
    let installed = recorder.installed.lock().expect("not poisoned").clone();
    assert_eq!(
        installed,
        ["HLAE.exe", "AfxHookSource2.dll", FFMPEG_IN_HLAE],
        "both are installed together"
    );
}

#[test]
fn a_pc_that_cannot_record_downloads_nothing_and_is_told_why() {
    let download = Downloads::serving();
    let recorder = Recorder {
        not_on_windows: true,
        ..Recorder::default()
    };
    let drivers = SetupDrivers {
        download: &download,
        recorder: &recorder,
    };

    let failed = set_up_recorder(drivers).expect_err("this PC can't record");

    assert_eq!(
        failed.problem,
        Problem::ClipsNeedWindows,
        "the user is told clips need Windows"
    );
    assert!(
        download.asked.take().is_empty(),
        "no Windows program is downloaded for a PC that can't run it"
    );
}

#[test]
fn a_failed_download_installs_nothing_and_says_why() {
    let timed_out = Reason::DownloadFailed("timed out".to_owned());
    let download = Downloads::failing_with(Some(FFMPEG_ARCHIVE_URL), timed_out);
    let recorder = Recorder::default();
    let drivers = SetupDrivers {
        download: &download,
        recorder: &recorder,
    };

    let failed = set_up_recorder(drivers).expect_err("the download timed out");

    assert_eq!(
        failed.problem,
        Problem::RecorderSetupFailed,
        "the user is told the setup failed"
    );
    assert!(
        recorder.installed.lock().expect("not poisoned").is_empty(),
        "nothing is installed"
    );
    assert!(
        failed.said.is_some_and(|said| said.contains("timed out")),
        "the download's own reason rides along"
    );
}

fn problem_when_the_release_fails_with(reason: Reason) -> Problem {
    let download = Downloads::failing_with(Some(HLAE_RELEASE_URL), reason);
    let recorder = Recorder::default();
    let drivers = SetupDrivers {
        download: &download,
        recorder: &recorder,
    };
    let failed = set_up_recorder(drivers).expect_err("the first download failed");
    failed.problem
}

#[test]
fn a_refused_or_missing_download_is_not_blamed_on_the_internet() {
    assert_eq!(
        problem_when_the_release_fails_with(Reason::DownloadNotAllowed),
        Problem::DownloadNotAllowed,
        "a server that answers and refuses is said as that, as when GitHub limits a PC's asks"
    );
    assert_eq!(
        problem_when_the_release_fails_with(Reason::DownloadGone),
        Problem::RecorderDownloadUnexpected,
        "an address with no file is one this build knows wrongly, which an update mends"
    );
    assert_eq!(
        problem_when_the_release_fails_with(Reason::DownloadFailed("no answer".to_owned())),
        Problem::RecorderSetupFailed,
        "no answer is still a reason to check the internet"
    );
}

#[test]
fn a_failed_install_says_the_tools_could_not_be_put_in_place_not_to_check_the_internet() {
    let download = Downloads::serving();
    let recorder = Recorder {
        disk_full: true,
        ..Recorder::default()
    };
    let drivers = SetupDrivers {
        download: &download,
        recorder: &recorder,
    };

    let failed = set_up_recorder(drivers).expect_err("the disk is full");

    assert_eq!(
        failed.problem,
        Problem::RecorderNotInstalled,
        "the downloads worked and the install did not"
    );
    assert!(
        failed.said.is_some_and(|said| said.contains("disk full")),
        "the system's own text stays beside the problem"
    );
}
