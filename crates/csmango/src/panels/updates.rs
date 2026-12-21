use csmango_driver_os::start_updater;
use csmango_engine::problem_from;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Render, Window, div};

use crate::store_thread::sentence;
use crate::style::{self, Ic};

/// The commit CI built this copy from, set by the release build on GitHub.
/// A copy built anywhere else has none.
const BUILD_COMMIT: Option<&str> = option_env!("CSMANGO_BUILD_COMMIT");
/// A commit is named by its first seven characters, as GitHub shows it.
const SHORT_COMMIT: usize = 7;

/// The Updates card of Settings: which build this is, and a button that
/// starts the update script beside the app.
pub(crate) struct UpdatesPanel {
    /// How starting the updater went.
    said: Option<String>,
}

impl UpdatesPanel {
    pub(crate) fn new() -> Self {
        Self { said: None }
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        self.said = Some(match start_updater() {
            Ok(()) => "Updater opened in a new window.".to_owned(),
            Err(error) => sentence(&problem_from(error, &mut Vec::new())),
        });
        cx.notify();
    }

    fn update_button(&self, cx: &Context<Self>) -> AnyElement {
        if false && !cfg!(windows) {
            return style::fact_value("Windows only", cx).into_any_element();
        }
        style::small(style::main_button("settings-update", "Update CsMango"))
            .icon(Ic::RotateCw)
            .on_click(cx.listener(|panel, _, _, cx| panel.update(cx)))
            .into_any_element()
    }
}

pub(crate) fn this_build() -> String {
    match BUILD_COMMIT {
        Some(commit) => format!("Build {}", commit.get(..SHORT_COMMIT).unwrap_or(commit)),
        None => "Built on this PC".to_owned(),
    }
}

impl Render for UpdatesPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let said = self
            .said
            .clone()
            .map(|said| style::group_row(cx).child(style::note(said, cx)));
        style::settings_group(cx)
            .child(style::setting_row(
                "This copy",
                this_build(),
                div(),
                cx,
            ))
            .child(style::setting_row(
                "Get the newest build",
                "Downloads it, then restarts CsMango. Your data stays. Asks for a GitHub token the first time.",
                self.update_button(cx),
                cx,
            ))
            .children(said)
    }
}
