//! Clips read back through FFmpeg: the one HLAE recorded with when the
//! app set it up, or any on the path.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};

use csmango_engine::{DriverError, FrameStream, Reason, VideoAsk, VideoDriver, VideoFrame};

use crate::worker::without_a_console_window;

/// Where FFmpeg sits inside the HLAE folder the app set up.
const FFMPEG_IN_TOOLS: &str = "ffmpeg/bin/ffmpeg.exe";
const FFMPEG_ON_PATH: &str = "ffmpeg";

/// `tools` is the app's HLAE folder, looked in before the path.
pub fn open_video_driver(tools: &Path) -> Box<dyn VideoDriver> {
    Box::new(Ffmpeg {
        program: ffmpeg_in(tools),
    })
}

/// The FFmpeg inside `tools`, the app's HLAE folder, or else the one on
/// the path.
pub(crate) fn ffmpeg_in(tools: &Path) -> PathBuf {
    let set_up = tools.join(FFMPEG_IN_TOOLS);
    if set_up.is_file() {
        set_up
    } else {
        PathBuf::from(FFMPEG_ON_PATH)
    }
}

struct Ffmpeg {
    program: PathBuf,
}

fn failed(what: &str, error: &dyn std::fmt::Display) -> DriverError {
    DriverError {
        reason: Reason::RecorderFailed(format!("{what}: {error}")),
    }
}

/// The picture scaled to fit the size asked, centred on black, at the
/// rate asked.
fn filter(ask: &VideoAsk<'_>) -> String {
    let (width, height) = (ask.width, ask.height);
    format!(
        "scale={width}:{height}:force_original_aspect_ratio=decrease,\
         pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,fps={}",
        ask.frames_per_second
    )
}

impl VideoDriver for Ffmpeg {
    fn open(&self, ask: &VideoAsk<'_>) -> Result<Box<dyn FrameStream>, DriverError> {
        let mut command = Command::new(&self.program);
        command
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(ask.file)
            .args(["-vf", &filter(ask)])
            .args(["-f", "rawvideo", "-pix_fmt", "bgra", "pipe:1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        without_a_console_window(&mut command);
        let mut child = command
            .spawn()
            .map_err(|error| failed("starting FFmpeg", &error))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| failed("reading FFmpeg", &"no output"))?;
        Ok(Box::new(Frames {
            child,
            output,
            width: ask.width,
            height: ask.height,
        }))
    }
}

struct Frames {
    child: Child,
    output: ChildStdout,
    width: u32,
    height: u32,
}

impl FrameStream for Frames {
    fn next_frame(&mut self) -> Option<VideoFrame> {
        let bytes = usize::try_from(self.width * self.height * 4).ok()?;
        let mut bgra = vec![0; bytes];
        self.output.read_exact(&mut bgra).ok()?;
        Some(VideoFrame {
            width: self.width,
            height: self.height,
            bgra,
        })
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        // A clip closed before its end leaves FFmpeg writing to no one.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
