use csmango_engine::{ImportStage, JobRow, JobState, MatchRow};
use gpui_kit::{
    Context, Div, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Window,
};

use crate::panels::dock_panel;
use crate::store_thread::{Ask, StoreHandle, sentence};
use crate::style;

/// The newest things the user was told stay on show. Older ones scroll away.
const SENTENCES_SHOWN: usize = 3;

/// Every match in the library, and the imports that are not done yet.
pub(crate) struct LibraryPanel {
    focus_handle: FocusHandle,
    store: StoreHandle,
    /// `None` until the store thread has listed the library once.
    matches: Option<Vec<MatchRow>>,
    imports: Vec<JobRow>,
    said: Vec<String>,
}

dock_panel!(LibraryPanel, name: "LibraryPanel", title: "Library");

impl LibraryPanel {
    pub(crate) fn new(store: StoreHandle, cx: &mut Context<Self>) -> Self {
        store.ask(Ask::ListMatches);
        Self {
            focus_handle: cx.focus_handle(),
            store,
            matches: None,
            imports: Vec::new(),
            said: Vec::new(),
        }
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

    fn match_rows(&self, body: Div, cx: &Context<Self>) -> Div {
        let Some(matches) = &self.matches else {
            return body.child(style::note("Reading the library", cx));
        };
        if matches.is_empty() {
            return body.child(style::note(
                "No matches yet. Drop a demo file anywhere on this window to add it.",
                cx,
            ));
        }
        matches.iter().enumerate().fold(body, |body, (place, row)| {
            let (store, match_id) = (self.store.clone(), row.match_id);
            body.child(
                style::list_row(("match", place), cx)
                    .child(style::fact_name(row.map.clone(), cx))
                    .child(style::fact_value(match_summary(row), cx))
                    .on_click(move |_, _, _| store.ask(Ask::OpenMatch(match_id))),
            )
        })
    }

    fn import_rows(&self, body: Div, cx: &Context<Self>) -> Div {
        if self.imports.is_empty() {
            return body;
        }
        let body = body.child(style::heading("Imports", cx));
        let body = self.imports.iter().fold(body, |body, job| {
            let name = job.demo.file_name().unwrap_or(job.demo.as_os_str());
            body.child(
                style::column()
                    .child(style::fact_name(name.to_string_lossy().into_owned(), cx))
                    .child(style::note(import_state(&job.state), cx)),
            )
        });
        let any_failed = self
            .imports
            .iter()
            .any(|job| matches!(job.state, JobState::Failed { .. }));
        if !any_failed {
            return body;
        }
        let store = self.store.clone();
        body.child(
            style::row().child(
                style::quiet_button("clear-failed-imports", "Clear failed imports")
                    .on_click(move |_, _, _| store.ask(Ask::ClearFailedImports)),
            ),
        )
    }
}

impl Render for LibraryPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = style::panel_body(cx).child(style::heading("Matches", cx));
        let body = self.match_rows(body, cx);
        let body = self.import_rows(body, cx);
        self.said
            .iter()
            .fold(body, |body, said| body.child(style::note(said.clone(), cx)))
            .id("library-panel")
            .overflow_y_scroll()
    }
}

fn match_summary(row: &MatchRow) -> String {
    format!(
        "{} : {}, {} rounds",
        row.score.team_a, row.score.team_b, row.rounds
    )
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
