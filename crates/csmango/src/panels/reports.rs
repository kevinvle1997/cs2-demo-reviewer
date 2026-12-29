use std::path::PathBuf;

use csmango_driver_os::{open_machine_driver, show_file};
use csmango_engine::Problem;
use gpui_kit::{
    AnyElement, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window,
};

use crate::perf_reports::{REPORTS_FOLDER, write_report};
use crate::perf_watch;
use crate::space;
use crate::store_thread::sentence;
use crate::style::{self, Ic};

/// The performance reports CsMango writes of itself on this PC, for
/// working out what to make faster.
pub(crate) struct ReportsPanel {
    said: Option<String>,
    writing: bool,
}

impl ReportsPanel {
    pub(crate) fn new() -> Self {
        Self {
            said: None,
            writing: false,
        }
    }

    fn write_now(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = data_folder() else {
            return self.say("No data folder on this PC.".to_owned(), cx);
        };
        self.writing = true;
        perf_watch::sum_up_now(cx);
        cx.notify();
        let written = cx.background_spawn(async move { write_report(&folder) });
        cx.spawn(async move |panel, cx| {
            let said = match written.await {
                Ok(Some(file)) => format!("Saved {}.", file_name(&file)),
                Ok(None) => "Nothing new since the last report.".to_owned(),
                Err(_) => "The report could not be saved.".to_owned(),
            };
            panel
                .update(cx, |panel, cx| {
                    panel.writing = false;
                    panel.say(said, cx);
                })
                .ok();
        })
        .detach();
    }

    fn open_folder(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = data_folder() else {
            return self.say("No data folder on this PC.".to_owned(), cx);
        };
        let reports = folder.join(REPORTS_FOLDER);
        // Opening a folder that is not there yet would show an error.
        let _made = std::fs::create_dir_all(&reports);
        if let Err(error) = show_file(&reports) {
            self.say(sentence(&Problem::from(error)), cx);
        }
    }

    fn say(&mut self, said: String, cx: &mut Context<Self>) {
        self.said = Some(said);
        cx.notify();
    }

    fn write_button(&self, cx: &Context<Self>) -> AnyElement {
        let label = if self.writing {
            "Writing…"
        } else {
            "Write a report now"
        };
        style::small_button_with_icon(
            style::ButtonKind::Main,
            "settings-write-report",
            Ic::ChartPie,
            label,
        )
        .on_click(cx.listener(|panel, _, _, cx| panel.write_now(cx)))
        .into_any_element()
    }

    fn folder_button(&self, cx: &Context<Self>) -> AnyElement {
        style::quiet_button("settings-open-reports", "Open folder")
            .on_click(cx.listener(|panel, _, _, cx| panel.open_folder(cx)))
            .into_any_element()
    }
}

fn data_folder() -> Option<PathBuf> {
    open_machine_driver()
        .and_then(|driver| driver.data_folder())
        .ok()
}

fn file_name(file: &std::path::Path) -> String {
    file.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Render for ReportsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let said = self
            .said
            .clone()
            .map(|said| style::group_row(cx).child(style::note(said, cx)));
        style::settings_group(cx)
            .mt(space::S16)
            .child(style::setting_row_tip(
                "Performance reports",
                "Written each time CsMango starts.",
                "From timings logged on this PC. Numbers only; nothing leaves the PC.",
                self.write_button(cx),
                cx,
            ))
            .child(style::setting_row_tip(
                "Where they are",
                "Next to the log.",
                "latest.md is the newest report.",
                self.folder_button(cx),
                cx,
            ))
            .children(said)
    }
}
