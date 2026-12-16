use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use csmango_engine::{
    DrawList, FindingFilter, PlaybackCommand, Redraw, RosterLine, RoundRequest, RoundTicks, Side,
    Speed, round_share, round_time, score,
};
use csmango_feature_replay::{Replay, ReplayMoment};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Image, ImageFormat, IntoElement,
    ParentElement as _, Render, RenderImage, Styled as _, Subscription, Window, canvas, div, fill,
};

use crate::frame_loop::FrameLoop;
use crate::panels::dock_panel;
use crate::panels::replay_canvas::{ReplayPaintJob, paint_replay};
use crate::panels::replay_side::{kill_feed, roster_columns, timeline_strip};
use crate::panels::scoreboard::scoreboard_table;
use crate::radar_image::placeholder_radar;
use crate::store_thread::{Ask, OpenedMatch, StoreHandle};
use crate::style;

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
    /// The roster of the moment on show, refilled the same way.
    roster: Vec<RosterLine>,
    showing: Showing,
    /// The replay moved and the scrub bar has not followed yet.
    scrub_is_stale: bool,
    tick_requested: bool,
    last_tick: Option<Instant>,
    /// The round whose ticks were asked for and have not arrived.
    asked_round: Option<u16>,
    _scrubbed: Subscription,
}

dock_panel!(ReplayPanel, name: "ReplayPanel", title: "Replay");

/// What the panel shows of its match.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Showing {
    Radar,
    Scoreboard,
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
            roster: Vec::new(),
            showing: Showing::Radar,
            scrub_is_stale: false,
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
        self.scrub_is_stale = true;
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

    pub(crate) fn show_round(
        &mut self,
        request: RoundRequest,
        ticks: RoundTicks,
        cx: &mut Context<Self>,
    ) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.round_loaded(request, ticks);
        }
        self.asked_round = None;
        cx.notify();
    }

    /// A round that could not be read stops a playing replay, so that it
    /// is asked for again when the user next moves the replay and not on
    /// every frame.
    pub(crate) fn round_not_read(&mut self, request: RoundRequest, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            let waits_for_it = replay.missing_round() == Some(request);
            if waits_for_it && replay.playback().playing {
                replay.command(PlaybackCommand::TogglePlaying);
            }
        }
        self.asked_round = None;
        cx.notify();
    }

    /// The match on show, for the review panel to read beside this one.
    pub(crate) fn shared_replay(&self) -> Rc<RefCell<Option<Replay>>> {
        self.replay.clone()
    }

    /// Plays from a little before one of the match's flags, on the radar.
    pub(crate) fn go_to_flag(&mut self, finding: usize, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.go_to_flag(finding);
        }
        self.showing = Showing::Radar;
        self.scrub_is_stale = true;
        self.ask_for_a_missing_round();
        cx.notify();
    }

    /// Plays from a moment of the match and shows its fight in the Aim
    /// view: a death picked in the clips list.
    pub(crate) fn go_to_moment(&mut self, moment: &ReplayMoment, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.go_to_moment(moment);
        }
        self.showing = Showing::Radar;
        self.scrub_is_stale = true;
        self.ask_for_a_missing_round();
        cx.notify();
    }

    /// Steps whole ticks on or back and pauses there.
    pub(crate) fn step_ticks(&mut self, ticks: i32, cx: &mut Context<Self>) {
        self.command(PlaybackCommand::Step(ticks), cx);
    }

    /// Plays the fight on show in the aim view again from its start, at a
    /// quarter of the speed.
    pub(crate) fn replay_fight_slowly(&mut self, cx: &mut Context<Self>) {
        let from = self.replay.borrow().as_ref().and_then(|replay| {
            let view = replay.aim_view()?;
            Some(PlaybackCommand::PlayFrom {
                round: view.round,
                tick: view.first,
            })
        });
        if let Some(from) = from {
            self.command(PlaybackCommand::SetSpeed(Speed::Quarter), cx);
            self.command(from, cx);
        }
    }

    /// Marks on the timeline the flags the review queue shows.
    pub(crate) fn show_flags(&mut self, filter: FindingFilter, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.show_flags(filter);
        }
        cx.notify();
    }

    fn command(&mut self, command: PlaybackCommand, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.command(command);
        }
        // A scrub came from the bar itself, which is where it should be.
        self.scrub_is_stale = !matches!(command, PlaybackCommand::Scrub(_));
        self.ask_for_a_missing_round();
        cx.notify();
    }

    /// Puts the scrub bar where the replay is, after the replay moved
    /// without it: a match was opened or the round changed while paused.
    fn move_scrub_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.scrub_is_stale {
            return;
        }
        self.scrub_is_stale = false;
        let share = self.replay.borrow().as_ref().map_or(0.0, |replay| {
            round_share(replay.playback(), &replay.open().rounds)
        });
        self.scrub
            .update(cx, |scrub, cx| scrub.set_value(share, window, cx));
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
        let (other, label) = match self.showing {
            Showing::Radar => (Showing::Scoreboard, "Scoreboard"),
            Showing::Scoreboard => (Showing::Radar, "Back to the replay"),
        };
        let switch = style::quiet_button("switch-showing", label).on_click(cx.listener(
            move |panel, _, _, cx| {
                panel.showing = other;
                cx.notify();
            },
        ));
        style::row()
            .gap_4()
            .child(style::heading(title, cx))
            .child(div().flex_1())
            .child(style::fact_value(round_label(replay), cx))
            .child(switch)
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
            good: style::good_color(cx),
            warn: style::warn_color(cx),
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

impl ReplayPanel {
    /// The radar with the kill feed over its corner, between the timeline
    /// above it and the roster below.
    fn radar_view(&self, replay: &Replay, body: Div, cx: &Context<Self>) -> Div {
        let radar = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.radar_canvas(cx))
            .child(kill_feed(replay, cx));
        body.child(self.controls(replay, cx))
            .child(
                style::column()
                    .w_full()
                    .flex_none()
                    .py_2()
                    .gap_1()
                    .child(Slider::new(&self.scrub).horizontal())
                    .child(timeline_strip(replay, cx)),
            )
            .child(radar)
            .child(roster_columns(replay, &self.roster, cx))
            .child(self.read_note(cx))
    }
}

impl Render for ReplayPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.request_tick(window, cx);
        self.move_scrub_bar(window, cx);
        let replay = self.replay.clone();
        let replay = replay.borrow();
        let Some(replay) = replay.as_ref() else {
            return style::panel_body(cx).child(style::note(
                "Pick a match from the library, or drop a demo file anywhere on this window.",
                cx,
            ));
        };
        let body = style::panel_body(cx).child(self.header(replay, cx));
        match self.showing {
            Showing::Scoreboard => body.child(scoreboard_table(replay, cx)),
            Showing::Radar => {
                replay.fill_roster(&mut self.roster);
                self.radar_view(replay, body, cx)
            }
        }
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

/// A PNG file's bytes as a texture. A file that is not a picture gives none.
fn radar_image(png: Vec<u8>, cx: &mut Context<ReplayPanel>) -> Option<Arc<RenderImage>> {
    let image = Image::from_bytes(ImageFormat::Png, png);
    image.to_image_data(cx.svg_renderer()).ok()
}
