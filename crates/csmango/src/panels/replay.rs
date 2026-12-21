use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use csmango_engine::{
    DrawList, FindingFilter, PlaybackCommand, PlayerSlot, Redraw, RosterLine, RoundRequest,
    RoundTicks, Side, Speed, SteamId, Tick, round_share, round_time,
};
use csmango_feature_replay::{Replay, ReplayMoment};
use gpui_kit::component::Selectable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, RenderImage, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, fill, px,
};

use crate::frame_loop::FrameLoop;
use crate::panels::clip_player::{ClipPlayer, ClipPlayerEvent, ClipsToPlay};
use crate::panels::replay_canvas::{ReplayPaintJob, paint_replay};
use crate::panels::replay_side::{
    HudLine, hud, kill_feed, roster_overlay, round_story, timeline_strip,
};
use crate::panels::scoreboard::scoreboard_table;
use crate::radar_image::placeholder_radar;
use crate::store_thread::{OpenedMatch, RetunedFindings, StoreHandle, StoreRequest};
use crate::style::{self, Ic};

/// The scrub bar moves in steps this fine: a thousandth of a round.
const SCRUB_STEP: f32 = 0.001;
/// The strip of rounds: a numbered box a round, as wide as the strip
/// allows up to a limit, a dot on a flagged one, and a wider gap where the
/// sides swap. Overtime has no such gap of its own.
const ROUND_BOX_HEIGHT: f32 = 22.0;
const ROUND_BOX_MAX_WIDTH: f32 = 56.0;
const ROUND_CORNER: f32 = 4.0;
const ROUND_FLAG_SIZE: f32 = 6.0;
const ROUND_GAP: f32 = 3.0;
const HALF_TIME_GAP: f32 = 10.0;
const REGULATION_ROUNDS: usize = 24;
/// A round not on show is a tint of the winner's colour, with its number
/// in that colour; the one on show is filled.
const OTHER_ROUND_TINT: f32 = 0.16;
const SECONDS_A_MINUTE: u64 = 60;
/// The speeds as the menu lists them, slowest first.
const SPEEDS: [Speed; 5] = [
    Speed::Quarter,
    Speed::Half,
    Speed::Normal,
    Speed::Double,
    Speed::Quadruple,
];

/// One stored match, played back on its map.
pub(crate) struct ReplayPanel {
    frame_loop: Entity<FrameLoop>,
    store: StoreHandle,
    /// Shared with the canvas, which draws it during paint.
    replay: Rc<RefCell<Option<Replay>>>,
    radar: Option<Arc<RenderImage>>,
    scrub: Entity<SliderState>,
    /// Filled again every frame and never reallocated.
    draw_list: Rc<RefCell<DrawList>>,
    /// The roster of the moment on show, refilled the same way.
    roster: Vec<RosterLine>,
    /// The replay moved and the scrub bar has not followed yet.
    scrub_is_stale: bool,
    tick_requested: bool,
    last_tick: Option<Instant>,
    /// The round whose ticks were asked for and have not arrived.
    asked_round: Option<u16>,
    /// Who the user is, to ring their dot on the map.
    me: Option<SteamId>,
    /// The rosters lie over the map only while they are asked for.
    shows_players: bool,
    /// The rounds that hold a flag the review queue has in its list.
    flagged_rounds: Vec<u16>,
    /// A death's clips, played over the map until closed.
    clip_player: Option<(Entity<ClipPlayer>, Subscription)>,
    _scrubbed: Subscription,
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
            frame_loop,
            store,
            replay: Rc::default(),
            radar: placeholder_radar(cx),
            scrub,
            draw_list: Rc::default(),
            roster: Vec::new(),
            scrub_is_stale: false,
            tick_requested: false,
            last_tick: None,
            asked_round: None,
            me: None,
            shows_players: false,
            flagged_rounds: Vec::new(),
            clip_player: None,
            _scrubbed: scrubbed,
        }
    }

    /// A match the store thread opened replaces whatever was on show.
    pub(crate) fn show_match(&mut self, opened: OpenedMatch, cx: &mut Context<Self>) {
        let map_image = opened.radar_png.and_then(|png| radar_image(png, cx));
        self.radar = map_image.or_else(|| placeholder_radar(cx));
        self.asked_round = None;
        self.scrub_is_stale = true;
        self.clip_player = None;
        *self.replay.borrow_mut() = Replay::new(opened.opened);
        cx.notify();
    }

    /// The open match's flags as other thresholds made them. Flags made for
    /// a match that is no longer on show are dropped.
    pub(crate) fn show_retuned(&mut self, retuned: RetunedFindings, cx: &mut Context<Self>) {
        let mut replay = self.replay.borrow_mut();
        let Some(replay) = replay.as_mut() else {
            return;
        };
        if replay.open().match_id != retuned.match_id {
            return;
        }
        replay.show_findings(retuned.findings, retuned.metrics);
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

    pub(crate) fn show_me(&mut self, me: Option<SteamId>, cx: &mut Context<Self>) {
        self.me = me;
        cx.notify();
    }

    /// Marks on the strip of rounds those that hold a flag of the queue's list.
    pub(crate) fn show_flagged_rounds(&mut self, rounds: Vec<u16>, cx: &mut Context<Self>) {
        self.flagged_rounds = rounds;
        cx.notify();
    }

    pub(crate) fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        self.command(PlaybackCommand::TogglePlaying, cx);
    }

    /// Plays a death's clips over the map, the replay paused behind them.
    pub(crate) fn play_clips(
        &mut self,
        play: ClipsToPlay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A player in full screen hands it on to the next clips.
        let mut full = None;
        if let Some((player, _)) = self.clip_player.take() {
            full = player.update(cx, |player, cx| player.hand_on(window, cx));
        }
        if self.is_playing() {
            self.command(PlaybackCommand::TogglePlaying, cx);
        }
        let player = cx.new(|cx| ClipPlayer::new(play, full, window, cx));
        let closed = cx.subscribe(&player, |panel, _, event: &ClipPlayerEvent, cx| {
            if matches!(event, ClipPlayerEvent::Closed) {
                panel.clip_player = None;
            }
            // The window draws a player in full screen over everything.
            cx.notify();
        });
        self.clip_player = Some((player, closed));
        cx.notify();
    }

    /// Escape leaves full screen, or closes the clips on show, or else
    /// the rosters.
    pub(crate) fn close_what_lies_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.clip_player.as_ref() {
            Some((player, _)) if player.read(cx).is_full() => {
                player.update(cx, |player, cx| player.toggle_full(window, cx));
            }
            Some((player, _)) => player.update(cx, |player, cx| player.close(window, cx)),
            None => self.hide_players(cx),
        }
    }

    /// The clips on show go full screen, or come back. True when there
    /// were clips to do it to.
    pub(crate) fn toggle_full_clips(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((player, _)) = &self.clip_player else {
            return false;
        };
        player.update(cx, |player, cx| player.toggle_full(window, cx));
        true
    }

    /// Whether clips are on show in full screen.
    pub(crate) fn clips_are_full(&self, cx: &App) -> bool {
        self.full_clip_player(cx).is_some()
    }

    /// The clip player, while it covers the whole window.
    pub(crate) fn full_clip_player(&self, cx: &App) -> Option<Entity<ClipPlayer>> {
        let (player, _) = self.clip_player.as_ref()?;
        player.read(cx).is_full().then(|| player.clone())
    }

    /// Play and the steps of a tick move the clips while they are on show.
    fn command_for_clips(&self, command: PlaybackCommand, cx: &mut Context<Self>) -> bool {
        let Some((player, _)) = &self.clip_player else {
            return false;
        };
        match command {
            PlaybackCommand::TogglePlaying => {
                player.update(cx, ClipPlayer::toggle_playing);
            }
            PlaybackCommand::Step(ticks) => {
                player.update(cx, |player, cx| player.step(ticks.signum(), cx));
            }
            PlaybackCommand::SetSpeed(_)
            | PlaybackCommand::Scrub(_)
            | PlaybackCommand::GoToRound(_)
            | PlaybackCommand::NextRound
            | PlaybackCommand::PreviousRound
            | PlaybackCommand::PlayFrom { .. }
            | PlaybackCommand::Skip(_)
            | PlaybackCommand::Faster
            | PlaybackCommand::Slower => return false,
        }
        true
    }

    /// Tab: with clips on show it switches the view in full screen;
    /// otherwise it shows or hides the players.
    pub(crate) fn toggle_players(&mut self, cx: &mut Context<Self>) {
        if let Some((player, _)) = &self.clip_player {
            player.update(cx, ClipPlayer::switch_view);
            return;
        }
        self.shows_players = !self.shows_players;
        cx.notify();
    }

    /// The open match's scoreboard, for the screen that shows it alone.
    pub(crate) fn scoreboard(&self, cx: &App) -> Option<Div> {
        let replay = self.replay.borrow();
        Some(scoreboard_table(replay.as_ref()?, self.me, cx))
    }

    /// The match on show, for the review panel to read beside this one.
    pub(crate) fn shared_replay(&self) -> Rc<RefCell<Option<Replay>>> {
        self.replay.clone()
    }

    /// Plays from a little before one of the match's flags.
    pub(crate) fn go_to_flag(&mut self, finding: usize, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.go_to_flag(finding);
        }
        self.scrub_is_stale = true;
        self.ask_for_a_missing_round();
        cx.notify();
    }

    /// The flag's moment plays again from its start when it ends, or plays on.
    pub(crate) fn toggle_loop(&mut self, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.toggle_loop();
        }
        cx.notify();
    }

    /// The map zooms to the flag's moment, or shows all of itself.
    pub(crate) fn toggle_zoom(&mut self, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.toggle_zoom();
        }
        cx.notify();
    }

    /// No flag is under review: the map shows everyone in full again.
    pub(crate) fn leave_flag(&mut self, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.leave_spot();
        }
        cx.notify();
    }

    /// Plays from a moment of the match and shows its fight in the Aim
    /// view: a death picked in the clips list.
    pub(crate) fn go_to_moment(&mut self, moment: &ReplayMoment, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.go_to_moment(moment);
        }
        self.scrub_is_stale = true;
        self.ask_for_a_missing_round();
        cx.notify();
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

    /// Marks on the timeline the moments the user marked.
    pub(crate) fn show_bookmarks(&mut self, bookmarks: Vec<(u16, Tick)>, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.show_bookmarks(bookmarks);
        }
        cx.notify();
    }

    /// Puts away the players over the map.
    pub(crate) fn hide_players(&mut self, cx: &mut Context<Self>) {
        self.shows_players = false;
        cx.notify();
    }

    pub(crate) fn command(&mut self, command: PlaybackCommand, cx: &mut Context<Self>) {
        if self.command_for_clips(command, cx) {
            return;
        }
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
            self.store.ask(StoreRequest::LoadRound(request));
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
            .update(cx, |frame_loop, cx| frame_loop.tick(now, window, cx));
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

    fn icon_command(
        id: &'static str,
        icon: Ic,
        tip: &'static str,
        command: PlaybackCommand,
        cx: &Context<Self>,
    ) -> Button {
        style::icon_button(id, icon, tip)
            .on_click(cx.listener(move |panel, _, _, cx| panel.command(command, cx)))
    }

    /// A numbered box a round, tinted with the colour of the side that won
    /// it, with a dot on the rounds that hold a flag of the queue's list. A
    /// click goes to the round.
    fn round_strip(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let rounds = &replay.open().rounds;
        let now = replay.playback().round;
        let last_of_first_half = rounds.len().min(REGULATION_ROUNDS) / 2;
        let strip = style::row().w_full().gap(px(ROUND_GAP));
        rounds.iter().fold(strip, |strip, round| {
            let square = RoundSquare {
                number: round.number,
                winner: round.winner,
                is_on_show: round.number == now,
                is_flagged: self.flagged_rounds.contains(&round.number),
            };
            let strip = strip.child(self.round_square(square, cx));
            if usize::from(round.number) == last_of_first_half {
                return strip.child(div().flex_none().w(px(HALF_TIME_GAP)));
            }
            strip
        })
    }

    fn round_square(&self, round: RoundSquare, cx: &Context<Self>) -> Stateful<Div> {
        let color = style::side_color(round.winner, cx);
        let number = round.number;
        let label = style::digits(number.to_string(), cx).text_xs();
        let square = div()
            .id(("round", usize::from(number)))
            .relative()
            .flex_1()
            .max_w(px(ROUND_BOX_MAX_WIDTH))
            .h(px(ROUND_BOX_HEIGHT))
            .rounded(px(ROUND_CORNER))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer();
        let square = if round.is_on_show {
            square
                .bg(color)
                .child(label.text_color(style::stage_text_color()))
        } else {
            square
                .bg(color.opacity(OTHER_ROUND_TINT))
                .hover(move |square| square.bg(color.opacity(OTHER_ROUND_TINT * 2.0)))
                .child(label.text_color(color))
        };
        let flag = round.is_flagged.then(|| {
            div()
                .absolute()
                .top(px(-ROUND_FLAG_SIZE / 2.0))
                .right(px(-ROUND_FLAG_SIZE / 2.0))
                .size(px(ROUND_FLAG_SIZE))
                .rounded_full()
                .border_1()
                .border_color(style::background_color(cx))
                .bg(style::flag_color(cx))
        });
        square
            .children(flag)
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.command(PlaybackCommand::GoToRound(number), cx);
            }))
    }

    /// The speed the replay runs at. Its menu holds the other speeds.
    fn speed_menu(&self, now: Speed, cx: &Context<Self>) -> impl IntoElement + use<> {
        let panel = cx.entity();
        style::small(style::quiet_button("speed", speed_label(now)))
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                SPEEDS.into_iter().fold(menu, |menu, speed| {
                    let panel = panel.clone();
                    let item = PopupMenuItem::new(speed_label(speed))
                        .checked(speed == now)
                        .on_click(move |_, _, cx| {
                            panel.update(cx, |panel, cx| {
                                panel.command(PlaybackCommand::SetSpeed(speed), cx);
                            });
                        });
                    menu.item(item)
                })
            })
    }

    /// The round on show and how far into it the replay is.
    fn hud_line(replay: &Replay) -> HudLine {
        let playback = replay.playback();
        let into_round = round_time(playback, &replay.open().rounds).as_secs();
        HudLine {
            round: playback.round,
            clock: format!(
                "{}:{:02}",
                into_round / SECONDS_A_MINUTE,
                into_round % SECONDS_A_MINUTE
            ),
        }
    }

    fn play_button(playing: bool, cx: &Context<Self>) -> Button {
        let (icon, tip) = if playing {
            (Ic::Pause, "Pause (Space)")
        } else {
            (Ic::Play, "Play (Space)")
        };
        Button::new("play-pause")
            .outline()
            .icon(icon)
            .tooltip(tip)
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_playing(cx)))
    }

    /// Loop and zoom, offered only while a flag's moment is on the map,
    /// where they mean something.
    fn flag_switches(replay: &Replay, cx: &Context<Self>) -> Vec<Button> {
        if !replay.shows_spot() {
            return Vec::new();
        }
        let looping = style::icon_button("toggle-loop", Ic::RotateCcw, "Play the moment again (L)")
            .selected(replay.loops())
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_loop(cx)));
        let zoom = style::icon_button("toggle-zoom", Ic::Focus, "Zoom to the moment (Z)")
            .selected(replay.zooms())
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_zoom(cx)));
        vec![looping, zoom]
    }

    /// Everything that moves the replay, in one row under the scrub bar.
    fn transport(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let playback = replay.playback();
        let previous = PlaybackCommand::PreviousRound;
        let next = PlaybackCommand::NextRound;
        let players = style::icon_button("toggle-players", Ic::Users, "Players (Tab)")
            .selected(self.shows_players)
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_players(cx)));

        style::row()
            .w_full()
            .items_center()
            .gap_1()
            .child(Self::icon_command(
                "previous-round",
                Ic::SkipBack,
                "Previous round",
                previous,
                cx,
            ))
            .child(Self::play_button(playback.playing, cx))
            .child(Self::icon_command(
                "next-round",
                Ic::SkipForward,
                "Next round",
                next,
                cx,
            ))
            .child(div().flex_1())
            .children(Self::flag_switches(replay, cx))
            .child(players)
            .child(self.speed_menu(playback.speed, cx))
    }

    fn radar_canvas(&self, replay: &Replay, cx: &Context<Self>) -> impl IntoElement + use<> {
        let players = &replay.open().players;
        let names = players
            .iter()
            .map(|player| SharedString::from(player.name.clone()))
            .collect();
        let my_place = self
            .me
            .and_then(|me| players.iter().position(|player| player.steam_id == me));
        let job = ReplayPaintJob {
            replay: self.replay.clone(),
            radar: self.radar.clone(),
            draw_list: self.draw_list.clone(),
            t: style::stage_side_color(Side::T),
            ct: style::stage_side_color(Side::Ct),
            outline: style::stage_color(),
            floor: style::stage_raised_color(),
            good: style::good_color(cx),
            warn: style::warn_color(cx),
            names: Rc::new(names),
            me: my_place.and_then(|place| u8::try_from(place).ok().map(PlayerSlot)),
            label: style::stage_text_color(),
            label_back: style::stage_overlay_color(),
        };
        let background = style::stage_color();
        canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                window.paint_quad(fill(bounds, background));
                paint_replay(&job, bounds, window, cx);
            },
        )
        .size_full()
    }

    /// The map as large as its dark stage allows, with the heads-up
    /// display, the kill feed and the rosters over its corners.
    fn stage(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let rosters = self.shows_players.then(|| {
            [Side::T, Side::Ct].map(|side| roster_overlay(replay, &self.roster, side, cx))
        });
        style::stage(cx)
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(self.radar_canvas(replay, cx))
            .child(hud(Self::hud_line(replay), &self.roster, cx))
            .child(kill_feed(replay))
            .children(rosters.into_iter().flatten())
    }

    /// Under the stage: the rounds, the scrub bar with the round's marks
    /// across it, what moves the replay, and the round's story.
    fn controls(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let scrub = div()
            .relative()
            .w_full()
            .child(Slider::new(&self.scrub).horizontal())
            .child(timeline_strip(replay, cx));
        style::column()
            .w_full()
            .flex_none()
            .pt_3()
            .gap_2()
            .child(self.round_strip(replay, cx))
            .child(scrub)
            .child(self.transport(replay, cx))
            .children(round_story(replay, cx))
    }
}

impl Render for ReplayPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.request_tick(window, cx);
        self.move_scrub_bar(window, cx);
        let replay = self.replay.clone();
        let replay = replay.borrow();
        let Some(replay) = replay.as_ref() else {
            return style::column().size_full();
        };
        if let Some((player, _)) = &self.clip_player {
            // In full screen the window draws the player over everything.
            if player.read(cx).is_full() {
                return style::column().size_full();
            }
            return style::column().size_full().child(player.clone());
        }
        replay.fill_roster(&mut self.roster);
        style::column()
            .size_full()
            .child(self.stage(replay, cx))
            .child(self.controls(replay, cx))
    }
}

/// What one square of the strip of rounds shows.
#[derive(Clone, Copy)]
struct RoundSquare {
    number: u16,
    winner: Side,
    is_on_show: bool,
    is_flagged: bool,
}

fn speed_label(speed: Speed) -> &'static str {
    match speed {
        Speed::Quarter => "0.25x",
        Speed::Half => "0.5x",
        Speed::Normal => "1x",
        Speed::Double => "2x",
        Speed::Quadruple => "4x",
    }
}

/// A PNG file's bytes as a texture. A file that is not a picture gives none.
fn radar_image(png: Vec<u8>, cx: &mut Context<ReplayPanel>) -> Option<Arc<RenderImage>> {
    let image = Image::from_bytes(ImageFormat::Png, png);
    image.to_image_data(cx.svg_renderer()).ok()
}
