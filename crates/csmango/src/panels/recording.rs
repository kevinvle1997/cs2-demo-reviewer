use csmango_engine::ClipSettings;
use gpui_kit::{
    AnyElement, App, Context, Div, IntoElement, ParentElement as _, Render, Styled as _, Window,
    div,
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

    fn set_up(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        self.store.ask(Ask::SetUpRecorder);
        cx.notify();
    }

    fn record_by_itself(&mut self, on: bool, cx: &mut Context<Self>) {
        self.clips.record_by_itself = on;
        self.store.ask(Ask::RecordByItself(on));
        cx.notify();
    }

    /// Set up, being set up, or ready.
    fn tools(&self, cx: &Context<Self>) -> AnyElement {
        if self.recorder.setting_up {
            return style::fact_value("Downloading HLAE and FFmpeg", cx).into_any_element();
        }
        if self.recorder.set_up {
            return style::fact_value("Ready", cx).into_any_element();
        }
        style::small(style::main_button(
            "settings-set-up-recording",
            "Set up recording",
        ))
        .icon(Ic::Video)
        .on_click(cx.listener(|panel, _, _, cx| panel.set_up(cx)))
        .into_any_element()
    }

    fn on_off(&self, cx: &Context<Self>) -> Div {
        let on = self.clips.record_by_itself;
        let choice = |id, label, chosen: bool| {
            if chosen {
                style::small(style::quiet_button(id, label))
            } else {
                style::small(style::ghost_button(id, label))
            }
        };
        style::row()
            .gap_1()
            .child(
                choice("record-by-itself-on", "On", on)
                    .on_click(cx.listener(|panel, _, _, cx| panel.record_by_itself(true, cx))),
            )
            .child(
                choice("record-by-itself-off", "Off", !on)
                    .on_click(cx.listener(|panel, _, _, cx| panel.record_by_itself(false, cx))),
            )
    }
}

/// A setting's name and what it does on the left, its control on the right.
fn setting(name: &'static str, does: String, control: impl IntoElement, cx: &App) -> Div {
    style::row()
        .w_full()
        .gap_4()
        .items_center()
        .justify_between()
        .child(
            style::column()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(style::fact_name(name, cx))
                .child(style::note(does, cx)),
        )
        .child(control)
}

impl Render for RecordingPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let idle = self.clips.idle_minutes;
        let minutes = if idle == 1 { "minute" } else { "minutes" };
        let by_itself = format!(
            "Records a newly imported match's clips once CS2 is closed and the PC has been left alone for {idle} {minutes}."
        );
        let said = self.said.clone().map(|said| style::note(said, cx));
        let waiting = self
            .recorder
            .waiting
            .clone()
            .map(|waiting| style::note(waiting, cx));
        style::plain_body(cx)
            .gap_4()
            .child(setting(
                "Recording tools",
                "HLAE and FFmpeg, downloaded once into CsMango's own folder. CS2 records the clips through them.".to_owned(),
                self.tools(cx),
                cx,
            ))
            .children(said)
            .child(setting("Record by itself", by_itself, self.on_off(cx), cx))
            .children(waiting)
            .child(setting(
                "Where your clips are",
                "Open a match and go to Deaths & clips (key 3). Record clips is over the list of your deaths; pick a death and press Play here to watch both views.".to_owned(),
                div(),
                cx,
            ))
    }
}
