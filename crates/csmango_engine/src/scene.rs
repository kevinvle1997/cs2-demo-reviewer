use std::f32::consts::TAU;
use std::time::Duration;

use crate::constants::{PLAYER_DOT_RADIUS, RADAR_IMAGE_SIDE, TEST_SCENE_DOTS};
use crate::decoded::{GrenadeKind, Presence};
use crate::facts::RoundTicks;
use crate::maps::{MapProjection, radar_pos};
use crate::types::{PlayerSlot, Side, Tick};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RadarPos {
    pub x: f32,
    pub y: f32,
}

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadarBox {
    pub min: RadarPos,
    pub max: RadarPos,
}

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestScene<'a> {
    pub at: Duration,
    pub view: &'a ViewTransform,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DotMark {
    pub slot: PlayerSlot,
    pub center: ScreenPos,
    pub radius: f32,
    pub side: Side,
    pub alive: bool,
    pub facing: ScreenPos,
    /// On the floor under the one the radar shows.
    pub lower: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrenadeMark {
    pub center: ScreenPos,
    pub radius: f32,
    pub kind: GrenadeKind,
    pub flying: bool,
}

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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawList {
    pub radar: ScreenRect,
    pub dots: Vec<DotMark>,
    pub grenades: Vec<GrenadeMark>,
    pub bomb: Option<BombMark>,
    pub spot: Option<SpotMarks>,
}

/// The moment under review as the map draws it: who is in it, and what
/// the rule measured, in panel pixels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpotMarks {
    pub involved: Vec<PlayerSlot>,
    pub lines: Vec<(ScreenPos, ScreenPos)>,
    pub ring: Option<(ScreenPos, f32)>,
    pub teammate: Option<(ScreenPos, ScreenPos, f32)>,
}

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
        lower: false,
    }
}

fn test_dot_side(dot: usize) -> Side {
    let first_half = dot < TEST_SCENE_DOTS / 2;
    if first_half { Side::T } else { Side::Ct }
}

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayScene<'a> {
    pub ticks: &'a RoundTicks,
    pub tick: f64,
    pub projection: &'a MapProjection,
    pub view: &'a ViewTransform,
    /// Where the map has a floor under another, the height between them.
    pub lower_level_top: Option<f32>,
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
    let lower = scene
        .lower_level_top
        .is_some_and(|top| between(&ticks.z) < top);
    Some(DotMark {
        slot,
        center: screen_pos(at, scene.view),
        radius: PLAYER_DOT_RADIUS * scene.view.scale,
        side,
        alive: ticks.alive[row],
        facing: ScreenPos {
            x: yaw.cos(),
            y: -yaw.sin(),
        },
        lower,
    })
}
