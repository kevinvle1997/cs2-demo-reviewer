use std::collections::BTreeMap;
use std::sync::Arc;

use csmango_engine::{
    ImportStage, JobRow, JobState, ListStep, MatchRow, map_title, place_after, short_day,
};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, Image, ImageFormat, InteractiveElement as _,
    IntoElement, ObjectFit, ParentElement as _, Render, RenderImage, ScrollHandle, Stateful,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window, div, img, px,
};

use crate::store_thread::{Ask, CatchUpShown, StoreHandle, sentence};
use crate::style::{self, Ic};

/// The newest things the user was told stay on show. Older ones scroll away.
const SENTENCES_SHOWN: usize = 3;
/// The list reads as a table up to here; wider, a score drifts from its map.
const PAGE_WIDTH: f32 = 1040.0;
/// The table's columns after the map, which takes what is left. Room for
/// "13 : 16" and for the longest numbers, so the columns line up.
const SCORE_COLUMN_WIDTH: f32 = 110.0;
const NUMBER_COLUMN_WIDTH: f32 = 90.0;
const ADDED_COLUMN_WIDTH: f32 = 110.0;
/// The map's radar image, small, at the start of its row.
const THUMB_SIZE: f32 = 36.0;
/// How far the tile zooms into the radar image.
const THUMB_ZOOM: f32 = 1.5;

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
    /// Each map's radar image, by the map's name in the game.
    map_art: BTreeMap<String, Arc<RenderImage>>,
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
            map_art: BTreeMap::new(),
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

    /// Maps' radar images, for their rows. A file that is not a picture
    /// leaves the rows without one.
    pub(crate) fn show_map_art(&mut self, art: Vec<(String, Vec<u8>)>, cx: &mut Context<Self>) {
        for (map, png) in art {
            let image = Image::from_bytes(ImageFormat::Png, png);
            if let Ok(art) = image.to_image_data(cx.svg_renderer()) {
                self.map_art.insert(map, art);
            }
        }
        cx.notify();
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
            .border_dashed()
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
    /// The map's radar image on the dark of the replay's stage, or the
    /// stage alone while there is no image.
    fn thumb(&self, map: &str, cx: &Context<Self>) -> Div {
        let tile = style::stage(cx)
            .relative()
            .size(px(THUMB_SIZE))
            .flex_none()
            .overflow_hidden();
        let Some(art) = self.map_art.get(map) else {
            return tile;
        };
        // A radar image has a wide empty margin: the tile shows its middle.
        let side = THUMB_SIZE * THUMB_ZOOM;
        let inset = (side - THUMB_SIZE) / 2.0;
        tile.child(
            img(art.clone())
                .absolute()
                .left(px(-inset))
                .top(px(-inset))
                .size(px(side))
                .object_fit(ObjectFit::Contain),
        )
    }

    fn match_row(&self, place: usize, row: &MatchRow, cx: &Context<Self>) -> Stateful<Div> {
        let (store, match_id) = (self.store.clone(), row.match_id);
        let under_pointer = style::tint_color(cx);
        let line = match_list_row(("match", place), cx);
        let line = if self.highlighted == Some(place) {
            line.bg(under_pointer)
        } else {
            line
        };
        let name = style::column()
            .flex_1()
            .min_w_0()
            .child(style::fact_name(map_title(&row.map), cx))
            .child(style::note(row.map.clone(), cx).text_xs());
        line.cursor_pointer()
            .hover(move |row| row.bg(under_pointer))
            .child(self.thumb(&row.map, cx))
            .child(name)
            .child(div().w(px(SCORE_COLUMN_WIDTH)).child(style::score(
                row.score.team_a,
                row.score.team_b,
                cx,
            )))
            .child(number_cell(row.rounds.to_string(), cx))
            .child(number_cell(row.kills.to_string(), cx))
            .child(
                div()
                    .w(px(ADDED_COLUMN_WIDTH))
                    .child(style::note(short_day(row.added), cx)),
            )
            .child(style::icon(Ic::ChevronRight, style::quiet_color(cx)).small())
            .on_click(move |_, _, _| store.ask(Ask::OpenMatch(match_id)))
    }

    /// The names of the table's columns, over its rows.
    fn table_head(cx: &Context<Self>) -> Div {
        let head =
            |name: &'static str, width: f32| div().w(px(width)).child(style::group_label(name, cx));
        style::row()
            .w_full()
            .px_4()
            .py_2()
            .gap_4()
            .items_center()
            .border_b_1()
            .border_color(style::line_color(cx))
            .bg(style::background_color(cx))
            .child(div().w(px(THUMB_SIZE)).flex_none())
            .child(div().flex_1().child(style::group_label("Map", cx)))
            .child(head("Score", SCORE_COLUMN_WIDTH))
            .child(head("Rounds", NUMBER_COLUMN_WIDTH))
            .child(head("Kills", NUMBER_COLUMN_WIDTH))
            .child(head("Added", ADDED_COLUMN_WIDTH))
            .child(div().w_4().flex_none())
    }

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
            .overflow_hidden()
            .child(Self::table_head(cx))
            .child(self.rows(rows, last, line))
    }

    fn rows(
        &self,
        rows: Vec<Stateful<Div>>,
        last: Option<Stateful<Div>>,
        line: gpui_kit::Hsla,
    ) -> Stateful<Div> {
        style::column()
            .id("match-rows")
            .w_full()
            .min_h_0()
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
        let count = self.matches.as_ref().map_or(0, Vec::len);
        style::row()
            .w_full()
            .items_baseline()
            .gap_3()
            .child(style::title("Matches", cx))
            .children((count > 0).then(|| style::count(count, cx).text_sm()))
            .child(div().flex_1())
            .child(style::key_hint(
                "Ctrl O",
                "add a demo, or drop one anywhere",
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
/// A number in its own column of the table.
fn number_cell(text: String, cx: &App) -> Div {
    div()
        .w(px(NUMBER_COLUMN_WIDTH))
        .child(style::digits(text, cx).text_sm())
}

fn match_list_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    style::row()
        .id(id)
        .w_full()
        .px_4()
        .py_2p5()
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
