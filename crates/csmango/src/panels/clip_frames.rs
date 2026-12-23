use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use csmango_driver_os::open_video_driver;
use csmango_engine::{
    FrameFormat, FramePixels, PLAYER_FRAMES_PER_SECOND, PLAYER_JPEG_QUALITY, VideoAsk,
};
use gpui_kit::{Image, ImageFormat, RenderImage, SvgRenderer};

/// One frame as FFmpeg sent it. The same frame is the same allocation, so
/// `Arc::ptr_eq` tells frames apart without numbering them.
pub(crate) type Jpeg = Arc<[u8]>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameSize {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// One view of a clip at one size, read by an FFmpeg of its own. Dropping
/// it stops that FFmpeg.
pub(crate) struct Reading {
    file: PathBuf,
    size: FrameSize,
    frames: Vec<Jpeg>,
    incoming: Option<Receiver<Jpeg>>,
}

impl Reading {
    pub(crate) fn start(file: PathBuf, tools: &Path, size: FrameSize) -> Self {
        let (sent, incoming) = channel();
        let (read_file, tools) = (file.clone(), tools.to_owned());
        let thread = std::thread::Builder::new()
            .name("clip reader".to_owned())
            .spawn(move || read_frames(&read_file, &tools, size, &sent));
        // A thread that cannot start drops its sender: the clip reads as
        // empty and the player says it could not be read.
        drop(thread);
        Self {
            file,
            size,
            frames: Vec::new(),
            incoming: Some(incoming),
        }
    }

    pub(crate) fn is_of(&self, file: &Path, size: FrameSize) -> bool {
        self.file == file && self.size == size
    }

    pub(crate) fn size(&self) -> FrameSize {
        self.size
    }

    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    pub(crate) fn frames(&self) -> &[Jpeg] {
        &self.frames
    }

    pub(crate) fn is_complete(&self) -> bool {
        self.incoming.is_none()
    }

    /// Takes the frames FFmpeg sent since the last call. True when the
    /// first frame or the end came in, which the screen shows.
    pub(crate) fn take_arrived(&mut self) -> bool {
        let Some(incoming) = &self.incoming else {
            return false;
        };
        let had_frames = !self.frames.is_empty();
        loop {
            match incoming.try_recv() {
                Ok(frame) => self.frames.push(frame),
                Err(TryRecvError::Empty) => return !had_frames && !self.frames.is_empty(),
                Err(TryRecvError::Disconnected) => {
                    self.incoming = None;
                    return true;
                }
            }
        }
    }
}

fn read_frames(file: &Path, tools: &Path, size: FrameSize, sent: &Sender<Jpeg>) {
    let ask = VideoAsk {
        file,
        width: size.width,
        height: size.height,
        frames_per_second: PLAYER_FRAMES_PER_SECOND,
        format: FrameFormat::Jpeg {
            quality: PLAYER_JPEG_QUALITY,
        },
    };
    let Ok(mut stream) = open_video_driver(tools).open(&ask) else {
        return;
    };
    while let Some(frame) = stream.next_frame() {
        let jpeg = match frame.pixels {
            FramePixels::Jpeg(jpeg) => jpeg,
            FramePixels::Bgra(_) => unreachable!("the player asks FFmpeg for JPEG frames"),
        };
        if sent.send(jpeg.into()).is_err() {
            return;
        }
    }
}

pub(crate) struct Decoded {
    pub(crate) jpeg: Jpeg,
    /// `None` when the frame would not decode: it is not asked for again.
    pub(crate) image: Option<Arc<RenderImage>>,
}

impl Decoded {
    pub(crate) fn is_of(&self, jpeg: &Jpeg) -> bool {
        Arc::ptr_eq(&self.jpeg, jpeg)
    }
}

/// Turns JPEG frames into pictures on a thread of its own: a full-size
/// frame takes 5 to 30 ms, which on the window's thread held up every
/// frame drawn while a clip played.
pub(crate) struct Decoder {
    asks: Sender<Vec<Jpeg>>,
    decoded: Receiver<Decoded>,
}

impl Decoder {
    pub(crate) fn start(svg_renderer: SvgRenderer) -> Self {
        let (asks, asked) = channel();
        let (sent, decoded) = channel();
        let thread = std::thread::Builder::new()
            .name("clip decoder".to_owned())
            .spawn(move || decode_asked(&asked, &sent, &svg_renderer));
        // Without the thread, no frame comes back and the player says
        // "Loading clip…", as it did before any frame was read.
        drop(thread);
        Self { asks, decoded }
    }

    /// Replaces what was asked before: only the newest ask is decoded.
    pub(crate) fn ask(&self, frames: Vec<Jpeg>) {
        self.asks.send(frames).ok();
    }

    pub(crate) fn take_decoded(&self) -> Vec<Decoded> {
        self.decoded.try_iter().collect()
    }
}

fn decode_asked(asked: &Receiver<Vec<Jpeg>>, sent: &Sender<Decoded>, svg_renderer: &SvgRenderer) {
    while let Ok(mut frames) = asked.recv() {
        if let Some(newest) = asked.try_iter().last() {
            frames = newest;
        }
        for jpeg in frames {
            let image = Image::from_bytes(ImageFormat::Jpeg, jpeg.to_vec())
                .to_image_data(svg_renderer.clone())
                .ok();
            if sent.send(Decoded { jpeg, image }).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading_fed_by_hand() -> (Reading, Sender<Jpeg>) {
        let (sent, incoming) = channel();
        let reading = Reading {
            file: PathBuf::from("clip.mp4"),
            size: FrameSize {
                width: 1280,
                height: 720,
            },
            frames: Vec::new(),
            incoming: Some(incoming),
        };
        (reading, sent)
    }

    #[test]
    fn the_first_frame_and_the_end_are_news_and_the_frames_between_are_not() {
        let (mut reading, sent) = reading_fed_by_hand();
        assert!(!reading.take_arrived());
        sent.send(Jpeg::from(vec![1_u8]))
            .expect("the reading is open");
        sent.send(Jpeg::from(vec![2_u8]))
            .expect("the reading is open");
        assert!(reading.take_arrived());
        sent.send(Jpeg::from(vec![3_u8]))
            .expect("the reading is open");
        assert!(!reading.take_arrived());
        assert_eq!(reading.frames().len(), 3);
        assert!(!reading.is_complete());
        drop(sent);
        assert!(reading.take_arrived());
        assert!(reading.is_complete());
        assert!(!reading.take_arrived());
    }

    #[test]
    fn a_reading_is_of_one_file_at_one_size() {
        let (reading, _sent) = reading_fed_by_hand();
        let side_by_side = FrameSize {
            width: 1280,
            height: 720,
        };
        let full = FrameSize {
            width: 1920,
            height: 1080,
        };
        assert!(reading.is_of(Path::new("clip.mp4"), side_by_side));
        assert!(!reading.is_of(Path::new("clip.mp4"), full));
        assert!(!reading.is_of(Path::new("other.mp4"), side_by_side));
    }
}
