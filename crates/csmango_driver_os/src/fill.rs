use std::path::{Path, PathBuf};
use std::time::Duration;

use csmango_engine::DriverError;

use crate::pc::{Pc, ThisPc, text};
use crate::recorder::failed;

const LEAST_BAR_SHARE: f64 = 0.02;
/// 16:9, and how far below it a picture counts as narrower.
const WIDE: f64 = 16.0 / 9.0;
const NARROWER_BY: f64 = 0.02;
/// Brightness at or below which `cropdetect` takes a pixel for black, of
/// 255. FFmpeg's own default.
const BLACK_AT: u8 = 24;
/// The encoder the recorder uses, so a filled clip looks the same.
const ENCODER: [&str; 8] = [
    "-c:v", "libx264", "-preset", "fast", "-crf", "18", "-pix_fmt", "yuv420p",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crop {
    pub width: u32,
    pub height: u32,
    pub x: u32,
    pub y: u32,
}

pub fn frame_size_in(ffmpeg_said: &str) -> Option<(u32, u32)> {
    let line = ffmpeg_said
        .lines()
        .find(|line| line.contains("Stream #") && line.contains("Video:"))?;
    line.split([',', ' '])
        .filter_map(|word| {
            let (width, height) = word.split_once('x')?;
            Some((width.parse().ok()?, height.parse().ok()?))
        })
        .find(|&(width, height): &(u32, u32)| width > 0 && height > 0)
}

pub fn crop_in(ffmpeg_said: &str) -> Option<Crop> {
    let last = ffmpeg_said.rsplit("crop=").next()?;
    if !ffmpeg_said.contains("crop=") {
        return None;
    }
    let numbers: Vec<u32> = last
        .split_whitespace()
        .next()?
        .split(':')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    match numbers[..] {
        [width, height, x, y] if width > 0 && height > 0 => Some(Crop {
            width,
            height,
            x,
            y,
        }),
        _ => None,
    }
}

pub fn fill_filter(frame: (u32, u32), crop: Option<Crop>) -> Option<String> {
    let (frame_width, frame_height) = frame;
    let is_bar =
        |kept: u32, whole: u32| f64::from(kept) < f64::from(whole) * (1.0 - LEAST_BAR_SHARE);
    let crop =
        crop.filter(|crop| is_bar(crop.width, frame_width) || is_bar(crop.height, frame_height));
    let (width, height) = crop.map_or(frame, |crop| (crop.width, crop.height));
    let narrower = f64::from(width) / f64::from(height) < WIDE - NARROWER_BY;
    let mut steps = Vec::new();
    if let Some(crop) = crop {
        steps.push(format!(
            "crop={}:{}:{}:{}",
            crop.width, crop.height, crop.x, crop.y
        ));
    }
    if narrower {
        // Even sizes, which yuv420p needs.
        let wide = (f64::from(height) * WIDE / 2.0).round() as u32 * 2;
        steps.push(format!("scale={wide}:{}", height - height % 2));
    }
    if steps.is_empty() {
        return None;
    }
    steps.push("setsar=1".to_owned());
    Some(steps.join(","))
}

/// How long one FFmpeg run over a clip may take. A clip is seconds long
/// and is read faster than it plays, so one still running after this
/// never ends.
const RUN_LIMIT: Duration = Duration::from_secs(300);

pub fn fill_clip(ffmpeg: &Path, clip: &Path) -> Result<u64, DriverError> {
    fill_clip_on(&ThisPc::open(), ffmpeg, clip)
}

fn look_arguments(clip: &Path) -> Vec<String> {
    let detect = format!("cropdetect=limit={BLACK_AT}:round=2:reset=0");
    let words = [
        "-hide_banner",
        "-nostdin",
        "-i",
        &text(clip),
        "-an",
        "-vf",
        &detect,
        "-f",
        "null",
        "-",
    ];
    words.map(str::to_owned).to_vec()
}

fn make_arguments(clip: &Path, filter: &str, filled: &Path) -> Vec<String> {
    let before = [
        "-v",
        "error",
        "-nostdin",
        "-y",
        "-i",
        &text(clip),
        "-an",
        "-vf",
        filter,
    ];
    let words = before.into_iter().chain(ENCODER);
    words.map(str::to_owned).chain([text(filled)]).collect()
}

pub(crate) fn fill_clip_on(pc: &dyn Pc, ffmpeg: &Path, clip: &Path) -> Result<u64, DriverError> {
    let looked = pc
        .ffmpeg((ffmpeg, &look_arguments(clip)), RUN_LIMIT)
        .map_err(|error| failed("running FFmpeg", &error))?;
    let said = looked.said;
    let frame = frame_size_in(&said).ok_or_else(|| failed("reading a clip", &"no video in it"))?;
    let size = |file: &Path| pc.size_of(file).unwrap_or(0);
    let Some(filter) = fill_filter(frame, crop_in(&said)) else {
        return Ok(size(clip));
    };
    let filled = filled_beside(clip);
    let made = pc.ffmpeg((ffmpeg, &make_arguments(clip, &filter, &filled)), RUN_LIMIT);
    let whole = made.as_ref().is_ok_and(|made| made.success) && size(&filled) > 0;
    if !whole {
        pc.remove(&filled);
        let why = made.map_or_else(|why| why, |made| made.said);
        return Err(failed("filling a clip", &why));
    }
    pc.rename(&filled, clip)
        .map_err(|error| failed("keeping a filled clip", &error))?;
    Ok(size(clip))
}

fn filled_beside(clip: &Path) -> PathBuf {
    let mut name = clip.file_stem().unwrap_or_default().to_owned();
    name.push(".filling.mp4");
    clip.with_file_name(name)
}
