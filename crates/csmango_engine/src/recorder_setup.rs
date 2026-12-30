use std::time::Duration;

use serde::Deserialize;

use crate::driver::{ArchiveFile, ArchiveRequest, DownloadDriver, DriverError, Failed};
use crate::problem::Problem;
use crate::recording::RecorderDriver;
use crate::types::Bytes;

pub const HLAE_RELEASE_URL: &str =
    "https://api.github.com/repos/advancedfx/advancedfx/releases/latest";
pub const FFMPEG_ARCHIVE_URL: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
pub const HLAE_PROGRAM: &str = "HLAE.exe";
pub const FFMPEG_IN_HLAE: &str = "ffmpeg/bin/ffmpeg.exe";

const RELEASE_LIMIT: Bytes = Bytes(Bytes::MEGABYTE);
const HLAE_LIMIT: Bytes = Bytes(400 * Bytes::MEGABYTE);
const FFMPEG_LIMIT: Bytes = Bytes(800 * Bytes::MEGABYTE);
const RELEASE_TIME: Duration = Duration::from_secs(30);
/// Long enough for FFmpeg's archive on a slow line: a download that hangs
/// ends at its first quiet minute, not at this.
const ARCHIVE_TIME: Duration = Duration::from_secs(2 * 60 * 60);

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

pub fn hlae_archive_url(release: &[u8]) -> Option<String> {
    let release: Release = serde_json::from_slice(release).ok()?;
    let portable = |asset: &&Asset| {
        let name = asset.name.to_lowercase();
        let other = ["setup", "source", "symbols", "pdb"]
            .iter()
            .any(|word| name.contains(word));
        name.starts_with("hlae") && name.ends_with(".zip") && !other
    };
    let asset = release.assets.iter().find(portable)?;
    Some(asset.browser_download_url.clone())
}

pub fn hlae_files(files: Vec<ArchiveFile>) -> Option<Vec<ArchiveFile>> {
    let program = files.iter().find(|file| {
        let name = file
            .name
            .rsplit('/')
            .next()
            .expect("splitting gives at least one part");
        name.eq_ignore_ascii_case(HLAE_PROGRAM)
    })?;
    let folder = program.name.len() - HLAE_PROGRAM.len();
    let prefix = program.name[..folder].to_owned();
    let inside = files.into_iter().filter_map(|file| {
        let name = file.name.strip_prefix(&prefix)?.to_owned();
        (!name.is_empty()).then_some(ArchiveFile {
            name,
            contents: file.contents,
        })
    });
    Some(inside.collect())
}

pub fn ffmpeg_file(files: Vec<ArchiveFile>) -> Option<ArchiveFile> {
    let program = files
        .into_iter()
        .find(|file| file.name.to_lowercase().ends_with("bin/ffmpeg.exe"))?;
    Some(ArchiveFile {
        name: FFMPEG_IN_HLAE.to_owned(),
        contents: program.contents,
    })
}

#[derive(Clone, Copy)]
pub struct SetupDrivers<'a> {
    pub download: &'a dyn DownloadDriver,
    pub recorder: &'a dyn RecorderDriver,
}

pub fn set_up_recorder(drivers: SetupDrivers<'_>) -> Result<(), Failed> {
    // A PC that can't record is told so before 1 GB of Windows programs
    // is downloaded for it.
    drivers.recorder.facts()?;
    let release = drivers
        .download
        .file(request(HLAE_RELEASE_URL, RELEASE_LIMIT, RELEASE_TIME))
        .map_err(not_downloaded)?;
    let hlae_url = hlae_archive_url(&release).ok_or(Problem::RecorderDownloadUnexpected)?;
    let hlae = drivers
        .download
        .archive(request(&hlae_url, HLAE_LIMIT, ARCHIVE_TIME))
        .map_err(not_downloaded)?;
    let mut tools = hlae_files(hlae).ok_or(Problem::RecorderDownloadUnexpected)?;
    let ffmpeg = drivers
        .download
        .archive(request(FFMPEG_ARCHIVE_URL, FFMPEG_LIMIT, ARCHIVE_TIME))
        .map_err(not_downloaded)?;
    tools.push(ffmpeg_file(ffmpeg).ok_or(Problem::RecorderDownloadUnexpected)?);
    drivers.recorder.install(&tools).map_err(|error| Failed {
        problem: Problem::RecorderNotInstalled,
        said: Failed::from(error).said,
    })
}

/// What a download that failed means for the setup. An address with no
/// file is one this build knows wrongly, which an update mends, and a
/// refusal is no reason to check the internet.
fn not_downloaded(error: DriverError) -> Failed {
    let failed = Failed::from(error);
    Failed {
        problem: setup_problem(&failed.problem),
        said: failed.said,
    }
}

fn setup_problem(download: &Problem) -> Problem {
    if *download == Problem::DownloadGone {
        return Problem::RecorderDownloadUnexpected;
    }
    if *download == Problem::DownloadNotAllowed {
        return Problem::DownloadNotAllowed;
    }
    Problem::RecorderSetupFailed
}

fn request(url: &str, limit: Bytes, time_limit: Duration) -> ArchiveRequest<'_> {
    ArchiveRequest {
        url,
        limit,
        time_limit,
    }
}
