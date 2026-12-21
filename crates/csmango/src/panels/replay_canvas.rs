//! What the replay's canvas paints: the radar image, the areas grenades
//! cover, the players, the grenades in the air and the bomb.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use csmango_engine::{
    BombMark, BombShown, DotMark, DrawList, GrenadeMark, LabelBox, PanelSize, PlayerSlot,
    ScreenPos, Side, SpotMarks, stack_labels,
};
use csmango_feature_replay::{Replay, ReplayPaint};
use gpui_kit::{
    App, BorderStyle, Bounds, Corners, FontWeight, Hsla, PathBuilder, Pixels, Point, RenderImage,
    ShapedLine, SharedString, TextAlign, TextRun, Window, fill, point, px, quad, size,
    transparent_black,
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

/// A name beside its dot: the type, the space from the dot, the patch
/// around the letters and the room between two names that stack.
const NAME_SIZE: f32 = 12.0;
const NAME_LINE: f32 = 16.0;
const NAME_GAP: f32 = 7.0;
const NAME_PAD_X: f32 = 4.0;
const NAME_PAD_Y: f32 = 1.0;
const NAME_CORNER: f32 = 3.0;
const NAME_STACK_GAP: f32 = 1.0;
/// A stacked name keeps its side by a short bar of the side's colour on
/// the patch's left edge, not by a frame around it.
const NAME_SIDE_BAR: f32 = 2.0;
const OWN_RING_GAP: f32 = 5.0;
/// One pixel at 100%, two at 175% and up: as thin as the dots' outline.
const OWN_RING_WIDTH: f32 = 1.5;
/// While a flag is on show, the players it is not about fade back.
const BYSTANDER_OPACITY: f32 = 0.3;
/// The lines a flag draws: from the enemy to the player, and to the
/// nearest teammate; and the ring of the rule's distance.
const FIGHT_LINE_WIDTH: f32 = 2.0;
const MATE_LINE_WIDTH: f32 = 1.5;
const LIMIT_RING_WIDTH: f32 = 1.5;
const LIMIT_RING_OPACITY: f32 = 0.8;
const LIMIT_AREA_OPACITY: f32 = 0.08;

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
    /// Each player's name by slot, written beside their dot.
    pub(crate) names: Rc<Vec<SharedString>>,
    /// The user's own slot, ringed on the map.
    pub(crate) me: Option<PlayerSlot>,
    pub(crate) label: Hsla,
    pub(crate) label_back: Hsla,
}

pub(crate) fn paint_replay(
    job: &ReplayPaintJob,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let replay = job.replay.borrow();
    let Some(replay) = replay.as_ref() else {
        return;
    };
    let view = replay.view(PanelSize {
        width: bounds.size.width.as_f32(),
        height: bounds.size.height.as_f32(),
    });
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
    if let Some(spot) = &draw_list.spot {
        paint_spot(job, spot, bounds.origin, window);
    }
    paint_marks(job, &draw_list, bounds.origin, window);
    paint_names(job, &draw_list, bounds.origin, window, cx);
    if let Some((_, mate, units)) = draw_list.spot.as_ref().and_then(|spot| spot.teammate) {
        let tag = format!("{units:.0} u");
        paint_tag(job, (&tag, mate), bounds.origin, window, cx);
    }
}

/// What the rule measured, under the players: the ring of its distance
/// around the player, the line to the nearest teammate, and the line from
/// the enemy in the fight.
fn paint_spot(job: &ReplayPaintJob, spot: &SpotMarks, origin: Point<Pixels>, window: &mut Window) {
    if let Some((center, radius)) = spot.ring {
        window.paint_quad(quad(
            circle(origin, center, radius),
            px(radius),
            job.warn.opacity(LIMIT_AREA_OPACITY),
            px(LIMIT_RING_WIDTH),
            job.warn.opacity(LIMIT_RING_OPACITY),
            BorderStyle::default(),
        ));
    }
    if let Some((from, to, _)) = spot.teammate {
        paint_line(window, (origin, from, to), MATE_LINE_WIDTH, job.label);
    }
    for (from, to) in &spot.lines {
        paint_line(window, (origin, *from, *to), FIGHT_LINE_WIDTH, job.warn);
    }
}

/// A straight line between two points of the panel.
fn paint_line(
    window: &mut Window,
    (origin, from, to): (Point<Pixels>, ScreenPos, ScreenPos),
    width: f32,
    color: Hsla,
) {
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(point(origin.x + px(from.x), origin.y + px(from.y)));
    path.line_to(point(origin.x + px(to.x), origin.y + px(to.y)));
    // A line too short to build is not worth drawing.
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// A short label on a patch, under a point: the distance to a teammate.
fn paint_tag(
    job: &ReplayPaintJob,
    (text, under): (&str, ScreenPos),
    origin: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let text = SharedString::from(text.to_owned());
    let run = TextRun {
        len: text.len(),
        font: window.text_style().font(),
        color: job.label,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text, px(NAME_SIZE), &[run], None);
    let width = line.width.as_f32() + 2.0 * NAME_PAD_X;
    let top_left = point(
        origin.x + px(under.x - width / 2.0),
        origin.y + px(under.y + NAME_GAP + NAME_PAD_Y),
    );
    let patch = Bounds::new(top_left, size(px(width), px(NAME_LINE + 2.0 * NAME_PAD_Y)));
    window.paint_quad(quad(
        patch,
        px(NAME_CORNER),
        job.label_back,
        px(0.0),
        transparent_black(),
        BorderStyle::default(),
    ));
    let text_at = point(top_left.x + px(NAME_PAD_X), top_left.y + px(NAME_PAD_Y));
    line.paint(text_at, px(NAME_LINE), TextAlign::Left, None, window, cx)
        .ok();
}

/// Whether a player's dot is drawn in full: always, unless a flag is on
/// show that is about someone else.
fn stands_out(spot: Option<&SpotMarks>, slot: PlayerSlot) -> bool {
    spot.is_none_or(|spot| spot.involved.contains(&slot))
}

/// A living player's name with where it goes on the canvas.
struct NameLabel<'a> {
    dot: &'a DotMark,
    line: ShapedLine,
    at: LabelBox,
}

/// The names of the living beside their dots, each on a patch that keeps it
/// readable over the map. Names that would cover each other stack.
fn paint_names(
    job: &ReplayPaintJob,
    list: &DrawList,
    origin: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    // While a flag is on show, only its players and the user are named.
    let named =
        |dot: &&DotMark| stands_out(list.spot.as_ref(), dot.slot) || job.me == Some(dot.slot);
    let mut labels: Vec<NameLabel<'_>> = list
        .dots
        .iter()
        .filter(|dot| dot.alive)
        .filter(named)
        .filter_map(|dot| name_label(job, dot, window))
        .collect();
    let mut boxes: Vec<LabelBox> = labels.iter().map(|label| label.at).collect();
    stack_labels(&mut boxes, NAME_STACK_GAP);
    for (label, at) in labels.iter_mut().zip(boxes) {
        label.at = at;
        paint_name(job, label, origin, window, cx);
    }
}

fn name_label<'a>(
    job: &ReplayPaintJob,
    dot: &'a DotMark,
    window: &Window,
) -> Option<NameLabel<'a>> {
    let name = job.names.get(usize::from(dot.slot.0))?;
    let mut font = window.text_style().font();
    font.weight = if job.me == Some(dot.slot) {
        FontWeight::BOLD
    } else {
        FontWeight::MEDIUM
    };
    let run = TextRun {
        len: name.len(),
        font,
        color: job.label,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(name.clone(), px(NAME_SIZE), &[run], None);
    let at = LabelBox {
        left: dot.center.x + dot.radius + NAME_GAP - NAME_PAD_X,
        top: dot.center.y - NAME_LINE / 2.0 - NAME_PAD_Y,
        width: line.width.as_f32() + 2.0 * NAME_PAD_X,
        height: NAME_LINE + 2.0 * NAME_PAD_Y,
    };
    Some(NameLabel { dot, line, at })
}

fn paint_name(
    job: &ReplayPaintJob,
    label: &NameLabel<'_>,
    origin: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let at = label.at;
    let top_left = point(origin.x + px(at.left), origin.y + px(at.top));
    let patch = Bounds::new(top_left, size(px(at.width), px(at.height)));
    window.paint_quad(quad(
        patch,
        px(NAME_CORNER),
        job.label_back,
        px(0.0),
        transparent_black(),
        BorderStyle::default(),
    ));
    let bar = Bounds::new(top_left, size(px(NAME_SIDE_BAR), px(at.height)));
    window.paint_quad(fill(bar, side_color(job, label.dot.side)));
    let text_at = point(top_left.x + px(NAME_PAD_X), top_left.y + px(NAME_PAD_Y));
    // A name that cannot be drawn this frame is drawn the next.
    label
        .line
        .paint(text_at, px(NAME_LINE), TextAlign::Left, None, window, cx)
        .ok();
}

/// The ring that tells the user's own dot from the nine others.
fn paint_own_ring(job: &ReplayPaintJob, dot: &DotMark, origin: Point<Pixels>, window: &mut Window) {
    let radius = dot.radius + OWN_RING_GAP;
    window.paint_quad(quad(
        circle(origin, dot.center, radius),
        px(radius),
        transparent_black(),
        px(OWN_RING_WIDTH),
        job.label,
        BorderStyle::default(),
    ));
}

/// Areas lie under the players; what flies, and the bomb, lie over them.
fn paint_marks(job: &ReplayPaintJob, list: &DrawList, origin: Point<Pixels>, window: &mut Window) {
    for mark in list.grenades.iter().filter(|mark| !mark.flying) {
        paint_grenade(job, mark, origin, window);
    }
    for dot in &list.dots {
        let dimmed = !stands_out(list.spot.as_ref(), dot.slot);
        paint_dot(job, (dot, dimmed), origin, window);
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

fn side_color(job: &ReplayPaintJob, side: Side) -> Hsla {
    match side {
        Side::T => job.t,
        Side::Ct => job.ct,
    }
}

fn paint_dot(
    job: &ReplayPaintJob,
    (dot, dimmed): (&DotMark, bool),
    origin: Point<Pixels>,
    window: &mut Window,
) {
    let color = side_color(job, dot.side);
    let color = if dimmed {
        color.opacity(BYSTANDER_OPACITY)
    } else {
        color
    };
    if dot.alive && job.me == Some(dot.slot) {
        paint_own_ring(job, dot, origin, window);
    }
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
