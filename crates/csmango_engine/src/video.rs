use std::path::Path;
use std::time::Duration;

use crate::driver::DriverError;

/// Two views side by side are read at this size at most. The player keeps
/// each frame as a JPEG, about 100 KB at this size, so a six-second view
/// holds about 20 MB where raw pixels would take 660 MB.
pub const PLAYER_WIDTH: u32 = 1280;
pub const PLAYER_HEIGHT: u32 = 720;
pub const FULL_PLAYER_WIDTH: u32 = 1920;
pub const FULL_PLAYER_HEIGHT: u32 = 1080;
/// A clip is read at the narrowest of these widths that covers its picture
/// on screen. This far apart, resizing the window seldom has FFmpeg read
/// the clip again, and a frame is at most this much wider than it is drawn.
const PLAYER_WIDTH_STEP: u32 = 160;
const NARROWEST_PLAYER_WIDTH: u32 = 640;
/// FFmpeg's JPEG quality for player frames, 2 (best) to 31.
pub const PLAYER_JPEG_QUALITY: u8 = 3;
/// Read back at this rate whatever the clip was recorded at: enough for
/// a fight at a quarter of its speed.
pub const PLAYER_FRAMES_PER_SECOND: u16 = 30;

/// The width to read a clip at for a picture drawn `drawn` device pixels
/// wide, `widest` at most. A frame larger than its picture costs more to
/// decode and to send to the GPU for nothing the eye gets back.
pub fn player_width(drawn: u32, widest: u32) -> u32 {
    let over = drawn.saturating_sub(NARROWEST_PLAYER_WIDTH);
    let stepped = NARROWEST_PLAYER_WIDTH + over.div_ceil(PLAYER_WIDTH_STEP) * PLAYER_WIDTH_STEP;
    stepped.min(widest)
}

/// Every player frame has the shape of `PLAYER_WIDTH` by `PLAYER_HEIGHT`.
pub fn player_height(width: u32) -> u32 {
    width * PLAYER_HEIGHT / PLAYER_WIDTH
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: FramePixels,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FramePixels {
    Bgra(Vec<u8>),
    Jpeg(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameFormat {
    Bgra,
    Jpeg { quality: u8 },
}

/// Whether the frames go on screen now or are read ahead of a clip that
/// may never be shown. A read ahead gives way to everything else on a busy
/// PC, the clip on screen among it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadFor {
    Now,
    Later,
}

#[derive(Clone, Copy, Debug)]
pub struct VideoAsk<'a> {
    pub file: &'a Path,
    pub width: u32,
    pub height: u32,
    pub frames_per_second: u16,
    pub format: FrameFormat,
    pub read_for: ReadFor,
}

pub trait FrameStream: Send {
    fn next_frame(&mut self) -> Option<VideoFrame>;
}

pub trait VideoDriver: Send + Sync {
    fn open(&self, ask: &VideoAsk<'_>) -> Result<Box<dyn FrameStream>, DriverError>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerSpeed {
    Quarter,
    Half,
    #[default]
    Normal,
}

impl PlayerSpeed {
    fn share(self) -> f64 {
        match self {
            Self::Quarter => 0.25,
            Self::Half => 0.5,
            Self::Normal => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipClock {
    pub frames_per_second: u16,
    pub speed: PlayerSpeed,
    pub playing: bool,
    position: f64,
}

impl ClipClock {
    pub fn new(frames_per_second: u16) -> Self {
        Self {
            frames_per_second,
            speed: PlayerSpeed::Normal,
            playing: false,
            position: 0.0,
        }
    }

    pub fn frame(&self, frames_held: usize) -> usize {
        let last = frames_held.saturating_sub(1);
        (self.position as usize).min(last)
    }

    pub fn advance(&mut self, elapsed: Duration, frames: FramesHeld) {
        if !self.playing {
            return;
        }
        let step = elapsed.as_secs_f64() * f64::from(self.frames_per_second) * self.speed.share();
        let last = frames.held.saturating_sub(1) as f64;
        self.position = (self.position + step).min(last);
        if frames.complete && self.position >= last {
            self.playing = false;
        }
    }

    pub fn toggle(&mut self, frames: FramesHeld) {
        let at_end = frames.complete && self.frame(frames.held) + 1 >= frames.held;
        if at_end && !self.playing {
            self.position = 0.0;
        }
        self.playing = !self.playing;
    }

    pub fn restart(&mut self) {
        self.position = 0.0;
        self.playing = true;
    }

    pub fn step(&mut self, forwards: bool, frames: FramesHeld) {
        self.playing = false;
        let now = self.frame(frames.held) as f64;
        let last = frames.held.saturating_sub(1) as f64;
        self.position = if forwards {
            (now + 1.0).min(last)
        } else {
            (now - 1.0).max(0.0)
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FramesHeld {
    pub held: usize,
    pub complete: bool,
}
