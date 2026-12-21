use std::f32::consts::TAU;
use std::time::Duration;

use crate::constants::{PLAYER_DOT_RADIUS, RADAR_IMAGE_SIDE, TEST_SCENE_DOTS};
use crate::decoded::{GrenadeKind, Presence};
use crate::facts::RoundTicks;
use crate::maps::{MapProjection, radar_pos};
use crate::types::{PlayerSlot, Side, Tick};

/// A position in pixels of the map image.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RadarPos {
    pub x: f32,
    pub y: f32,
}

/// A position in window pixels, relative to the panel's top left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenPos {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreenRect {
    pub top_left: ScreenPos,
    pub side: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelSize {
    pub width: f32,
    pub height: f32,
}

/// Radar pixels to window pixels: scale, then shift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewTransform {
    pub scale: f32,
    pub shift: ScreenPos,
}

pub fn screen_pos(radar: RadarPos, view: &ViewTransform) -> ScreenPos {
    ScreenPos {
        x: radar.x * view.scale + view.shift.x,
        y: radar.y * view.scale + view.shift.y,
    }
}

/// The view that shows the whole radar image, centered in the panel.
pub fn view_fitting(panel: PanelSize) -> ViewTransform {
    let scale = panel.width.min(panel.height) / RADAR_IMAGE_SIDE;
    let shown_side = RADAR_IMAGE_SIDE * scale;
    ViewTransform {
        scale,
        shift: ScreenPos {
            x: (panel.width - shown_side) / 2.0,
            y: (panel.height - shown_side) / 2.0,
        },
    }
}

/// A part of the radar image, in its pixels: what a zoomed view shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadarBox {
    pub min: RadarPos,
    pub max: RadarPos,
}

/// The view that shows `focus` as large as the panel allows, centered,
/// never smaller than the whole image fitted and never more than
/// `most_zoom` times that.
pub fn view_focusing(panel: PanelSize, focus: RadarBox, most_zoom: f32) -> ViewTransform {
    let fitted = view_fitting(panel);
    let side = (focus.max.x - focus.min.x)
        .max(focus.max.y - focus.min.y)
        .max(1.0);
    let scale = (panel.width.min(panel.height) / side)
        .clamp(fitted.scale, fitted.scale * most_zoom.max(1.0));
    let center = RadarPos {
        x: (focus.min.x + focus.max.x) / 2.0,
        y: (focus.min.y + focus.max.y) / 2.0,
    };
    ViewTransform {
        scale,
        shift: ScreenPos {
            x: panel.width / 2.0 - center.x * scale,
            y: panel.height / 2.0 - center.y * scale,
        },
    }
}

/// Ten dots that move the way players do, with no demo behind them. It
/// stands in for a round until a real one can be loaded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestScene<'a> {
    pub at: Duration,
    pub view: &'a ViewTransform,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DotMark {
    /// Whose mark it is, so the window can write the player's name by it.
    pub slot: PlayerSlot,
    pub center: ScreenPos,
    pub radius: f32,
    pub side: Side,
    pub alive: bool,
    /// Where the player looks, as a direction on screen: x to the right and
    /// y downward, of length 1.
    pub facing: ScreenPos,
}

/// A grenade at one moment: on its way, or doing what it does where it
/// landed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrenadeMark {
    pub center: ScreenPos,
    /// The size of the thing in the air, or of the area it covers.
    pub radius: f32,
    pub kind: GrenadeKind,
    pub flying: bool,
}

/// What a bomb that nobody carries is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BombShown {
    Dropped,
    Planted,
    Defused,
    Exploded,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BombMark {
    pub center: ScreenPos,
    pub radius: f32,
    pub shown: BombShown,
}

/// The room a player's name takes beside their dot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelBox {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl LabelBox {
    fn bottom(&self) -> f32 {
        self.top + self.height
    }

    fn overlaps(&self, other: &Self) -> bool {
        let apart_sideways =
            self.left + self.width <= other.left || other.left + other.width <= self.left;
        let apart_upright = self.bottom() <= other.top || other.bottom() <= self.top;
        !(apart_sideways || apart_upright)
    }
}

/// Moves labels down until none lies over another, so the names of players
/// who stand together read as a list. The highest label keeps its place and
/// each one after it goes under whatever it would cover, `gap` apart.
pub fn stack_labels(labels: &mut [LabelBox], gap: f32) {
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by(|a, b| labels[*a].top.total_cmp(&labels[*b].top));
    for placed in 1..order.len() {
        let label = order[placed];
        let above = &order[..placed];
        while let Some(covered) = above
            .iter()
            .find(|other| labels[**other].overlaps(&labels[label]))
        {
            labels[label].top = labels[*covered].bottom() + gap;
        }
    }
}

/// What the canvas draws, in order: the radar image, the areas grenades
/// cover, the dots, the grenades in the air, then the bomb.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawList {
    pub radar: ScreenRect,
    pub dots: Vec<DotMark>,
    pub grenades: Vec<GrenadeMark>,
    /// `None` while a player carries it.
    pub bomb: Option<BombMark>,
    /// The moment under review, while the replay is in it.
    pub spot: Option<SpotMarks>,
}

/// The moment under review as the map draws it: who is in it, and what
/// the rule measured, in panel pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpotMarks {
    /// Drawn in full and named; everyone else is dimmed.
    pub involved: Vec<PlayerSlot>,
    /// From each enemy in the fight to the player.
    pub lines: Vec<(ScreenPos, ScreenPos)>,
    /// The distance the rule held the nearest teammate to, as a ring
    /// around the player: its center and radius.
    pub ring: Option<(ScreenPos, f32)>,
    /// To the nearest living teammate, and how far that is in game units.
    pub teammate: Option<(ScreenPos, ScreenPos, f32)>,
}

/// Refills `out` in place, so a playing replay allocates nothing per frame.
pub fn fill_draw_list(scene: &TestScene<'_>, out: &mut DrawList) {
    out.radar = ScreenRect {
        top_left: screen_pos(RadarPos::default(), scene.view),
        side: RADAR_IMAGE_SIDE * scene.view.scale,
    };
    out.dots.clear();
    out.grenades.clear();
    out.bomb = None;
    out.dots
        .extend((0..TEST_SCENE_DOTS).map(|dot| dot_mark(dot, scene)));
}

fn dot_mark(dot: usize, scene: &TestScene<'_>) -> DotMark {
    DotMark {
        slot: PlayerSlot(u8::try_from(dot).expect("the test scene has ten dots")),
        center: screen_pos(test_dot_pos(dot, scene.at), scene.view),
        radius: PLAYER_DOT_RADIUS * scene.view.scale,
        side: test_dot_side(dot),
        alive: true,
        facing: ScreenPos { x: 1.0, y: 0.0 },
    }
}

fn test_dot_side(dot: usize) -> Side {
    let first_half = dot < TEST_SCENE_DOTS / 2;
    if first_half { Side::T } else { Side::Ct }
}

/// Each dot circles its own point at its own pace, all inside the image.
fn test_dot_pos(dot: usize, at: Duration) -> RadarPos {
    const ORBIT_RADIUS: f32 = 110.0;
    const SLOWEST_LAP_SECONDS: f32 = 12.0;
    let nth = dot as f32;
    let column = nth % 5.0;
    let row = (nth / 5.0).floor();
    let lap_seconds = SLOWEST_LAP_SECONDS / (1.0 + nth * 0.25);
    let angle = TAU * (at.as_secs_f32() / lap_seconds + nth / TEST_SCENE_DOTS as f32);
    RadarPos {
        x: 192.0 + column * 160.0 + ORBIT_RADIUS * angle.cos(),
        y: 352.0 + row * 320.0 + ORBIT_RADIUS * angle.sin(),
    }
}

/// One moment of a stored round: where every player is at `tick`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayScene<'a> {
    pub ticks: &'a RoundTicks,
    /// The moment shown, with a fraction between two ticks.
    pub tick: f64,
    pub projection: &'a MapProjection,
    pub view: &'a ViewTransform,
}

/// Refills `out` with the players of one moment, the dead before the living
/// so that the living are drawn on top.
pub fn fill_replay_draw_list(scene: &ReplayScene<'_>, out: &mut DrawList) {
    out.radar = ScreenRect {
        top_left: screen_pos(RadarPos::default(), scene.view),
        side: RADAR_IMAGE_SIDE * scene.view.scale,
    };
    out.dots.clear();
    let slots = || (0..scene.ticks.players).map(PlayerSlot);
    for alive in [false, true] {
        let marks = slots().filter_map(|slot| replay_dot(slot, scene));
        out.dots.extend(marks.filter(|dot| dot.alive == alive));
    }
}

/// A player's mark at the scene's moment: between two ticks it stands part
/// of the way from one to the other, so motion is smooth at any refresh rate.
fn replay_dot(slot: PlayerSlot, scene: &ReplayScene<'_>) -> Option<DotMark> {
    let ticks = scene.ticks;
    let whole = scene.tick.floor();
    let past = (scene.tick - whole) as f32;
    let row = ticks.row(slot, Tick(whole as i32))?;
    let side = match ticks.presence[row] {
        Presence::Absent => return None,
        Presence::T => Side::T,
        Presence::Ct => Side::Ct,
    };
    // A player who dies or leaves on the next tick does not slide toward it.
    let next = ticks
        .row(slot, Tick(whole as i32 + 1))
        .filter(|next| ticks.alive[*next] && ticks.presence[*next] == ticks.presence[row])
        .unwrap_or(row);
    let between = |column: &[f32]| column[row] + (column[next] - column[row]) * past;
    let at = radar_pos(between(&ticks.x), between(&ticks.y), scene.projection);
    let yaw = ticks.yaw[row].to_radians();
    Some(DotMark {
        slot,
        center: screen_pos(at, scene.view),
        radius: PLAYER_DOT_RADIUS * scene.view.scale,
        side,
        alive: ticks.alive[row],
        // Yaw turns counter-clockwise from east, and screen y points down.
        facing: ScreenPos {
            x: yaw.cos(),
            y: -yaw.sin(),
        },
    })
}
