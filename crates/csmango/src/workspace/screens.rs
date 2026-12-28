use gpui_kit::{
    AnyElement, App, Context, Div, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, StatefulInteractiveElement as _, StyleRefinement, Styled as _, div,
    px, relative,
};

use csmango_driver_os::show_file;
use csmango_engine::{ListStep, PlaybackCommand};
use gpui_kit::base::actions::Cancel;

use super::library::MatchName;
use super::sidebar::SidebarView;
use super::{Library, Overlay, Screen, Workspace};
use crate::key_sheet::key_sheet;
use crate::keys::{AppCommand, key_on};
use crate::panels::ScenePanel;
use crate::style::{self, Ic};

/// Wide enough for a flag's evidence to wrap as sentences; the rest of the
/// window goes to the map.
const SIDE_COLUMN_WIDTH: Pixels = px(372.);
const TOP_BAR_HEIGHT: Pixels = px(52.);
const AIM_DRAWER_HEIGHT: Pixels = px(232.);
/// The replay keeps a radar about 170 high under the fight drawer in the
/// smallest window; the drawer gives way first.
const STAGE_LEAST_HEIGHT: Pixels = px(360.);
const CHECK_SIDE_WIDTH: Pixels = px(440.);
const TABLE_WIDTH: Pixels = px(1040.);
const PALETTE_WIDTH: Pixels = px(560.);
const OVERLAY_TOP: Pixels = px(96.);
const SAID_WIDTH: Pixels = px(520.);
const STOPPED_WIDTH: Pixels = px(480.);

#[derive(Clone, Copy)]
pub(super) enum SideList {
    Flags,
    Deaths,
    Peeks,
    Notes,
}

struct KeyHint {
    run: AppCommand,
    does: &'static str,
}

/// What the line under a side list hints at. A screen shows the hints
/// whose command has a key there, with that key.
const MATCH_HINTS: [KeyHint; 4] = [
    KeyHint {
        run: AppCommand::Row(ListStep::Next),
        does: "next",
    },
    KeyHint {
        run: AppCommand::Row(ListStep::Previous),
        does: "back",
    },
    KeyHint {
        run: AppCommand::Playback(PlaybackCommand::TogglePlaying),
        does: "play",
    },
    KeyHint {
        run: AppCommand::KeySheet,
        does: "all keys",
    },
];

/// The hints that step through a list, left out while it has no row.
const STEP_HINTS: [&str; 2] = ["next", "back"];

/// Deaths & clips has no row with nobody picked as me, or no death.
fn has_rows(library: &Library, list: SideList, cx: &App) -> bool {
    match list {
        SideList::Deaths => {
            let shown = library.clips.read(cx).shown();
            shown.is_some_and(|shown| !shown.clips.plan.clips.is_empty())
        }
        SideList::Peeks | SideList::Flags | SideList::Notes => true,
    }
}

/// The hints for one screen: each key as shown, and what it does.
fn hints_on(screen: Screen) -> impl Iterator<Item = (String, &'static str)> {
    MATCH_HINTS
        .iter()
        .filter_map(move |hint| Some((key_on(screen, hint.run)?, hint.does)))
}

impl Workspace {
    fn match_screen(&self, library: &Library, list: SideList, cx: &Context<Self>) -> AnyElement {
        let Some(name) = library.match_name(cx) else {
            return nothing_open(cx).into_any_element();
        };
        let stage = div()
            .flex_1()
            .min_h(STAGE_LEAST_HEIGHT)
            .w_full()
            .child(library.replay.clone());
        let aim = library.shows_a_fight(cx).then(|| {
            style::surface(cx)
                .w_full()
                .h(AIM_DRAWER_HEIGHT)
                .flex_shrink(1.)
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
            .child(side_column(library, list, self.screen, cx));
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

    /// The Matches page lists the store's sentences itself.
    pub(super) fn said_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let (said, _) = self.said.as_ref()?;
        if self.screen == Screen::Matches {
            return None;
        }
        let close = style::small_icon_button("said-close", Ic::X, "Dismiss")
            .on_click(cx.listener(|workspace, _, _, cx| workspace.dismiss_said(cx)));
        let note = style::surface(cx)
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .pl_4()
            .pr_2()
            .py_2()
            .max_w(SAID_WIDTH)
            .shadow_lg()
            .occlude()
            .child(div().text_sm().child(said.clone()))
            .child(close);
        let place = style::row().absolute().left_0().w_full().justify_center();
        let place = if self.undo.is_some() {
            place.bottom_20()
        } else {
            place.bottom_6()
        };
        Some(place.child(note))
    }

    /// What a click in Settings changed, with a way to take it back.
    pub(super) fn undo_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let offer = self.undo.as_ref()?;
        let undo = style::small(style::quiet_button("undo-setting", "Undo"))
            .on_click(cx.listener(|workspace, _, _, cx| workspace.take_back(cx)));
        let note = style::surface(cx)
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .pl_4()
            .pr_2()
            .py_2()
            .max_w(SAID_WIDTH)
            .shadow_lg()
            .occlude()
            .child(div().text_sm().child(offer.said.clone()))
            .child(undo);
        Some(
            style::row()
                .absolute()
                .bottom_6()
                .left_0()
                .w_full()
                .justify_center()
                .child(note),
        )
    }

    /// The store has ended, so no screen under this would answer. Its last
    /// sentence covers the window.
    pub(super) fn stopped_layer(&self, cx: &Context<Self>) -> Option<Div> {
        let stopped = self.stopped.as_ref()?;
        let close =
            style::main_button("stopped-close", "Close CsMango").on_click(|_, _, cx| cx.quit());
        let written = stopped.written_in.clone().map(|file| {
            let words = format!("What went wrong is written in {}.", file.display());
            let open =
                style::quiet_button("stopped-open", "Open that file").on_click(move |_, _, _| {
                    // With the store gone there is nobody left to say that
                    // the file did not open; its place is on screen.
                    let _unopened = show_file(&file);
                });
            (style::note(words, cx), open)
        });
        let (where_written, open) = written.unzip();
        let title = if stopped.at_start {
            "CsMango didn't start"
        } else {
            "CsMango has stopped"
        };
        let card = style::surface(cx)
            .flex()
            .flex_col()
            .gap_3()
            .p_6()
            .w(STOPPED_WIDTH)
            .shadow_lg()
            .child(style::title(title, cx))
            .child(div().child(stopped.said.clone()))
            .children(where_written)
            .child(style::row().gap_2().child(close).children(open));
        Some(
            style::column()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .items_center()
                .justify_center()
                .bg(style::overlay_color(cx))
                .occlude()
                .child(card),
        )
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
            // The palette's own Escape empties what was typed first and
            // closes only on a second press; the sheet of keys says it closes.
            Overlay::Palette(palette) => div()
                .w(PALETTE_WIDTH)
                .capture_action(cx.listener(|_, _: &Cancel, window, cx| {
                    cx.stop_propagation();
                    cx.defer_in(window, |workspace, window, cx| {
                        workspace.close_overlay(window, cx);
                    });
                }))
                .child(palette.element(cx)),
            Overlay::Sheet => key_sheet(cx),
        };
        let veil = style::column()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .items_center()
            .pt(OVERLAY_TOP)
            .pb(OVERLAY_TOP)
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

    pub(super) fn library_screens(&self, library: &Library, cx: &Context<Self>) -> Div {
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
            Screen::Settings => self.settings_screen(library, cx),
        };
        let laid = SidebarView::laid_out(self.shows_panel(), self.sidebar_collapsed);
        let sidebar = self
            .sidebar_view
            .clone()
            .expect("render makes the sidebar view before the screens")
            .cached(laid);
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

fn side_column(library: &Library, list: SideList, screen: Screen, cx: &App) -> Div {
    // Cached: a playing replay draws every frame, and the flag list, at a
    // hundred rows, cost more than the map. Each panel tells when it
    // changes.
    let steps = has_rows(library, list, cx);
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
    let hints = hints_on(screen)
        .filter(|(_, does)| steps || !STEP_HINTS.contains(does))
        .map(|(key, does)| style::key_hint(key, does, cx));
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
        .child(style::note("Pick a match or drop a demo.", cx))
}

#[cfg(test)]
mod tests {
    use super::hints_on;
    use crate::workspace::Screen;

    fn hinted(screen: Screen) -> Vec<String> {
        hints_on(screen)
            .map(|(key, does)| format!("{key} {does}"))
            .collect()
    }

    #[test]
    fn each_side_list_hints_at_the_keys_that_work_on_its_screen() {
        let with_n_and_p = ["N next", "P back", "Space play", "? all keys"];
        assert_eq!(hinted(Screen::Review), with_n_and_p);
        assert_eq!(hinted(Screen::Deaths), with_n_and_p);
        assert_eq!(
            hinted(Screen::Peeks),
            with_n_and_p,
            "Peeks steps with N and P, as the lists one click away do"
        );
        assert_eq!(
            hinted(Screen::Notes),
            ["Space play", "? all keys"],
            "no key steps through the notes"
        );
    }
}
