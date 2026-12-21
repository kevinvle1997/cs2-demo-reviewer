use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use csmango_engine::{DriverError, Reason};

use crate::worker::without_a_console_window;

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

fn failed(what: &str, error: &dyn std::fmt::Display) -> DriverError {
    DriverError {
        reason: Reason::RecorderFailed(format!("{what}: {error}")),
    }
}

pub fn fill_clip(ffmpeg: &Path, clip: &Path) -> Result<u64, DriverError> {
    let mut looking = Command::new(ffmpeg);
    looking
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(clip)
        .args(["-an", "-vf"])
        .arg(format!("cropdetect=limit={BLACK_AT}:round=2:reset=0"))
        .args(["-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    without_a_console_window(&mut looking);
    let looked = looking
        .output()
        .map_err(|error| failed("starting FFmpeg", &error))?;
    let said = String::from_utf8_lossy(&looked.stderr);
    let frame = frame_size_in(&said).ok_or_else(|| failed("reading a clip", &"no video in it"))?;
    let size = |file: &Path| fs::metadata(file).map(|meta| meta.len()).unwrap_or(0);
    let Some(filter) = fill_filter(frame, crop_in(&said)) else {
        return Ok(size(clip));
    };
    let filled = filled_beside(clip);
    let mut making = Command::new(ffmpeg);
    making
        .args(["-v", "error", "-nostdin", "-y", "-i"])
        .arg(clip)
        .args(["-an", "-vf", &filter])
        .args(ENCODER)
        .arg(&filled)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    without_a_console_window(&mut making);
    let made = making
        .status()
        .map_err(|error| failed("starting FFmpeg", &error))?;
    if !made.success() || size(&filled) == 0 {
        let _ = fs::remove_file(&filled);
        return Err(failed("filling a clip", &made));
    }
    fs::rename(&filled, clip).map_err(|error| failed("keeping a filled clip", &error))?;
    Ok(size(clip))
}

fn filled_beside(clip: &Path) -> PathBuf {
    let mut name = clip.file_stem().unwrap_or_default().to_owned();
    name.push(".filling.mp4");
    clip.with_file_name(name)
}
