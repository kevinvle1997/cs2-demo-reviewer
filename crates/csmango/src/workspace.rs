use std::rc::Rc;

use gpui_kit::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Render, Styled as _, Window, div, px,
};

use crate::frame_loop::FrameLoop;
use crate::machine_reading::start_machine_reading;
use crate::panels::{FramesPanel, MachinePanel, ScenePanel};
use crate::style;
use crate::style::dock::{DockArea, DockLayout, DockPlacement, DockSkin, panel_handle};

const SIDE_DOCK_WIDTH: Pixels = px(440.);
const MACHINE_PANEL_HEIGHT: Pixels = px(290.);

/// The window's content: a bar over a dock. Slice 0 fills the dock with the
/// test scene and the two panels that say how this PC handles it.
pub(crate) struct Workspace {
    frame_loop: Entity<FrameLoop>,
    dock_area: Entity<DockArea>,
    /// Keeps the dock's look alive for as long as the dock.
    _dock_skin: Rc<DockSkin>,
}

impl Workspace {
    pub(crate) fn new(check_and_quit: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        window
            .observe_window_appearance(style::follow_system_theme)
            .detach();
        let machine = start_machine_reading(cx);
        let window_id = window.window_handle().window_id();
        let frame_loop = cx.new(|_| FrameLoop::new(window_id, machine.clone()));
        if check_and_quit {
            frame_loop.update(cx, |frame_loop, cx| frame_loop.start_check(true, cx));
        }
        cx.observe(&frame_loop, |_, _, cx| cx.notify()).detach();

        let scene = cx.new(|cx| ScenePanel::new(frame_loop.clone(), cx));
        let machine_panel = cx.new(|cx| MachinePanel::new(machine, cx));
        let frames = cx.new(|cx| FramesPanel::new(frame_loop.clone(), cx));

        let (dock_area, dock_skin) = DockSkin::dock_area("workspace", Some(1), window, cx);
        dock_area.update(cx, |area, cx| {
            let center = DockLayout::tabs().panel_view(panel_handle(scene), cx);
            area.set_center(center, window, cx);
            // This PC above its frame times: the two are read together.
            let side = DockLayout::v_split()
                .child(
                    DockLayout::tabs().panel_view(panel_handle(machine_panel), cx),
                    Some(MACHINE_PANEL_HEIGHT),
                )
                .child(
                    DockLayout::tabs().panel_view(panel_handle(frames), cx),
                    None,
                );
            area.set_dock(DockPlacement::Right, side, window, cx);
            area.set_dock_size(DockPlacement::Right, SIDE_DOCK_WIDTH, window, cx);
        });
        Self {
            frame_loop,
            dock_area,
            _dock_skin: dock_skin,
        }
    }

    fn play_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let frame_loop = self.frame_loop.clone();
        let label = if frame_loop.read(cx).is_playing() {
            "Pause"
        } else {
            "Play"
        };
        style::quiet_button("play-pause", label).on_click(move |_, _, cx| {
            frame_loop.update(cx, |frame_loop, cx| frame_loop.toggle_playing(cx));
        })
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme_button = style::quiet_button("switch-theme", style::other_theme_name(cx))
            .on_click(|_, _, cx| style::switch_theme(cx));
        style::column()
            .id("workspace")
            .size_full()
            .bg(style::background_color(cx))
            .child(
                style::top_bar(cx)
                    .child(style::app_name(cx))
                    .child(div().flex_1())
                    .child(self.play_button(cx))
                    .child(theme_button),
            )
            .child(div().flex_1().min_h_0().child(self.dock_area.clone()))
    }
}
