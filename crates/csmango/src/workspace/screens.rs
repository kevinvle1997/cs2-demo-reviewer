use gpui_kit::{
    AnyElement, App, Context, Div, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, StatefulInteractiveElement as _, StyleRefinement, Styled as _, div,
    prelude::FluentBuilder as _, px, relative,
};

use super::library::MatchName;
use super::sidebar::SidebarView;
use super::{Library, Overlay, Screen, Workspace};
use crate::key_sheet::key_sheet;
use crate::panels::ScenePanel;
use crate::style;

/// Wide enough for a flag's evidence to wrap as sentences; the rest of the
/// window goes to the map.
const SIDE_COLUMN_WIDTH: Pixels = px(372.);
const TOP_BAR_HEIGHT: Pixels = px(52.);
const AIM_DRAWER_HEIGHT: Pixels = px(232.);
const CHECK_SIDE_WIDTH: Pixels = px(440.);
const TABLE_WIDTH: Pixels = px(1040.);
const PALETTE_WIDTH: Pixels = px(560.);
const OVERLAY_TOP: Pixels = px(96.);

#[derive(Clone, Copy)]
pub(super) enum SideList {
    Flags,
    Deaths,
    Peeks,
    Notes,
}

pub(super) struct KeyHint {
    key: &'static str,
    does: &'static str,
}

const MATCH_HINTS: [KeyHint; 4] = [
    KeyHint {
        key: "N",
        does: "next",
    },
    KeyHint {
        key: "P",
        does: "back",
    },
    KeyHint {
        key: "Space",
        does: "play",
    },
    KeyHint {
        key: "?",
        does: "all keys",
    },
];

impl Workspace {
    fn match_screen(&self, library: &Library, list: SideList, cx: &Context<Self>) -> AnyElement {
        let Some(name) = library.match_name(cx) else {
            return nothing_open(cx).into_any_element();
        };
        let stage = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(library.replay.clone());
        let aim = library.shows_a_fight(cx).then(|| {
            style::surface(cx)
                .w_full()
                .h(AIM_DRAWER_HEIGHT)
                .flex_none()
                .overflow_hidden()
                .child(library.aim.clone())
        });
        let left = style::column()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_4()
            .child(stage)
            .children(aim);
        let body = style::row()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_start()
            .child(left.p_4().pr_3())
            .child(side_column(library, list, cx));
        style::column()
            .size_full()
            .child(top_bar(&name, cx))
            .child(body)
            .into_any_element()
    }

    fn scoreboard_screen(&self, library: &Library, cx: &Context<Self>) -> AnyElement {
        let Some(name) = library.match_name(cx) else {
            return nothing_open(cx).into_any_element();
        };
        let table = style::column()
            .id("scoreboard-screen")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .items_center()
            .p_6()
            .child(
                style::surface(cx)
                    .w_full()
                    .max_w(TABLE_WIDTH)
                    .overflow_hidden()
                    .children(library.replay.read(cx).scoreboard(cx)),
            );
        style::column()
            .size_full()
            .child(top_bar(&name, cx))
            .child(table)
            .into_any_element()
    }

    pub(super) fn check_screen(&self, scene: &Entity<ScenePanel>, cx: &Context<Self>) -> Div {
        let frame_loop = self.frame_loop.clone();
        let label = if frame_loop.read(cx).is_playing() {
            "Pause"
        } else {
            "Play"
        };
        let play = style::quiet_button("play-pause", label).on_click(move |_, _, cx| {
            frame_loop.update(cx, |frame_loop, cx| frame_loop.toggle_playing(cx));
        });
        let side = style::column()
            .id("check-side")
            .w(CHECK_SIDE_WIDTH)
            .h_full()
            .flex_none()
            .overflow_y_scroll()
            .p_5()
            .gap_4()
            .child(style::row().child(play))
            .child(self.machine.clone())
            .child(self.frames.clone());
        style::row()
            .size_full()
            .child(div().flex_1().min_w_0().h_full().child(scene.clone()))
            .child(side)
    }

    pub(super) fn arrival_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let list = self.library()?.list.clone();
        let note = list.read(cx).arrival_note(list.clone(), cx)?;
        Some(div().absolute().bottom_6().right_6().occlude().child(note))
    }

    pub(super) fn full_clips_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let player = self.library()?.replay.read(cx).full_clip_player(cx)?;
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(style::background_color(cx))
                .occlude()
                .child(player),
        )
    }

    pub(super) fn overlay_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let card = match self.overlay.as_ref()? {
            Overlay::Palette(palette) => div().w(PALETTE_WIDTH).child(palette.element(cx)),
            Overlay::Sheet => key_sheet(cx),
        };
        let veil = style::column()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .items_center()
            .pt(OVERLAY_TOP)
            .bg(style::overlay_color(cx))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|workspace, _, window, cx| workspace.close_overlay(window, cx)),
            );
        Some(
            veil.child(
                card.shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            ),
        )
    }

    pub(super) fn library_screens(&self, library: &Library, scale: f32, cx: &Context<Self>) -> Div {
        let screen = match self.screen {
            Screen::Home => self.home_screen(library, cx),
            Screen::Matches => library.list.clone().into_any_element(),
            Screen::Activity => library.activity.clone().into_any_element(),
            Screen::Review => self.match_screen(library, SideList::Flags, cx),
            Screen::Deaths => self.match_screen(library, SideList::Deaths, cx),
            Screen::Peeks => self.match_screen(library, SideList::Peeks, cx),
            Screen::Scoreboard => self.scoreboard_screen(library, cx),
            Screen::Notes => self.match_screen(library, SideList::Notes, cx),
            Screen::Focus => library.focus.clone().into_any_element(),
            Screen::Settings => self.settings_screen(cx),
        };
        let sidebar = match &self.sidebar_view {
            Some(view) => {
                let laid = SidebarView::laid_out(self.shows_panel(), self.sidebar_collapsed);
                view.clone().cached(laid).into_any_element()
            }
            None => style::row()
                .h_full()
                .flex_none()
                .child(self.rail(library, scale, cx))
                .when(self.shows_panel(), |row| row.child(self.panel(library, cx)))
                .into_any_element(),
        };
        style::row()
            .size_full()
            .child(sidebar)
            .child(div().flex_1().min_w_0().h_full().child(screen))
    }

    /// Home is a page of its own and Settings brings its own section list:
    /// the panel of the open match would only crowd them.
    pub(super) fn shows_panel(&self) -> bool {
        !matches!(self.screen, Screen::Home | Screen::Settings)
    }
}

fn side_column(library: &Library, list: SideList, cx: &App) -> Div {
    // Cached: a playing replay draws every frame, and the flag list, at a
    // hundred rows, cost more than the map. Each panel tells when it
    // changes.
    let full = || {
        let mut laid = StyleRefinement::default();
        laid.size.width = Some(relative(1.).into());
        laid.size.height = Some(relative(1.).into());
        laid
    };
    let list = match list {
        SideList::Deaths => library.clips.clone().cached(full()).into_any_element(),
        SideList::Peeks => library.peeks.clone().cached(full()).into_any_element(),
        SideList::Flags => library.review.clone().cached(full()).into_any_element(),
        SideList::Notes => library.notes.clone().cached(full()).into_any_element(),
    };
    let hints = MATCH_HINTS
        .iter()
        .map(|hint| style::key_hint(hint.key, hint.does, cx));
    style::column()
        .w(SIDE_COLUMN_WIDTH)
        .h_full()
        .flex_none()
        .border_l_1()
        .border_color(style::line_color(cx))
        .child(div().flex_1().min_h_0().w_full().p_4().child(list))
        .child(
            style::row()
                .w_full()
                .px_4()
                .py_2()
                .gap_3()
                .flex_wrap()
                .border_t_1()
                .border_color(style::line_color(cx))
                .children(hints),
        )
}

fn top_bar(name: &MatchName, cx: &App) -> Div {
    style::row()
        .w_full()
        .h(TOP_BAR_HEIGHT)
        .flex_none()
        .px_5()
        .gap_3()
        .items_center()
        .border_b_1()
        .border_color(style::line_color(cx))
        .child(style::note("Matches  /", cx))
        .child(style::fact_name(name.map.clone(), cx))
        .child(style::score(name.won, name.lost, cx))
        .child(style::note(format!("{} rounds", name.rounds), cx))
}

fn nothing_open(cx: &App) -> Div {
    style::column()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .child(style::subtitle("No match open", cx))
        .child(style::note("Pick a match, or drop a demo here.", cx))
}
