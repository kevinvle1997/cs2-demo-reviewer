use std::rc::Rc;

use csmango_engine::{Settings, Verdict};
use csmango_feature_review::Step;
use futures_channel::mpsc::UnboundedReceiver;
use gpui_kit::{
    AppContext as _, Context, Entity, ExternalPaths, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, Render, Styled as _, Window, div, px,
};

use crate::Launch;
use crate::frame_loop::FrameLoop;
use crate::machine_reading::start_machine_reading;
use crate::panels::{
    AimPanel, ClipsPanel, FramesPanel, LibraryPanel, MachinePanel, ReplayPanel, ReviewPanel,
    ScenePanel,
};
use crate::store_thread::{Ask, OpenedMatch, StoreHandle, Told, start_store_thread};
use crate::style;
use crate::style::dock::{DockArea, DockLayout, DockPlacement, DockSkin, panel_handle};

const SIDE_DOCK_WIDTH: Pixels = px(440.);
const LIBRARY_DOCK_WIDTH: Pixels = px(320.);
const MACHINE_PANEL_HEIGHT: Pixels = px(290.);
/// Room for a handful of matches and an import above the review queue.
const LIBRARY_PANEL_HEIGHT: Pixels = px(250.);
/// Room for the aim view's three strips under the replay.
const AIM_PANEL_HEIGHT: Pixels = px(330.);

/// The window's content: a bar over a dock. The library is on the left, the
/// replay in the middle, and on the right the two panels that say how this
/// PC handles it. The frame-time check alone keeps the test scene of slice 0.
pub(crate) struct Workspace {
    frame_loop: Entity<FrameLoop>,
    dock_area: Entity<DockArea>,
    /// `None` while the window only runs the frame-time check.
    library: Option<Library>,
    /// Keeps the dock's look alive for as long as the dock.
    _dock_skin: Rc<DockSkin>,
}

/// The panels that show the library, and the way to the thread behind them.
struct Library {
    store: StoreHandle,
    list: Entity<LibraryPanel>,
    replay: Entity<ReplayPanel>,
    review: Entity<ReviewPanel>,
    clips: Entity<ClipsPanel>,
    aim: Entity<AimPanel>,
}

impl Library {
    /// A match was opened: the replay takes it, and the panels that read
    /// the replay's match show their part of it.
    fn show_match(&self, opened: OpenedMatch, cx: &mut Context<Workspace>) {
        self.replay
            .update(cx, |replay, cx| replay.show_match(opened, cx));
        self.review.update(cx, ReviewPanel::show_match);
        self.clips.update(cx, ClipsPanel::show_match);
    }

    fn show_settings(&self, settings: &Settings, cx: &mut Context<Workspace>) {
        self.clips
            .update(cx, |clips, cx| clips.show_settings(settings.clone(), cx));
        self.review
            .update(cx, |review, cx| review.show_settings(settings.clone(), cx));
    }
}

impl Workspace {
    pub(crate) fn new(launch: &Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let check_and_quit = launch.check_and_quit;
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
        let library = (!check_and_quit).then(|| open_library_panels(&frame_loop, window, cx));
        if let (Some(library), false) = (&library, launch.demos.is_empty()) {
            library.store.ask(Ask::ImportDemos(launch.demos.clone()));
        }

        let side = SidePanels {
            machine: cx.new(|cx| MachinePanel::new(machine, cx)),
            frames: cx.new(|cx| FramesPanel::new(frame_loop.clone(), cx)),
        };
        let (dock_area, dock_skin) = DockSkin::dock_area("workspace", Some(2), window, cx);
        dock_area.update(cx, |area, cx| {
            match &library {
                Some(library) => place_library(area, library, window, cx),
                None => {
                    let scene = cx.new(|cx| ScenePanel::new(frame_loop.clone(), cx));
                    let center = DockLayout::tabs().panel_view(panel_handle(scene), cx);
                    area.set_center(center, window, cx);
                }
            }
            place_side_panels(area, side, window, cx);
        });
        Self {
            frame_loop,
            dock_area,
            library,
            _dock_skin: dock_skin,
        }
    }

    /// Passes on what the store thread said to the panel that shows it.
    fn told(&mut self, told: Told, cx: &mut Context<Self>) {
        let Some(library) = &self.library else {
            return;
        };
        match told {
            Told::Matches(matches) => library
                .list
                .update(cx, |list, cx| list.show_matches(matches, cx)),
            Told::Imports(imports) => library
                .list
                .update(cx, |list, cx| list.show_imports(imports, cx)),
            Told::Said(said) => library
                .list
                .update(cx, |list, cx| list.show_sentence(said, cx)),
            Told::Opened(opened) => library.show_match(*opened, cx),
            Told::Settings(settings) => library.show_settings(&settings, cx),
            Told::Clips(shown) => library
                .clips
                .update(cx, |clips, cx| clips.show_clips(*shown, cx)),
            Told::ClipsSaid(said) => library
                .clips
                .update(cx, |clips, cx| clips.show_said(said, cx)),
            Told::Judgments(judgments) => library
                .review
                .update(cx, |review, cx| review.show_judgments(judgments, cx)),
            Told::Round { request, ticks } => library
                .replay
                .update(cx, |replay, cx| replay.show_round(request, *ticks, cx)),
            Told::RoundNotRead(request) => library
                .replay
                .update(cx, |replay, cx| replay.round_not_read(request, cx)),
            Told::Radar { map, png } => library
                .replay
                .update(cx, |replay, cx| replay.show_radar(&map, png, cx)),
        }
    }

    /// The keys that work wherever in the window they are pressed: N and
    /// P go to the next flag of the review queue and the one before, the
    /// comma and the full stop step the replay a tick back and on, and R
    /// and W say the selected flag was right or wrong.
    fn key_pressed(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(library) = &self.library else {
            return;
        };
        if event.keystroke.modifiers.modified() {
            return;
        }
        let (review, replay) = (&library.review, &library.replay);
        match event.keystroke.key.as_str() {
            "n" => review.update(cx, |review, cx| review.step(Step::Next, cx)),
            "p" => review.update(cx, |review, cx| review.step(Step::Previous, cx)),
            "," => replay.update(cx, |replay, cx| replay.step_ticks(-1, cx)),
            "." => replay.update(cx, |replay, cx| replay.step_ticks(1, cx)),
            "r" => review.update(cx, |review, cx| review.judge_selected(Verdict::Right, cx)),
            "w" => review.update(cx, |review, cx| review.judge_selected(Verdict::Wrong, cx)),
            _ => {}
        }
    }

    /// The test scene's own button. The replay has its controls in its panel.
    fn play_button(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.library.is_some() {
            return None;
        }
        let frame_loop = self.frame_loop.clone();
        let label = if frame_loop.read(cx).is_playing() {
            "Pause"
        } else {
            "Play"
        };
        Some(
            style::quiet_button("play-pause", label).on_click(move |_, _, cx| {
                frame_loop.update(cx, |frame_loop, cx| frame_loop.toggle_playing(cx));
            }),
        )
    }
}

/// The two panels that say how this PC handles the window.
struct SidePanels {
    machine: Entity<MachinePanel>,
    frames: Entity<FramesPanel>,
}

/// The library on the left, and in the middle the replay over the aim view.
fn place_library(
    area: &mut DockArea,
    library: &Library,
    window: &mut Window,
    cx: &mut Context<DockArea>,
) {
    let list = DockLayout::v_split()
        .child(
            DockLayout::tabs().panel_view(panel_handle(library.list.clone()), cx),
            Some(LIBRARY_PANEL_HEIGHT),
        )
        .child(
            DockLayout::tabs()
                .panel_view(panel_handle(library.review.clone()), cx)
                .panel_view(panel_handle(library.clips.clone()), cx),
            None,
        );
    area.set_dock(DockPlacement::Left, list, window, cx);
    area.set_dock_size(DockPlacement::Left, LIBRARY_DOCK_WIDTH, window, cx);
    let replay = DockLayout::v_split()
        .child(
            DockLayout::tabs().panel_view(panel_handle(library.replay.clone()), cx),
            None,
        )
        .child(
            DockLayout::tabs().panel_view(panel_handle(library.aim.clone()), cx),
            Some(AIM_PANEL_HEIGHT),
        );
    area.set_center(replay, window, cx);
}

/// This PC above its frame times: the two are read together.
fn place_side_panels(
    area: &mut DockArea,
    side: SidePanels,
    window: &mut Window,
    cx: &mut Context<DockArea>,
) {
    let split = DockLayout::v_split()
        .child(
            DockLayout::tabs().panel_view(panel_handle(side.machine), cx),
            Some(MACHINE_PANEL_HEIGHT),
        )
        .child(
            DockLayout::tabs().panel_view(panel_handle(side.frames), cx),
            None,
        );
    area.set_dock(DockPlacement::Right, split, window, cx);
    area.set_dock_size(DockPlacement::Right, SIDE_DOCK_WIDTH, window, cx);
}

fn open_library_panels(
    frame_loop: &Entity<FrameLoop>,
    window: &Window,
    cx: &mut Context<Workspace>,
) -> Library {
    let (store, told) = start_store_thread();
    listen_to_the_store(told, window, cx);
    let replay = cx.new(|cx| ReplayPanel::new(frame_loop.clone(), store.clone(), cx));
    Library {
        list: cx.new(|cx| LibraryPanel::new(store.clone(), cx)),
        review: cx.new(|cx| ReviewPanel::new(replay.clone(), store.clone(), cx)),
        clips: cx.new(|cx| ClipsPanel::new(replay.clone(), store.clone(), cx)),
        aim: cx.new(|cx| AimPanel::new(replay.clone(), cx)),
        replay,
        store,
    }
}

fn listen_to_the_store(
    mut told: UnboundedReceiver<Told>,
    window: &Window,
    cx: &mut Context<Workspace>,
) {
    cx.spawn_in(window, async move |workspace, cx| {
        // The loop ends when the store thread does, or when the window is gone.
        while let Ok(told) = told.recv().await {
            let shown = workspace.update(cx, |workspace, cx| workspace.told(told, cx));
            if shown.is_err() {
                return;
            }
        }
    })
    .detach();
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme_button = style::quiet_button("switch-theme", style::other_theme_name(cx))
            .on_click(|_, _, cx| style::switch_theme(cx));
        let store = self.library.as_ref().map(|library| library.store.clone());
        style::column()
            .id("workspace")
            .size_full()
            .bg(style::background_color(cx))
            .on_key_down(cx.listener(Self::key_pressed))
            .on_drop(move |dropped: &ExternalPaths, _, _| {
                if let Some(store) = &store {
                    store.ask(Ask::ImportDemos(dropped.paths().to_vec()));
                }
            })
            .child(
                style::top_bar(cx)
                    .child(style::app_name(cx))
                    .child(div().flex_1())
                    .children(self.play_button(cx))
                    .child(theme_button),
            )
            .child(div().flex_1().min_h_0().child(self.dock_area.clone()))
    }
}
