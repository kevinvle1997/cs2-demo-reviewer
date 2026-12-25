use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{MatchId, NoteChange, PlaybackCommand, TICKS_PER_SECOND, Tick};
use csmango_feature_notes::{MomentLine, ReplayPosition, mark_here, marked_ticks, moment_lines};
use csmango_feature_replay::Replay;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div,
};

use crate::keys::{AppCommand, Scope, key_in, with_key};
use crate::panels::{MatchOpened, ReplayPanel};
use crate::store_thread::{StoreHandle, StoreRequest};
use crate::style::{self, Ic};
use crate::user_state::{NotesChanged, UserState};

/// A note is gone to from a little before it, so what led up to it shows.
const LEAD_IN_SECONDS: f64 = 2.0;

pub(crate) struct NotesPanel {
    store: StoreHandle,
    replay_panel: Entity<ReplayPanel>,
    replay: Rc<RefCell<Option<Replay>>>,
    user: Entity<UserState>,
    input: Option<Entity<InputState>>,
    _entered: Option<Subscription>,
}

impl NotesPanel {
    pub(crate) fn new(
        replay_panel: Entity<ReplayPanel>,
        user: Entity<UserState>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let replay = replay_panel.read(cx).shared_replay();
        cx.subscribe(&replay_panel, |notes, _, _: &MatchOpened, cx| {
            notes.show_match(cx);
        })
        .detach();
        cx.subscribe(&user, |notes, _, _: &NotesChanged, cx| {
            notes.mark_timeline(cx);
            cx.notify();
        })
        .detach();
        Self {
            store,
            replay_panel,
            replay,
            user,
            input: None,
            _entered: None,
        }
    }

    fn show_match(&mut self, cx: &mut Context<Self>) {
        self.mark_timeline(cx);
        cx.notify();
    }

    fn match_id(&self) -> Option<MatchId> {
        Some(self.replay.borrow().as_ref()?.open().match_id)
    }

    fn mark_timeline(&self, cx: &mut Context<Self>) {
        let Some(match_id) = self.match_id() else {
            return;
        };
        let ticks = marked_ticks(self.user.read(cx).notes(), match_id);
        self.replay_panel
            .update(cx, |replay, cx| replay.show_bookmarks(ticks, cx));
    }

    pub(crate) fn moment_count(&self, cx: &App) -> Option<usize> {
        let match_id = self.match_id()?;
        Some(self.user.read(cx).notes().of_match(match_id).len())
    }

    fn here(&self) -> Option<ReplayPosition> {
        let replay = self.replay.borrow();
        let replay = replay.as_ref()?;
        let (round, tick) = replay.here();
        Some(ReplayPosition {
            match_id: replay.open().match_id,
            round,
            tick,
        })
    }

    pub(crate) fn bookmark_here(&self) {
        if let Some(here) = self.here() {
            self.store.ask(StoreRequest::Note(mark_here(here, "")));
        }
    }

    fn write_here(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(here), Some(input)) = (self.here(), &self.input) else {
            return;
        };
        let text = input.read(cx).value();
        if text.trim().is_empty() {
            return;
        }
        self.store.ask(StoreRequest::Note(mark_here(here, &text)));
        input.update(cx, |input, cx| input.set_value("", window, cx));
        window.blur(cx);
    }

    fn remove(&self, tick: Tick) {
        if let Some(match_id) = self.match_id() {
            self.store
                .ask(StoreRequest::Note(NoteChange::Remove { match_id, tick }));
        }
    }

    fn go_to(&self, line: &MomentLine, cx: &mut Context<Self>) {
        let command = PlaybackCommand::PlayFrom {
            round: line.round,
            tick: Tick(line.tick.0 - (LEAD_IN_SECONDS * TICKS_PER_SECOND) as i32),
        };
        self.replay_panel
            .update(cx, |replay, cx| replay.command(command, cx));
    }

    fn input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(input) = &self.input {
            return input.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Add a note, then Enter"));
        let entered = cx.subscribe_in(
            &input,
            window,
            |panel, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    panel.write_here(window, cx);
                }
            },
        );
        self.input = Some(input.clone());
        self._entered = Some(entered);
        input
    }

    fn moment_row(&self, index: usize, line: MomentLine, cx: &Context<Self>) -> impl IntoElement {
        let tick = line.tick;
        let remove = style::small_icon_button("remove-note", Ic::Trash, "Remove").on_click(
            cx.listener(move |panel, _, _, cx| {
                // The row under the button hears the same click, and a
                // click on the row plays its note.
                cx.stop_propagation();
                panel.remove(tick);
            }),
        );
        let text = style::column()
            .flex_1()
            .min_w_0()
            .child(style::mono(line.when.clone(), cx))
            .child(div().text_sm().child(line.note.clone()));
        style::list_row(("note", index), cx)
            .child(text)
            .child(remove)
            .on_click(cx.listener(move |panel, _, _, cx| panel.go_to(&line, cx)))
    }

    fn list(&self, cx: &Context<Self>) -> Div {
        let lines = {
            let replay = self.replay.borrow();
            replay
                .as_ref()
                .map(|replay| moment_lines(self.user.read(cx).notes(), replay.open()))
                .unwrap_or_default()
        };
        if lines.is_empty() {
            return style::column().child(style::note(no_notes_yet(), cx));
        }
        lines
            .into_iter()
            .enumerate()
            .fold(style::column().w_full().gap_1(), |list, (index, line)| {
                list.child(self.moment_row(index, line, cx))
            })
    }
}

fn no_notes_yet() -> String {
    match key_in(Scope::Match, AppCommand::Bookmark) {
        Some(key) => format!("No notes yet. Press {key} to bookmark."),
        None => "No notes yet.".to_owned(),
    }
}

impl Render for NotesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.replay.borrow().is_none() {
            return style::column()
                .id("notes")
                .child(style::note("Open a match to take notes.", cx));
        }
        let input = self.input(window, cx);
        let bookmark = style::small_button_with_icon(
            style::ButtonKind::Quiet,
            "bookmark-here",
            Ic::Bookmark,
            with_key("Bookmark", key_in(Scope::Match, AppCommand::Bookmark)),
        )
        .on_click(cx.listener(|panel, _, _, _| panel.bookmark_here()));
        let save = style::small(style::ghost_button("save-note", "Save note"))
            .on_click(cx.listener(|panel, _, window, cx| panel.write_here(window, cx)));
        style::column()
            .id("notes")
            .size_full()
            .gap_3()
            .overflow_y_scroll()
            .child(Input::new(&input))
            .child(style::row().gap_2().child(bookmark).child(save))
            .child(self.list(cx))
    }
}
