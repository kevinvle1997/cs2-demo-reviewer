use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use csmango_engine::{
    DotMark, DrawList, PanelSize, Redraw, ScreenPos, Side, TestScene, fill_draw_list, view_fitting,
};
use gpui_kit::{
    App, BorderStyle, Bounds, Context, Corners, Entity, FocusHandle, Hsla, IntoElement, Pixels,
    Point, Render, RenderImage, Styled as _, Window, canvas, fill, point, px, quad, size,
};

use crate::frame_loop::FrameLoop;
use crate::panels::dock_panel;
use crate::radar_image::placeholder_radar;
use crate::style;

const DOT_OUTLINE: f32 = 1.5;

/// Ten dots moving over a radar image: what a replay frame will draw, with
/// no demo behind it yet.
pub(crate) struct ScenePanel {
    focus_handle: FocusHandle,
    frame_loop: Entity<FrameLoop>,
    radar: Option<Arc<RenderImage>>,
    /// Filled again every frame and never reallocated.
    draw_list: Rc<RefCell<DrawList>>,
    tick_requested: bool,
}

dock_panel!(ScenePanel, name: "ScenePanel", title: "Test scene");

/// Everything one frame's paint needs, gathered before the canvas runs.
struct ScenePaint {
    at: Duration,
    radar: Option<Arc<RenderImage>>,
    draw_list: Rc<RefCell<DrawList>>,
    t: Hsla,
    ct: Hsla,
    outline: Hsla,
    floor: Hsla,
}

impl ScenePanel {
    pub(crate) fn new(frame_loop: Entity<FrameLoop>, cx: &mut Context<Self>) -> Self {
        cx.observe(&frame_loop, |_, _, cx| cx.notify()).detach();
        Self {
            focus_handle: cx.focus_handle(),
            frame_loop,
            radar: placeholder_radar(cx),
            draw_list: Rc::default(),
            tick_requested: false,
        }
    }

    /// Asks for the next frame while the scene plays. A paused scene asks for
    /// nothing, so an idle window draws nothing.
    fn request_tick(&mut self, window: &Window, cx: &mut Context<Self>) {
        let frame_loop = self.frame_loop.read(cx);
        if self.tick_requested || !frame_loop.is_playing() {
            return;
        }
        let redraw = frame_loop.redraw(Instant::now());
        self.tick_requested = true;
        let panel = cx.weak_entity();
        let tick = move |_: &mut Window, cx: &mut App| {
            // The panel can be gone by the next frame; then there is no scene to move.
            panel.update(cx, |panel, cx| panel.tick(cx)).ok();
        };
        match redraw {
            Redraw::EveryRefresh => window.on_next_frame(tick),
            Redraw::EverySecondRefresh => {
                window.on_next_frame(move |window, _| window.on_next_frame(tick));
            }
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.tick_requested = false;
        self.frame_loop
            .update(cx, |frame_loop, cx| frame_loop.tick(Instant::now(), cx));
        cx.notify();
    }
}

impl Render for ScenePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.request_tick(window, cx);
        let paint = ScenePaint {
            at: self.frame_loop.read(cx).scene_time(),
            radar: self.radar.clone(),
            draw_list: self.draw_list.clone(),
            t: style::side_color(Side::T, cx),
            ct: style::side_color(Side::Ct, cx),
            outline: style::dot_outline_color(cx),
            floor: style::line_color(cx),
        };
        let background = style::background_color(cx);
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                window.paint_quad(fill(bounds, background));
                paint_scene(&paint, bounds, window);
            },
        )
        .size_full()
    }
}

fn paint_scene(paint: &ScenePaint, bounds: Bounds<Pixels>, window: &mut Window) {
    let view = view_fitting(PanelSize {
        width: bounds.size.width.as_f32(),
        height: bounds.size.height.as_f32(),
    });
    let mut draw_list = paint.draw_list.borrow_mut();
    let scene = TestScene {
        at: paint.at,
        view: &view,
    };
    fill_draw_list(&scene, &mut draw_list);
    let radar = square(
        bounds.origin,
        draw_list.radar.top_left,
        draw_list.radar.side,
    );
    paint_radar(paint, radar, window);
    for dot in &draw_list.dots {
        paint_dot(paint, dot, bounds.origin, window);
    }
}

fn paint_radar(paint: &ScenePaint, radar: Bounds<Pixels>, window: &mut Window) {
    let painted = paint.radar.as_ref().is_some_and(|image| {
        window
            .paint_image(radar, radar, Corners::default(), image.clone(), 0, false)
            .is_ok()
    });
    if !painted {
        window.paint_quad(fill(radar, paint.floor));
    }
}

fn paint_dot(paint: &ScenePaint, dot: &DotMark, origin: Point<Pixels>, window: &mut Window) {
    let top_left = ScreenPos {
        x: dot.center.x - dot.radius,
        y: dot.center.y - dot.radius,
    };
    let color = match dot.side {
        Side::T => paint.t,
        Side::Ct => paint.ct,
    };
    window.paint_quad(quad(
        square(origin, top_left, dot.radius * 2.0),
        px(dot.radius),
        color,
        px(DOT_OUTLINE),
        paint.outline,
        BorderStyle::default(),
    ));
}

/// The engine places things relative to the panel; GPUI paints in window
/// coordinates.
fn square(origin: Point<Pixels>, top_left: ScreenPos, side: f32) -> Bounds<Pixels> {
    Bounds::new(
        point(origin.x + px(top_left.x), origin.y + px(top_left.y)),
        size(px(side), px(side)),
    )
}
