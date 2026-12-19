use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{NoteChange, Notes, PlaybackCommand, Tick};
use csmango_feature_notes::{Here, MomentLine, mark_here, marked_ticks, moment_lines};
use csmango_feature_replay::Replay;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Div, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div,
};

use crate::panels::ReplayPanel;
use crate::store_thread::{Ask, StoreHandle};
use crate::style::{self, Ic};

/// A note is gone to from a little before it, so what led up to it shows.
const LEAD_IN_TICKS: i32 = 2 * 64;

/// The open match's bookmarks and notes, beside the replay. A note is
/// written at the moment the replay stands at; a bookmark is a note with
/// no words.
pub(crate) struct NotesPanel {
    store: StoreHandle,
    replay_panel: Entity<ReplayPanel>,
    replay: Rc<RefCell<Option<Replay>>>,
    /// Every moment the user marked, in every match.
    notes: Notes,
    /// Made on the first draw, which has the window an input needs.
    input: Option<Entity<InputState>>,
    _entered: Option<Subscription>,
}

impl NotesPanel {
    pub(crate) fn new(
        replay_panel: Entity<ReplayPanel>,
        store: StoreHandle,
        cx: &Context<Self>,
    ) -> Self {
        let replay = replay_panel.read(cx).shared_replay();
        Self {
            store,
            replay_panel,
            replay,
            notes: Notes::default(),
            input: None,
            _entered: None,
        }
    }

    /// The notes as kept, after the start and after each change.
    pub(crate) fn show_notes(&mut self, notes: Notes, cx: &mut Context<Self>) {
        self.notes = notes;
        self.mark_timeline(cx);
        cx.notify();
    }

    /// A match was opened: its moments go on its timeline.
    pub(crate) fn show_match(&mut self, cx: &mut Context<Self>) {
        self.mark_timeline(cx);
        cx.notify();
    }

    fn mark_timeline(&self, cx: &mut Context<Self>) {
        let match_id = self
            .replay
            .borrow()
            .as_ref()
            .map(|replay| replay.open().match_id);
        let Some(match_id) = match_id else {
            return;
        };
        let ticks = marked_ticks(&self.notes, match_id);
        self.replay_panel
            .update(cx, |replay, cx| replay.show_bookmarks(ticks, cx));
    }

    /// How many moments the open match has marked, for the sidebar.
    pub(crate) fn moment_count(&self) -> Option<usize> {
        let replay = self.replay.borrow();
        let match_id = replay.as_ref()?.open().match_id;
        Some(self.notes.of_match(match_id).len())
    }

    /// Where the replay stands, if a match is open.
    fn here(&self) -> Option<Here> {
        let replay = self.replay.borrow();
        let replay = replay.as_ref()?;
        let (round, tick) = replay.here();
        Some(Here {
            match_id: replay.open().match_id,
            round,
            tick,
        })
    }

    /// Marks where the replay stands, with no words.
    pub(crate) fn bookmark_here(&self) {
        if let Some(here) = self.here() {
            self.store.ask(Ask::Note(mark_here(here, "")));
        }
    }

    /// Keeps what was typed as a note on the moment the replay stands at,
    /// and empties the box for the next one.
    fn write_here(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(here), Some(input)) = (self.here(), &self.input) else {
            return;
        };
        let text = input.read(cx).value();
        if text.trim().is_empty() {
            return;
        }
        self.store.ask(Ask::Note(mark_here(here, &text)));
        input.update(cx, |input, cx| input.set_value("", window, cx));
        // The keys of the screen work again once the note is kept.
        window.blur(cx);
    }

    fn remove(&self, tick: Tick) {
        let match_id = self
            .replay
            .borrow()
            .as_ref()
            .map(|replay| replay.open().match_id);
        if let Some(match_id) = match_id {
            self.store
                .ask(Ask::Note(NoteChange::Remove { match_id, tick }));
        }
    }

    fn go_to(&self, line: &MomentLine, cx: &mut Context<Self>) {
        let command = PlaybackCommand::PlayFrom {
            round: line.round,
            tick: Tick(line.tick.0 - LEAD_IN_TICKS),
        };
        self.replay_panel
            .update(cx, |replay, cx| replay.command(command, cx));
    }

    /// Whether the note box holds the keyboard: the screen's single keys
    /// rest while it does, so a letter typed is only a letter.
    pub(crate) fn is_typing(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        self.input
            .as_ref()
            .is_some_and(|input| input.read(cx).focus_handle(cx).is_focused(window))
    }

    fn input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(input) = &self.input {
            return input.clone();
        }
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder("A note on this moment, then Enter"));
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
        let remove = style::small(style::icon_button("remove-note", Ic::Trash, "Remove"))
            .on_click(cx.listener(move |panel, _, _, _| panel.remove(tick)));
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
                .map(|replay| moment_lines(&self.notes, replay.open()))
                .unwrap_or_default()
        };
        if lines.is_empty() {
            return style::column().child(style::note(
                "Nothing marked in this match yet. Press B to bookmark the moment on show.",
                cx,
            ));
        }
        lines
            .into_iter()
            .enumerate()
            .fold(style::column().w_full().gap_1(), |list, (index, line)| {
                list.child(self.moment_row(index, line, cx))
            })
    }
}

impl Render for NotesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.replay.borrow().is_none() {
            return style::column()
                .id("notes")
                .child(style::note("Open a match to keep notes on it.", cx));
        }
        let input = self.input(window, cx);
        let bookmark = style::small(style::quiet_button("bookmark-here", "Bookmark (B)"))
            .icon(Ic::Bookmark)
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
