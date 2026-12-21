//! Both clips of a death played side by side inside the app, over the
//! replay: the user's own view and the killer's, on one clock.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use csmango_driver_os::open_video_driver;
use csmango_engine::{
    ClipClock, FULL_PLAYER_HEIGHT, FULL_PLAYER_WIDTH, FrameFormat, FramePixels, FramesHeld,
    PLAYER_FRAMES_PER_SECOND, PLAYER_HEIGHT, PLAYER_JPEG_QUALITY, PLAYER_WIDTH, PlayerSpeed,
    VideoAsk, VideoFrame,
};
use futures_channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::component::Selectable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::{
    App, Bounds, Context, Corners, Div, EventEmitter, FontWeight, Image, ImageFormat, IntoElement,
    ParentElement as _, Pixels, Render, RenderImage, SharedString, Styled as _, Window, canvas,
    div, fill, point, px, size,
};

use crate::style::{self, Ic};

const FILE_HEADER_BYTES: u32 = 14;
const INFO_HEADER_BYTES: u32 = 40;
const BITS_PER_PIXEL: u16 = 32;
const VIEW_GAP: f32 = 12.0;
const SPEEDS: [PlayerSpeed; 3] = [PlayerSpeed::Quarter, PlayerSpeed::Half, PlayerSpeed::Normal];

/// One clip to play, and what to call it over its picture.
pub(crate) struct ClipToPlay {
    pub(crate) label: &'static str,
    pub(crate) file: PathBuf,
}

/// The clips of one death, and where the FFmpeg that reads them is.
pub(crate) struct ClipsToPlay {
    pub(crate) title: SharedString,
    pub(crate) clips: Vec<ClipToPlay>,
    pub(crate) tools: PathBuf,
}

/// Told to the replay panel: the player asks to be taken away, or went
/// into full screen or out of it.
pub(crate) enum ClipPlayerEvent {
    Closed,
    FullScreen,
}

/// One clip as read so far.
struct View {
    label: &'static str,
    file: PathBuf,
    /// Each frame as a picture GPUI can decode, made on the reading thread.
    frames: Vec<Image>,
    complete: bool,
    /// The frame on show as a texture, by its place.
    on_show: Option<(usize, Arc<RenderImage>)>,
}

impl View {
    fn failed(&self) -> bool {
        self.complete && self.frames.is_empty()
    }
}

pub(crate) struct ClipPlayer {
    title: SharedString,
    views: Vec<View>,
    /// Where the FFmpeg that reads the clips is.
    tools: PathBuf,
    /// Counts the times the clips were read; frames of an older reading
    /// are dropped.
    reading: u32,
    /// The player covers the whole screen, one view at a time.
    full: bool,
    /// The view on show in full screen, by its place.
    shown: usize,
    clock: ClipClock,
    last_tick: Option<Instant>,
    tick_requested: bool,
    /// Textures no longer on show, freed at the next frame.
    stale: Vec<Arc<RenderImage>>,
}

impl EventEmitter<ClipPlayerEvent> for ClipPlayer {}

impl ClipPlayer {
    /// Starts reading every clip, each on a thread of its own, and plays
    /// them as soon as the first frames are in.
    /// `full` carries full screen over from the clips played before, with
    /// the view they had on show.
    pub(crate) fn new(
        play: ClipsToPlay,
        full: Option<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut clock = ClipClock::new(PLAYER_FRAMES_PER_SECOND);
        clock.playing = true;
        let views = play
            .clips
            .into_iter()
            .map(|clip| View {
                label: clip.label,
                file: clip.file,
                frames: Vec::new(),
                complete: false,
                on_show: None,
            })
            .collect();
        let mut player = Self {
            title: play.title,
            views,
            tools: play.tools,
            reading: 0,
            full: full.is_some(),
            shown: 0,
            clock,
            last_tick: None,
            tick_requested: false,
            stale: Vec::new(),
        };
        player.shown = full.unwrap_or(0).min(player.views.len().saturating_sub(1));
        player.read_all(window, cx);
        player
    }

    /// Reads every clip from the start, at the size the player has now.
    /// The clock keeps its place.
    fn read_all(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.reading = self.reading.wrapping_add(1);
        let size = if self.full {
            (FULL_PLAYER_WIDTH, FULL_PLAYER_HEIGHT)
        } else {
            (PLAYER_WIDTH, PLAYER_HEIGHT)
        };
        for (place, view) in self.views.iter_mut().enumerate() {
            view.frames.clear();
            view.complete = false;
            self.stale
                .extend(view.on_show.take().map(|(_, image)| image));
            let reading = Reading {
                place,
                number: self.reading,
                size,
            };
            read_clip(reading, view.file.clone(), self.tools.clone(), window, cx);
        }
    }

    /// Full screen and back. The window goes full screen with the player,
    /// and the clips are read again at the size that suits it.
    pub(crate) fn toggle_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.full = !self.full;
        if window.is_fullscreen() != self.full {
            window.toggle_fullscreen();
        }
        self.free_stale(window);
        self.read_all(window, cx);
        cx.emit(ClipPlayerEvent::FullScreen);
        cx.notify();
    }

    pub(crate) fn is_full(&self) -> bool {
        self.full
    }

    /// Full screen shows the other view: the user's own or the killer's.
    pub(crate) fn switch_view(&mut self, cx: &mut Context<Self>) {
        if self.views.len() > 1 {
            self.shown = (self.shown + 1) % self.views.len();
        }
        cx.notify();
    }

    fn show_view(&mut self, place: usize, cx: &mut Context<Self>) {
        self.shown = place.min(self.views.len().saturating_sub(1));
        cx.notify();
    }

    /// The frames every view can show: the shortest clip read so far,
    /// leaving out a clip that could not be read.
    fn held(&self) -> FramesHeld {
        let readable = self.views.iter().filter(|view| !view.failed());
        let held = readable.clone().map(|view| view.frames.len()).min();
        FramesHeld {
            held: held.unwrap_or(0),
            complete: self.views.iter().all(|view| view.complete),
        }
    }

    fn took_frame(&mut self, reading: Reading, frame: Image, cx: &mut Context<Self>) {
        if reading.number != self.reading {
            return;
        }
        let Some(view) = self.views.get_mut(reading.place) else {
            return;
        };
        view.frames.push(frame);
        // The first frame replaces "Reading the clip"; later ones are
        // shown by the clock, which redraws on its own.
        if view.frames.len() == 1 {
            cx.notify();
        }
    }

    fn read_to_the_end(&mut self, reading: Reading, cx: &mut Context<Self>) {
        if reading.number != self.reading {
            return;
        }
        if let Some(view) = self.views.get_mut(reading.place) {
            view.complete = true;
        }
        cx.notify();
    }

    pub(crate) fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        self.clock.toggle(self.held());
        cx.notify();
    }

    /// A frame on, or back when `frames` is negative, paused.
    pub(crate) fn step(&mut self, frames: i32, cx: &mut Context<Self>) {
        let held = self.held();
        for _ in 0..frames.unsigned_abs() {
            self.clock.step(frames > 0, held);
        }
        cx.notify();
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        self.clock.restart();
        cx.notify();
    }

    fn set_speed(&mut self, speed: PlayerSpeed, cx: &mut Context<Self>) {
        self.clock.speed = speed;
        cx.notify();
    }

    /// Frees the textures on show for the next clips to take this one's
    /// place. In full screen the window stays so, and the view on show is
    /// returned for the next player to keep.
    pub(crate) fn hand_on(&mut self, window: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        for view in &mut self.views {
            self.stale
                .extend(view.on_show.take().map(|(_, image)| image));
        }
        self.free_stale(window);
        self.full.then_some(self.shown)
    }

    /// Frees the textures on show, leaves full screen, then asks to be
    /// taken away.
    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for view in &mut self.views {
            self.stale
                .extend(view.on_show.take().map(|(_, image)| image));
        }
        self.free_stale(window);
        if self.full && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        cx.emit(ClipPlayerEvent::Closed);
    }

    fn free_stale(&mut self, window: &mut Window) {
        for image in self.stale.drain(..) {
            // Freeing waits for frames that still paint the texture.
            window.drop_image(image).ok();
        }
    }

    fn request_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.clock.playing {
            self.last_tick = None;
            return;
        }
        if self.tick_requested {
            return;
        }
        self.tick_requested = true;
        let player = cx.weak_entity();
        window.on_next_frame(move |_, cx: &mut App| {
            // The player can be closed by the next frame.
            player.update(cx, |player, cx| player.tick(cx)).ok();
        });
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.tick_requested = false;
        let now = Instant::now();
        let elapsed = self
            .last_tick
            .map_or(Duration::ZERO, |last| now.duration_since(last));
        self.last_tick = Some(now);
        self.clock.advance(elapsed, self.held());
        cx.notify();
    }

    /// Each view's texture for the frame the clock is on, made only when
    /// the frame changed.
    fn bring_frames_up(&mut self, cx: &App) {
        let frame = self.clock.frame(self.held().held);
        for view in &mut self.views {
            let Some(last) = view.frames.len().checked_sub(1) else {
                continue;
            };
            let wanted = frame.min(last);
            if view.on_show.as_ref().is_some_and(|(at, _)| *at == wanted) {
                continue;
            }
            let Some(image) = view.frames.get(wanted) else {
                continue;
            };
            let Ok(texture) = image.to_image_data(cx.svg_renderer()) else {
                continue;
            };
            let old = view.on_show.replace((wanted, texture));
            self.stale.extend(old.map(|(_, image)| image));
        }
    }

    fn top(&self, cx: &Context<Self>) -> Div {
        let close = style::icon_button("close-clips", Ic::X, "Close (Esc)")
            .on_click(cx.listener(|player, _, window, cx| player.close(window, cx)));
        let (icon, tip) = if self.full {
            (Ic::Minimize, "Leave full screen (F or Esc)")
        } else {
            (Ic::Maximize, "Full screen, one view at a time (F)")
        };
        let full = style::icon_button("clips-full-screen", icon, tip)
            .on_click(cx.listener(|player, _, window, cx| player.toggle_full(window, cx)));
        let views = self.full.then(|| self.view_choice(cx));
        style::row()
            .w_full()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .children(views)
            .child(full)
            .child(close)
    }

    /// In full screen, which view is on show: one button each, and Tab
    /// to switch.
    fn view_choice(&self, cx: &Context<Self>) -> Div {
        let buttons = self.views.iter().enumerate().map(|(place, view)| {
            let id = ("clip-view", place);
            let label = if self.views.len() > 1 {
                format!("{} (Tab)", view.label)
            } else {
                view.label.to_owned()
            };
            Button::new(id)
                .ghost()
                .label(label)
                .selected(self.shown == place)
                .on_click(cx.listener(move |player, _, _, cx| player.show_view(place, cx)))
        });
        style::row()
            .gap_1()
            .items_center()
            .child(style::note("N next clip, P previous", cx).pr_2())
            .children(buttons)
    }

    fn controls(&self, cx: &Context<Self>) -> Div {
        let (icon, tip) = if self.clock.playing {
            (Ic::Pause, "Pause (Space)")
        } else {
            (Ic::Play, "Play (Space)")
        };
        let play = Button::new("clip-play")
            .outline()
            .icon(icon)
            .tooltip(tip)
            .on_click(cx.listener(|player, _, _, cx| player.toggle_playing(cx)));
        let restart = style::icon_button("clip-restart", Ic::RotateCcw, "From the start")
            .on_click(cx.listener(|player, _, _, cx| player.restart(cx)));
        let back = style::icon_button("clip-back", Ic::StepBack, "A frame back (,)")
            .on_click(cx.listener(|player, _, _, cx| player.step(-1, cx)));
        let on = style::icon_button("clip-on", Ic::StepForward, "A frame on (.)")
            .on_click(cx.listener(|player, _, _, cx| player.step(1, cx)));
        style::row()
            .w_full()
            .items_center()
            .gap_1()
            .child(restart)
            .child(back)
            .child(play)
            .child(on)
            .child(style::note(self.clock_words(), cx).pl_2())
            .child(div().flex_1())
            .children(SPEEDS.map(|speed| self.speed_button(speed, cx)))
    }

    fn speed_button(&self, speed: PlayerSpeed, cx: &Context<Self>) -> Button {
        let (id, label) = match speed {
            PlayerSpeed::Quarter => ("clip-speed-quarter", "0.25x"),
            PlayerSpeed::Half => ("clip-speed-half", "0.5x"),
            PlayerSpeed::Normal => ("clip-speed-normal", "1x"),
        };
        style::ghost_button(id, label)
            .selected(self.clock.speed == speed)
            .on_click(cx.listener(move |player, _, _, cx| player.set_speed(speed, cx)))
    }

    /// "1.23 of 6.00 s", counted in the clip's own time.
    fn clock_words(&self) -> String {
        let held = self.held();
        let rate = f32::from(PLAYER_FRAMES_PER_SECOND);
        let now = self.clock.frame(held.held) as f32 / rate;
        let length = held.held as f32 / rate;
        if held.complete {
            return format!("{now:.2} of {length:.2} s");
        }
        format!("{now:.2} s, reading the clip")
    }

    fn view(view: &View, full: bool, cx: &Context<Self>) -> Div {
        let picture = match (&view.on_show, view.failed()) {
            (Some((_, image)), _) => picture(image.clone(), cx).into_any_element(),
            (None, true) => style::note(
                "This clip could not be read. Open it from the list to play it outside the app.",
                cx,
            )
            .into_any_element(),
            (None, false) => style::note("Reading the clip", cx).into_any_element(),
        };
        // In full screen the label is the chosen button over the picture.
        let label = (!full).then(|| style::note(view.label, cx));
        style::column()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_1()
            .children(label)
            .child(div().flex_1().min_h_0().child(picture))
    }
}

/// A frame as large as its place allows, kept to the clip's shape.
fn picture(image: Arc<RenderImage>, cx: &App) -> impl IntoElement + use<> {
    let background = style::line_color(cx);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            window.paint_quad(fill(bounds, background));
            let fitted = fit(bounds);
            window
                .paint_image(fitted, fitted, Corners::default(), image, 0, false)
                .ok();
        },
    )
    .size_full()
}

/// The largest box of the clip's shape inside `bounds`, centred.
fn fit(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let shape = PLAYER_WIDTH as f32 / PLAYER_HEIGHT as f32;
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let (fitted_width, fitted_height) = if width / height > shape {
        (height * shape, height)
    } else {
        (width, width / shape)
    };
    let left = f32::from(bounds.origin.x) + (width - fitted_width) / 2.0;
    let top = f32::from(bounds.origin.y) + (height - fitted_height) / 2.0;
    Bounds::new(
        point(px(left), px(top)),
        size(px(fitted_width), px(fitted_height)),
    )
}

/// Which clip a reading is of, which reading it is, and the frame size.
#[derive(Clone, Copy)]
struct Reading {
    place: usize,
    number: u32,
    size: (u32, u32),
}

/// Reads one clip on a thread of its own and hands each frame to the
/// player. Closing the player, or a newer reading, ends the thread at its
/// next frame, and with it FFmpeg.
fn read_clip(
    reading: Reading,
    file: PathBuf,
    tools: PathBuf,
    window: &Window,
    cx: &mut Context<ClipPlayer>,
) {
    let (sent, mut received) = unbounded();
    let size = reading.size;
    let thread = std::thread::Builder::new()
        .name("clip reader".to_owned())
        .spawn(move || read_frames(&file, &tools, size, &sent));
    // A thread that cannot start drops its sender: the clip reads as
    // empty and the player says it could not be read.
    drop(thread);
    cx.spawn_in(window, async move |player, cx| {
        while let Ok(frame) = received.recv().await {
            let taken = player.update(cx, |player, cx| {
                // An older reading stops here, and its FFmpeg with it.
                let current = player.reading == reading.number;
                player.took_frame(reading, frame, cx);
                current
            });
            if !taken.unwrap_or(false) {
                return;
            }
        }
        player
            .update(cx, |player, cx| player.read_to_the_end(reading, cx))
            .ok();
    })
    .detach();
}

fn read_frames(
    file: &std::path::Path,
    tools: &std::path::Path,
    (width, height): (u32, u32),
    sent: &UnboundedSender<Image>,
) {
    let ask = VideoAsk {
        file,
        width,
        height,
        frames_per_second: PLAYER_FRAMES_PER_SECOND,
        format: FrameFormat::Jpeg {
            quality: PLAYER_JPEG_QUALITY,
        },
    };
    let Ok(mut stream) = open_video_driver(tools).open(&ask) else {
        return;
    };
    while let Some(frame) = stream.next_frame() {
        let image = picture_of(frame);
        if sent.unbounded_send(image).is_err() {
            return;
        }
    }
}

/// A frame as a picture GPUI decodes when it comes on show: a JPEG as it
/// is, raw pixels as a 32-bit BMP stored top row first.
fn picture_of(frame: VideoFrame) -> Image {
    match frame.pixels {
        FramePixels::Jpeg(jpeg) => Image::from_bytes(ImageFormat::Jpeg, jpeg),
        FramePixels::Bgra(bgra) => {
            Image::from_bytes(ImageFormat::Bmp, bmp(frame.width, frame.height, &bgra))
        }
    }
}

fn bmp(width: u32, height: u32, bgra: &[u8]) -> Vec<u8> {
    let pixels = u32::try_from(bgra.len()).unwrap_or(u32::MAX);
    let start = FILE_HEADER_BYTES + INFO_HEADER_BYTES;
    let height = i32::try_from(height).unwrap_or(i32::MAX);
    let mut bmp = Vec::with_capacity(start as usize + bgra.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(start.saturating_add(pixels)).to_le_bytes());
    bmp.extend_from_slice(&0_u32.to_le_bytes());
    bmp.extend_from_slice(&start.to_le_bytes());
    bmp.extend_from_slice(&INFO_HEADER_BYTES.to_le_bytes());
    bmp.extend_from_slice(&width.to_le_bytes());
    // A negative height says the rows run from the top.
    bmp.extend_from_slice(&(-height).to_le_bytes());
    bmp.extend_from_slice(&1_u16.to_le_bytes());
    bmp.extend_from_slice(&BITS_PER_PIXEL.to_le_bytes());
    bmp.extend_from_slice(&0_u32.to_le_bytes());
    bmp.extend_from_slice(&pixels.to_le_bytes());
    bmp.extend_from_slice(&[0; 16]);
    // Four bytes a pixel never need padding at the end of a row.
    bmp.extend_from_slice(bgra);
    bmp
}

impl Render for ClipPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.request_tick(window, cx);
        self.bring_frames_up(cx);
        self.free_stale(window);
        let shown = self.shown;
        let views = self
            .views
            .iter()
            .enumerate()
            .filter(|(place, _)| !self.full || *place == shown)
            .map(|(_, view)| Self::view(view, self.full, cx));
        style::column()
            .size_full()
            .px_5()
            .py_4()
            .gap_3()
            .child(self.top(cx))
            .child(
                style::row()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .gap(px(VIEW_GAP))
                    .children(views),
            )
            .child(self.controls(cx))
    }
}
