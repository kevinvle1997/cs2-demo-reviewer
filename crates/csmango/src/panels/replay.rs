use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use csmango_engine::{
    DotMark, DrawList, PanelSize, PlaybackCommand, Redraw, ScreenPos, Side, Speed, round_share,
    round_time, score, view_fitting,
};
use csmango_feature_replay::{Replay, ReplayPaint};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::{
    App, AppContext as _, BorderStyle, Bounds, Context, Corners, Div, Entity, FocusHandle, Hsla,
    Image, ImageFormat, IntoElement, ParentElement as _, Pixels, Point, Render, RenderImage,
    Styled as _, Subscription, Window, canvas, div, fill, point, px, quad, size,
};

use crate::frame_loop::FrameLoop;
use crate::panels::dock_panel;
use crate::radar_image::placeholder_radar;
use crate::store_thread::{Ask, OpenedMatch, StoreHandle};
use crate::style;

const DOT_OUTLINE: f32 = 1.5;
/// A dead player's mark, against a living one's.
const DEAD_DOT_SCALE: f32 = 0.6;
const DEAD_DOT_OPACITY: f32 = 0.4;
/// The mark that shows where a player looks, against the player's dot.
const FACING_MARK_SCALE: f32 = 0.4;
/// The scrub bar moves in steps this fine: a thousandth of a round.
const SCRUB_STEP: f32 = 0.001;

/// One stored match, played back on its map.
pub(crate) struct ReplayPanel {
    focus_handle: FocusHandle,
    frame_loop: Entity<FrameLoop>,
    store: StoreHandle,
    /// Shared with the canvas, which draws it during paint.
    replay: Rc<RefCell<Option<Replay>>>,
    radar: Option<Arc<RenderImage>>,
    read_in: Duration,
    scrub: Entity<SliderState>,
    /// Filled again every frame and never reallocated.
    draw_list: Rc<RefCell<DrawList>>,
    tick_requested: bool,
    last_tick: Option<Instant>,
    /// The round whose ticks were asked for and have not arrived.
    asked_round: Option<u16>,
    _scrubbed: Subscription,
}

dock_panel!(ReplayPanel, name: "ReplayPanel", title: "Replay");

/// Everything one frame's paint needs, gathered before the canvas runs.
struct ReplayPaintJob {
    replay: Rc<RefCell<Option<Replay>>>,
    radar: Option<Arc<RenderImage>>,
    draw_list: Rc<RefCell<DrawList>>,
    t: Hsla,
    ct: Hsla,
    outline: Hsla,
    floor: Hsla,
}

impl ReplayPanel {
    pub(crate) fn new(
        frame_loop: Entity<FrameLoop>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&frame_loop, |_, _, cx| cx.notify()).detach();
        let scrub = cx.new(|_| SliderState::new().min(0.).max(1.).step(SCRUB_STEP));
        let scrubbed = cx.subscribe(&scrub, |panel, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            panel.command(PlaybackCommand::Scrub(value.end()), cx);
        });
        Self {
            focus_handle: cx.focus_handle(),
            frame_loop,
            store,
            replay: Rc::default(),
            radar: placeholder_radar(cx),
            read_in: Duration::ZERO,
            scrub,
            draw_list: Rc::default(),
            tick_requested: false,
            last_tick: None,
            asked_round: None,
            _scrubbed: scrubbed,
        }
    }

    /// A match the store thread opened replaces whatever was on show.
    pub(crate) fn show_match(&mut self, opened: OpenedMatch, cx: &mut Context<Self>) {
        let map_image = opened.radar_png.and_then(|png| radar_image(png, cx));
        self.radar = map_image.or_else(|| placeholder_radar(cx));
        self.read_in = opened.read_in;
        self.asked_round = None;
        *self.replay.borrow_mut() = Replay::new(opened.opened);
        cx.notify();
    }

    /// A radar image that was fetched after its match was opened. By then
    /// another map may be on show, and then it is not for this replay.
    pub(crate) fn show_radar(&mut self, map: &str, png: Vec<u8>, cx: &mut Context<Self>) {
        let is_on_show = self
            .replay
            .borrow()
            .as_ref()
            .is_some_and(|replay| replay.open().header.map == map);
        if !is_on_show {
            return;
        }
        if let Some(image) = radar_image(png, cx) {
            self.radar = Some(image);
            cx.notify();
        }
    }

    pub(crate) fn show_round(&mut self, ticks: csmango_engine::RoundTicks, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.round_loaded(ticks);
        }
        self.asked_round = None;
        cx.notify();
    }

    fn command(&mut self, command: PlaybackCommand, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.command(command);
        }
        self.ask_for_a_missing_round();
        cx.notify();
    }

    /// The ticks of a round the replay moved to are read off this thread.
    fn ask_for_a_missing_round(&mut self) {
        let missing = self
            .replay
            .borrow()
            .as_ref()
            .and_then(Replay::missing_round);
        let Some(request) = missing else {
            return;
        };
        if self.asked_round != Some(request.round) {
            self.asked_round = Some(request.round);
            self.store.ask(Ask::LoadRound(request));
        }
    }

    fn is_playing(&self) -> bool {
        self.replay
            .borrow()
            .as_ref()
            .is_some_and(|replay| replay.playback().playing)
    }

    /// Asks for the next frame while the replay plays or a frame-time check
    /// runs. A paused replay asks for nothing, so an idle window draws nothing.
    fn request_tick(&mut self, window: &Window, cx: &mut Context<Self>) {
        let frame_loop = self.frame_loop.read(cx);
        let wanted = self.is_playing() || frame_loop.is_checking();
        if !wanted {
            self.last_tick = None;
        }
        if self.tick_requested || !wanted {
            return;
        }
        let redraw = frame_loop.redraw(Instant::now());
        self.tick_requested = true;
        let panel = cx.weak_entity();
        let tick = move |window: &mut Window, cx: &mut App| {
            // The panel can be gone by the next frame; then there is no replay to move.
            panel.update(cx, |panel, cx| panel.tick(window, cx)).ok();
        };
        match redraw {
            Redraw::EveryRefresh => window.on_next_frame(tick),
            Redraw::EverySecondRefresh => {
                window.on_next_frame(move |window, _| window.on_next_frame(tick));
            }
        }
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tick_requested = false;
        let now = Instant::now();
        self.frame_loop
            .update(cx, |frame_loop, cx| frame_loop.tick(now, cx));
        let elapsed = self
            .last_tick
            .map_or(Duration::ZERO, |last| now.duration_since(last));
        self.last_tick = Some(now);
        let share = self.replay.borrow_mut().as_mut().map(|replay| {
            replay.advance(elapsed);
            round_share(replay.playback(), &replay.open().rounds)
        });
        if let Some(share) = share {
            self.scrub
                .update(cx, |scrub, cx| scrub.set_value(share, window, cx));
        }
        self.ask_for_a_missing_round();
        cx.notify();
    }

    fn command_button(
        &self,
        id: &'static str,
        label: &'static str,
        command: PlaybackCommand,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        style::quiet_button(id, label)
            .on_click(cx.listener(move |panel, _, _, cx| panel.command(command, cx)))
    }

    fn speed_button(
        &self,
        speed: Speed,
        now: Speed,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (id, label) = speed_label(speed);
        let button = if speed == now {
            style::main_button(id, label)
        } else {
            style::quiet_button(id, label)
        };
        let command = PlaybackCommand::SetSpeed(speed);
        button.on_click(cx.listener(move |panel, _, _, cx| panel.command(command, cx)))
    }

    fn controls(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let playback = replay.playback();
        let play_label = if playback.playing { "Pause" } else { "Play" };
        let speeds = [
            Speed::Quarter,
            Speed::Half,
            Speed::Normal,
            Speed::Double,
            Speed::Quadruple,
        ];
        let row = style::row()
            .gap_2()
            .child(self.command_button(
                "previous-round",
                "Previous round",
                PlaybackCommand::PreviousRound,
                cx,
            ))
            .child(self.command_button(
                "play-pause",
                play_label,
                PlaybackCommand::TogglePlaying,
                cx,
            ))
            .child(self.command_button("next-round", "Next round", PlaybackCommand::NextRound, cx))
            .child(div().w_4());
        speeds.into_iter().fold(row, |row, speed| {
            row.child(self.speed_button(speed, playback.speed, cx))
        })
    }

    fn header(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let open = replay.open();
        let score = score(&open.rounds);
        let title = format!("{}   {} : {}", open.header.map, score.team_a, score.team_b);
        style::row()
            .justify_between()
            .child(style::heading(title, cx))
            .child(style::fact_value(round_label(replay), cx))
    }

    fn read_note(&self, cx: &Context<Self>) -> Div {
        let read = format!(
            "Read from the library in {:.1} ms",
            self.read_in.as_secs_f64() * 1000.0
        );
        style::note(read, cx)
    }

    fn radar_canvas(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let job = ReplayPaintJob {
            replay: self.replay.clone(),
            radar: self.radar.clone(),
            draw_list: self.draw_list.clone(),
            t: style::side_color(Side::T, cx),
            ct: style::side_color(Side::Ct, cx),
            outline: style::dot_outline_color(cx),
            floor: style::line_color(cx),
        };
        let background = style::background_color(cx);
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                window.paint_quad(fill(bounds, background));
                paint_replay(&job, bounds, window);
            },
        )
        .size_full()
    }
}

impl Render for ReplayPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.request_tick(window, cx);
        let replay = self.replay.clone();
        let replay = replay.borrow();
        let Some(replay) = replay.as_ref() else {
            return style::panel_body(cx).child(style::note(
                "Pick a match from the library, or drop a demo file anywhere on this window.",
                cx,
            ));
        };
        style::panel_body(cx)
            .child(self.header(replay, cx))
            .child(self.controls(replay, cx))
            .child(
                div()
                    .w_full()
                    .flex_none()
                    .py_2()
                    .child(Slider::new(&self.scrub).horizontal()),
            )
            .child(div().flex_1().min_h_0().child(self.radar_canvas(cx)))
            .child(self.read_note(cx))
    }
}

fn speed_label(speed: Speed) -> (&'static str, &'static str) {
    match speed {
        Speed::Quarter => ("speed-quarter", "0.25x"),
        Speed::Half => ("speed-half", "0.5x"),
        Speed::Normal => ("speed-normal", "1x"),
        Speed::Double => ("speed-double", "2x"),
        Speed::Quadruple => ("speed-quadruple", "4x"),
    }
}

fn round_label(replay: &Replay) -> String {
    let rounds = &replay.open().rounds;
    let into_round = round_time(replay.playback(), rounds).as_secs();
    format!(
        "Round {} of {}   {}:{:02}",
        replay.playback().round,
        rounds.len(),
        into_round / 60,
        into_round % 60
    )
}

fn paint_replay(job: &ReplayPaintJob, bounds: Bounds<Pixels>, window: &mut Window) {
    let view = view_fitting(PanelSize {
        width: bounds.size.width.as_f32(),
        height: bounds.size.height.as_f32(),
    });
    let replay = job.replay.borrow();
    let Some(replay) = replay.as_ref() else {
        return;
    };
    let mut draw_list = job.draw_list.borrow_mut();
    replay.fill(&ReplayPaint { view: &view }, &mut draw_list);
    let radar = square(
        bounds.origin,
        draw_list.radar.top_left,
        draw_list.radar.side,
    );
    let painted = job.radar.as_ref().is_some_and(|image| {
        window
            .paint_image(radar, radar, Corners::default(), image.clone(), 0, false)
            .is_ok()
    });
    if !painted {
        window.paint_quad(fill(radar, job.floor));
    }
    for dot in &draw_list.dots {
        paint_dot(job, dot, bounds.origin, window);
    }
}

fn paint_dot(job: &ReplayPaintJob, dot: &DotMark, origin: Point<Pixels>, window: &mut Window) {
    let color = match dot.side {
        Side::T => job.t,
        Side::Ct => job.ct,
    };
    if !dot.alive {
        let radius = dot.radius * DEAD_DOT_SCALE;
        let faded = color.opacity(DEAD_DOT_OPACITY);
        return paint_circle(
            window,
            circle(origin, dot.center, radius),
            faded,
            job.outline,
        );
    }
    paint_circle(
        window,
        circle(origin, dot.center, dot.radius),
        color,
        job.outline,
    );
    let looking_at = ScreenPos {
        x: dot.center.x + dot.facing.x * dot.radius,
        y: dot.center.y + dot.facing.y * dot.radius,
    };
    let mark = circle(origin, looking_at, dot.radius * FACING_MARK_SCALE);
    paint_circle(window, mark, job.outline, color);
}

fn paint_circle(window: &mut Window, bounds: Bounds<Pixels>, color: Hsla, outline: Hsla) {
    window.paint_quad(quad(
        bounds,
        bounds.size.width / 2.,
        color,
        px(DOT_OUTLINE),
        outline,
        BorderStyle::default(),
    ));
}

fn circle(origin: Point<Pixels>, center: ScreenPos, radius: f32) -> Bounds<Pixels> {
    let top_left = ScreenPos {
        x: center.x - radius,
        y: center.y - radius,
    };
    square(origin, top_left, radius * 2.0)
}

/// The engine places things relative to the panel; GPUI paints in window
/// coordinates.
fn square(origin: Point<Pixels>, top_left: ScreenPos, side: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(origin.x + px(top_left.x), origin.y + px(top_left.y)),
        size(px(side), px(side)),
    )
}

/// A PNG file's bytes as a texture. A file that is not a picture gives none.
fn radar_image(png: Vec<u8>, cx: &mut Context<ReplayPanel>) -> Option<Arc<RenderImage>> {
    let image = Image::from_bytes(ImageFormat::Png, png);
    image.to_image_data(cx.svg_renderer()).ok()
}
