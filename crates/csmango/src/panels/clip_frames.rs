use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use csmango_engine::{
    FrameFormat, FramePixels, PLAYER_FRAMES_PER_SECOND, PLAYER_JPEG_QUALITY, Problem, ReadFor,
    TimeTaken, Timed, VideoAsk, VideoDriver,
};
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// What reads a clip's frames: FFmpeg, or a stand-in for it in a test.
pub(crate) type Video = Arc<dyn VideoDriver>;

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
    incoming: Option<Receiver<Result<Jpeg, Problem>>>,
    /// Why FFmpeg could not start, said where the view would be.
    not_read: Option<Problem>,
    /// When a view on screen was asked for, until its first frame came.
    /// A view read ahead waits for N, so its wait says nothing.
    waiting_since: Option<Instant>,
    waited: Option<Duration>,
}

struct ReadAsk {
    file: PathBuf,
    video: Video,
    size: FrameSize,
    read_for: ReadFor,
}

impl Reading {
    pub(crate) fn start(file: PathBuf, video: &Video, size: FrameSize, read_for: ReadFor) -> Self {
        let ask = ReadAsk {
            file,
            video: video.clone(),
            size,
            read_for,
        };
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
            not_read: None,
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

    pub(crate) fn not_read(&self) -> Option<&Problem> {
        self.not_read.as_ref()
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
                Ok(Ok(frame)) => {
                    if let Some(since) = self.waiting_since.take() {
                        self.waited = Some(since.elapsed());
                    }
                    self.frames.push(frame);
                }
                Ok(Err(problem)) => self.not_read = Some(problem),
                Err(TryRecvError::Empty) => return !had_frames && !self.frames.is_empty(),
                Err(TryRecvError::Disconnected) => {
                    self.incoming = None;
                    return true;
                }
            }
        }
    }
}

fn read_frames(read: &ReadAsk, sent: &Sender<Result<Jpeg, Problem>>) {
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
    let mut stream = match read.video.open(&ask) {
        Ok(stream) => stream,
        Err(error) => {
            let _ = sent.send(Err(Problem::from(error)));
            return;
        }
    };
    while let Some(frame) = stream.next_frame() {
        let jpeg = match frame.pixels {
            FramePixels::Jpeg(jpeg) => jpeg,
            FramePixels::Bgra(_) => unreachable!("the player asks FFmpeg for JPEG frames"),
        };
        if sent.send(Ok(jpeg.into())).is_err() {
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

/// Stand-ins for FFmpeg, so that a player is tested with no FFmpeg on the
/// PC and no clip on the disk.
#[cfg(test)]
pub(crate) mod stand_ins {
    use std::sync::mpsc::Sender;
    use std::time::Duration;

    use csmango_engine::{
        DriverError, FramePixels, FrameStream, Reason, VideoAsk, VideoDriver, VideoFrame,
    };

    /// An FFmpeg that sends frames for as long as it is read, and says
    /// when its reader has let go of it.
    pub(crate) struct Endless {
        pub(crate) let_go: Sender<()>,
    }

    struct EndlessFrames {
        let_go: Sender<()>,
    }

    impl VideoDriver for Endless {
        fn open(&self, _: &VideoAsk<'_>) -> Result<Box<dyn FrameStream>, DriverError> {
            Ok(Box::new(EndlessFrames {
                let_go: self.let_go.clone(),
            }))
        }
    }

    impl FrameStream for EndlessFrames {
        fn next_frame(&mut self) -> Option<VideoFrame> {
            std::thread::sleep(Duration::from_millis(1));
            Some(VideoFrame {
                width: 1,
                height: 1,
                pixels: FramePixels::Jpeg(vec![0]),
            })
        }
    }

    impl Drop for EndlessFrames {
        fn drop(&mut self) {
            let _ = self.let_go.send(());
        }
    }

    /// A PC where recording was never set up: there is no FFmpeg to start.
    pub(crate) struct NoFfmpeg;

    impl VideoDriver for NoFfmpeg {
        fn open(&self, _: &VideoAsk<'_>) -> Result<Box<dyn FrameStream>, DriverError> {
            Err(DriverError {
                reason: Reason::RecorderNotFound,
            })
        }
    }

    /// An FFmpeg that starts and finds no frame: the file is gone, cut
    /// short or no video.
    pub(crate) struct NoFrames;

    struct Ended;

    impl VideoDriver for NoFrames {
        fn open(&self, _: &VideoAsk<'_>) -> Result<Box<dyn FrameStream>, DriverError> {
            Ok(Box::new(Ended))
        }
    }

    impl FrameStream for Ended {
        fn next_frame(&mut self) -> Option<VideoFrame> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::stand_ins::{Endless, NoFfmpeg, NoFrames};
    use super::*;

    /// A reader thread that has not done this by now never will.
    const SOON: Duration = Duration::from_secs(10);
    const SIZE: FrameSize = FrameSize {
        width: 1280,
        height: 720,
    };

    fn read_with(video: Video) -> Reading {
        Reading::start(PathBuf::from("clip.mp4"), &video, SIZE, ReadFor::Now)
    }

    /// Takes what the reader sent until the reading is as asked.
    fn wait_until(reading: &mut Reading, is_so: impl Fn(&Reading) -> bool) {
        let started = Instant::now();
        while !is_so(reading) {
            assert!(started.elapsed() < SOON, "the reader thread got nowhere");
            std::thread::sleep(Duration::from_millis(1));
            reading.take_arrived();
        }
    }

    #[test]
    fn a_reading_that_is_let_go_stops_its_ffmpeg_within_a_frame() {
        let (let_go, was_let_go) = channel();
        let mut reading = read_with(Arc::new(Endless { let_go }));
        wait_until(&mut reading, |reading| reading.frames().len() >= 5);
        assert!(
            was_let_go.try_recv().is_err(),
            "FFmpeg is read for as long as its view is there"
        );

        drop(reading);

        assert!(
            was_let_go.recv_timeout(SOON).is_ok(),
            "a view that is closed stops the FFmpeg that read for it"
        );
    }

    #[test]
    fn with_no_ffmpeg_to_start_the_reading_ends_and_keeps_why() {
        let mut reading = read_with(Arc::new(NoFfmpeg));
        wait_until(&mut reading, Reading::is_complete);

        assert!(reading.frames().is_empty(), "no frame was read");
        assert_eq!(
            reading.not_read(),
            Some(&Problem::RecorderNotFound),
            "the player can say that recording is not set up"
        );
    }

    #[test]
    fn a_file_with_no_frame_in_it_ends_the_reading_with_nothing_wrong_with_ffmpeg() {
        let mut reading = read_with(Arc::new(NoFrames));
        wait_until(&mut reading, Reading::is_complete);

        assert!(reading.frames().is_empty(), "no frame was read");
        assert_eq!(
            reading.not_read(),
            None,
            "FFmpeg started, so the clip is what cannot be read"
        );
    }

    fn reading_fed_by_hand() -> (Reading, Sender<Result<Jpeg, Problem>>) {
        let (sent, incoming) = channel();
        let reading = Reading {
            file: PathBuf::from("clip.mp4"),
            size: SIZE,
            frames: Vec::new(),
            incoming: Some(incoming),
            not_read: None,
            waiting_since: None,
            waited: None,
        };
        (reading, sent)
    }

    fn frame(byte: u8) -> Result<Jpeg, Problem> {
        Ok(Jpeg::from(vec![byte]))
    }

    #[test]
    fn the_first_frame_and_the_end_are_news_and_the_frames_between_are_not() {
        let (mut reading, sent) = reading_fed_by_hand();
        assert!(
            !reading.take_arrived(),
            "nothing came yet, so there is no news"
        );
        sent.send(frame(1)).expect("the reading is open");
        sent.send(frame(2)).expect("the reading is open");
        assert!(reading.take_arrived(), "the first frames are news");
        sent.send(frame(3)).expect("the reading is open");
        assert!(
            !reading.take_arrived(),
            "a frame after the first is not news"
        );
        assert_eq!(reading.frames().len(), 3, "every frame sent is kept");
        assert!(
            !reading.is_complete(),
            "the reading goes on while FFmpeg sends"
        );
        drop(sent);
        assert!(reading.take_arrived(), "the end is news");
        assert!(
            reading.is_complete(),
            "the reading is complete once FFmpeg stops"
        );
        assert!(!reading.take_arrived(), "the end is news once");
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
        assert!(
            reading.is_of(Path::new("clip.mp4"), side_by_side),
            "a reading is of its file at its size"
        );
        assert!(
            !reading.is_of(Path::new("clip.mp4"), full),
            "a reading is not of its file at another size"
        );
        assert!(
            !reading.is_of(Path::new("other.mp4"), side_by_side),
            "a reading is not of another file"
        );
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
        assert_eq!(
            pixels.len(),
            16 * 8 * 4,
            "four bytes for each of the 16 by 8 pixels"
        );
        let [blue, green, red, alpha] = pixels[..4] else {
            panic!("four bytes a pixel");
        };
        assert!(
            blue < 10 && green < 10 && red > 245,
            "a red pixel is written blue, green, red: {blue}, {green}, {red}"
        );
        assert_eq!(alpha, 255, "a frame is opaque");
    }

    #[test]
    fn bytes_that_are_no_jpeg_give_no_picture() {
        assert!(
            picture_of(b"not a frame").is_none(),
            "bytes that are no JPEG decode to nothing"
        );
    }
}
