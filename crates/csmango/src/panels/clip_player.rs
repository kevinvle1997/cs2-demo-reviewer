//! Both clips of a death played side by side inside the app, over the
//! replay: the user's own view and the killer's, on one clock.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use csmango_driver_os::open_video_driver;
use csmango_engine::{
    ClipClock, FramesHeld, PLAYER_FRAMES_PER_SECOND, PLAYER_HEIGHT, PLAYER_WIDTH, PlayerSpeed,
    VideoAsk, VideoFrame,
};
use futures_channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::component::Selectable as _;
use gpui_kit::component::button::Button;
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

/// Told to the replay panel, which then takes the player away.
pub(crate) struct ClipPlayerClosed;

/// One clip as read so far.
struct View {
    label: &'static str,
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
    clock: ClipClock,
    last_tick: Option<Instant>,
    tick_requested: bool,
    /// Textures no longer on show, freed at the next frame.
    stale: Vec<Arc<RenderImage>>,
}

impl EventEmitter<ClipPlayerClosed> for ClipPlayer {}

impl ClipPlayer {
    /// Starts reading every clip, each on a thread of its own, and plays
    /// them as soon as the first frames are in.
    pub(crate) fn new(play: ClipsToPlay, window: &Window, cx: &mut Context<Self>) -> Self {
        let mut clock = ClipClock::new(PLAYER_FRAMES_PER_SECOND);
        clock.playing = true;
        let views = play
            .clips
            .into_iter()
            .enumerate()
            .map(|(place, clip)| {
                read_clip(place, clip.file, play.tools.clone(), window, cx);
                View {
                    label: clip.label,
                    frames: Vec::new(),
                    complete: false,
                    on_show: None,
                }
            })
            .collect();
        Self {
            title: play.title,
            views,
            clock,
            last_tick: None,
            tick_requested: false,
            stale: Vec::new(),
        }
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

    fn took_frame(&mut self, place: usize, frame: Image, cx: &mut Context<Self>) {
        let Some(view) = self.views.get_mut(place) else {
            return;
        };
        view.frames.push(frame);
        // The first frame replaces "Reading the clip"; later ones are
        // shown by the clock, which redraws on its own.
        if view.frames.len() == 1 {
            cx.notify();
        }
    }

    fn read_to_the_end(&mut self, place: usize, cx: &mut Context<Self>) {
        if let Some(view) = self.views.get_mut(place) {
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

    /// Frees the textures on show, then asks to be taken away.
    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for view in &mut self.views {
            self.stale
                .extend(view.on_show.take().map(|(_, image)| image));
        }
        self.free_stale(window);
        cx.emit(ClipPlayerClosed);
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
        style::row()
            .w_full()
            .items_center()
            .justify_between()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title.clone()),
            )
            .child(close)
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

    fn view(view: &View, cx: &Context<Self>) -> Div {
        let picture = match (&view.on_show, view.failed()) {
            (Some((_, image)), _) => picture(image.clone(), cx).into_any_element(),
            (None, true) => style::note(
                "This clip could not be read. Open it from the list to play it outside the app.",
                cx,
            )
            .into_any_element(),
            (None, false) => style::note("Reading the clip", cx).into_any_element(),
        };
        style::column()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_1()
            .child(style::note(view.label, cx))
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

/// Reads one clip on a thread of its own and hands each frame to the
/// player. Closing the player ends the thread at its next frame, and with
/// it FFmpeg.
fn read_clip(
    place: usize,
    file: PathBuf,
    tools: PathBuf,
    window: &Window,
    cx: &mut Context<ClipPlayer>,
) {
    let (sent, mut received) = unbounded();
    let reading = std::thread::Builder::new()
        .name("clip reader".to_owned())
        .spawn(move || read_frames(&file, &tools, &sent));
    // A thread that cannot start drops its sender: the clip reads as
    // empty and the player says it could not be read.
    drop(reading);
    cx.spawn_in(window, async move |player, cx| {
        while let Ok(frame) = received.recv().await {
            let taken = player.update(cx, |player, cx| player.took_frame(place, frame, cx));
            if taken.is_err() {
                return;
            }
        }
        player
            .update(cx, |player, cx| player.read_to_the_end(place, cx))
            .ok();
    })
    .detach();
}

fn read_frames(file: &std::path::Path, tools: &std::path::Path, sent: &UnboundedSender<Image>) {
    let ask = VideoAsk {
        file,
        width: PLAYER_WIDTH,
        height: PLAYER_HEIGHT,
        frames_per_second: PLAYER_FRAMES_PER_SECOND,
    };
    let Ok(mut stream) = open_video_driver(tools).open(&ask) else {
        return;
    };
    while let Some(frame) = stream.next_frame() {
        let image = Image::from_bytes(ImageFormat::Bmp, bmp(&frame));
        if sent.unbounded_send(image).is_err() {
            return;
        }
    }
}

/// A frame as a 32-bit BMP stored top row first, which GPUI decodes
/// without an image library of the app's own.
fn bmp(frame: &VideoFrame) -> Vec<u8> {
    let pixels = u32::try_from(frame.bgra.len()).unwrap_or(u32::MAX);
    let start = FILE_HEADER_BYTES + INFO_HEADER_BYTES;
    let height = i32::try_from(frame.height).unwrap_or(i32::MAX);
    let mut bmp = Vec::with_capacity(start as usize + frame.bgra.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(start.saturating_add(pixels)).to_le_bytes());
    bmp.extend_from_slice(&0_u32.to_le_bytes());
    bmp.extend_from_slice(&start.to_le_bytes());
    bmp.extend_from_slice(&INFO_HEADER_BYTES.to_le_bytes());
    bmp.extend_from_slice(&frame.width.to_le_bytes());
    // A negative height says the rows run from the top.
    bmp.extend_from_slice(&(-height).to_le_bytes());
    bmp.extend_from_slice(&1_u16.to_le_bytes());
    bmp.extend_from_slice(&BITS_PER_PIXEL.to_le_bytes());
    bmp.extend_from_slice(&0_u32.to_le_bytes());
    bmp.extend_from_slice(&pixels.to_le_bytes());
    bmp.extend_from_slice(&[0; 16]);
    // Four bytes a pixel never need padding at the end of a row.
    bmp.extend_from_slice(&frame.bgra);
    bmp
}

impl Render for ClipPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.request_tick(window, cx);
        self.bring_frames_up(cx);
        self.free_stale(window);
        let views = self.views.iter().map(|view| Self::view(view, cx));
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
