//! Clips read back through FFmpeg: the one HLAE recorded with when the
//! app set it up, or any on the path.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};

use csmango_engine::{
    DriverError, FrameFormat, FramePixels, FrameStream, Reason, VideoAsk, VideoDriver, VideoFrame,
};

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
            .args(output_options(ask.format))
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
            output: BufReader::new(output),
            width: ask.width,
            height: ask.height,
            format: ask.format,
        }))
    }
}

/// What FFmpeg writes to the pipe: raw pixels, or one JPEG after another.
fn output_options(format: FrameFormat) -> Vec<String> {
    match format {
        FrameFormat::Bgra => ["-f", "rawvideo", "-pix_fmt", "bgra", "pipe:1"]
            .map(str::to_owned)
            .to_vec(),
        FrameFormat::Jpeg { quality } => vec![
            "-f".to_owned(),
            "image2pipe".to_owned(),
            "-c:v".to_owned(),
            "mjpeg".to_owned(),
            "-q:v".to_owned(),
            quality.to_string(),
            "pipe:1".to_owned(),
        ],
    }
}

struct Frames {
    child: Child,
    output: BufReader<ChildStdout>,
    width: u32,
    height: u32,
    format: FrameFormat,
}

impl FrameStream for Frames {
    fn next_frame(&mut self) -> Option<VideoFrame> {
        let pixels = match self.format {
            FrameFormat::Bgra => {
                let bytes = usize::try_from(self.width * self.height * 4).ok()?;
                let mut bgra = vec![0; bytes];
                self.output.read_exact(&mut bgra).ok()?;
                FramePixels::Bgra(bgra)
            }
            FrameFormat::Jpeg { .. } => FramePixels::Jpeg(next_jpeg(&mut self.output)?),
        };
        Some(VideoFrame {
            width: self.width,
            height: self.height,
            pixels,
        })
    }
}

/// One JPEG from a stream of them: up to and with its end marker. Inside
/// a JPEG's data a 0xFF byte is always followed by 0x00 or a restart
/// marker, so 0xFF 0xD9 is only ever the end.
pub fn next_jpeg(input: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut jpeg = Vec::new();
    loop {
        let read = input.read_until(0xFF, &mut jpeg).ok()?;
        if read == 0 {
            return None;
        }
        // 0xFF bytes in a row are fill before a marker.
        let mut marker = [0xFF];
        while marker[0] == 0xFF {
            input.read_exact(&mut marker).ok()?;
            jpeg.push(marker[0]);
        }
        if marker[0] == 0xD9 && jpeg.len() > 4 {
            return Some(jpeg);
        }
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        // A clip closed before its end leaves FFmpeg writing to no one.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
