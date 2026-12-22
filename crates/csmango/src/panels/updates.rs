use csmango_driver_os::start_updater;
use csmango_engine::Problem;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Render, Window, div};

use crate::store_thread::sentence;
use crate::style::{self, Ic};

const BUILD_COMMIT: Option<&str> = option_env!("CSMANGO_BUILD_COMMIT");
const SHORT_COMMIT: usize = 7;

pub(crate) struct UpdatesPanel {
    said: Option<String>,
}

impl UpdatesPanel {
    pub(crate) fn new() -> Self {
        Self { said: None }
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        self.said = Some(match start_updater() {
            Ok(()) => "Updater opened in a new window.".to_owned(),
            Err(error) => sentence(&Problem::from(error)),
        });
        cx.notify();
    }

    fn update_button(&self, cx: &Context<Self>) -> AnyElement {
        if false && !cfg!(windows) {
            return style::fact_value("Windows only", cx).into_any_element();
        }
        style::small_button_with_icon(
            style::ButtonKind::Main,
            "settings-update",
            Ic::RotateCw,
            "Update CsMango",
        )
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
