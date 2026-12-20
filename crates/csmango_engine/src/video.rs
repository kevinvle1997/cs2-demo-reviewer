//! Clips played inside the app: a recorded MP4 read back as small frames
//! of raw pixels, and the clock that says which frame is on show.

use std::path::Path;
use std::time::Duration;

use crate::driver::DriverError;

/// Frames are read this small: two views side by side fit the Clips
/// screen, and a clip's frames fit in memory.
pub const PLAYER_WIDTH: u32 = 384;
pub const PLAYER_HEIGHT: u32 = 216;
/// Full screen shows one view at a time, read again this large: sharper,
/// while both views' frames of a six-second clip still fit in about
/// 330 MB.
pub const FULL_PLAYER_WIDTH: u32 = 640;
pub const FULL_PLAYER_HEIGHT: u32 = 360;
/// Read back at this rate whatever the clip was recorded at: enough for
/// a fight at a quarter of its speed.
pub const PLAYER_FRAMES_PER_SECOND: u16 = 30;

/// One frame, as blue, green, red and alpha bytes, row by row from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Which clip to read, and the size and rate to read it at.
#[derive(Clone, Copy, Debug)]
pub struct VideoAsk<'a> {
    pub file: &'a Path,
    pub width: u32,
    pub height: u32,
    pub frames_per_second: u16,
}

/// A clip being read, one frame at a time. `Send`, so it is read on a
/// thread of its own.
pub trait FrameStream: Send {
    /// `None` at the end of the clip, or when it cannot be read further.
    fn next_frame(&mut self) -> Option<VideoFrame>;
}

/// The seam for the program that decodes clips.
pub trait VideoDriver: Send + Sync {
    fn open(&self, ask: &VideoAsk<'_>) -> Result<Box<dyn FrameStream>, DriverError>;
}

/// How fast a clip plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

/// Where a clip is in its playing: which frame, whether it plays, and how
/// fast. Plain state, so a frame may ask it anything.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipClock {
    pub frames_per_second: u16,
    pub speed: PlayerSpeed,
    pub playing: bool,
    /// In frames, with the part of a frame played so far.
    position: f64,
}

impl ClipClock {
    /// Paused on the first frame.
    pub fn new(frames_per_second: u16) -> Self {
        Self {
            frames_per_second,
            speed: PlayerSpeed::Normal,
            playing: false,
            position: 0.0,
        }
    }

    /// The frame on show, never past the last one read so far.
    pub fn frame(&self, frames_held: usize) -> usize {
        let last = frames_held.saturating_sub(1);
        (self.position as usize).min(last)
    }

    /// Moves the clock on. At the end of a clip whose frames are all read
    /// it stops on the last frame; while frames are still arriving it
    /// waits on the last one held.
    pub fn advance(&mut self, elapsed: Duration, frames: FramesHeld) {
        if !self.playing {
            return;
        }
        let step = elapsed.as_secs_f64() * f64::from(self.frames_per_second) * self.speed.share();
        let last = frames.held.saturating_sub(1) as f64;
        self.position = (self.position + step).min(last.max(0.0));
        if frames.complete && self.position >= last {
            self.playing = false;
        }
    }

    /// Plays, or pauses. Playing a clip that has ended starts it again.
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

    /// One frame back or on, paused.
    pub fn step(&mut self, forwards: bool, frames: FramesHeld) {
        self.playing = false;
        let now = self.frame(frames.held) as f64;
        let last = frames.held.saturating_sub(1) as f64;
        self.position = if forwards {
            (now + 1.0).min(last.max(0.0))
        } else {
            (now - 1.0).max(0.0)
        };
    }
}

/// How many frames of a clip are read, and whether that is all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FramesHeld {
    pub held: usize,
    pub complete: bool,
}
