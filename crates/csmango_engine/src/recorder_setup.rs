//! Setting the recorder up with one click: HLAE, which starts CS2 with
//! the hook that records, and FFmpeg, which HLAE encodes clips with, are
//! downloaded and put in the app's own folder. Nothing is installed
//! system-wide and nothing asks for an administrator.

use std::time::Duration;

use serde::Deserialize;

use crate::driver::{ArchiveFile, ArchiveRequest, DownloadDriver, problem_from};
use crate::problem::Problem;
use crate::recording::RecorderDriver;
use crate::types::Bytes;

/// HLAE's newest release, as GitHub describes it.
pub const HLAE_RELEASE_URL: &str =
    "https://api.github.com/repos/advancedfx/advancedfx/releases/latest";
/// A Windows build of FFmpeg with every encoder HLAE may ask for, from
/// the builds FFmpeg's own site points Windows users to.
pub const FFMPEG_ARCHIVE_URL: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
/// HLAE's program, which marks the folder the rest of its files sit in.
pub const HLAE_PROGRAM: &str = "HLAE.exe";
/// Where HLAE looks for FFmpeg, from its own folder.
pub const FFMPEG_IN_HLAE: &str = "ffmpeg/bin/ffmpeg.exe";

const MEGABYTE: u64 = Bytes::MEGABYTE;
const RELEASE_LIMIT: Bytes = Bytes(MEGABYTE);
/// HLAE's archive is tens of megabytes, FFmpeg's a couple of hundred.
const HLAE_LIMIT: Bytes = Bytes(400 * MEGABYTE);
const FFMPEG_LIMIT: Bytes = Bytes(800 * MEGABYTE);
const RELEASE_TIME: Duration = Duration::from_secs(30);
/// Long enough for FFmpeg's archive on a slow line, short enough to end a
/// download that hangs.
const ARCHIVE_TIME: Duration = Duration::from_secs(30 * 60);

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// The address of HLAE's portable archive in a release's description:
/// the zip named after HLAE, not its installer or its sources.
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

/// HLAE's files, named from the folder `HLAE.exe` is in. An archive may
/// hold that folder or its contents; files outside it are left out.
pub fn hlae_files(files: Vec<ArchiveFile>) -> Option<Vec<ArchiveFile>> {
    let program = files.iter().find(|file| {
        let name = file.name.rsplit('/').next().unwrap_or(&file.name);
        name.eq_ignore_ascii_case(HLAE_PROGRAM)
    })?;
    let folder = program.name.len() - HLAE_PROGRAM.len();
    let prefix = program.name.get(..folder)?.to_owned();
    let inside = files.into_iter().filter_map(|file| {
        let name = file.name.strip_prefix(&prefix)?.to_owned();
        (!name.is_empty()).then_some(ArchiveFile {
            name,
            contents: file.contents,
        })
    });
    Some(inside.collect())
}

/// FFmpeg's program out of its archive, named where HLAE looks for it.
pub fn ffmpeg_file(files: Vec<ArchiveFile>) -> Option<ArchiveFile> {
    let program = files
        .into_iter()
        .find(|file| file.name.to_lowercase().ends_with("bin/ffmpeg.exe"))?;
    Some(ArchiveFile {
        name: FFMPEG_IN_HLAE.to_owned(),
        contents: program.contents,
    })
}

/// What setting the recorder up uses.
#[derive(Clone, Copy)]
pub struct SetupDrivers<'a> {
    pub download: &'a dyn DownloadDriver,
    pub recorder: &'a dyn RecorderDriver,
}

/// Downloads HLAE and FFmpeg and hands them to the recorder to keep. It
/// takes minutes on a slow line, so it runs off the window's thread.
pub fn set_up_recorder(
    drivers: SetupDrivers<'_>,
    diagnostics: &mut Vec<String>,
) -> Result<(), Problem> {
    let mut failed = |error| {
        problem_from(error, diagnostics);
        Problem::RecorderSetupFailed
    };
    let release = drivers
        .download
        .file(request(HLAE_RELEASE_URL, RELEASE_LIMIT, RELEASE_TIME))
        .map_err(&mut failed)?;
    let hlae_url = hlae_archive_url(&release).ok_or(Problem::RecorderSetupFailed)?;
    let hlae = drivers
        .download
        .archive(request(&hlae_url, HLAE_LIMIT, ARCHIVE_TIME))
        .map_err(&mut failed)?;
    let mut tools = hlae_files(hlae).ok_or(Problem::RecorderSetupFailed)?;
    let ffmpeg = drivers
        .download
        .archive(request(FFMPEG_ARCHIVE_URL, FFMPEG_LIMIT, ARCHIVE_TIME))
        .map_err(&mut failed)?;
    tools.push(ffmpeg_file(ffmpeg).ok_or(Problem::RecorderSetupFailed)?);
    drivers.recorder.install(&tools).map_err(failed)
}

fn request(url: &str, limit: Bytes, time_limit: Duration) -> ArchiveRequest<'_> {
    ArchiveRequest {
        url,
        limit,
        time_limit,
    }
}
