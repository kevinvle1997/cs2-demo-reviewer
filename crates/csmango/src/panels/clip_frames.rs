use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use csmango_driver_os::open_video_driver;
use csmango_engine::{
    FrameFormat, FramePixels, PLAYER_FRAMES_PER_SECOND, PLAYER_JPEG_QUALITY, ReadFor, TimeTaken,
    Timed, VideoAsk,
};
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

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
    /// When a view on screen was asked for, until its first frame came.
    /// A view read ahead waits for N, so its wait says nothing.
    waiting_since: Option<Instant>,
    waited: Option<Duration>,
}

/// What one FFmpeg is started to read.
struct ReadAsk {
    file: PathBuf,
    tools: PathBuf,
    size: FrameSize,
    read_for: ReadFor,
}

impl Reading {
    /// Reads a view that is on screen, or about to be.
    pub(crate) fn start(file: PathBuf, tools: &Path, size: FrameSize) -> Self {
        Self::begin(ReadAsk {
            file,
            tools: tools.to_owned(),
            size,
            read_for: ReadFor::Now,
        })
    }

    /// Reads a view of the next clip while this one plays. Its FFmpeg
    /// gives way to the one that reads the clip on screen.
    pub(crate) fn start_ahead(file: PathBuf, tools: &Path, size: FrameSize) -> Self {
        Self::begin(ReadAsk {
            file,
            tools: tools.to_owned(),
            size,
            read_for: ReadFor::Later,
        })
    }

    fn begin(ask: ReadAsk) -> Self {
        let (sent, incoming) = channel();
        let (file, size) = (ask.file.clone(), ask.size);
        let waiting_since = match ask.read_for {
            ReadFor::Now => Some(Instant::now()),
            ReadFor::Later => None,
        };
        let thread = std::thread::Builder::new()
            .name("clip reader".to_owned())
            .spawn(move || read_frames(&ask, &sent));
        // A thread that cannot start drops its sender: the clip reads as
        // empty and the player says it could not be read.
        drop(thread);
        Self {
            file,
            size,
            frames: Vec::new(),
            incoming: Some(incoming),
            waiting_since,
            waited: None,
        }
    }

    /// How long the first frame took to come, once.
    pub(crate) fn take_first_frame_wait(&mut self) -> Option<TimeTaken> {
        self.waited.take().map(|took| TimeTaken {
            what: Timed::ClipFirstFrame,
            of: size_name(self.size),
            took,
        })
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
                Ok(frame) => {
                    if let Some(since) = self.waiting_since.take() {
                        self.waited = Some(since.elapsed());
                    }
                    self.frames.push(frame);
                }
                Err(TryRecvError::Empty) => return !had_frames && !self.frames.is_empty(),
                Err(TryRecvError::Disconnected) => {
                    self.incoming = None;
                    return true;
                }
            }
        }
    }
}

fn read_frames(read: &ReadAsk, sent: &Sender<Jpeg>) {
    let ask = VideoAsk {
        file: &read.file,
        width: read.size.width,
        height: read.size.height,
        frames_per_second: PLAYER_FRAMES_PER_SECOND,
        format: FrameFormat::Jpeg {
            quality: PLAYER_JPEG_QUALITY,
        },
        read_for: read.read_for,
    };
    let Ok(mut stream) = open_video_driver(&read.tools).open(&ask) else {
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

/// A size's name on a log line, by its height.
fn size_name(size: FrameSize) -> &'static str {
    const SMALL: u32 = 480;
    const MEDIUM: u32 = 720;
    if size.height <= SMALL {
        return "480p or less";
    }
    if size.height <= MEDIUM {
        return "720p";
    }
    "above 720p"
}

pub(crate) struct Decoded {
    pub(crate) jpeg: Jpeg,
    /// `None` when the frame would not decode: it is not asked for again.
    pub(crate) image: Option<Arc<RenderImage>>,
    pub(crate) took: TimeTaken,
}

impl Decoded {
    pub(crate) fn is_of(&self, jpeg: &Jpeg) -> bool {
        Arc::ptr_eq(&self.jpeg, jpeg)
    }
}

/// A JPEG frame as a picture GPUI draws. The decoder writes blue, green,
/// red, alpha, the order GPUI keeps pixels in, so the frame is written
/// once: by way of GPUI's own image reader it was copied, decoded to
/// three bytes a pixel, widened to four and then swapped in place, which
/// took a sixth longer at 1920 by 1080.
fn picture_of(jpeg: &[u8]) -> Option<Arc<RenderImage>> {
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::BGRA);
    let mut decoder = JpegDecoder::new_with_options(Cursor::new(jpeg), options);
    let pixels = decoder.decode().ok()?;
    let (width, height) = decoder.dimensions()?;
    let image = RgbaImage::from_raw(
        u32::try_from(width).ok()?,
        u32::try_from(height).ok()?,
        pixels,
    )?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(image)])))
}

/// Turns JPEG frames into pictures on a thread of its own: a full-size
/// frame takes 5 to 30 ms, which on the window's thread held up every
/// frame drawn while a clip played.
pub(crate) struct Decoder {
    asks: Sender<Vec<Jpeg>>,
    decoded: Receiver<Decoded>,
}

impl Decoder {
    pub(crate) fn start() -> Self {
        let (asks, asked) = channel();
        let (sent, decoded) = channel();
        let thread = std::thread::Builder::new()
            .name("clip decoder".to_owned())
            .spawn(move || decode_asked(&asked, &sent));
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

fn decode_asked(asked: &Receiver<Vec<Jpeg>>, sent: &Sender<Decoded>) {
    while let Ok(mut frames) = asked.recv() {
        if let Some(newest) = asked.try_iter().last() {
            frames = newest;
        }
        for jpeg in frames {
            let started = Instant::now();
            let image = picture_of(&jpeg);
            let took = TimeTaken {
                what: Timed::ClipDecode,
                of: image.as_ref().map_or("", |image| {
                    let size = image.size(0);
                    size_name(FrameSize {
                        width: u32::try_from(size.width.0).unwrap_or(0),
                        height: u32::try_from(size.height.0).unwrap_or(0),
                    })
                }),
                took: started.elapsed(),
            };
            if sent.send(Decoded { jpeg, image, took }).is_err() {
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
            waiting_since: None,
            waited: None,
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

    #[test]
    fn a_jpeg_frame_becomes_a_picture_in_the_order_gpui_keeps_pixels() {
        let red = image::RgbImage::from_pixel(16, 8, image::Rgb([255, 0, 0]));
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
            .encode_image(&red)
            .expect("a red frame encodes");

        let picture = picture_of(&jpeg).expect("the frame decodes");

        let pixels = picture.as_bytes(0).expect("one frame");
        assert_eq!(pixels.len(), 16 * 8 * 4);
        let [blue, green, red, alpha] = pixels[..4] else {
            panic!("four bytes a pixel");
        };
        assert!(blue < 10 && green < 10 && red > 245, "blue, green, red");
        assert_eq!(alpha, 255);
    }

    #[test]
    fn bytes_that_are_no_jpeg_give_no_picture() {
        assert!(picture_of(b"not a frame").is_none());
    }
}
