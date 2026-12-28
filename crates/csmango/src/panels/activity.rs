use csmango_engine::{JobRow, JobState, JobWait, Problem, RetryWhen, job_wait};
use gpui_kit::{
    AnyElement, App, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::library::stage_name;
use crate::store_thread::{ActivityShown, Ended, LOOK_EVERY, StoreHandle, StoreRequest, sentence};
use crate::style::{self, Ic};

const PAGE_WIDTH: f32 = 880.0;
const IN_LINE_SHOWN: usize = 20;
const MINUTE_MS: u64 = 60_000;
/// A demo whose match the library held already, decoded by this build.
const ALREADY_THERE: &str = "Already in your library";

pub(crate) struct ActivityPanel {
    store: StoreHandle,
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

    pub(crate) fn open_count(&self) -> usize {
        self.jobs.len()
    }

    fn waits(&self) -> impl Iterator<Item = (&JobRow, JobWait)> {
        let when = self.shown.run_conditions();
        self.jobs.iter().map(move |job| (job, job_wait(job, &when)))
    }

    fn watching(&self, cx: &Context<Self>) -> Div {
        let folders = &self.shown.watched;
        let text = match folders.len() {
            0 if self.shown.settings_not_read => {
                "Can't read your settings file, so no folder is watched.".to_owned()
            }
            0 => "No folders watched. Add one in Settings > Library.".to_owned(),
            1 => format!(
                "Watching 1 folder, checked every {} s.",
                LOOK_EVERY.as_secs()
            ),
            count => format!(
                "Watching {count} folders, checked every {} s.",
                LOOK_EVERY.as_secs()
            ),
        };
        let game = self.shown.pc.game_running.then(|| {
            style::row()
                .gap_2()
                .items_center()
                .child(style::small_icon(Ic::Gamepad2, style::flag_color(cx)))
                .child(style::note("CS2 is open. Found demos wait.", cx))
        });
        style::column()
            .gap_2()
            .child(style::note(text, cx))
            .children(folders.iter().map(|folder| {
                style::row()
                    .gap_2()
                    .items_center()
                    .child(style::small_icon(Ic::Folder, style::quiet_color(cx)))
                    .child(style::mono(folder.display().to_string(), cx).text_size(style::CAPTION))
            }))
            .children(game)
    }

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
            .on_click(move |_, _, _| store.ask(StoreRequest::ClearFailedImports));
        Some(
            section("Needs you", failed.len(), rows.collect(), cx).child(style::row().child(clear)),
        )
    }

    fn failed_row(&self, place: usize, job: &JobRow, cx: &Context<Self>) -> Stateful<Div> {
        let (store, id) = (self.store.clone(), job.id);
        let why = import_state(&job.state);
        let again = style::small_button_with_icon(
            style::ButtonKind::Quiet,
            ("activity-try-again", place),
            Ic::RotateCw,
            "Try again",
        )
        .on_click(move |_, _, _| store.ask(StoreRequest::TryAgain(id)));
        activity_row(("activity-failed", place), cx)
            .child(style::small_icon(Ic::TriangleAlert, style::warn_color(cx)))
            .child(name_and_note(job_file_name(job), why, cx))
            .child(again)
    }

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
        let more = (more > 0).then(|| style::note(format!("and {more} more"), cx));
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
            JobWait::Running => style::spinner().into_any_element(),
            JobWait::InLine
            | JobWait::ForTheGame
            | JobWait::ForTime { .. }
            | JobWait::ForUpdate
            | JobWait::ForYou
            | JobWait::Done => {
                style::small_icon(Ic::Clock, style::quiet_color(cx)).into_any_element()
            }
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
        Some(section("Recent", recent.len(), rows, cx))
    }
}

impl Render for ActivityPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lately = self.lately(cx);
        // An empty page needs saying; a Recent list already says it.
        let quiet = (self.jobs.is_empty() && lately.is_none())
            .then(|| style::note("Nothing to import.", cx));
        let page = style::column()
            .w_full()
            .max_w(px(PAGE_WIDTH))
            .gap_6()
            .child(style::title("Activity", cx))
            .child(self.watching(cx))
            .children(quiet)
            .children(self.needs_you(cx))
            .children(self.in_line(cx))
            .children(lately);
        style::column()
            .id("activity-screen")
            .size_full()
            .overflow_y_scroll()
            .items_center()
            .px_10()
            .py_8()
            .child(page)
    }
}

fn section(name: &'static str, count: usize, rows: Vec<Stateful<Div>>, cx: &App) -> Div {
    let head = style::row()
        .gap_2()
        .items_center()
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
        .children((!note.is_empty()).then(|| style::note(note, cx).text_size(style::CAPTION)))
}

fn ended_row(place: usize, ended: &Ended, now_ms: u64, cx: &App) -> Stateful<Div> {
    let (lead, note): (AnyElement, String) = match &ended.job.state {
        JobState::Done {
            already_there: true,
            ..
        } => (
            style::small_icon(Ic::Check, style::quiet_color(cx)).into_any_element(),
            ALREADY_THERE.to_owned(),
        ),
        JobState::Done {
            already_there: false,
            ..
        } => (
            // The check says it worked.
            style::small_icon(Ic::Check, style::good_color(cx)).into_any_element(),
            String::new(),
        ),
        JobState::Failed { problem } => (
            style::small_icon(Ic::TriangleAlert, style::warn_color(cx)).into_any_element(),
            sentence(problem),
        ),
        JobState::Waiting { problem, until, .. } => (
            style::small_icon(Ic::RotateCw, style::quiet_color(cx)).into_any_element(),
            waiting_note(problem, until),
        ),
        JobState::Queued | JobState::Running { .. } => {
            (div().into_any_element(), import_state(&ended.job.state))
        }
    };
    activity_row(("activity-ended", place), cx)
        .child(lead)
        .child(name_and_note(job_file_name(&ended.job), note, cx))
        .child(style::note(ago(now_ms, ended.at.0), cx).text_size(style::CAPTION))
}

/// A sentence for a wait on an update already says when it's tried again.
fn waiting_note(problem: &Problem, until: &RetryWhen) -> String {
    match until {
        RetryWhen::Time { .. } => format!("{} Retrying.", sentence(problem)),
        RetryWhen::NewerApp { .. } => sentence(problem),
    }
}

fn wait_text(job: &JobRow, wait: &JobWait, now_ms: u64) -> String {
    match wait {
        JobWait::Running => import_state(&job.state),
        JobWait::InLine => "Waiting".to_owned(),
        JobWait::ForTheGame => "Waits for CS2 to close".to_owned(),
        JobWait::ForTime { at_ms } => {
            format!("Failed, retrying {}", from_now(now_ms, *at_ms))
        }
        JobWait::ForUpdate => "Waits for a CsMango update".to_owned(),
        JobWait::ForYou | JobWait::Done => import_state(&job.state),
    }
}

fn from_now(now_ms: u64, at_ms: u64) -> String {
    let minutes = at_ms.saturating_sub(now_ms).div_ceil(MINUTE_MS);
    match minutes {
        0 => "now".to_owned(),
        1 => "in a minute".to_owned(),
        minutes => format!("in {minutes} minutes"),
    }
}

fn ago(now_ms: u64, at_ms: u64) -> String {
    let minutes = now_ms.saturating_sub(at_ms) / MINUTE_MS;
    match minutes {
        0 => "just now".to_owned(),
        1 => "a minute ago".to_owned(),
        minutes => format!("{minutes} minutes ago"),
    }
}

fn import_state(state: &JobState) -> String {
    match state {
        JobState::Queued => "Waiting".to_owned(),
        JobState::Running { stage: None } => "Starting".to_owned(),
        JobState::Running { stage: Some(stage) } => stage_name(*stage).to_owned(),
        JobState::Done {
            already_there: true,
            ..
        } => ALREADY_THERE.to_owned(),
        JobState::Done {
            already_there: false,
            ..
        } => "Done".to_owned(),
        JobState::Failed { problem } => sentence(problem),
        JobState::Waiting { .. } => "Failed, retrying".to_owned(),
    }
}

fn job_file_name(job: &JobRow) -> String {
    let name = job.demo.file_name().unwrap_or(job.demo.as_os_str());
    name.to_string_lossy().into_owned()
}
