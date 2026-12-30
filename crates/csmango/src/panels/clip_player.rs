use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use csmango_engine::{
    ClipClock, DrawPace, FULL_PLAYER_HEIGHT, FULL_PLAYER_WIDTH, FramesHeld, ListStep,
    PLAYER_FRAMES_PER_SECOND, PLAYER_HEIGHT, PLAYER_WIDTH, PlaybackCommand, PlayerSpeed, ReadFor,
    TimeTaken, player_height, player_width,
};
use gpui_kit::component::Selectable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::{
    App, Bounds, Context, Corners, Div, EventEmitter, FontWeight, Global, IntoElement,
    ParentElement as _, Pixels, Render, RenderImage, SharedString, Styled as _, WeakEntity, Window,
    canvas, div, fill, point, px, size,
};

use crate::draw_pace::{behind_the_game_every, pace_now};
use crate::keys::{AppCommand, ClipsCommand, key_on, with_key};
use crate::panels::clip_frames::{Decoded, Decoder, FrameSize, Jpeg, Reading, Video};
use crate::perf_watch;
use crate::space;
use crate::store_thread::sentence;
use crate::style::{self, Ic};
use crate::workspace::Screen;

const VIEW_GAP: f32 = 12.0;
const SPEEDS: [PlayerSpeed; 3] = [PlayerSpeed::Quarter, PlayerSpeed::Half, PlayerSpeed::Normal];
/// Said where a view is when FFmpeg started but sent no frame.
/// FFmpeg started and no frame came: the file is gone, cut short or not a
/// video. Why FFmpeg did not start is said in the problem's own sentence.
const NOT_READ: &str = "This clip can't be read.";
/// Frames decoded ahead of the clock while it plays: a frame lasts 33 ms
/// at 1x and a full-size decode can take 30 ms on a slow PC.
const DECODED_AHEAD: usize = 2;
/// Readings kept for N and P in full screen: the clip before and the clip
/// after, two views each, about 30 MB a view.
const SPARE_READINGS: usize = 4;
/// Frames behind the clock that may stand in while its own frame decodes:
/// on a slow PC the clock moves on before a decode comes back.
const STAND_IN_FRAMES: usize = 8;
/// "Loading clip…" waits this long: a clip read ahead shows within a few
/// frames, and a note flashed for that long reads as a flicker.
const LOADING_NOTE_AFTER: Duration = Duration::from_millis(300);
/// A picture has to keep a new size this long before its clip is read
/// again: a window dragged wider passes through many sizes on the way.
const SIZE_SETTLES: Duration = Duration::from_millis(300);
/// The largest frames each layout reads, and what it reads until a
/// picture has been drawn and measured.
const SIDE_BY_SIDE: FrameSize = FrameSize {
    width: PLAYER_WIDTH,
    height: PLAYER_HEIGHT,
};
const FULL_SCREEN: FrameSize = FrameSize {
    width: FULL_PLAYER_WIDTH,
    height: FULL_PLAYER_HEIGHT,
};

/// The sizes clips were last read at. Kept between players, so that the
/// next clip, and a clip read before Play here, start at the size this
/// window draws them.
#[derive(Clone, Copy)]
struct SizesRead {
    side_by_side: FrameSize,
    full: FrameSize,
}

impl Default for SizesRead {
    fn default() -> Self {
        Self {
            side_by_side: SIDE_BY_SIDE,
            full: FULL_SCREEN,
        }
    }
}

impl Global for SizesRead {}

fn size_for(full: bool, cx: &App) -> FrameSize {
    let sizes = cx.try_global::<SizesRead>().copied().unwrap_or_default();
    if full { sizes.full } else { sizes.side_by_side }
}

/// The size to read a death's clips at before Play here shows them.
pub(crate) fn side_by_side_size(cx: &App) -> FrameSize {
    size_for(false, cx)
}

/// How wide a view's picture was when it last drew, in the display's own
/// pixels, and in which layout.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Drawn {
    full: bool,
    width: u32,
}

impl Drawn {
    /// The frames that cover the picture and no more, up to the largest
    /// its layout reads.
    fn frames(self) -> FrameSize {
        let widest = if self.full { FULL_SCREEN } else { SIDE_BY_SIDE };
        let width = player_width(self.width, widest.width);
        FrameSize {
            width,
            height: player_height(width),
        }
    }
}

/// Tells the player how wide its pictures draw. Only painting knows.
struct Measure {
    drawn: Rc<Cell<Option<Drawn>>>,
    full: bool,
    player: WeakEntity<ClipPlayer>,
}

impl Measure {
    fn note(&self, width: Pixels, window: &mut Window) {
        let width = (f32::from(width) * window.scale_factor()).ceil();
        let now = Drawn {
            full: self.full,
            width: width as u32,
        };
        if self.drawn.replace(Some(now)) == Some(now) {
            return;
        }
        // A paused player draws nothing by itself, and would not see it.
        let player = self.player.clone();
        window.on_next_frame(move |_, cx| {
            player.update(cx, |_, cx| cx.notify()).ok();
        });
    }
}

pub(crate) struct ClipToPlay {
    pub(crate) label: &'static str,
    pub(crate) file: PathBuf,
}

pub(crate) struct ClipsToPlay {
    pub(crate) title: SharedString,
    pub(crate) clips: Vec<ClipToPlay>,
    pub(crate) video: Video,
    /// The next recorded death's views, read ahead in full screen so N
    /// shows them at once.
    pub(crate) next_clip: Vec<PathBuf>,
    /// The screen whose list plays them. Its keys are the ones the player
    /// names.
    pub(crate) list: Screen,
    pub(crate) start: PlayerStart,
}

/// What a player leaves to the one that takes its place: whether it was
/// full screen, on which view, and every frame it had read.
#[derive(Default)]
pub(crate) struct HandedOn {
    full: Option<usize>,
    readings: Vec<Reading>,
    /// The speed it played at, so N and the next death keep it.
    speed: Option<PlayerSpeed>,
}

impl HandedOn {
    pub(crate) fn with_read_early(mut self, early: &mut ClipsReadEarly) -> Self {
        self.readings.append(&mut early.readings);
        self
    }
}

/// The open death's clips, read while the user looks at the row so that
/// Play here starts at once: FFmpeg takes 0.2 to 0.4 s to its first frame.
#[derive(Default)]
pub(crate) struct ClipsReadEarly {
    readings: Vec<Reading>,
}

impl ClipsReadEarly {
    pub(crate) fn read(&mut self, files: &[PathBuf], video: &Video, size: FrameSize) {
        self.readings
            .retain(|reading| files.iter().any(|file| reading.is_of(file, size)));
        let missing: Vec<&PathBuf> = files
            .iter()
            .filter(|file| {
                !self
                    .readings
                    .iter()
                    .any(|reading| reading.is_of(file, size))
            })
            .collect();
        for file in missing {
            self.readings
                .push(Reading::start(file.clone(), video, size, ReadFor::Now));
        }
    }

    pub(crate) fn forget(&mut self) {
        self.readings.clear();
    }
}

pub(crate) enum ClipPlayerEvent {
    Closed,
    FullScreen,
    /// Every view played to its end, and Settings asks for the next.
    Ended,
}

pub(crate) fn player_speed_label(speed: PlayerSpeed) -> &'static str {
    match speed {
        PlayerSpeed::Quarter => "0.25x",
        PlayerSpeed::Half => "0.5x",
        PlayerSpeed::Normal => "1x",
    }
}

/// How Settings > Clips asks a player to start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PlayerStart {
    pub(crate) speed: PlayerSpeed,
    pub(crate) full: bool,
    /// The next death plays at the end, where there is one.
    pub(crate) then_next: bool,
}

struct OnShow {
    jpeg: Jpeg,
    image: Arc<RenderImage>,
}

struct View {
    label: &'static str,
    file: PathBuf,
    reading: Reading,
    /// The same view at the size asked for last. The old frames stay on
    /// show until it reaches the clock, so a size change never blanks it.
    coming: Option<Reading>,
    decoder: Decoder,
    on_show: Option<OnShow>,
    decoded: Vec<Decoded>,
    asked: Vec<Jpeg>,
    measured: Vec<TimeTaken>,
}

impl View {
    fn new(clip: ClipToPlay, reading: Reading) -> Self {
        Self {
            label: clip.label,
            file: clip.file,
            reading,
            coming: None,
            decoder: Decoder::start(),
            on_show: None,
            decoded: Vec::new(),
            asked: Vec::new(),
            measured: Vec::new(),
        }
    }

    fn failed(&self) -> bool {
        self.reading.is_complete() && self.reading.frames().is_empty() && self.coming.is_none()
    }

    fn read_at(&mut self, size: FrameSize, video: &Video) {
        if self.reading.is_of(&self.file, size) {
            self.coming = None;
            return;
        }
        let asked_already = self
            .coming
            .as_ref()
            .is_some_and(|coming| coming.is_of(&self.file, size));
        if !asked_already {
            self.coming = Some(Reading::start(self.file.clone(), video, size, ReadFor::Now));
        }
    }

    /// True when the screen has news: a first frame, the end of the clip,
    /// or the frames at a new size taking over.
    fn take_arrived(&mut self, frame: usize) -> bool {
        let mut news = self.reading.take_arrived();
        self.measured.extend(self.reading.take_first_frame_wait());
        if let Some(coming) = &mut self.coming {
            coming.take_arrived();
            self.measured.extend(coming.take_first_frame_wait());
        }
        news |= self.take_over_when_caught_up(frame);
        for decoded in self.decoder.take_decoded() {
            self.measured.push(decoded.took);
            self.asked.retain(|jpeg| !decoded.is_of(jpeg));
            self.decoded.push(decoded);
        }
        news
    }

    fn take_over_when_caught_up(&mut self, frame: usize) -> bool {
        // A size that would not read leaves the frames there are on show.
        self.coming
            .take_if(|coming| coming.is_complete() && coming.frames().is_empty());
        let caught_up = self
            .coming
            .take_if(|coming| coming.is_complete() || coming.frames().len() > frame);
        let Some(coming) = caught_up else {
            return false;
        };
        self.reading = coming;
        true
    }

    /// Puts the clock's frame on show once it is decoded, and asks for it
    /// and the frames after it. True when the picture changed.
    fn bring_up(&mut self, frame: usize, ahead: usize, stale: &mut Vec<Arc<RenderImage>>) -> bool {
        let frames = self.reading.frames();
        let Some(last) = frames.len().checked_sub(1) else {
            return false;
        };
        let frame = frame.min(last);
        let first = frame.saturating_sub(STAND_IN_FRAMES);
        let usable = frames[first..=(frame + ahead).min(last)].to_vec();
        let (behind, wanted) = usable.split_at(frame - first);
        let shown = self.show_newest(behind, wanted, stale);
        let (kept, dropped): (Vec<Decoded>, Vec<Decoded>) = std::mem::take(&mut self.decoded)
            .into_iter()
            .partition(|decoded| usable.iter().any(|jpeg| decoded.is_of(jpeg)));
        self.decoded = kept;
        stale.extend(dropped.into_iter().filter_map(|decoded| decoded.image));
        self.ask_for(wanted);
        shown
    }

    /// Shows the clock's frame or, while it decodes, the newest decoded
    /// frame before it, unless what is on show is newer still.
    fn show_newest(
        &mut self,
        behind: &[Jpeg],
        wanted: &[Jpeg],
        stale: &mut Vec<Arc<RenderImage>>,
    ) -> bool {
        let up_to_the_clock: Vec<&Jpeg> = behind.iter().chain(wanted.first()).collect();
        let newest = up_to_the_clock
            .iter()
            .enumerate()
            .rev()
            .find_map(|(place, jpeg)| {
                // A frame that would not decode stays in `decoded` so it is not
                // asked for again, and is never shown.
                let found = self
                    .decoded
                    .iter()
                    .position(|decoded| decoded.is_of(jpeg) && decoded.image.is_some())?;
                Some((place, found))
            });
        let Some((place, found)) = newest else {
            return false;
        };
        let on_show_at = self.on_show.as_ref().and_then(|shown| {
            up_to_the_clock
                .iter()
                .position(|jpeg| Arc::ptr_eq(jpeg, &shown.jpeg))
        });
        if on_show_at.is_some_and(|on_show_at| on_show_at >= place) {
            return false;
        }
        let decoded = self.decoded.swap_remove(found);
        let Some(image) = decoded.image else {
            return false;
        };
        let old = self.on_show.replace(OnShow {
            jpeg: decoded.jpeg,
            image,
        });
        stale.extend(old.map(|old| old.image));
        true
    }

    fn ask_for(&mut self, wanted: &[Jpeg]) {
        let missing: Vec<Jpeg> = wanted
            .iter()
            .filter(|jpeg| !self.is_decoded(jpeg))
            .cloned()
            .collect();
        let asked_already = missing
            .iter()
            .all(|jpeg| self.asked.iter().any(|asked| Arc::ptr_eq(asked, jpeg)));
        if asked_already {
            return;
        }
        self.decoder.ask(missing.clone());
        self.asked = missing;
    }

    fn is_on_show(&self, jpeg: &Jpeg) -> bool {
        self.on_show
            .as_ref()
            .is_some_and(|shown| Arc::ptr_eq(&shown.jpeg, jpeg))
    }

    fn is_decoded(&self, jpeg: &Jpeg) -> bool {
        self.is_on_show(jpeg) || self.decoded.iter().any(|decoded| decoded.is_of(jpeg))
    }

    fn is_waiting(&self, frame: usize) -> bool {
        let frames = self.reading.frames();
        let behind = frames
            .get(frame.min(frames.len().saturating_sub(1)))
            .is_some_and(|jpeg| !self.is_decoded(jpeg));
        behind || !self.reading.is_complete() || self.coming.is_some() || !self.asked.is_empty()
    }

    fn has_begun(&self) -> bool {
        !self.reading.frames().is_empty() || self.reading.is_complete()
    }

    fn into_readings(self, stale: &mut Vec<Arc<RenderImage>>) -> impl Iterator<Item = Reading> {
        stale.extend(self.on_show.map(|shown| shown.image));
        stale.extend(self.decoded.into_iter().filter_map(|decoded| decoded.image));
        std::iter::once(self.reading).chain(self.coming)
    }
}

pub(crate) struct ClipPlayer {
    title: SharedString,
    views: Vec<View>,
    video: Video,
    next_clip: Vec<PathBuf>,
    then_next: bool,
    list: Screen,
    spare: Vec<Reading>,
    full: bool,
    shown: usize,
    clock: ClipClock,
    last_tick: Option<Instant>,
    tick_requested: bool,
    stale: Vec<Arc<RenderImage>>,
    started: Instant,
    loading_note_shown: bool,
    drawn: Rc<Cell<Option<Drawn>>>,
    /// A size the picture asks for that the clip is not read at, and
    /// since when it has asked.
    settling: Option<(FrameSize, Instant)>,
}

impl EventEmitter<ClipPlayerEvent> for ClipPlayer {}

impl ClipPlayer {
    pub(crate) fn new(play: ClipsToPlay, handed: HandedOn, cx: &App) -> Self {
        let mut clock = ClipClock::new(PLAYER_FRAMES_PER_SECOND);
        clock.playing = true;
        clock.speed = handed.speed.unwrap_or(play.start.speed);
        let then_next = play.start.then_next && !play.next_clip.is_empty();
        let full = handed.full.is_some();
        let size = size_for(full, cx);
        let mut readings = handed.readings;
        let views: Vec<View> = play
            .clips
            .into_iter()
            .map(|clip| {
                let reading = take_reading(&mut readings, &clip.file, size).unwrap_or_else(|| {
                    Reading::start(clip.file.clone(), &play.video, size, ReadFor::Now)
                });
                View::new(clip, reading)
            })
            .collect();
        let spare = if full { readings } else { Vec::new() };
        let shown = handed.full.unwrap_or(0).min(views.len().saturating_sub(1));
        Self {
            title: play.title,
            views,
            video: play.video,
            next_clip: play.next_clip,
            then_next,
            list: play.list,
            spare,
            full,
            shown,
            clock,
            last_tick: None,
            tick_requested: false,
            stale: Vec::new(),
            started: Instant::now(),
            loading_note_shown: false,
            drawn: Rc::default(),
            settling: None,
        }
    }

    pub(crate) fn toggle_full(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.full = !self.full;
        if window.is_fullscreen() != self.full {
            window.toggle_fullscreen();
        }
        let size = size_for(self.full, cx);
        for view in &mut self.views {
            view.read_at(size, &self.video);
        }
        if !self.full {
            self.spare.clear();
        }
        cx.emit(ClipPlayerEvent::FullScreen);
        cx.notify();
    }

    pub(crate) fn is_full(&self) -> bool {
        self.full
    }

    pub(crate) fn plays(&self, files: &[PathBuf]) -> bool {
        files
            .iter()
            .all(|file| self.views.iter().any(|view| &view.file == file))
    }

    /// Whether any of the files is shown, read ahead for N, or kept for P.
    pub(crate) fn holds_any(&self, files: &[PathBuf]) -> bool {
        let views = self.views.iter().map(|view| view.file.as_path());
        let spare = self.spare.iter().map(Reading::file);
        let next = self.next_clip.iter().map(PathBuf::as_path);
        let mut held = views.chain(spare).chain(next);
        held.any(|held| files.iter().any(|file| file == held))
    }

    pub(crate) fn switch_view(&mut self, cx: &mut Context<Self>) {
        if self.views.len() > 1 {
            self.shown = (self.shown + 1) % self.views.len();
        }
        cx.notify();
    }

    fn show_view(&mut self, place: usize, cx: &mut Context<Self>) {
        self.shown = place;
        cx.notify();
    }

    fn held(&self) -> FramesHeld {
        let readable = self.views.iter().filter(|view| !view.failed());
        let held = readable.map(|view| view.reading.frames().len()).min();
        FramesHeld {
            held: held.unwrap_or(0),
            complete: self.views.iter().all(|view| view.reading.is_complete()),
        }
    }

    fn frame(&self) -> usize {
        self.clock.frame(self.held().held)
    }

    pub(crate) fn toggle_playing(&mut self, cx: &mut Context<Self>) {
        self.clock.toggle(self.held());
        cx.notify();
    }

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

    pub(crate) fn hand_on(&mut self, window: &mut Window) -> HandedOn {
        let mut readings = Vec::new();
        for view in self.views.drain(..) {
            readings.extend(view.into_readings(&mut self.stale));
        }
        readings.append(&mut self.spare);
        self.free_stale(window);
        HandedOn {
            full: self.full.then_some(self.shown),
            readings,
            speed: Some(self.clock.speed),
        }
    }

    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        drop(self.hand_on(window));
        if self.full && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        cx.emit(ClipPlayerEvent::Closed);
    }

    fn free_stale(&mut self, window: &mut Window) {
        for image in self.stale.drain(..) {
            window.drop_image(image).ok();
        }
    }

    fn request_tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let frame = self.frame();
        let waiting = self.views.iter().any(|view| view.is_waiting(frame));
        if !self.clock.playing && !waiting && self.settling.is_none() {
            self.last_tick = None;
            return;
        }
        if self.tick_requested {
            return;
        }
        self.tick_requested = true;
        if pace_now(window, cx) == DrawPace::BehindTheGame {
            // A tick at each of the display's refreshes wakes the window
            // up to 240 times a second for a clip nobody may be watching.
            let wait = behind_the_game_every(cx);
            cx.spawn_in(window, async move |player, cx| {
                cx.background_executor().timer(wait).await;
                let _gone = player.update_in(cx, |player, window, cx| player.tick(window, cx));
            })
            .detach();
            return;
        }
        let player = cx.weak_entity();
        window.on_next_frame(move |window, cx: &mut App| {
            player.update(cx, |player, cx| player.tick(window, cx)).ok();
        });
    }

    /// Redraws only when the picture, the clock's frame or what was read
    /// changed: the clock runs at 30 frames a second, the screen at up to
    /// 240.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tick_requested = false;
        let (frame_before, playing_before) = (self.frame(), self.clock.playing);
        let mut news = false;
        for view in &mut self.views {
            news |= view.take_arrived(frame_before);
        }
        let measured: Vec<TimeTaken> = self
            .views
            .iter_mut()
            .flat_map(|view| view.measured.drain(..))
            .collect();
        perf_watch::note_times(measured, cx);
        self.advance_clock();
        let frame = self.frame();
        let ahead = if self.clock.playing { DECODED_AHEAD } else { 0 };
        for view in &mut self.views {
            news |= view.bring_up(frame, ahead, &mut self.stale);
        }
        news |= frame != frame_before || playing_before != self.clock.playing;
        if playing_before && !self.clock.playing && self.then_next {
            // Played to the end by itself: a pause leaves the clock where
            // it was, and never gets here.
            cx.emit(ClipPlayerEvent::Ended);
        }
        self.read_at_the_size_drawn(cx);
        self.read_ahead(cx);
        self.free_stale(window);
        news |= self.loading_note_is_due() && !self.loading_note_shown;
        if news {
            cx.notify();
        } else {
            self.request_tick(window, cx);
        }
    }

    fn loading_note_is_due(&self) -> bool {
        let loading = self
            .views
            .iter()
            .any(|view| view.on_show.is_none() && !view.failed());
        loading && self.started.elapsed() >= LOADING_NOTE_AFTER
    }

    fn advance_clock(&mut self) {
        // The clip starts when its first picture shows, not when it was asked for.
        let on_show = self
            .views
            .iter()
            .all(|view| view.failed() || view.on_show.is_some());
        if !on_show {
            return;
        }
        let now = Instant::now();
        let elapsed = self
            .last_tick
            .map_or(Duration::ZERO, |last| now.duration_since(last));
        self.last_tick = self.clock.playing.then_some(now);
        self.clock.advance(elapsed, self.held());
    }

    /// Reads the clip again once its picture has settled at a size that
    /// wants other frames. The frames on show stay until those catch up.
    fn read_at_the_size_drawn(&mut self, cx: &mut Context<Self>) {
        let read_at = size_for(self.full, cx);
        let drawn = self.drawn.get().filter(|drawn| drawn.full == self.full);
        let wanted = drawn.map(Drawn::frames).filter(|wanted| *wanted != read_at);
        let Some(wanted) = wanted else {
            self.settling = None;
            return;
        };
        let since = match self.settling {
            Some((size, since)) if size == wanted => since,
            Some(_) | None => Instant::now(),
        };
        self.settling = Some((wanted, since));
        if since.elapsed() < SIZE_SETTLES {
            return;
        }
        self.settling = None;
        let sizes = cx.default_global::<SizesRead>();
        if self.full {
            sizes.full = wanted;
        } else {
            sizes.side_by_side = wanted;
        }
        for view in &mut self.views {
            view.read_at(wanted, &self.video);
        }
    }

    /// In full screen, starts reading the next clip once this one shows,
    /// and keeps the clip before, so N and P switch without a wait.
    fn read_ahead(&mut self, cx: &App) {
        if !self.full || !self.views.iter().all(View::has_begun) {
            return;
        }
        let size = size_for(true, cx);
        let missing: Vec<PathBuf> = self
            .next_clip
            .iter()
            .filter(|file| !self.spare.iter().any(|reading| reading.is_of(file, size)))
            .cloned()
            .collect();
        if missing.is_empty() {
            return;
        }
        let (mut next, mut others): (Vec<Reading>, Vec<Reading>) = std::mem::take(&mut self.spare)
            .into_iter()
            .filter(|reading| reading.size() == size)
            .partition(|reading| self.next_clip.iter().any(|file| file == reading.file()));
        others.truncate(SPARE_READINGS.saturating_sub(self.next_clip.len()));
        next.extend(
            missing
                .into_iter()
                .map(|file| Reading::start(file, &self.video, size, ReadFor::Later)),
        );
        others.append(&mut next);
        self.spare = others;
    }

    /// What a control does, with the key that does the same on the screen
    /// whose list plays the clips.
    fn tip(&self, does: &str, run: AppCommand) -> String {
        with_key(does, key_on(self.list, run))
    }

    /// The keys that step from clip to clip. Only the list of deaths
    /// steps so: a peek's clip is played by itself.
    fn step_note(&self) -> Option<String> {
        if self.list != Screen::Deaths {
            return None;
        }
        let next = key_on(self.list, AppCommand::Row(ListStep::Next))?;
        let previous = key_on(self.list, AppCommand::Row(ListStep::Previous))?;
        Some(format!("{next} next clip, {previous} previous"))
    }

    fn top(&self, cx: &Context<Self>) -> Div {
        let close = style::icon_button("close-clips", Ic::X, self.tip("Close", AppCommand::Close))
            .on_click(cx.listener(|player, _, window, cx| player.close(window, cx)));
        let (icon, does) = if self.full {
            (Ic::Minimize, "Exit full screen")
        } else {
            (Ic::Maximize, "Full screen")
        };
        let tip = self.tip(does, AppCommand::Clips(ClipsCommand::FullScreen));
        let full = style::icon_button("clips-full-screen", icon, tip)
            .on_click(cx.listener(|player, _, window, cx| player.toggle_full(window, cx)));
        let views = self.full.then(|| self.view_choice(cx));
        style::row()
            .w_full()
            .items_center()
            .gap(space::S8)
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

    fn view_choice(&self, cx: &Context<Self>) -> Div {
        let buttons = self.views.iter().enumerate().map(|(place, view)| {
            let id = ("clip-view", place);
            let label = if self.views.len() > 1 {
                self.tip(view.label, AppCommand::Players)
            } else {
                view.label.to_owned()
            };
            style::control(Button::new(id))
                .ghost()
                .label(label)
                .selected(self.shown == place)
                .on_click(cx.listener(move |player, _, _, cx| player.show_view(place, cx)))
        });
        style::row()
            .gap(space::S4)
            .items_center()
            .children(
                self.step_note()
                    .map(|note| style::note(note, cx).pr(space::S8)),
            )
            .children(buttons)
    }

    fn controls(&self, cx: &Context<Self>) -> Div {
        let (icon, does) = if self.clock.playing {
            (Ic::Pause, "Pause")
        } else {
            (Ic::Play, "Play")
        };
        let step =
            |does, frames| self.tip(does, AppCommand::Playback(PlaybackCommand::Step(frames)));
        let play = style::icon_control(Button::new("clip-play"))
            .outline()
            .icon(style::button_icon(icon))
            .tooltip(self.tip(does, AppCommand::Playback(PlaybackCommand::TogglePlaying)))
            .on_click(cx.listener(|player, _, _, cx| player.toggle_playing(cx)));
        let restart = style::icon_button("clip-restart", Ic::RotateCcw, "Restart")
            .on_click(cx.listener(|player, _, _, cx| player.restart(cx)));
        let back = style::icon_button("clip-back", Ic::StepBack, step("Frame back", -1))
            .on_click(cx.listener(|player, _, _, cx| player.step(-1, cx)));
        let on = style::icon_button("clip-on", Ic::StepForward, step("Frame forward", 1))
            .on_click(cx.listener(|player, _, _, cx| player.step(1, cx)));
        let transport = style::row()
            .items_center()
            .gap(space::S4)
            .child(restart)
            .child(back)
            .child(play)
            .child(on)
            .child(style::note(self.clock_words(), cx).pl(space::S8));
        let speeds = style::row()
            .items_center()
            .gap(space::S4)
            .children(SPEEDS.map(|speed| self.speed_button(speed, cx)));
        // In a narrow player the speeds go to a line of their own rather
        // than past its edge.
        style::row()
            .w_full()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(space::S4)
            .child(transport)
            .child(speeds)
    }

    fn speed_button(&self, speed: PlayerSpeed, cx: &Context<Self>) -> Button {
        let id = match speed {
            PlayerSpeed::Quarter => "clip-speed-quarter",
            PlayerSpeed::Half => "clip-speed-half",
            PlayerSpeed::Normal => "clip-speed-normal",
        };
        style::ghost_button(id, player_speed_label(speed))
            .selected(self.clock.speed == speed)
            .on_click(cx.listener(move |player, _, _, cx| player.set_speed(speed, cx)))
    }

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

    fn view(&self, view: &View, loading_note: bool, cx: &Context<Self>) -> Div {
        let full = self.full;
        let measure = Measure {
            drawn: self.drawn.clone(),
            full,
            player: cx.weak_entity(),
        };
        let picture = match (&view.on_show, view.failed()) {
            (Some(shown), _) => picture(shown.image.clone(), measure, cx).into_any_element(),
            (None, true) => style::note(why_not_played(&view.reading), cx).into_any_element(),
            (None, false) => div()
                .children(loading_note.then(|| style::note("Loading clip…", cx)))
                .into_any_element(),
        };
        let label = (!full).then(|| style::note(view.label, cx));
        style::column()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(space::S4)
            .children(label)
            .child(div().flex_1().min_h_0().child(picture))
    }
}

fn picture(image: Arc<RenderImage>, measure: Measure, cx: &App) -> impl IntoElement + use<> {
    let background = style::line_color(cx);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            window.paint_quad(fill(bounds, background));
            let fitted = fit(bounds);
            measure.note(fitted.size.width, window);
            window
                .paint_image(fitted, fitted, Corners::default(), image, 0, false)
                .ok();
        },
    )
    .size_full()
}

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

fn take_reading(
    readings: &mut Vec<Reading>,
    file: &std::path::Path,
    size: FrameSize,
) -> Option<Reading> {
    let place = readings
        .iter()
        .position(|reading| reading.is_of(file, size))?;
    Some(readings.swap_remove(place))
}

impl Render for ClipPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.read_at_the_size_drawn(cx);
        self.request_tick(window, cx);
        self.free_stale(window);
        self.loading_note_shown = self.loading_note_is_due();
        let (shown, loading_note) = (self.shown, self.loading_note_shown);
        let views = self
            .views
            .iter()
            .enumerate()
            .filter(|(place, _)| !self.full || *place == shown)
            .map(|(_, view)| self.view(view, loading_note, cx));
        style::column()
            .size_full()
            .px(space::INSET)
            .py(space::S16)
            .gap(space::S12)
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

/// What a view with no picture says: why FFmpeg did not start, or that it
/// started and found no frame.
fn why_not_played(reading: &Reading) -> String {
    let not_started = reading.not_read().map(sentence);
    not_started.unwrap_or_else(|| NOT_READ.to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use csmango_engine::Problem;

    use super::*;
    use crate::panels::clip_frames::stand_ins::{NoFfmpeg, NoFrames};

    /// The reading of a clip once its reader thread has ended.
    fn read_to_the_end(video: Video) -> Reading {
        let file = PathBuf::from("clip.mp4");
        let mut reading = Reading::start(file, &video, SIDE_BY_SIDE, ReadFor::Now);
        let started = Instant::now();
        while !reading.is_complete() {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the reader thread got nowhere"
            );
            std::thread::sleep(Duration::from_millis(1));
            reading.take_arrived();
        }
        reading
    }

    #[test]
    fn a_view_with_no_picture_says_whether_ffmpeg_or_the_clip_is_missing() {
        assert_eq!(
            why_not_played(&read_to_the_end(Arc::new(NoFfmpeg))),
            sentence(&Problem::RecorderNotFound),
            "with no FFmpeg, the way to get one is said"
        );
        assert_eq!(
            why_not_played(&read_to_the_end(Arc::new(NoFrames))),
            NOT_READ,
            "with FFmpeg and no frame, the clip is what cannot be read"
        );
    }

    fn files_read(early: &ClipsReadEarly) -> Vec<&Path> {
        early.readings.iter().map(Reading::file).collect()
    }

    #[test]
    fn reading_early_keeps_the_views_asked_again_and_drops_the_rest() {
        let video: Video = Arc::new(NoFrames);
        let (own, killer, next) = (
            PathBuf::from("r4_own.mp4"),
            PathBuf::from("r4_killer.mp4"),
            PathBuf::from("r8_own.mp4"),
        );
        let mut early = ClipsReadEarly::default();
        early.read(&[own.clone(), killer.clone()], &video, SIDE_BY_SIDE);
        assert_eq!(
            files_read(&early),
            [own.as_path(), killer.as_path()],
            "both views asked for are read"
        );
        early.read(&[killer.clone(), next.clone()], &video, SIDE_BY_SIDE);
        assert_eq!(
            files_read(&early),
            [killer.as_path(), next.as_path()],
            "the view asked again is kept, the one not asked is dropped and the new one read"
        );
        early.forget();
        assert!(early.readings.is_empty(), "forgetting drops every reading");
    }
}
