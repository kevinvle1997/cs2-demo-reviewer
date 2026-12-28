//! The Peeks screen's list: the player's jiggle peeks, tight swings and
//! wide swings in the open match, each going to its moment on the map and
//! playing its clip when one was recorded. Peeks are found where the clips
//! are planned, so the list reads them from the Deaths & clips panel.

use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{ListStep, PeekKind, place_after};
use csmango_feature_clips::{ClipLineKind, PeekRow, peek_rows};
use csmango_feature_replay::{Replay, ReplayMoment};
use gpui_kit::component::Selectable as _;
use gpui_kit::{
    AnyElement, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};

use crate::panels::clips::{has_recorded, is_recorded, trash_room};
use crate::panels::{ClipsPanel, MatchOpened, ReplayPanel};
use crate::space;
use crate::store_thread::ClipsShown;
use crate::style::{self, Ic};
use crate::user_state::UserState;

const FILTERS: [(Option<PeekKind>, &str); 4] = [
    (None, "All"),
    (Some(PeekKind::Jiggle), "Jiggle"),
    (Some(PeekKind::TightSwing), "Tight"),
    (Some(PeekKind::WideSwing), "Wide"),
];

pub(crate) struct PeeksPanel {
    clips: Entity<ClipsPanel>,
    replay_panel: Entity<ReplayPanel>,
    replay: Rc<RefCell<Option<Replay>>>,
    user: Entity<UserState>,
    kind: Option<PeekKind>,
    /// Place in the list as filtered.
    selected: Option<usize>,
    scroll: ScrollHandle,
}

impl PeeksPanel {
    pub(crate) fn new(clips: Entity<ClipsPanel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&clips, |_, _, cx| cx.notify()).detach();
        let (replay_panel, user) = clips.read(cx).panels();
        let replay = replay_panel.read(cx).shared_replay();
        cx.subscribe(&replay_panel, |peeks, _, _: &MatchOpened, cx| {
            peeks.show_match(cx);
        })
        .detach();
        Self {
            clips,
            replay_panel,
            replay,
            user,
            kind: None,
            selected: None,
            scroll: ScrollHandle::new(),
        }
    }

    fn show_match(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        cx.notify();
    }

    pub(crate) fn peek_count(&self, cx: &gpui_kit::App) -> Option<usize> {
        let clips = self.clips.read(cx);
        let shown = clips.shown()?;
        shown.clips.subject?;
        Some(shown.clips.peeks.len())
    }

    fn rows(&self, cx: &gpui_kit::App) -> Vec<PeekRow> {
        let clips = self.clips.read(cx);
        let rows = clips.shown().map(|shown| peek_rows(&shown.clips));
        let shows = |row: &PeekRow| self.kind.is_none_or(|kind| row.kind == kind);
        rows.unwrap_or_default().into_iter().filter(shows).collect()
    }

    fn filter(&mut self, kind: Option<PeekKind>, cx: &mut Context<Self>) {
        self.kind = kind;
        self.selected = None;
        cx.notify();
    }

    fn select(&mut self, place: usize, row: &PeekRow, cx: &mut Context<Self>) {
        self.selected = Some(place);
        let moment = ReplayMoment {
            round: row.round,
            from: row.from,
            fight: row.moment,
        };
        self.replay_panel
            .update(cx, |panel, cx| panel.go_to_moment(&moment, cx));
        cx.notify();
    }

    pub(crate) fn step(&mut self, step: ListStep, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        let Some(place) = place_after(self.selected, step, rows.len()) else {
            return;
        };
        self.select(place, &rows[place], cx);
        self.scroll.scroll_to_item(place);
    }

    pub(crate) fn replay_selected(&mut self, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        if let Some((place, row)) = self
            .selected
            .and_then(|place| Some((place, rows.get(place)?)))
        {
            self.select(place, row, cx);
        }
    }

    fn play(&self, row: &PeekRow, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(line) = row.clip.clone() {
            self.clips
                .update(cx, |clips, cx| clips.play(&line, None, window, cx));
        }
    }

    fn delete(&self, row: &PeekRow, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(line) = row.clip.clone() {
            self.clips
                .update(cx, |clips, cx| clips.delete_line(&line, window, cx));
        }
    }

    fn trash(
        &self,
        id: (&'static str, usize),
        row: &PeekRow,
        cx: &Context<Self>,
    ) -> gpui_kit::component::button::Button {
        let deleted = row.clone();
        style::small_icon_button(id, Ic::Trash, "Delete this clip").on_click(cx.listener(
            move |panel, _, window, cx| {
                cx.stop_propagation();
                panel.delete(&deleted, window, cx);
            },
        ))
    }

    fn filters(&self, all: &[PeekRow], cx: &Context<Self>) -> Div {
        let buttons = FILTERS.iter().enumerate().map(|(place, (kind, label))| {
            let count = all
                .iter()
                .filter(|row| kind.is_none_or(|kind| row.kind == kind))
                .count();
            let kind = *kind;
            style::small(style::quiet_button(
                ("peek-filter", place),
                format!("{label} {count}"),
            ))
            .selected(self.kind == kind)
            .on_click(cx.listener(move |panel, _, _, cx| panel.filter(kind, cx)))
        });
        style::row().gap(space::S4).flex_wrap().children(buttons)
    }

    fn head(&self, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let all = peek_rows(&shown.clips);
        let with_clips = all.iter().filter(|row| has_clip(row, shown)).count();
        let planned = all.iter().filter(|row| row.clip.is_some()).count();
        let record = self.clips.read(cx).can_record().then(|| {
            style::small_button_with_icon(
                style::ButtonKind::Quiet,
                "record-peeks",
                Ic::Video,
                "Record clips",
            )
            .on_click(cx.listener(|panel, _, _, cx| panel.clips.update(cx, ClipsPanel::record)))
        });
        let clips_line = style::row()
            .w_full()
            .items_center()
            .justify_between()
            .child(style::note(
                format!("{with_clips} of {planned} clips recorded"),
                cx,
            ))
            .children(record);
        let said = self
            .clips
            .read(cx)
            .said()
            .map(|said| style::said_note(said.to_owned(), cx));
        style::column()
            .w_full()
            .flex_none()
            .gap(space::S8)
            .child(self.filters(&all, cx))
            .child(clips_line)
            .children(said)
    }

    fn row_buttons(&self, row: &PeekRow, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let recorded = has_clip(row, shown);
        let played = row.clone();
        let play = recorded.then(|| {
            style::small_button_with_icon(
                style::ButtonKind::Main,
                "play-peek",
                Ic::Play,
                "Play here",
            )
            .on_click(cx.listener(move |panel, _, window, cx| panel.play(&played, window, cx)))
        });
        let from = row.from;
        let watch = style::small_button_with_icon(
            style::ButtonKind::Quiet,
            "watch-peek-in-cs2",
            Ic::ExternalLink,
            "Watch in CS2",
        )
        .on_click(cx.listener(move |panel, _, _, cx| panel.clips.read(cx).watch_at(from)));
        let deleted = row.clone();
        let delete = has_any_view(row, shown).then(|| {
            style::small_button_with_icon(
                style::ButtonKind::Ghost,
                "delete-peek-clip",
                Ic::Trash,
                "Delete",
            )
            .on_click(cx.listener(move |panel, _, window, cx| panel.delete(&deleted, window, cx)))
        });
        style::row()
            .pt(space::S8)
            .gap(space::S8)
            .flex_wrap()
            .children(play)
            .child(watch)
            .children(delete)
    }

    fn open_row(&self, row: &PeekRow, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        let recorded = has_clip(row, shown);
        let clip = match &row.clip {
            // A peek that ended in a death is shown by the death's clip:
            // deleting one deletes the other.
            Some(line) if recorded && line.kind == ClipLineKind::Death => {
                "Recorded clip, shared with your death".to_owned()
            }
            // The length planned now may not be the one it was recorded with.
            Some(_) if recorded => "Recorded clip".to_owned(),
            Some(line) => format!("{}, not recorded", line.length),
            None => "No clip: no fight".to_owned(),
        };
        style::surface(cx)
            .w_full()
            .flex_none()
            .px(space::RAISED_ROW_PAD)
            .py(space::S12)
            .flex()
            .flex_col()
            .gap(space::S4)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                "Round {}, {} at {}",
                row.round,
                row.name.to_lowercase(),
                row.time
            )))
            .child(style::note(row.detail.clone(), cx))
            .child(style::note(clip, cx))
            .child(self.row_buttons(row, shown, cx))
    }

    fn closed_row(
        &self,
        place: usize,
        row: PeekRow,
        shown: &ClipsShown,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let recorded = has_clip(&row, shown);
        let film = row.clip.as_ref().map(|_| {
            let color = if recorded {
                style::text_color(cx)
            } else {
                style::line_color(cx)
            };
            style::small_icon(Ic::Film, color)
        });
        // Only a peek with a planned clip has the film mark, and its trash.
        let trash = match &row.clip {
            Some(_) if has_any_view(&row, shown) => Some(
                self.trash(("delete-peek-row", place), &row, cx)
                    .into_any_element(),
            ),
            Some(_) => Some(trash_room().into_any_element()),
            None => None,
        };
        let round = style::mono(format!("R{}", row.round), cx)
            .w(gpui_kit::px(36.))
            .flex_none();
        let name = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(row.name);
        let fight = row.fight.map(|fight| style::note(fight, cx));
        style::list_row(("peek", place), cx)
            .gap(space::S8)
            .child(round)
            .child(name)
            .children(fight)
            .child(style::mono(row.time.clone(), cx))
            .children(film)
            .children(trash)
            .on_click(cx.listener(move |panel, _, _, cx| panel.select(place, &row, cx)))
    }

    fn list(&self, body: Div, shown: &ClipsShown, cx: &Context<Self>) -> Div {
        if shown.clips.peeks.is_empty() {
            return body.child(style::note("No peeks this match.", cx));
        }
        let rows = self.rows(cx);
        let list = style::column()
            .id("peeks-list")
            .mx(-space::ROW_BLEED)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap(space::S4);
        let items = rows
            .into_iter()
            .enumerate()
            .map(|(place, row)| -> AnyElement {
                if self.selected == Some(place) {
                    return self.open_row(&row, shown, cx).into_any_element();
                }
                self.closed_row(place, row, shown, cx).into_any_element()
            });
        body.child(self.head(shown, cx)).child(list.children(items))
    }
}

/// Whether the peek's clip from the player's own view is on disk.
fn has_clip(row: &PeekRow, shown: &ClipsShown) -> bool {
    row.clip
        .as_ref()
        .is_some_and(|line| is_recorded(line.own, shown))
}

/// Whether either view of the peek's clip is on disk, for the trash.
fn has_any_view(row: &PeekRow, shown: &ClipsShown) -> bool {
    !shown.recording
        && row
            .clip
            .as_ref()
            .is_some_and(|line| has_recorded(line, shown))
}

impl Render for PeeksPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cx: &Context<Self> = cx;
        let body = style::column().size_full().gap(space::S12);
        let is_open = self.replay.borrow().is_some();
        let me = self.user.read(cx).settings().my_steam_id;
        let clips = self.clips.read(cx);
        match (clips.shown(), is_open, me) {
            (_, false, _) => body.child(style::note("Open a match to see your peeks.", cx)),
            (_, true, None) => body.child(style::note(
                "Pick yourself in Review and press This is me.",
                cx,
            )),
            (None, true, Some(_)) => body.child(style::note("Finding your peeks…", cx)),
            (Some(shown), true, Some(_)) if shown.clips.subject.is_none() => {
                body.child(style::note("You're not in this match.", cx))
            }
            (Some(shown), true, Some(_)) => self.list(body, shown, cx),
        }
    }
}
