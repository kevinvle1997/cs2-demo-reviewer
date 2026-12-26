use csmango_engine::{
    ClipLength, ClipSettings, ClipSwitch, RecordingTools, SettingsChange, millis_typed,
    seconds_shown,
};
use csmango_feature_clips::{ClipSpace, ClipsToDelete, OLD_CLIP_DAYS, clips_counted, size_of};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{InputEvent, InputState, MaskPattern, NumberInput};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, Focusable as _, IntoElement,
    ParentElement as _, Pixels, Render, Styled as _, Subscription, Window, div, px,
};

use crate::panels::ReplayPanel;
use crate::store_thread::{RecorderShown, StoreHandle, StoreRequest};
use crate::style::{self, Ic};
use crate::user_state::UserState;

/// The minus and plus beside a clip length move it by half a second.
const LENGTH_STEP_SECONDS: f64 = 0.5;
/// Wide enough for "12.5" between the minus and the plus.
const LENGTH_BOX_WIDTH: Pixels = px(132.);

pub(crate) struct RecordingPanel {
    store: StoreHandle,
    recorder: RecorderShown,
    user: Entity<UserState>,
    /// Holds the clip player, which lets go of a clip before it is deleted.
    replay: Entity<ReplayPanel>,
    said: Option<String>,
    space: ClipSpace,
    asking: Option<Sweep>,
    /// What the last delete asked for here did, said under Disk space.
    /// A delete on a match's screen is said there.
    deleted: Option<String>,
    deleting: bool,
    /// Made at the first draw, which has the window a text box needs.
    lengths: Option<LengthBoxes>,
}

struct LengthBoxes {
    before: Entity<InputState>,
    after: Entity<InputState>,
    _typed: [Subscription; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sweep {
    Old,
    All,
}

impl RecordingPanel {
    pub(crate) fn new(
        replay: Entity<ReplayPanel>,
        user: Entity<UserState>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        Self {
            store,
            recorder: RecorderShown::default(),
            user,
            replay,
            said: None,
            space: ClipSpace::default(),
            asking: None,
            deleted: None,
            deleting: false,
            lengths: None,
        }
    }

    pub(crate) fn show_space(&mut self, space: ClipSpace, cx: &mut Context<Self>) {
        self.space = space;
        if self
            .asking
            .is_some_and(|sweep| self.files_of(sweep).is_empty())
        {
            self.asking = None;
        }
        cx.notify();
    }

    fn files_of(&self, sweep: Sweep) -> &ClipsToDelete {
        match sweep {
            Sweep::Old => &self.space.old,
            Sweep::All => &self.space.all,
        }
    }

    pub(crate) fn show_deleted(&mut self, said: String, cx: &mut Context<Self>) {
        if self.deleting {
            self.deleting = false;
            self.deleted = Some(said);
            cx.notify();
        }
    }

    fn ask(&mut self, asking: Option<Sweep>, cx: &mut Context<Self>) {
        self.asking = asking;
        self.deleted = None;
        cx.notify();
    }

    /// Deletes the very files the question named.
    fn sweep(&mut self, sweep: Sweep, window: &mut Window, cx: &mut Context<Self>) {
        self.asking = None;
        let files = self.files_of(sweep).files.clone();
        if !files.is_empty() {
            self.replay
                .update(cx, |replay, cx| replay.let_go_of(&files, window, cx));
            self.store.ask(StoreRequest::DeleteClips(files));
            self.deleting = true;
        }
        cx.notify();
    }

    pub(crate) fn show_recorder(&mut self, recorder: RecorderShown, cx: &mut Context<Self>) {
        self.recorder = recorder;
        cx.notify();
    }

    pub(crate) fn show_said(&mut self, said: String, cx: &mut Context<Self>) {
        self.said = Some(said);
        cx.notify();
    }

    pub(crate) fn tools(&self) -> RecordingTools {
        self.recorder.tools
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

    fn tools_state(&self, cx: &Context<Self>) -> AnyElement {
        if self.recorder.setting_up {
            return style::pill("Downloading tools", style::warn_color(cx)).into_any_element();
        }
        match self.recorder.tools {
            RecordingTools::NeedsWindows => {
                style::pill("Clips need Windows", style::warn_color(cx)).into_any_element()
            }
            RecordingTools::NotDownloaded => self.set_up_button(cx),
            RecordingTools::GameNotFound => {
                style::pill("CS2 not found", style::warn_color(cx)).into_any_element()
            }
            RecordingTools::Ready => style::pill("Ready", style::good_color(cx)).into_any_element(),
        }
    }

    fn set_up_button(&self, cx: &Context<Self>) -> AnyElement {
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
        Switch::new(id).checked(on).on_click(move |on, _, cx| {
            let on = *on;
            panel.update(cx, |panel, cx| panel.switch(switch, on, cx));
        })
    }
}

impl RecordingPanel {
    fn by_itself_row(&self, cx: &Context<Self>) -> Div {
        let idle = self.clips(cx).idle_minutes;
        let minutes = if idle == 1 { "minute" } else { "minutes" };
        let does =
            format!("Records new matches when CS2 is closed and the PC idles {idle} {minutes}.");
        let switch = self.on_off("record-by-itself", ClipSwitch::RecordByItself, cx);
        // Once the tools are here, what waits is short news; before, it is
        // a sentence about setting them up, said under the switch.
        let waiting = self.recorder.waiting.clone();
        let (pill, line) = match waiting {
            Some(waiting) if self.recorder.tools == RecordingTools::Ready => {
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
            "Stretches 4:3 clips to 16:9.".to_owned(),
            switch,
            cx,
        )
    }
}

impl RecordingPanel {
    fn length_box(
        &self,
        length: ClipLength,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<InputState>, Subscription) {
        let most = f64::from(length.most_millis()) / 1000.0;
        let shown = seconds_shown(self.clips(cx).length(length));
        let state = cx.new(|cx| {
            // The number mask keeps only digits and a dot, which turned a typed
            // "1,5" into 15; what can become seconds is checked here instead.
            let mut state = InputState::new(window, cx)
                .mask_pattern(MaskPattern::None)
                .validate(|text, _| can_become_seconds(text))
                .step(LENGTH_STEP_SECONDS)
                .min(0.0)
                .max(most);
            state.set_value(shown, window, cx);
            state
        });
        let typed = cx.subscribe_in(
            &state,
            window,
            move |panel, state, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    let text = state.read(cx).value();
                    panel.set_length(length, &text, cx);
                }
            },
        );
        (state, typed)
    }

    /// Keeps what is typed once it reads as seconds; until then the box
    /// holds the text and the setting stays.
    fn set_length(&mut self, length: ClipLength, text: &str, cx: &mut Context<Self>) {
        let Some(millis) = millis_typed(text) else {
            return;
        };
        let millis = millis.min(length.most_millis());
        if millis == self.clips(cx).length(length) {
            return;
        }
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::ClipLength(length, millis), store, cx);
        });
    }

    fn length_boxes(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Entity<InputState>; 2] {
        if self.lengths.is_none() {
            let (before, typed_before) = self.length_box(ClipLength::BeforeFight, window, cx);
            let (after, typed_after) = self.length_box(ClipLength::AfterDeath, window, cx);
            self.lengths = Some(LengthBoxes {
                before,
                after,
                _typed: [typed_before, typed_after],
            });
        }
        let boxes = self.lengths.as_ref().expect("made just above");
        let boxes = [boxes.before.clone(), boxes.after.clone()];
        for (state, length) in boxes
            .iter()
            .zip([ClipLength::BeforeFight, ClipLength::AfterDeath])
        {
            self.show_kept_length(state, length, window, cx);
        }
        boxes
    }

    /// A box nobody is typing into says what is kept, written the one way:
    /// the setting as it reads after a restart, "4" for a stepped "4.0", or
    /// the most after too much was typed.
    fn show_kept_length(
        &self,
        state: &Entity<InputState>,
        length: ClipLength,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let kept = seconds_shown(self.clips(cx).length(length));
        let typing = state.focus_handle(cx).is_focused(window);
        if !typing && state.read(cx).value() != kept.as_str() {
            state.update(cx, |state, cx| state.set_value(kept, window, cx));
        }
    }

    fn length_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) -> [Div; 2] {
        let [before, after] = self.length_boxes(window, cx);
        let control = |state: &Entity<InputState>, name: &'static str| {
            NumberInput::new(state)
                .small()
                .suffix(style::note("s", cx))
                .accessibility_label(name)
                .w(LENGTH_BOX_WIDTH)
                .flex_none()
        };
        [
            style::setting_row(
                "Before the fight",
                "Seconds kept before the fight starts. A clip still starts at least 4 s and at most 12 s before the death.",
                control(&before, "Before the fight, in seconds"),
                cx,
            ),
            style::setting_row(
                "After the death",
                format!(
                    "Seconds kept after the death, up to {}.",
                    seconds_shown(ClipLength::AfterDeath.most_millis())
                ),
                control(&after, "After the death, in seconds"),
                cx,
            ),
        ]
    }
}

impl RecordingPanel {
    fn space_row(&self, cx: &Context<Self>) -> Div {
        if let Some(sweep) = self.asking {
            return self.sweep_question(sweep, cx);
        }
        let (all, old) = (&self.space.all, &self.space.old);
        let does = self.space_said();
        let old_button = (!old.is_empty()).then(|| {
            style::small_button_with_icon(
                style::ButtonKind::Quiet,
                "delete-old-clips",
                Ic::Trash,
                "Delete old",
            )
            .on_click(cx.listener(|panel, _, _, cx| panel.ask(Some(Sweep::Old), cx)))
        });
        let all_button = (!all.is_empty()).then(|| {
            style::small_button_with_icon(
                style::ButtonKind::Ghost,
                "delete-all-clips",
                Ic::Trash,
                "Delete all",
            )
            .on_click(cx.listener(|panel, _, _, cx| panel.ask(Some(Sweep::All), cx)))
        });
        let control = style::row()
            .gap_2()
            .items_center()
            .children(old_button)
            .children(all_button);
        style::setting_row("Disk space", does, control, cx)
    }

    /// "23 clips take 776.5 MB. 16 of them (640.0 MB) are over 30 days old."
    fn space_said(&self) -> String {
        let (all, old) = (&self.space.all, &self.space.old);
        let take = format!(
            "{} take {}.",
            clips_counted(all.files.len()),
            size_of(all.bytes)
        );
        let does = match (all.is_empty(), old.is_empty()) {
            (true, _) => "No clips recorded yet.".to_owned(),
            (false, true) => format!("{take} None are over {OLD_CLIP_DAYS} days old."),
            (false, false) => format!(
                "{take} {} of them ({}) are over {OLD_CLIP_DAYS} days old.",
                old.files.len(),
                size_of(old.bytes)
            ),
        };
        match &self.deleted {
            Some(deleted) => format!("{deleted} {does}"),
            None => does,
        }
    }

    fn sweep_question(&self, sweep: Sweep, cx: &Context<Self>) -> Div {
        let files = self.files_of(sweep);
        let (count, size) = (clips_counted(files.files.len()), size_of(files.bytes));
        let which = match sweep {
            Sweep::Old => format!("Delete {count} over {OLD_CLIP_DAYS} days old ({size})?"),
            Sweep::All => format!("Delete all {count} ({size})?"),
        };
        let question = format!("{which} Record clips on a match makes its clips again.");
        let delete = style::small_button_with_icon(
            style::ButtonKind::Main,
            "confirm-delete-clips",
            Ic::Trash,
            "Delete",
        )
        .on_click(cx.listener(move |panel, _, window, cx| panel.sweep(sweep, window, cx)));
        let keep = style::small(style::ghost_button("keep-clips", "Keep"))
            .on_click(cx.listener(|panel, _, _, cx| panel.ask(None, cx)));
        let control = style::row()
            .gap_2()
            .items_center()
            .child(delete)
            .child(keep);
        style::setting_row("Disk space", question, control, cx)
    }
}

impl Render for RecordingPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let [before, after] = self.length_rows(window, cx);
        let said = self
            .said
            .clone()
            .map(|said| style::group_row(cx).child(style::note(said, cx)));
        style::settings_group(cx)
            .child(style::setting_row(
                "Recording tools",
                "HLAE and FFmpeg record clips in CS2.".to_owned(),
                self.tools_state(cx),
                cx,
            ))
            .children(said)
            .child(self.by_itself_row(cx))
            .child(self.stretch_row(cx))
            .child(before)
            .child(after)
            .child(self.space_row(cx))
            .child(style::setting_row(
                "Find your clips",
                "Open a match, then Deaths & clips (key 3).".to_owned(),
                div(),
                cx,
            ))
    }
}

/// Digits with at most one decimal point or comma, as "1,5" is typed on a
/// German or French keyboard.
fn can_become_seconds(text: &str) -> bool {
    let points = text.chars().filter(|ch| matches!(ch, '.' | ',')).count();
    let only_digits_and_points = text
        .chars()
        .all(|ch| ch.is_ascii_digit() || matches!(ch, '.' | ','));
    only_digits_and_points && points <= 1
}
