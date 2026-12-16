//! What the replay's canvas paints: the radar image, the areas grenades
//! cover, the players, the grenades in the air and the bomb.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use csmango_engine::{
    BombMark, BombShown, DotMark, DrawList, GrenadeMark, PanelSize, ScreenPos, Side, view_fitting,
};
use csmango_feature_replay::{Replay, ReplayPaint};
use gpui_kit::{
    BorderStyle, Bounds, Corners, Hsla, Pixels, Point, RenderImage, Window, fill, point, px, quad,
    size,
};

use crate::style;

const DOT_OUTLINE: f32 = 1.5;
/// A dead player's mark, against a living one's.
const DEAD_DOT_SCALE: f32 = 0.6;
const DEAD_DOT_OPACITY: f32 = 0.4;
/// The mark that shows where a player looks, against the player's dot.
const FACING_MARK_SCALE: f32 = 0.4;
/// The area a smoke or a fire covers lets the map and the players show
/// through.
const AREA_OPACITY: f32 = 0.45;
/// The corners of the bomb's mark: a small box, not another dot.
const BOMB_CORNER: f32 = 2.0;
/// An explosion's mark, against the bomb's own.
const EXPLOSION_SCALE: f32 = 4.0;

/// Everything one frame's paint needs, gathered before the canvas runs.
pub(crate) struct ReplayPaintJob {
    pub(crate) replay: Rc<RefCell<Option<Replay>>>,
    pub(crate) radar: Option<Arc<RenderImage>>,
    pub(crate) draw_list: Rc<RefCell<DrawList>>,
    pub(crate) t: Hsla,
    pub(crate) ct: Hsla,
    pub(crate) outline: Hsla,
    pub(crate) floor: Hsla,
    pub(crate) good: Hsla,
    pub(crate) warn: Hsla,
}

pub(crate) fn paint_replay(job: &ReplayPaintJob, bounds: Bounds<Pixels>, window: &mut Window) {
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
    paint_marks(job, &draw_list, bounds.origin, window);
}

/// Areas lie under the players; what flies, and the bomb, lie over them.
fn paint_marks(job: &ReplayPaintJob, list: &DrawList, origin: Point<Pixels>, window: &mut Window) {
    for mark in list.grenades.iter().filter(|mark| !mark.flying) {
        paint_grenade(job, mark, origin, window);
    }
    for dot in &list.dots {
        paint_dot(job, dot, origin, window);
    }
    for mark in list.grenades.iter().filter(|mark| mark.flying) {
        paint_grenade(job, mark, origin, window);
    }
    if let Some(bomb) = &list.bomb {
        paint_bomb(job, bomb, origin, window);
    }
}

fn paint_grenade(
    job: &ReplayPaintJob,
    mark: &GrenadeMark,
    origin: Point<Pixels>,
    window: &mut Window,
) {
    let color = style::grenade_color(mark.kind);
    let bounds = circle(origin, mark.center, mark.radius);
    if mark.flying {
        paint_circle(window, bounds, color, job.outline);
    } else {
        paint_circle(window, bounds, color.opacity(AREA_OPACITY), color);
    }
}

fn paint_bomb(job: &ReplayPaintJob, bomb: &BombMark, origin: Point<Pixels>, window: &mut Window) {
    let color = match bomb.shown {
        BombShown::Dropped | BombShown::Planted => style::bomb_color(),
        BombShown::Defused => job.good,
        BombShown::Exploded => job.warn,
    };
    if bomb.shown == BombShown::Exploded {
        let blast = circle(origin, bomb.center, bomb.radius * EXPLOSION_SCALE);
        paint_circle(window, blast, color.opacity(AREA_OPACITY), color);
    }
    window.paint_quad(quad(
        circle(origin, bomb.center, bomb.radius),
        px(BOMB_CORNER),
        color,
        px(DOT_OUTLINE),
        job.outline,
        BorderStyle::default(),
    ));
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
