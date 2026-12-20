use csmango_engine::{JobRow, JobState, JobWait, job_wait};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::{
    AnyElement, App, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::library::{import_state, job_file_name};
use crate::store_thread::{ActivityShown, Ask, Ended, StoreHandle, sentence};
use crate::style::{self, Ic};

/// The page reads as one column of lines up to here.
const PAGE_WIDTH: f32 = 880.0;
/// The jobs in line listed by name. The rest are counted.
const IN_LINE_SHOWN: usize = 20;
const MINUTE_MS: u64 = 60_000;

/// The Activity screen: what the app does by itself. Imports running and
/// waiting, and what each waits for; failed ones with why and a way to try
/// again; the folders it watches; the imports that ended lately.
pub(crate) struct ActivityPanel {
    store: StoreHandle,
    /// Every import that is not done.
    jobs: Vec<JobRow>,
    shown: ActivityShown,
}

impl ActivityPanel {
    pub(crate) fn new(store: StoreHandle) -> Self {
        Self {
            store,
            jobs: Vec::new(),
            shown: ActivityShown::default(),
        }
    }

    pub(crate) fn show_imports(&mut self, jobs: Vec<JobRow>, cx: &mut Context<Self>) {
        self.jobs = jobs;
        cx.notify();
    }

    pub(crate) fn show_activity(&mut self, shown: ActivityShown, cx: &mut Context<Self>) {
        self.shown = shown;
        cx.notify();
    }

    /// How many imports are not done, for the sidebar.
    pub(crate) fn open_count(&self) -> usize {
        self.jobs.len()
    }

    fn waits(&self) -> impl Iterator<Item = (&JobRow, JobWait)> {
        let when = self.shown.run_conditions();
        self.jobs.iter().map(move |job| (job, job_wait(job, &when)))
    }

    /// What is watched, and whether CS2 holds work back.
    fn watching(&self, cx: &Context<Self>) -> Div {
        let folders = &self.shown.watched;
        let text = match folders.len() {
            0 => "No folder is watched. Add one in Settings, Library, or turn on CS2's own replays folder.".to_owned(),
            1 => "Watching 1 folder for new demos. It is looked in every 30 seconds.".to_owned(),
            count => format!("Watching {count} folders for new demos. They are looked in every 30 seconds."),
        };
        let game = self.shown.game_running.then(|| {
            style::row()
                .gap_2()
                .items_center()
                .child(style::icon(Ic::Gamepad2, style::flag_color(cx)).small())
                .child(style::note(
                    "CS2 is running: demos the app found wait until it closes. Ones you add start at once.",
                    cx,
                ))
        });
        style::column()
            .gap_2()
            .child(style::note(text, cx))
            .children(folders.iter().map(|folder| {
                style::row()
                    .gap_2()
                    .items_center()
                    .child(style::icon(Ic::Folder, style::quiet_color(cx)).small())
                    .child(style::mono(folder.display().to_string(), cx).text_xs())
            }))
            .children(game)
    }

    /// Failed imports, each with why and a way to try it again.
    fn needs_you(&self, cx: &Context<Self>) -> Option<Div> {
        let failed: Vec<&JobRow> = self
            .waits()
            .filter(|(_, wait)| *wait == JobWait::ForYou)
            .map(|(job, _)| job)
            .collect();
        if failed.is_empty() {
            return None;
        }
        let rows = failed
            .iter()
            .enumerate()
            .map(|(place, job)| self.failed_row(place, job, cx));
        let store = self.store.clone();
        let clear = style::small(style::ghost_button("activity-clear-failed", "Clear all"))
            .on_click(move |_, _, _| store.ask(Ask::ClearFailedImports));
        Some(
            section("Needs you", failed.len(), rows.collect(), cx).child(style::row().child(clear)),
        )
    }

    fn failed_row(&self, place: usize, job: &JobRow, cx: &Context<Self>) -> Stateful<Div> {
        let (store, id) = (self.store.clone(), job.id);
        let why = match &job.state {
            JobState::Failed { problem } => sentence(problem),
            JobState::Queued
            | JobState::Running { .. }
            | JobState::Done { .. }
            | JobState::Waiting { .. } => import_state(&job.state),
        };
        let again = style::small(style::quiet_button(
            ("activity-try-again", place),
            "Try again",
        ))
        .icon(Ic::RotateCw)
        .on_click(move |_, _, _| store.ask(Ask::TryAgain(id)));
        activity_row(("activity-failed", place), cx)
            .child(style::icon(Ic::TriangleAlert, style::warn_color(cx)).small())
            .child(name_and_note(job_file_name(job), why, cx))
            .child(again)
    }

    /// Running and waiting imports, in the order they run.
    fn in_line(&self, cx: &Context<Self>) -> Option<Div> {
        let waiting: Vec<(&JobRow, JobWait)> = self
            .waits()
            .filter(|(_, wait)| !matches!(wait, JobWait::ForYou | JobWait::Done))
            .collect();
        if waiting.is_empty() {
            return None;
        }
        let rows = waiting
            .iter()
            .take(IN_LINE_SHOWN)
            .enumerate()
            .map(|(place, (job, wait))| self.waiting_row(place, job, wait, cx))
            .collect();
        let more = waiting.len().saturating_sub(IN_LINE_SHOWN);
        let more = (more > 0).then(|| style::note(format!("and {more} more after these"), cx));
        Some(section("In line", waiting.len(), rows, cx).children(more))
    }

    fn waiting_row(
        &self,
        place: usize,
        job: &JobRow,
        wait: &JobWait,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let lead = match wait {
            JobWait::Running => Spinner::new().small().into_any_element(),
            JobWait::InLine
            | JobWait::ForTheGame
            | JobWait::ForTime { .. }
            | JobWait::ForUpdate
            | JobWait::ForYou
            | JobWait::Done => style::icon(Ic::Clock, style::quiet_color(cx))
                .small()
                .into_any_element(),
        };
        let note = wait_text(job, wait, self.shown.now_ms);
        activity_row(("activity-waiting", place), cx)
            .child(lead)
            .child(name_and_note(job_file_name(job), note, cx))
    }

    /// Imports that ended since the app started, newest first.
    fn lately(&self, cx: &Context<Self>) -> Option<Div> {
        let recent = &self.shown.recent;
        if recent.is_empty() {
            return None;
        }
        let rows = recent
            .iter()
            .enumerate()
            .map(|(place, ended)| ended_row(place, ended, self.shown.now_ms, cx))
            .collect();
        Some(section("Ended lately", recent.len(), rows, cx))
    }
}

impl Render for ActivityPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let quiet = self.jobs.is_empty().then(|| {
            style::note(
                "Nothing to import. New demos in a watched folder show up here first.",
                cx,
            )
        });
        let page = style::column()
            .w_full()
            .max_w(px(PAGE_WIDTH))
            .gap_6()
            .child(style::title("Activity", cx))
            .child(self.watching(cx))
            .children(quiet)
            .children(self.needs_you(cx))
            .children(self.in_line(cx))
            .children(self.lately(cx));
        style::column()
            .id("activity-screen")
            .size_full()
            .overflow_y_scroll()
            .px_10()
            .py_8()
            .child(page)
    }
}

/// A group of lines under its name and count.
fn section(name: &'static str, count: usize, rows: Vec<Stateful<Div>>, cx: &App) -> Div {
    let head = style::row()
        .gap_2()
        .items_baseline()
        .child(style::heading(name, cx))
        .child(style::count(count, cx));
    let line = style::line_color(cx);
    let mut rows = rows;
    let last = rows.pop();
    let list = style::surface(cx)
        .w_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .children(
            rows.into_iter()
                .map(|row| row.border_b_1().border_color(line)),
        )
        .children(last);
    style::column().w_full().gap_2().child(head).child(list)
}

fn activity_row(id: impl Into<gpui_kit::ElementId>, cx: &App) -> Stateful<Div> {
    style::row()
        .id(id)
        .w_full()
        .px_4()
        .py_2p5()
        .gap_3()
        .items_center()
        .text_color(style::text_color(cx))
}

fn name_and_note(name: String, note: String, cx: &App) -> Div {
    style::column()
        .flex_1()
        .min_w_0()
        .child(style::fact_name(name, cx))
        .child(style::note(note, cx).text_xs())
}

fn ended_row(place: usize, ended: &Ended, now_ms: u64, cx: &App) -> Stateful<Div> {
    let (lead, note): (AnyElement, String) = match &ended.job.state {
        JobState::Done { .. } => (
            style::icon(Ic::Check, style::good_color(cx))
                .small()
                .into_any_element(),
            "In the library".to_owned(),
        ),
        JobState::Failed { problem } => (
            style::icon(Ic::TriangleAlert, style::warn_color(cx))
                .small()
                .into_any_element(),
            sentence(problem),
        ),
        JobState::Waiting { problem, .. } => (
            style::icon(Ic::RotateCw, style::quiet_color(cx))
                .small()
                .into_any_element(),
            format!("{} It is tried again by itself.", sentence(problem)),
        ),
        JobState::Queued | JobState::Running { .. } => {
            (div().into_any_element(), import_state(&ended.job.state))
        }
    };
    activity_row(("activity-ended", place), cx)
        .child(lead)
        .child(name_and_note(job_file_name(&ended.job), note, cx))
        .child(style::note(ago(now_ms, ended.at.0), cx).text_xs())
}

/// What a job that is not done waits for, as a sentence.
fn wait_text(job: &JobRow, wait: &JobWait, now_ms: u64) -> String {
    match wait {
        JobWait::Running => import_state(&job.state),
        JobWait::InLine => "Waiting its turn".to_owned(),
        JobWait::ForTheGame => "Waiting for CS2 to close".to_owned(),
        JobWait::ForTime { at_ms } => {
            format!("Failed, and tried again {}", from_now(now_ms, *at_ms))
        }
        JobWait::ForUpdate => {
            "This version cannot read it. It is tried again after the next update.".to_owned()
        }
        JobWait::ForYou | JobWait::Done => import_state(&job.state),
    }
}

/// "in 9 minutes", rounded up, so a wait never reads as over early.
fn from_now(now_ms: u64, at_ms: u64) -> String {
    let minutes = at_ms.saturating_sub(now_ms).div_ceil(MINUTE_MS);
    match minutes {
        0 => "now".to_owned(),
        1 => "in a minute".to_owned(),
        minutes => format!("in {minutes} minutes"),
    }
}

/// "3 minutes ago", rounded down.
fn ago(now_ms: u64, at_ms: u64) -> String {
    let minutes = now_ms.saturating_sub(at_ms) / MINUTE_MS;
    match minutes {
        0 => "just now".to_owned(),
        1 => "a minute ago".to_owned(),
        minutes => format!("{minutes} minutes ago"),
    }
}
