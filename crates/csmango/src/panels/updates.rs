use csmango_driver_os::start_updater;
use csmango_engine::problem_from;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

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

fn this_build() -> String {
    match BUILD_COMMIT {
        Some(commit) => format!("Build {}", commit.get(..SHORT_COMMIT).unwrap_or(commit)),
        None => "Built on this PC".to_owned(),
    }
}

impl Render for UpdatesPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let said = self.said.clone().map(|said| style::note(said, cx));
        let does = style::column()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(style::fact_name("Get the newest build", cx))
            .child(style::note(
                "Downloads it, then restarts CsMango. Your data stays. Asks for a GitHub token the first time.",
                cx,
            ));
        style::plain_body(cx)
            .gap_4()
            .child(style::fact("This copy", this_build(), cx))
            .child(
                style::row()
                    .w_full()
                    .gap_4()
                    .items_center()
                    .justify_between()
                    .child(does)
                    .child(self.update_button(cx)),
            )
            .children(said)
    }
}
