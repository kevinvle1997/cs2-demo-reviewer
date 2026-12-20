//! What the aim view's two canvases paint: the fight over time in three
//! strips (crosshair error, speed, keys) and the spray as it left the gun.

use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{AimMoment, AimShot, AimView, Keys, Tick};
use csmango_feature_replay::Replay;
use gpui_kit::{BorderStyle, Bounds, Hsla, Pixels, Window, fill, point, px, quad, size};

/// The share of the chart's height each strip takes, top to bottom. The
/// labels beside the canvas are laid out by the same shares.
pub(crate) const ERROR_SHARE: f32 = 0.4;
pub(crate) const SPEED_SHARE: f32 = 0.4;
pub(crate) const KEYS_SHARE: f32 = 0.2;
/// Room left free at the bottom of a strip, so that strips do not touch.
const STRIP_GAP: f32 = 8.0;
/// The error strip shows at least this many degrees, so that a steady
/// crosshair does not fill the strip with its own jitter.
const LEAST_ERROR_TOP: f32 = 10.0;
/// The speed strip always shows the fastest anyone runs: a knife's 250.
const LEAST_SPEED_TOP: f32 = 260.0;
/// A series is a step line with the area under it lightly filled.
const SERIES_LINE: f32 = 2.0;
const SERIES_AREA_OPACITY: f32 = 0.14;
/// A shot's line is one whole pixel: a width of a pixel and a half lands
/// as one pixel or two depending on where the shot falls.
const SHOT_LINE: f32 = 1.0;
const SHOT_DOT: f32 = 7.0;
const CURSOR_LINE: f32 = 1.0;
/// The spray canvas shows at least this many degrees to each side.
const LEAST_SPRAY_REACH: f32 = 2.0;
/// How much of the spray canvas's half side the farthest bullet reaches.
const SPRAY_FILL: f32 = 0.85;
/// The keys strip's rows, top to bottom: forward, left, back, right, fire.
const KEY_ROWS: [u8; 5] = [
    Keys::FORWARD,
    Keys::LEFT,
    Keys::BACK,
    Keys::RIGHT,
    Keys::FIRE,
];

/// Everything one frame's paint needs, gathered before the canvas runs.
#[derive(Clone)]
pub(crate) struct AimPaintJob {
    pub(crate) replay: Rc<RefCell<Option<Replay>>>,
    /// The player's own colour: their side's.
    pub(crate) own: Hsla,
    /// The opponent's.
    pub(crate) other: Hsla,
    pub(crate) good: Hsla,
    pub(crate) warn: Hsla,
    pub(crate) quiet: Hsla,
    pub(crate) line: Hsla,
    pub(crate) cursor: Hsla,
    /// The ground of each strip, a step back from the drawer's surface.
    pub(crate) panel: Hsla,
}

/// One strip of the chart: where it is, and what value its top stands for.
struct Strip {
    bounds: Bounds<Pixels>,
    first: Tick,
    last: Tick,
    top: f32,
}

impl Strip {
    fn x(&self, tick: Tick) -> Pixels {
        let span = (self.last.0 - self.first.0).max(1) as f32;
        let share = (tick.0 - self.first.0) as f32 / span;
        self.bounds.origin.x + self.bounds.size.width * share.clamp(0.0, 1.0)
    }

    fn y(&self, value: f32) -> Pixels {
        let share = (value / self.top).clamp(0.0, 1.0);
        let height = self.bounds.size.height - px(STRIP_GAP);
        self.bounds.origin.y + height * (1.0 - share)
    }

    fn bottom(&self) -> Pixels {
        self.y(0.0)
    }
}

fn most(view: &AimView, value: fn(&AimMoment) -> f32, least: f32) -> f32 {
    view.moments.iter().map(value).fold(least, f32::max)
}

/// The degrees the top of the error strip stands for.
pub(crate) fn error_top(view: &AimView) -> f32 {
    most(view, |moment| moment.error.unwrap_or(0.0), LEAST_ERROR_TOP)
}

/// The speed the top of the speed strip stands for.
pub(crate) fn speed_top(view: &AimView) -> f32 {
    most(view, |moment| moment.speed, LEAST_SPEED_TOP)
}

fn strip(bounds: Bounds<Pixels>, shares: (f32, f32), view: &AimView, top: f32) -> Strip {
    let (from, share) = shares;
    let height = bounds.size.height;
    Strip {
        bounds: Bounds::new(
            point(bounds.origin.x, bounds.origin.y + height * from),
            size(bounds.size.width, height * share),
        ),
        first: view.first,
        last: view.last,
        top,
    }
}

fn dot(center: (Pixels, Pixels), side: f32, color: Hsla) -> gpui_kit::PaintQuad {
    let half = px(side / 2.0);
    let bounds = Bounds::new(
        point(center.0 - half, center.1 - half),
        size(px(side), px(side)),
    );
    quad(bounds, half, color, px(0.0), color, BorderStyle::default())
}

fn upright(x: Pixels, strip: &Strip, width: f32, color: Hsla) -> gpui_kit::PaintQuad {
    let height = strip.bottom() - strip.bounds.origin.y;
    fill(
        Bounds::new(point(x, strip.bounds.origin.y), size(px(width), height)),
        color,
    )
}

fn shot_color(job: &AimPaintJob, shot: &AimShot) -> Hsla {
    match (shot.at_opponent, shot.hit) {
        (_, true) => job.good,
        (true, false) => job.warn,
        (false, false) => job.quiet,
    }
}

pub(crate) fn paint_aim_charts(job: &AimPaintJob, bounds: Bounds<Pixels>, window: &mut Window) {
    let replay = job.replay.borrow();
    let Some((replay, view)) = replay
        .as_ref()
        .and_then(|replay| Some((replay, replay.aim_view()?)))
    else {
        return;
    };
    let errors = strip(bounds, (0.0, ERROR_SHARE), view, error_top(view));
    let speeds = strip(bounds, (ERROR_SHARE, SPEED_SHARE), view, speed_top(view));
    let keys = strip(bounds, (ERROR_SHARE + SPEED_SHARE, KEYS_SHARE), view, 1.0);
    paint_errors(job, view, &errors, window);
    paint_speeds(job, view, &speeds, window);
    paint_keys(job, view, &keys, window);
    let shown = Tick(replay.playback().tick.floor() as i32);
    if (view.first..=view.last).contains(&shown) {
        let whole = strip(bounds, (0.0, 1.0), view, 1.0);
        window.paint_quad(upright(whole.x(shown), &whole, CURSOR_LINE, job.cursor));
    }
}

/// A strip's ground, its floor, and a line at half its height so a value
/// can be read against the top the label gives.
fn paint_floor(job: &AimPaintJob, strip: &Strip, window: &mut Window) {
    let ground = Bounds::new(
        strip.bounds.origin,
        size(
            strip.bounds.size.width,
            strip.bottom() - strip.bounds.origin.y,
        ),
    );
    window.paint_quad(fill(ground, job.panel));
    for at in [strip.bottom(), strip.y(strip.top / 2.0)] {
        let line = Bounds::new(
            point(strip.bounds.origin.x, at),
            size(strip.bounds.size.width, px(1.0)),
        );
        window.paint_quad(fill(line, job.line));
    }
}

/// A value over time as a step line, the area under it lightly filled.
/// A tick with no value breaks the line.
fn paint_series(strip: &Strip, points: &[(Tick, Option<f32>)], color: Hsla, window: &mut Window) {
    for pair in points.windows(2) {
        let [(from, Some(value)), (to, _)] = pair else {
            continue;
        };
        let (left, right) = (strip.x(*from), strip.x(*to));
        let top = strip.y(*value);
        let width = (right - left).max(px(1.0));
        let area = Bounds::new(point(left, top), size(width, strip.bottom() - top));
        window.paint_quad(fill(area, color.opacity(SERIES_AREA_OPACITY)));
        let line = Bounds::new(
            point(left, top - px(SERIES_LINE / 2.0)),
            size(width, px(SERIES_LINE)),
        );
        window.paint_quad(fill(line, color));
    }
}

/// The crosshair's distance from the opponent's head at each tick, with a
/// line down the strip for each bullet either fired.
fn paint_errors(job: &AimPaintJob, view: &AimView, strip: &Strip, window: &mut Window) {
    paint_floor(job, strip, window);
    if let Some(seen) = view.seen {
        window.paint_quad(upright(strip.x(seen), strip, SHOT_LINE, job.quiet));
    }
    for shot in &view.shots {
        let color = shot_color(job, shot);
        window.paint_quad(upright(strip.x(shot.tick), strip, SHOT_LINE, color));
    }
    for answer in &view.answers {
        let at = (strip.x(answer.tick), strip.bounds.origin.y + px(SHOT_DOT));
        window.paint_quad(dot(at, SHOT_DOT, job.other));
    }
    let errors: Vec<(Tick, Option<f32>)> = view
        .moments
        .iter()
        .map(|moment| (moment.tick, moment.error))
        .collect();
    paint_series(strip, &errors, job.own, window);
}

/// The player's speed at each tick, the speed under which their gun is
/// accurate as a line, and each bullet as a dot at the speed it left at.
fn paint_speeds(job: &AimPaintJob, view: &AimView, strip: &Strip, window: &mut Window) {
    paint_floor(job, strip, window);
    if let Some(shot) = view.shots.first() {
        let accurate = Bounds::new(
            point(strip.bounds.origin.x, strip.y(shot.accurate_speed)),
            size(strip.bounds.size.width, px(1.0)),
        );
        window.paint_quad(fill(accurate, job.good));
    }
    let speeds: Vec<(Tick, Option<f32>)> = view
        .moments
        .iter()
        .map(|moment| (moment.tick, Some(moment.speed)))
        .collect();
    paint_series(strip, &speeds, job.own, window);
    for shot in &view.shots {
        let color = if shot.moving { job.warn } else { job.good };
        let at = (strip.x(shot.tick), strip.y(shot.speed));
        window.paint_quad(dot(at, SHOT_DOT, color));
    }
}

/// One row per key, filled for the ticks the key was held. A run of
/// ticks with the key down is one bar.
fn paint_keys(job: &AimPaintJob, view: &AimView, strip: &Strip, window: &mut Window) {
    let rows = KEY_ROWS.len() as f32;
    let row_height = (strip.bounds.size.height - px(STRIP_GAP)) / rows;
    for (row, key) in KEY_ROWS.iter().enumerate() {
        let top = strip.bounds.origin.y + row_height * row as f32;
        let color = if *key == Keys::FIRE {
            job.warn
        } else {
            job.own
        };
        let mut held_since: Option<Tick> = None;
        let mut bar = |from: Tick, to: Tick| {
            let (left, right) = (strip.x(from), strip.x(to));
            let bounds = Bounds::new(
                point(left, top + px(1.0)),
                size((right - left).max(px(1.0)), row_height - px(2.0)),
            );
            window.paint_quad(fill(bounds, color));
        };
        for moment in &view.moments {
            let held = moment.keys & key != 0;
            match (held, held_since) {
                (true, None) => held_since = Some(moment.tick),
                (false, Some(since)) => {
                    bar(since, moment.tick);
                    held_since = None;
                }
                (true, Some(_)) | (false, None) => {}
            }
        }
        if let Some(since) = held_since {
            bar(since, view.last);
        }
    }
}

/// Each bullet where it left against the first bullet of its spray, which
/// sits on the cross in the middle.
pub(crate) fn paint_spray(job: &AimPaintJob, bounds: Bounds<Pixels>, window: &mut Window) {
    let replay = job.replay.borrow();
    let Some(view) = replay.as_ref().and_then(Replay::aim_view) else {
        return;
    };
    let middle = bounds.center();
    let half = bounds.size.width.min(bounds.size.height) / 2.0;
    let square = Bounds::new(
        point(middle.x - half, middle.y - half),
        size(half * 2.0, half * 2.0),
    );
    window.paint_quad(quad(
        square,
        px(4.0),
        job.panel,
        px(0.0),
        job.panel,
        BorderStyle::default(),
    ));
    let across = Bounds::new(point(middle.x - half, middle.y), size(half * 2.0, px(1.0)));
    let down = Bounds::new(point(middle.x, middle.y - half), size(px(1.0), half * 2.0));
    window.paint_quad(fill(across, job.line));
    window.paint_quad(fill(down, job.line));
    let reach = view
        .shots
        .iter()
        .map(|shot| shot.right.abs().max(shot.up.abs()))
        .fold(LEAST_SPRAY_REACH, f32::max);
    let per_degree = half * SPRAY_FILL / reach;
    for shot in &view.shots {
        let at = (
            middle.x + per_degree * shot.right,
            middle.y - per_degree * shot.up,
        );
        window.paint_quad(dot(at, SHOT_DOT, shot_color(job, shot)));
    }
}
