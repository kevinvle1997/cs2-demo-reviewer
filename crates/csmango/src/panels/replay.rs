use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use csmango_engine::{
    DrawList, FindingFilter, PlaybackCommand, PlayerSlot, Redraw, RosterLine, RoundFact,
    RoundRequest, RoundTicks, Side, Speed, Tick, clock_text, lower_level_top, round_share,
    round_time,
};
use csmango_feature_replay::{Replay, ReplayMoment};
use gpui_kit::component::Selectable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, RenderImage, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div, fill, px,
};

use crate::draw_pace::behind_the_game_every;
use crate::frame_loop::FrameLoop;
use crate::keys::{AppCommand, Scope, key_in, with_key};
use crate::panels::clip_frames::Video;
use crate::panels::clip_player::{
    ClipPlayer, ClipPlayerEvent, ClipsReadEarly, ClipsToPlay, side_by_side_size,
};
use crate::panels::replay_canvas::{ReplayPaintJob, paint_replay};
use crate::panels::replay_side::{
    HudLine, hud, kill_feed, roster_overlay, round_story, timeline_strip,
};
use crate::panels::scoreboard::scoreboard_table;
use crate::radar_image::{decode_png_then, placeholder_radar};
use crate::space;
use crate::store_thread::{OpenedMatch, RetunedFindings, StoreHandle, StoreRequest};
use crate::style::{self, Ic};
use crate::user_state::UserState;

const SCRUB_STEP: f32 = 0.001;
const ROUND_BOX_HEIGHT: f32 = 22.0;
const ROUND_BOX_MAX_WIDTH: f32 = 56.0;
const ROUND_CORNER: f32 = 4.0;
const ROUND_FLAG_SIZE: f32 = 6.0;
const ROUND_GAP: f32 = 3.0;
const HALF_TIME_GAP: f32 = 10.0;
const OTHER_ROUND_TINT: f32 = 0.10;
/// The speeds as the menu lists them, slowest first.
pub(crate) const SPEEDS: [Speed; 5] = [
    Speed::Quarter,
    Speed::Half,
    Speed::Normal,
    Speed::Double,
    Speed::Quadruple,
];

/// A match was opened. What the panels of the open match keep about it
/// is about another match from here on.
pub(crate) struct MatchOpened;

/// The open match's flags were made again with other limits.
pub(crate) struct FindingsChanged;

/// A death's clips played to their end, and Settings asks for the next.
pub(crate) struct ClipsEnded;

// The one writer of the shared replay says when it has written a new
// match or new flags. A panel that shows either hears it here, where it
// is made, and no list of such panels is kept.
impl EventEmitter<MatchOpened> for ReplayPanel {}
impl EventEmitter<FindingsChanged> for ReplayPanel {}
impl EventEmitter<ClipsEnded> for ReplayPanel {}

pub(crate) struct ReplayPanel {
    frame_loop: Entity<FrameLoop>,
    store: StoreHandle,
    user: Entity<UserState>,
    replay: Rc<RefCell<Option<Replay>>>,
    radar: Option<Arc<RenderImage>>,
    /// The map whose whole radar `radar` is. `None` while a stand-in shows.
    radar_of: Option<String>,
    /// The grid drawn where a map has no radar image, made once.
    placeholder: Arc<RenderImage>,
    scrub: Entity<SliderState>,
    draw_list: Rc<RefCell<DrawList>>,
    roster: Vec<RosterLine>,
    scrub_is_stale: bool,
    tick_requested: bool,
    last_tick: Option<Instant>,
    asked_round: Option<u16>,
    shows_players: bool,
    flagged_rounds: Vec<u16>,
    clip_player: Option<(Entity<ClipPlayer>, Subscription)>,
    clips_read_early: ClipsReadEarly,
    _scrubbed: Subscription,
}

impl ReplayPanel {
    pub(crate) fn new(
        frame_loop: Entity<FrameLoop>,
        user: Entity<UserState>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&frame_loop, |_, _, cx| cx.notify()).detach();
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        let scrub = cx.new(|_| SliderState::new().min(0.).max(1.).step(SCRUB_STEP));
        let scrubbed = cx.subscribe(&scrub, |panel, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            panel.command(PlaybackCommand::Scrub(value.end()), cx);
        });
        let placeholder = placeholder_radar();
        Self {
            frame_loop,
            store,
            user,
            replay: Rc::default(),
            radar: Some(placeholder.clone()),
            radar_of: None,
            placeholder,
            scrub,
            draw_list: Rc::default(),
            roster: Vec::new(),
            scrub_is_stale: false,
            tick_requested: false,
            last_tick: None,
            asked_round: None,
            shows_players: false,
            flagged_rounds: Vec::new(),
            clip_player: None,
            clips_read_early: ClipsReadEarly::default(),
            _scrubbed: scrubbed,
        }
    }

    /// Shows an opened match. Its map's radar is decoded in the
    /// background, unless the match before was on the same map. Until it
    /// is, `small` stands in: the copy Matches draws its tiles from,
    /// stretched, or the grid where there is none.
    pub(crate) fn show_match(
        &mut self,
        opened: OpenedMatch,
        small: Option<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) {
        let map = opened.opened.open.header.map.clone();
        if self.radar_of.as_deref() != Some(map.as_str()) {
            self.radar = Some(small.unwrap_or_else(|| self.placeholder.clone()));
            self.radar_of = None;
            if let Some(png) = opened.radar_png {
                self.show_radar(&map, png, cx);
            }
        }
        self.asked_round = None;
        self.scrub_is_stale = true;
        self.clip_player = None;
        self.clips_read_early.forget();
        let mut replay = Replay::new(opened.opened);
        let start_speed = self.user.read(cx).settings().replay.start_speed;
        if let Some(replay) = replay.as_mut() {
            replay.command(PlaybackCommand::SetSpeed(start_speed));
        }
        *self.replay.borrow_mut() = replay;
        cx.emit(MatchOpened);
        cx.notify();
    }

    pub(crate) fn show_retuned(&mut self, retuned: RetunedFindings, cx: &mut Context<Self>) {
        let mut replay = self.replay.borrow_mut();
        let Some(replay) = replay.as_mut() else {
            return;
        };
        if replay.open().match_id != retuned.match_id {
            return;
        }
        replay.show_findings(retuned.findings, retuned.metrics);
        cx.emit(FindingsChanged);
        cx.notify();
    }

    /// Shows a map's radar once it is decoded, if that map is still the
    /// one on show by then.
    pub(crate) fn show_radar(&mut self, map: &str, png: Vec<u8>, cx: &mut Context<Self>) {
        let map = map.to_owned();
        decode_png_then(png, cx, move |panel, image, cx| {
            let is_on_show = panel
                .replay
                .borrow()
                .as_ref()
                .is_some_and(|replay| replay.open().header.map == map);
            if is_on_show {
                panel.radar = Some(image);
                panel.radar_of = Some(map);
                cx.notify();
            }
        });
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

    pub(crate) fn show_flagged_rounds(&mut self, rounds: Vec<u16>, cx: &mut Context<Self>) {
        self.flagged_rounds = rounds;
        cx.notify();
    }

    pub(crate) fn play_clips(
        &mut self,
        play: ClipsToPlay,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handed = self
            .clip_player
            .take()
            .map(|(player, _)| player.update(cx, |player, _| player.hand_on(window)))
            .unwrap_or_default()
            .with_read_early(&mut self.clips_read_early);
        if self.is_playing() {
            self.command(PlaybackCommand::TogglePlaying, cx);
        }
        let full = play.start.full;
        let player = cx.new(|cx| ClipPlayer::new(play, handed, cx));
        if full && !player.read(cx).is_full() {
            player.update(cx, |player, cx| player.toggle_full(window, cx));
        }
        let closed = cx.subscribe(&player, |panel, _, event: &ClipPlayerEvent, cx| {
            match event {
                ClipPlayerEvent::Closed => panel.clip_player = None,
                ClipPlayerEvent::Ended => cx.emit(ClipsEnded),
                ClipPlayerEvent::FullScreen => {}
            }
            cx.notify();
        });
        self.clip_player = Some((player, closed));
        cx.notify();
    }

    /// Starts reading a death's clips before Play here, unless a player
    /// already shows them or is full screen, where N reads ahead itself.
    pub(crate) fn read_clips_early(&mut self, files: &[PathBuf], video: &Video, cx: &App) {
        let player = self.clip_player.as_ref().map(|(player, _)| player.read(cx));
        let needless = player.is_some_and(|player| player.is_full() || player.plays(files));
        if needless {
            return;
        }
        self.clips_read_early
            .read(files, video, side_by_side_size(cx));
    }

    /// Closes the player and stops reading early where they hold any of
    /// these files, so that they can be deleted: Windows keeps a file that
    /// FFmpeg reads from being removed.
    pub(crate) fn let_go_of(
        &mut self,
        files: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clips_read_early.forget();
        let holds = self
            .clip_player
            .as_ref()
            .is_some_and(|(player, _)| player.read(cx).holds_any(files));
        if let Some((player, _)) = self.clip_player.as_ref().filter(|_| holds) {
            player.update(cx, |player, cx| player.close(window, cx));
        }
    }

    pub(crate) fn close_what_lies_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.clip_player.as_ref() {
            Some((player, _)) if player.read(cx).is_full() => {
                player.update(cx, |player, cx| player.toggle_full(window, cx));
            }
            Some((player, _)) => player.update(cx, |player, cx| player.close(window, cx)),
            None => self.hide_players(cx),
        }
    }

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

    pub(crate) fn full_clip_player(&self, cx: &App) -> Option<Entity<ClipPlayer>> {
        let (player, _) = self.clip_player.as_ref()?;
        player.read(cx).is_full().then(|| player.clone())
    }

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

    /// Tab: with clips shown it switches the view in full screen;
    /// otherwise it shows or hides the players.
    pub(crate) fn toggle_players(&mut self, cx: &mut Context<Self>) {
        if let Some((player, _)) = &self.clip_player {
            player.update(cx, ClipPlayer::switch_view);
            return;
        }
        self.shows_players = !self.shows_players;
        cx.notify();
    }

    pub(crate) fn scoreboard(&self, cx: &App) -> Option<Div> {
        let replay = self.replay.borrow();
        let me = self.user.read(cx).settings().my_steam_id;
        Some(scoreboard_table(replay.as_ref()?, me, cx))
    }

    pub(crate) fn shared_replay(&self) -> Rc<RefCell<Option<Replay>>> {
        self.replay.clone()
    }

    pub(crate) fn go_to_flag(&mut self, finding: usize, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.go_to_flag(finding);
        }
        self.scrub_is_stale = true;
        self.ask_for_a_missing_round();
        cx.notify();
    }

    pub(crate) fn toggle_loop(&mut self, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.toggle_loop();
        }
        cx.notify();
    }

    pub(crate) fn toggle_zoom(&mut self, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.toggle_zoom();
        }
        cx.notify();
    }

    pub(crate) fn leave_flag(&mut self, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.leave_spot();
        }
        cx.notify();
    }

    pub(crate) fn go_to_moment(&mut self, moment: &ReplayMoment, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.go_to_moment(moment);
        }
        self.scrub_is_stale = true;
        self.ask_for_a_missing_round();
        cx.notify();
    }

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

    pub(crate) fn show_flags(&mut self, filter: FindingFilter, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.show_flags(filter);
        }
        cx.notify();
    }

    pub(crate) fn show_bookmarks(&mut self, bookmarks: Vec<(u16, Tick)>, cx: &mut Context<Self>) {
        if let Some(replay) = self.replay.borrow_mut().as_mut() {
            replay.show_bookmarks(bookmarks);
        }
        cx.notify();
    }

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
        self.scrub_is_stale = !matches!(command, PlaybackCommand::Scrub(_));
        self.ask_for_a_missing_round();
        cx.notify();
    }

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
        let behind_the_game = frame_loop.draws_behind_the_game(window, cx);
        self.tick_requested = true;
        if behind_the_game {
            self.tick_after_a_wait(window, cx);
            return;
        }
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

    /// Behind the game the replay moves on a timer, not with the display:
    /// asking for the next frame would draw the whole window at each of
    /// the display's refreshes.
    fn tick_after_a_wait(&self, window: &Window, cx: &mut Context<Self>) {
        let wait = behind_the_game_every(cx);
        cx.spawn_in(window, async move |panel, cx| {
            cx.background_executor().timer(wait).await;
            let _gone = panel.update_in(cx, |panel, window, cx| panel.tick(window, cx));
        })
        .detach();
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

    fn round_strip(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let rounds = &replay.open().rounds;
        let now = replay.playback().round;
        // In a narrow replay the rounds go on in a second line rather than
        // past its edge.
        let strip = style::row().w_full().flex_wrap().gap(px(ROUND_GAP));
        rounds
            .iter()
            .enumerate()
            .fold(strip, |strip, (place, round)| {
                let square = RoundSquare {
                    number: round.number,
                    winner: round.winner,
                    is_on_show: round.number == now,
                    is_flagged: self.flagged_rounds.contains(&round.number),
                };
                let strip = strip.child(self.round_square(square, cx));
                if is_a_break_after(rounds, place) {
                    return strip.child(div().flex_none().w(px(HALF_TIME_GAP)));
                }
                strip
            })
    }

    fn round_square(&self, round: RoundSquare, cx: &Context<Self>) -> Stateful<Div> {
        let color = style::side_color(round.winner, cx);
        let number = round.number;
        let label = style::digits(number.to_string(), cx).text_size(style::CAPTION);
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

    fn hud_line(replay: &Replay) -> HudLine {
        let playback = replay.playback();
        let into_round = round_time(playback, &replay.open().rounds).as_secs();
        HudLine {
            round: playback.round,
            clock: clock_text(u32::try_from(into_round).unwrap_or(u32::MAX)),
            two_floors: lower_level_top(&replay.open().header.map).is_some(),
        }
    }

    fn play_button(playing: bool, cx: &Context<Self>) -> Button {
        let (icon, does) = if playing {
            (Ic::Pause, "Pause")
        } else {
            (Ic::Play, "Play")
        };
        let toggle = AppCommand::Playback(PlaybackCommand::TogglePlaying);
        Button::new("play-pause")
            .secondary()
            .icon(style::button_icon(icon))
            .tooltip(with_key(does, key_in(Scope::Match, toggle)))
            .on_click(cx.listener(|panel, _, _, cx| {
                panel.command(PlaybackCommand::TogglePlaying, cx);
            }))
    }

    fn flag_switches(replay: &Replay, cx: &Context<Self>) -> Vec<Button> {
        if !replay.shows_spot() {
            return Vec::new();
        }
        let tip = |does, run| with_key(does, key_in(Scope::Match, run));
        let looping = style::icon_button(
            "toggle-loop",
            Ic::RotateCcw,
            tip("Replay", AppCommand::Loop),
        )
        .selected(replay.loops())
        .on_click(cx.listener(|panel, _, _, cx| panel.toggle_loop(cx)));
        let zoom = style::icon_button("toggle-zoom", Ic::Focus, tip("Zoom", AppCommand::Zoom))
            .selected(replay.zooms())
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_zoom(cx)));
        vec![looping, zoom]
    }

    fn transport(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let playback = replay.playback();
        let previous = PlaybackCommand::PreviousRound;
        let next = PlaybackCommand::NextRound;
        let tip = with_key("Players", key_in(Scope::Match, AppCommand::Players));
        let players = style::icon_button("toggle-players", Ic::Users, tip)
            .selected(self.shows_players)
            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_players(cx)));

        style::row()
            .w_full()
            .items_center()
            .gap(space::S4)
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
            .user
            .read(cx)
            .settings()
            .my_steam_id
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
            drawn: self.user.read(cx).settings().replay,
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

    fn controls(&self, replay: &Replay, cx: &Context<Self>) -> Div {
        let scrub = div()
            .relative()
            .w_full()
            .child(Slider::new(&self.scrub).horizontal())
            .child(timeline_strip(replay, cx));
        style::column()
            .w_full()
            .flex_none()
            .pt(space::S12)
            .gap(space::S8)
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

#[derive(Clone, Copy)]
struct RoundSquare {
    number: u16,
    winner: Side,
    is_on_show: bool,
    is_flagged: bool,
}

pub(crate) fn speed_label(speed: Speed) -> &'static str {
    match speed {
        Speed::Quarter => "0.25x",
        Speed::Half => "0.5x",
        Speed::Normal => "1x",
        Speed::Double => "2x",
        Speed::Quadruple => "4x",
    }
}

/// Whether the strip leaves a gap after the round at `place`: at the end
/// of each half, of regulation and of each overtime.
fn is_a_break_after(rounds: &[RoundFact], place: usize) -> bool {
    sides_swap_after(rounds, place) || ends_a_period(rounds, place)
}

fn sides_swap_after(rounds: &[RoundFact], place: usize) -> bool {
    let next = rounds.get(place + 1);
    next.is_some_and(|next| next.t_team != rounds[place].t_team)
}

/// The end of regulation or of an overtime, where the teams keep their
/// sides, so no swap shows it. Each period is two of its halves, and a
/// half is as long as the rounds before the first swap in it.
fn ends_a_period(rounds: &[RoundFact], place: usize) -> bool {
    let played = place + 1;
    let is_last = played >= rounds.len();
    let Some(half) = rounds_to_a_swap(rounds, 0) else {
        return false;
    };
    let regulation = 2 * half;
    if is_last || played < regulation {
        return false;
    }
    if played == regulation {
        return true;
    }
    let Some(overtime_half) = rounds_to_a_swap(rounds, regulation) else {
        return false;
    };
    (played - regulation).is_multiple_of(2 * overtime_half)
}

/// How many rounds from `from` are played before the sides swap.
fn rounds_to_a_swap(rounds: &[RoundFact], from: usize) -> Option<usize> {
    let swap = (from..rounds.len()).find(|place| sides_swap_after(rounds, *place))?;
    Some(swap + 1 - from)
}

#[cfg(test)]
mod tests {
    use csmango_engine::{RoundFact, Side, Team, Tick};

    use super::is_a_break_after;

    fn rounds_with_t(t_teams: &[Team]) -> Vec<RoundFact> {
        let round = |(place, t_team): (usize, &Team)| RoundFact {
            number: u16::try_from(place + 1).expect("a few rounds"),
            start: Tick(0),
            freeze_end: Tick(0),
            end: Tick(0),
            last: Tick(0),
            winner: Side::T,
            t_team: *t_team,
            lineup: 0,
            reason: String::new(),
        };
        t_teams.iter().enumerate().map(round).collect()
    }

    #[test]
    fn a_13_3_match_shows_half_time_after_round_12_not_after_round_8() {
        let first_half = [Team::A; 12];
        let second_half = [Team::B; 4];
        let rounds = rounds_with_t(&[first_half.as_slice(), &second_half].concat());
        assert_eq!(
            gaps_after(&rounds),
            [12],
            "the one gap is where the sides swap, after round 12"
        );
    }

    fn gaps_after(rounds: &[RoundFact]) -> Vec<u16> {
        (0..rounds.len())
            .filter(|place| is_a_break_after(rounds, *place))
            .map(|place| rounds[place].number)
            .collect()
    }

    #[test]
    fn overtime_shows_the_end_of_regulation_and_each_half_and_end_of_overtime() {
        let (a, b) = (Team::A, Team::B);
        let (regulation_a, regulation_b) = ([a; 12], [b; 12]);
        let (overtime_a, overtime_b) = ([a; 3], [b; 3]);
        let halves = [
            regulation_a.as_slice(),
            &regulation_b,
            // Overtime starts on the sides regulation ended on.
            &overtime_b,
            &overtime_a,
            &overtime_a,
            &overtime_b,
        ];
        let rounds = rounds_with_t(&halves.concat());
        assert_eq!(
            gaps_after(&rounds),
            [12, 24, 27, 30, 33],
            "a gap after half time, regulation, and each half of overtime, none after the last"
        );
        let one_overtime = rounds_with_t(&halves[..4].concat());
        assert_eq!(
            gaps_after(&one_overtime),
            [12, 24, 27],
            "a 30-round match breaks after 12, 24 and 27"
        );
    }
}
