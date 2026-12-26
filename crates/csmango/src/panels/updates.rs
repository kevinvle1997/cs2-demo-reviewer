use csmango_driver_os::{open_machine_driver, start_updater};
use csmango_engine::Failed;
use gpui_kit::component::button::Button;
use gpui_kit::{AppContext as _, Context, IntoElement, ParentElement as _, Render, Window, div};

use crate::build_identity::BUILD_COMMIT;
use crate::store_thread::{note_said, sentence};
use crate::style::{self, Ic};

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
            Err(error) => {
                let failed = Failed::from(error);
                let said = sentence(&failed.problem);
                note_on_disk(failed, cx);
                said
            }
        });
        cx.notify();
    }

    fn update_button(&self, cx: &Context<Self>) -> Button {
        style::small_button_with_icon(
            style::ButtonKind::Main,
            "settings-update",
            Ic::RotateCw,
            "Update CsMango",
        )
        .on_click(cx.listener(|panel, _, _, cx| panel.update(cx)))
    }
}

fn note_on_disk(failed: Failed, cx: &mut Context<UpdatesPanel>) {
    cx.background_spawn(async move {
        // With no data folder there is no log to write the line to.
        let Ok(data_folder) = open_machine_driver().and_then(|machine| machine.data_folder())
        else {
            return;
        };
        note_said(&failed, &data_folder);
    })
    .detach();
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
            .child(style::setting_row("This copy", this_build(), div(), cx))
            .child(style::setting_row(
                "Get the newest build",
                "Downloads and restarts. Your data stays.",
                self.update_button(cx),
                cx,
            ))
            .children(said)
    }
}
