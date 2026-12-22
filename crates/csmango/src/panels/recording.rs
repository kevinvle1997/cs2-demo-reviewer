use csmango_engine::{ClipSettings, ClipSwitch, SettingsChange};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div,
};

use crate::store_thread::{RecorderShown, StoreHandle, StoreRequest};
use crate::style::{self, Ic};
use crate::user_state::UserState;

pub(crate) struct RecordingPanel {
    store: StoreHandle,
    recorder: RecorderShown,
    user: Entity<UserState>,
    said: Option<String>,
}

impl RecordingPanel {
    pub(crate) fn new(user: Entity<UserState>, store: StoreHandle, cx: &mut Context<Self>) -> Self {
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            recorder: RecorderShown::default(),
            user,
            said: None,
        }
    }

    pub(crate) fn show_recorder(&mut self, recorder: RecorderShown, cx: &mut Context<Self>) {
        self.recorder = recorder;
        cx.notify();
    }

    pub(crate) fn show_said(&mut self, said: String, cx: &mut Context<Self>) {
        self.said = Some(said);
        cx.notify();
    }

    pub(crate) fn tools_ready(&self) -> bool {
        self.recorder.set_up
    }

    pub(crate) fn waiting(&self) -> Option<&str> {
        self.recorder.waiting.as_deref()
    }

    pub(crate) fn records_by_itself(&self, cx: &App) -> bool {
        self.clips(cx).record_by_itself
    }

    fn clips<'a>(&self, cx: &'a App) -> &'a ClipSettings {
        &self.user.read(cx).settings().clips
    }

    fn set_up(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        self.store.ask(StoreRequest::SetUpRecorder);
        cx.notify();
    }

    fn switch(&mut self, switch: ClipSwitch, on: bool, cx: &mut Context<Self>) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Clips(switch, on), store, cx);
        });
    }

    fn tools(&self, cx: &Context<Self>) -> AnyElement {
        if self.recorder.setting_up {
            return style::pill("Downloading tools", style::warn_color(cx)).into_any_element();
        }
        if self.recorder.set_up {
            return style::pill("Ready", style::good_color(cx)).into_any_element();
        }
        style::small_button_with_icon(
            style::ButtonKind::Main,
            "settings-set-up-recording",
            Ic::Video,
            "Set up recording",
        )
        .on_click(cx.listener(|panel, _, _, cx| panel.set_up(cx)))
        .into_any_element()
    }

    fn on_off(&self, id: &'static str, switch: ClipSwitch, cx: &Context<Self>) -> Switch {
        let on = match switch {
            ClipSwitch::RecordByItself => self.clips(cx).record_by_itself,
            ClipSwitch::FillWide => self.clips(cx).fill_wide,
        };
        let panel = cx.entity();
        style::switch(id, on).on_click(move |on, _, cx| {
            let on = *on;
            panel.update(cx, |panel, cx| panel.switch(switch, on, cx));
        })
    }
}

impl RecordingPanel {
    fn by_itself_row(&self, cx: &Context<Self>) -> Div {
        let idle = self.clips(cx).idle_minutes;
        let minutes = if idle == 1 { "minute" } else { "minutes" };
        let does = format!(
            "Records new matches once CS2 is closed and the PC is idle for {idle} {minutes}."
        );
        let switch = self.on_off("record-by-itself", ClipSwitch::RecordByItself, cx);
        // Once the tools are here, what waits is short news; before, it is
        // a sentence about setting them up, said under the switch.
        let waiting = self.recorder.waiting.clone();
        let (pill, line) = match waiting {
            Some(waiting) if self.recorder.set_up => {
                (Some(style::pill(waiting, style::this_color(cx))), None)
            }
            Some(waiting) => (None, Some(waiting)),
            None => (None, None),
        };
        let does = match line {
            Some(line) => format!("{does} {line}"),
            None => does,
        };
        let control = style::row()
            .gap_3()
            .items_center()
            .children(pill)
            .child(switch);
        style::setting_row("Record by itself", does, control, cx)
    }

    fn stretch_row(&self, cx: &Context<Self>) -> Div {
        let switch = self.on_off("fill-wide", ClipSwitch::FillWide, cx);
        style::setting_row(
            "Fill 16:9",
            "Cuts black bars and stretches 4:3 to 16:9. Applies to new clips.".to_owned(),
            switch,
            cx,
        )
    }
}

impl Render for RecordingPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let said = self
            .said
            .clone()
            .map(|said| style::group_row(cx).child(style::note(said, cx)));
        style::settings_group(cx)
            .child(style::setting_row(
                "Recording tools",
                "HLAE and FFmpeg, used by CS2 to record clips.".to_owned(),
                self.tools(cx),
                cx,
            ))
            .children(said)
            .child(self.by_itself_row(cx))
            .child(self.stretch_row(cx))
            .child(style::setting_row(
                "Find your clips",
                "Open a match, then Deaths & clips (key 3).".to_owned(),
                div(),
                cx,
            ))
    }
}
