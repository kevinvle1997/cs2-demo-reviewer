use csmango_engine::ClipSettings;
use csmango_feature_clips::ClipSwitch;
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    AnyElement, Context, Div, IntoElement, ParentElement as _, Render, Styled as _, Window, div,
};

use crate::store_thread::{Ask, RecorderShown, StoreHandle};
use crate::style::{self, Ic};

/// The Clips card of Settings: whether the tools that record clips are
/// here, whether clips record by themselves, and where the clips are.
/// The Deaths screen of a match has the same set-up button, but a user
/// who looks for clips in Settings finds them here too.
pub(crate) struct RecordingPanel {
    store: StoreHandle,
    recorder: RecorderShown,
    clips: ClipSettings,
    /// How the last set-up or recording run went.
    said: Option<String>,
}

impl RecordingPanel {
    pub(crate) fn new(store: StoreHandle) -> Self {
        Self {
            store,
            recorder: RecorderShown::default(),
            clips: ClipSettings::default(),
            said: None,
        }
    }

    pub(crate) fn show_recorder(&mut self, recorder: RecorderShown, cx: &mut Context<Self>) {
        self.recorder = recorder;
        cx.notify();
    }

    pub(crate) fn show_settings(&mut self, clips: ClipSettings, cx: &mut Context<Self>) {
        self.clips = clips;
        cx.notify();
    }

    pub(crate) fn show_said(&mut self, said: String, cx: &mut Context<Self>) {
        self.said = Some(said);
        cx.notify();
    }

    /// Whether the tools that record clips are here.
    pub(crate) fn tools_ready(&self) -> bool {
        self.recorder.set_up
    }

    /// What waits to be recorded, as the recorder says it.
    pub(crate) fn waiting(&self) -> Option<&str> {
        self.recorder.waiting.as_deref()
    }

    pub(crate) fn records_by_itself(&self) -> bool {
        self.clips.record_by_itself
    }

    fn set_up(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        self.store.ask(Ask::SetUpRecorder);
        cx.notify();
    }

    fn switch(&mut self, switch: ClipSwitch, on: bool, cx: &mut Context<Self>) {
        match switch {
            ClipSwitch::RecordByItself => self.clips.record_by_itself = on,
            ClipSwitch::FillWide => self.clips.fill_wide = on,
        }
        self.store.ask(Ask::ClipSwitch(switch, on));
        cx.notify();
    }

    /// Set up, being set up, or ready.
    fn tools(&self, cx: &Context<Self>) -> AnyElement {
        if self.recorder.setting_up {
            return style::pill("Downloading tools", style::warn_color(cx)).into_any_element();
        }
        if self.recorder.set_up {
            return style::pill("Ready", style::good_color(cx)).into_any_element();
        }
        style::small(style::main_button(
            "settings-set-up-recording",
            "Set up recording",
        ))
        .icon(Ic::Video)
        .on_click(cx.listener(|panel, _, _, cx| panel.set_up(cx)))
        .into_any_element()
    }

    /// The switch of one setting.
    fn on_off(&self, id: &'static str, switch: ClipSwitch, cx: &Context<Self>) -> Switch {
        let on = match switch {
            ClipSwitch::RecordByItself => self.clips.record_by_itself,
            ClipSwitch::FillWide => self.clips.fill_wide,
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
        let idle = self.clips.idle_minutes;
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
