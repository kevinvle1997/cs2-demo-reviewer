use csmango_engine::{ImportStage, JobRow, JobState, ListStep, MatchRow, map_title, place_after};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollHandle, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, px,
};

use crate::store_thread::{Ask, CatchUpShown, StoreHandle, sentence};
use crate::style::{self, Ic};

/// The newest things the user was told stay on show. Older ones scroll away.
const SENTENCES_SHOWN: usize = 3;
/// The list reads as a table up to here; wider, a score drifts from its map.
const PAGE_WIDTH: f32 = 880.0;
/// Room for the longest map name, and for "13 : 16", so the columns line up.
const MAP_COLUMN_WIDTH: f32 = 150.0;
const SCORE_COLUMN_WIDTH: f32 = 90.0;

/// The Matches page: every match in the library, newest first, and the
/// imports that are not done yet. It is where a match is picked.
pub(crate) struct LibraryPanel {
    store: StoreHandle,
    /// `None` until the store thread has listed the library once.
    matches: Option<Vec<MatchRow>>,
    imports: Vec<JobRow>,
    said: Vec<String>,
    /// Stored matches being brought up to this build and the user's thresholds.
    catch_up: CatchUpShown,
    /// The match the keyboard is on, by its place in the list.
    highlighted: Option<usize>,
    /// Keeps the match the keyboard is on inside the part of the list on show.
    scroll: ScrollHandle,
}

impl LibraryPanel {
    pub(crate) fn new(store: StoreHandle) -> Self {
        store.ask(Ask::ListMatches);
        Self {
            store,
            matches: None,
            imports: Vec::new(),
            said: Vec::new(),
            catch_up: CatchUpShown::default(),
            highlighted: None,
            scroll: ScrollHandle::new(),
        }
    }

    /// Every match in the library, newest first, for the palette to offer.
    pub(crate) fn matches(&self) -> &[MatchRow] {
        self.matches.as_deref().unwrap_or_default()
    }

    /// Moves the keyboard's place one match down or up the list.
    pub(crate) fn step(&mut self, step: ListStep, cx: &mut Context<Self>) {
        self.highlighted = place_after(self.highlighted, step, self.matches().len());
        if let Some(place) = self.highlighted {
            let imports_listed = self.imports_listed().count();
            self.scroll.scroll_to_item(imports_listed + place);
        }
        cx.notify();
    }

    /// Opens the match the keyboard is on. Before it has moved, that is
    /// the newest match, the one that carries the filled button.
    pub(crate) fn open_highlighted(&self) {
        let place = self.highlighted.unwrap_or_default();
        let row = self.matches().get(place);
        if let Some(row) = row {
            self.store.ask(Ask::OpenMatch(row.match_id));
        }
    }

    /// The imports that are not done, which the list shows over the matches.
    fn imports_listed(&self) -> impl Iterator<Item = (usize, &JobRow)> {
        self.imports
            .iter()
            .enumerate()
            .filter(|(_, job)| !is_done(&job.state))
    }

    pub(crate) fn show_catch_up(&mut self, catch_up: CatchUpShown, cx: &mut Context<Self>) {
        self.catch_up = catch_up;
        cx.notify();
    }

    /// How many stored matches still wait for their flags to be made again.
    fn catch_up_note(&self, cx: &Context<Self>) -> Option<Div> {
        let CatchUpShown { left, stage } = self.catch_up;
        if left == 0 {
            return None;
        }
        let matches = if left == 1 { "match" } else { "matches" };
        let doing = stage.map_or("waiting", stage_name);
        let text = format!(
            "Bringing {left} stored {matches} up to your thresholds and this version ({doing}). The flags of one you open are already current."
        );
        Some(
            style::row()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(style::note(text, cx)),
        )
    }

    pub(crate) fn show_matches(&mut self, matches: Vec<MatchRow>, cx: &mut Context<Self>) {
        self.matches = Some(matches);
        cx.notify();
    }

    pub(crate) fn show_imports(&mut self, imports: Vec<JobRow>, cx: &mut Context<Self>) {
        self.imports = imports;
        cx.notify();
    }

    pub(crate) fn show_sentence(&mut self, said: String, cx: &mut Context<Self>) {
        self.said.push(said);
        let extra = self.said.len().saturating_sub(SENTENCES_SHOWN);
        self.said.drain(..extra);
        cx.notify();
    }

    /// What an empty library shows where its list will be.
    fn drop_card(cx: &Context<Self>) -> Div {
        style::surface(cx)
            .w_full()
            .py_12()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(style::icon(Ic::Upload, style::quiet_color(cx)).large())
            .child(style::fact_name("Drop a demo file here", cx))
            .child(style::note(
                "Anywhere on this window works. It shows up here once it is read.",
                cx,
            ))
    }

    /// A demo on its way in: its file, and how far it is or why it failed.
    fn import_row(place: usize, job: &JobRow, cx: &Context<Self>) -> Stateful<Div> {
        let name = job.demo.file_name().unwrap_or(job.demo.as_os_str());
        let lead = if is_failed(&job.state) {
            style::icon(Ic::TriangleAlert, style::warn_color(cx))
                .small()
                .into_any_element()
        } else {
            Spinner::new().small().into_any_element()
        };
        match_list_row(("import", place), cx)
            .child(lead)
            .child(style::fact_name(name.to_string_lossy().into_owned(), cx))
            .child(div().flex_1())
            .child(style::note(import_state(&job.state), cx))
    }

    /// A stored match. The newest one carries the page's one filled button.
    fn match_row(&self, place: usize, row: &MatchRow, cx: &Context<Self>) -> Stateful<Div> {
        let (store, match_id) = (self.store.clone(), row.match_id);
        let score = format!("{} : {}", row.score.team_a, row.score.team_b);
        let way_in = if place == 0 {
            style::small(style::main_button("review-newest", "Review")).into_any_element()
        } else {
            style::icon(Ic::ChevronRight, style::quiet_color(cx))
                .small()
                .into_any_element()
        };
        let under_pointer = style::tint_color(cx);
        let (map, rounds) = (map_title(&row.map), row.rounds);
        let line = match_list_row(("match", place), cx);
        let line = if self.highlighted == Some(place) {
            line.bg(under_pointer)
        } else {
            line
        };
        line.cursor_pointer()
            .hover(move |row| row.bg(under_pointer))
            .child(
                div()
                    .w(px(MAP_COLUMN_WIDTH))
                    .child(style::fact_name(map, cx)),
            )
            .child(
                div()
                    .w(px(SCORE_COLUMN_WIDTH))
                    .font_weight(FontWeight::MEDIUM)
                    .child(score),
            )
            .child(style::note(format!("{rounds} rounds"), cx))
            .child(div().flex_1())
            .child(way_in)
            .on_click(move |_, _, _| store.ask(Ask::OpenMatch(match_id)))
    }

    /// The imports that are not done, then every match, newest first, as
    /// one list with a line between its rows.
    fn list(&self, matches: &[MatchRow], cx: &Context<Self>) -> Stateful<Div> {
        let imports = self
            .imports_listed()
            .map(|(place, job)| Self::import_row(place, job, cx));
        let matches = matches
            .iter()
            .enumerate()
            .map(|(place, row)| self.match_row(place, row, cx));
        let line = style::line_color(cx);
        let mut rows: Vec<Stateful<Div>> = imports.chain(matches).collect();
        let last = rows.pop();
        style::surface(cx)
            .id("match-list")
            .w_full()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(
                rows.into_iter()
                    .map(|row| row.border_b_1().border_color(line)),
            )
            .children(last)
    }

    fn clear_failed_imports(&self) -> Option<Div> {
        self.imports
            .iter()
            .any(|job| is_failed(&job.state))
            .then_some(())?;
        let store = self.store.clone();
        let clear = style::small(style::ghost_button(
            "clear-failed-imports",
            "Clear failed imports",
        ))
        .on_click(move |_, _, _| store.ask(Ask::ClearFailedImports));
        Some(style::row().child(clear))
    }

    /// The page's title with how many matches there are, and how to add one.
    fn head(&self, cx: &Context<Self>) -> Div {
        let count = match self.matches.as_ref().map_or(0, Vec::len) {
            0 => String::new(),
            1 => "1 match".to_owned(),
            many => format!("{many} matches"),
        };
        style::row()
            .w_full()
            .items_baseline()
            .gap_3()
            .child(style::title("Matches", cx))
            .child(style::note(count, cx))
            .child(div().flex_1())
            .child(style::note(
                "Drop a demo file anywhere, or press Ctrl O to pick one",
                cx,
            ))
    }

    fn body(&self, cx: &Context<Self>) -> AnyElement {
        let Some(matches) = &self.matches else {
            return style::note("Reading the library", cx).into_any_element();
        };
        if matches.is_empty() && self.imports.is_empty() {
            return Self::drop_card(cx).into_any_element();
        }
        self.list(matches, cx).into_any_element()
    }
}

impl Render for LibraryPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let said = self
            .said
            .iter()
            .map(|said| style::said_note(said.clone(), cx).mx_0());
        let page = style::column()
            .w_full()
            .h_full()
            .max_w(px(PAGE_WIDTH))
            .gap_5()
            .child(self.head(cx))
            .children(self.catch_up_note(cx))
            .children(said)
            .child(self.body(cx))
            .children(self.clear_failed_imports());
        style::column().size_full().px_10().py_8().child(page)
    }
}

/// A row of the list of matches: wider set than a row of a side list.
fn match_list_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    style::row()
        .id(id)
        .w_full()
        .px_5()
        .py_3()
        .gap_4()
        .items_center()
        .text_color(style::text_color(cx))
}

fn is_failed(state: &JobState) -> bool {
    match state {
        JobState::Failed { .. } => true,
        JobState::Queued | JobState::Running { .. } | JobState::Done { .. } => false,
    }
}

fn is_done(state: &JobState) -> bool {
    match state {
        JobState::Done { .. } => true,
        JobState::Queued | JobState::Running { .. } | JobState::Failed { .. } => false,
    }
}

fn import_state(state: &JobState) -> String {
    match state {
        JobState::Queued => "Waiting".to_owned(),
        JobState::Running { stage: None } => "Starting".to_owned(),
        JobState::Running { stage: Some(stage) } => stage_name(*stage).to_owned(),
        JobState::Done { .. } => "In the library".to_owned(),
        JobState::Failed { problem } => sentence(problem),
    }
}

fn stage_name(stage: ImportStage) -> &'static str {
    match stage {
        ImportStage::Store => "Storing the demo",
        ImportStage::Decode => "Reading the demo",
        ImportStage::Analyze => "Looking for moments to review",
        ImportStage::Write => "Writing its tables",
        ImportStage::Check => "Checking what was written",
    }
}
