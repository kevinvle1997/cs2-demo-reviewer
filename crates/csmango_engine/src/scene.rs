use std::f32::consts::TAU;
use std::time::Duration;

use crate::constants::{PLAYER_DOT_RADIUS, RADAR_IMAGE_SIDE, TEST_SCENE_DOTS};
use crate::types::Side;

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

/// Ten dots that move the way players do, with no demo behind them. It
/// stands in for a round until a real one can be loaded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestScene<'a> {
    pub at: Duration,
    pub view: &'a ViewTransform,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DotMark {
    pub center: ScreenPos,
    pub radius: f32,
    pub side: Side,
}

/// What the canvas draws, in order: the radar image, then the dots.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawList {
    pub radar: ScreenRect,
    pub dots: Vec<DotMark>,
}

/// Refills `out` in place, so a playing replay allocates nothing per frame.
pub fn fill_draw_list(scene: &TestScene<'_>, out: &mut DrawList) {
    out.radar = ScreenRect {
        top_left: screen_pos(RadarPos::default(), scene.view),
        side: RADAR_IMAGE_SIDE * scene.view.scale,
    };
    out.dots.clear();
    out.dots
        .extend((0..TEST_SCENE_DOTS).map(|dot| dot_mark(dot, scene)));
}

fn dot_mark(dot: usize, scene: &TestScene<'_>) -> DotMark {
    DotMark {
        center: screen_pos(test_dot_pos(dot, scene.at), scene.view),
        radius: PLAYER_DOT_RADIUS * scene.view.scale,
        side: test_dot_side(dot),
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
