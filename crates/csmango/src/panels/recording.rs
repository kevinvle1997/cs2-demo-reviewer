use csmango_engine::{
    ClipChange, ClipFolder, ClipLength, ClipSettings, ClipSwitch, DELETE_AFTER_DAYS_CHOICES,
    KEEP_AT_MOST_GB_CHOICES, Language, MOST_MOMENTS_CHOICES, PlayerSpeed, RecordingTools,
    SettingsChange, TRIGGERS, Words, millis_typed, seconds_shown, trigger_name, words_in,
};
use csmango_feature_clips::{ClipSpace, ClipsToDelete, OLD_CLIP_DAYS, clips_counted, size_of};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{InputEvent, InputState, MaskPattern, NumberInput};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, Focusable as _, IntoElement,
    ParentElement as _, PathPromptOptions, Pixels, Render, SharedString, Styled as _, Subscription,
    Window, div, px,
};

use crate::panels::{ReplayPanel, player_speed_label};
use crate::setting_inputs::{self, Setting, Tick, choice, reset_button, segmented, sub_setting};
use crate::space;
use crate::store_thread::{RecorderShown, StoreHandle, StoreRequest};
use crate::style::{self, Ic};
use crate::user_state::UserState;

/// The minus and plus beside a clip length move it by half a second.
const LENGTH_STEP_SECONDS: f64 = 0.5;
/// Wide enough for "12.5" between the minus and the plus.
const LENGTH_BOX_WIDTH: Pixels = px(132.);
/// The frame rates offered: what the player shows at a quarter of the
/// speed is a quarter of these, so 120 still moves at 30 in slow motion.
const FRAME_RATES: [u16; 4] = [30, 60, 120, 240];
/// The waits offered before recording by itself, in minutes.
const IDLE_CHOICES: [u16; 5] = [2, 5, 10, 15, 30];
/// The clip-window bar runs from the most before the fight to the most
/// after the death, with the fight itself, which takes as long as it
/// takes, drawn as the one point between them.
const WINDOW_BAR_WIDTH: Pixels = px(360.);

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
    window_bar: Entity<SliderState>,
    words: Words,
    folder_picker_failed: bool,
    _dragged: Subscription,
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
        let window_bar = cx.new(|_| clip_window_bar());
        let dragged = cx.subscribe(&window_bar, |panel, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            panel.window_dragged(*value, cx);
        });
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
            window_bar,
            words: words_in(Language::English),
            folder_picker_failed: false,
            _dragged: dragged,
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

    fn change(&self, change: ClipChange, cx: &mut App) {
        let store = &self.store;
        self.user.update(cx, |user, cx| {
            user.change_settings(SettingsChange::Clips(change), store, cx);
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
            RecordingTools::GameNotFound => style::row()
                .gap(space::ITEM_GAP)
                .child(step("HLAE and FFmpeg", true, cx))
                .child(step("CS2 not found", false, cx))
                .into_any_element(),
            RecordingTools::Ready => style::row()
                .gap(space::ITEM_GAP)
                .child(step("HLAE and FFmpeg", true, cx))
                .child(step("CS2 found", true, cx))
                .into_any_element(),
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
        let on = self.clips(cx).is_on(switch);
        let panel = cx.entity();
        Switch::new(id).checked(on).on_click(move |on, _, cx| {
            let change = ClipChange::Switch(switch, *on);
            panel.update(cx, |panel, cx| panel.change(change, cx));
        })
    }

    /// The mark and the reset of a switch moved off where it starts.
    fn switch_setting(&self, setting: Setting, switch: ClipSwitch, cx: &Context<Self>) -> Setting {
        let at_first = ClipSettings::default().is_on(switch);
        let panel = cx.entity();
        setting.reset_when(self.clips(cx).is_on(switch) != at_first, || {
            reset_button(("reset-clip-switch", switch as usize)).on_click(move |_, _, cx| {
                let change = ClipChange::Switch(switch, at_first);
                panel.update(cx, |panel, cx| panel.change(change, cx));
            })
        })
    }
}

impl RecordingPanel {
    fn by_itself_row(&self, cx: &Context<Self>) -> Div {
        let does = "After CS2 closes, once the PC is left alone.".to_owned();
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
            .gap(space::S12)
            .items_center()
            .children(pill)
            .child(switch);
        let setting = Setting::new("Record by itself", does);
        let setting = self.switch_setting(setting, ClipSwitch::RecordByItself, cx);
        setting_inputs::setting(setting, control, cx)
    }

    fn idle_row(&self, cx: &Context<Self>) -> Div {
        let idle = self.clips(cx).idle_minutes;
        let at_first = ClipSettings::default().idle_minutes;
        let mut minutes: Vec<u16> = IDLE_CHOICES.to_vec();
        if !minutes.contains(&idle) {
            minutes.push(idle);
            minutes.sort_unstable();
        }
        let choices = minutes
            .into_iter()
            .map(|minutes| choice(minutes, style::plural(minutes, "minute", "minutes")))
            .collect();
        let panel = cx.entity();
        let pick = {
            let panel = panel.clone();
            move |minutes: u16, cx: &mut App| {
                panel.update(cx, |panel, cx| {
                    panel.change(ClipChange::IdleMinutes(minutes), cx)
                });
            }
        };
        let menu = setting_inputs::pick_menu("idle-minutes", choices, idle, pick);
        let setting =
            Setting::new("After the PC idles for", "").reset_when(idle != at_first, || {
                reset_button("reset-idle-minutes").on_click(move |_, _, cx| {
                    panel.update(cx, |panel, cx| {
                        panel.change(ClipChange::IdleMinutes(at_first), cx)
                    });
                })
            });
        sub_setting(setting_inputs::setting(setting, menu, cx))
    }

    /// A menu of a clip limit's choices, kept with a reset to "none".
    fn limit_row(
        &self,
        (id, name, does): (&'static str, &'static str, &'static str),
        (choices, now): (Vec<setting_inputs::Choice<u16>>, u16),
        change: fn(u16) -> ClipChange,
        cx: &Context<Self>,
    ) -> Div {
        let panel = cx.entity();
        let pick = {
            let panel = panel.clone();
            move |value: u16, cx: &mut App| {
                panel.update(cx, |panel, cx| panel.change(change(value), cx));
            }
        };
        let menu = setting_inputs::pick_menu(id, choices, now, pick);
        let setting = Setting::new(name, does).reset_when(now != 0, || {
            reset_button(SharedString::from(format!("reset-{id}"))).on_click(move |_, _, cx| {
                panel.update(cx, |panel, cx| panel.change(change(0), cx));
            })
        });
        setting_inputs::setting(setting, menu, cx)
    }

    fn delete_after_row(&self, cx: &Context<Self>) -> Div {
        let days = self.clips(cx).delete_after_days;
        let choices = DELETE_AFTER_DAYS_CHOICES
            .map(|days| match days {
                0 => choice(days, "Never"),
                days => choice(days, format!("After {days} days")),
            })
            .into();
        let does = "Deleted by themselves, as CsMango starts and after it records.";
        let names = ("delete-after-days", "Delete old clips", does);
        self.limit_row(names, (choices, days), ClipChange::DeleteAfterDays, cx)
    }

    fn most_moments_row(&self, cx: &Context<Self>) -> Div {
        let most = self.clips(cx).most_moments;
        let choices = MOST_MOMENTS_CHOICES
            .map(|most| match most {
                0 => choice(most, "No limit"),
                most => choice(most, most.to_string()),
            })
            .into();
        let does = "A death that was also a whiff or a peek goes first.";
        let names = ("most-moments", "Most moments per match", does);
        self.limit_row(names, (choices, most), ClipChange::MostMoments, cx)
    }

    fn keep_at_most_row(&self, cx: &Context<Self>) -> Div {
        let gb = self.clips(cx).keep_at_most_gb;
        let choices = KEEP_AT_MOST_GB_CHOICES
            .map(|gb| match gb {
                0 => choice(gb, "No limit"),
                gb => choice(gb, format!("{gb} GB")),
            })
            .into();
        let does = "The oldest clips go first to stay under it.";
        let names = ("keep-at-most-gb", "Keep at most", does);
        self.limit_row(names, (choices, gb), ClipChange::KeepAtMostGb, cx)
    }

    fn stretch_row(&self, cx: &Context<Self>) -> Div {
        let panel = cx.entity();
        let choices = vec![choice(false, "Keep 4:3"), choice(true, "Stretch to 16:9")];
        let picked = self.clips(cx).fill_wide;
        let pick = move |wide: bool, cx: &mut App| {
            let change = ClipChange::Switch(ClipSwitch::FillWide, wide);
            panel.update(cx, |panel, cx| panel.change(change, cx));
        };
        let control = segmented("fill-wide", choices, picked, pick, cx);
        let setting = Setting::new("4:3 clips", "How a clip recorded in 4:3 is shown.");
        let setting = self.switch_setting(setting, ClipSwitch::FillWide, cx);
        setting_inputs::setting(setting, control, cx)
    }

    fn killer_row(&self, cx: &Context<Self>) -> Div {
        let switch = self.on_off("killer-view", ClipSwitch::KillerView, cx);
        let setting = Setting::new(
            "Record the killer's view too",
            "Two clips per death, side by side in the player.",
        );
        let setting = self.switch_setting(setting, ClipSwitch::KillerView, cx);
        setting_inputs::setting(setting, switch, cx)
    }

    fn switch_row(
        &self,
        (id, name, does): (&'static str, &'static str, &'static str),
        switch: ClipSwitch,
        cx: &Context<Self>,
    ) -> Div {
        let control = self.on_off(id, switch, cx);
        let setting = self.switch_setting(Setting::new(name, does), switch, cx);
        setting_inputs::setting(setting, control, cx)
    }

    fn start_speed_row(&self, cx: &Context<Self>) -> Div {
        let speed = self.clips(cx).start_speed;
        let at_first = ClipSettings::default().start_speed;
        let choices = [PlayerSpeed::Quarter, PlayerSpeed::Half, PlayerSpeed::Normal]
            .map(|speed| choice(speed, player_speed_label(speed)))
            .into();
        let panel = cx.entity();
        let pick = {
            let panel = panel.clone();
            move |speed, cx: &mut App| {
                panel.update(cx, |panel, cx| {
                    panel.change(ClipChange::StartSpeed(speed), cx)
                });
            }
        };
        let setting = Setting::new("Start clips at", "Slow is easier to read a fight in.")
            .reset_when(speed != at_first, || {
                reset_button("reset-clip-speed").on_click(move |_, _, cx| {
                    panel.update(cx, |panel, cx| {
                        panel.change(ClipChange::StartSpeed(at_first), cx);
                    });
                })
            });
        let control = setting_inputs::segmented("clip-start-speed", choices, speed, pick, cx);
        setting_inputs::setting(setting, control, cx)
    }

    fn player_group(&self, cx: &Context<Self>) -> Div {
        let next = (
            "play-next",
            "Play the next death",
            "On Deaths, once a death's clips end.",
        );
        let full = (
            "open-full",
            "Open clips full screen",
            "F switches either way.",
        );
        style::settings_group(cx)
            .child(self.start_speed_row(cx))
            .child(self.switch_row(next, ClipSwitch::PlayNext, cx))
            .child(self.switch_row(full, ClipSwitch::OpenFull, cx))
    }

    fn frame_rate_row(&self, cx: &Context<Self>) -> Div {
        let frames = self.clips(cx).frames_per_second;
        let at_first = ClipSettings::default().frames_per_second;
        let choices = FRAME_RATES
            .into_iter()
            .map(|rate| choice(rate, format!("{rate}")))
            .collect();
        let panel = cx.entity();
        let pick = {
            let panel = panel.clone();
            move |rate: u16, cx: &mut App| {
                panel.update(cx, |panel, cx| {
                    panel.change(ClipChange::FramesPerSecond(rate), cx)
                });
            }
        };
        let control = style::row()
            .gap(space::ITEM_GAP)
            .items_center()
            .child(segmented("frame-rate", choices, frames, pick, cx))
            .child(style::note("fps", cx));
        let setting = Setting::new(
            "Frame rate",
            "Higher stays smooth in slow motion, and takes more disk.",
        )
        .reset_when(frames != at_first, || {
            reset_button("reset-frame-rate").on_click(move |_, _, cx| {
                panel.update(cx, |panel, cx| {
                    panel.change(ClipChange::FramesPerSecond(at_first), cx)
                });
            })
        });
        setting_inputs::setting(setting, control, cx)
    }

    fn moments_row(&self, cx: &Context<Self>) -> Div {
        let clips = self.clips(cx);
        let ticks = TRIGGERS
            .iter()
            .map(|trigger| Tick {
                id: SharedString::from(format!("clip-trigger-{}", trigger.key)).into(),
                label: trigger_name(trigger, &self.words).into(),
                on: clips.clips_trigger(trigger.key),
                count: None,
            })
            .collect();
        let panel = cx.entity();
        let turn = move |place: usize, on: bool, cx: &mut App| {
            let Some(trigger) = TRIGGERS.get(place) else {
                return;
            };
            let change = ClipChange::Trigger {
                key: trigger.key,
                on,
            };
            panel.update(cx, |panel, cx| panel.change(change, cx));
        };
        let changed = !clips.triggers_off.is_empty();
        let reset_panel = cx.entity();
        let setting = Setting::new(
            "Clip these moments",
            "Each kind is clipped after an import.",
        )
        .reset_when(changed, || {
            reset_button("reset-clip-triggers").on_click(move |_, _, cx| {
                for trigger in TRIGGERS {
                    let change = ClipChange::Trigger {
                        key: trigger.key,
                        on: true,
                    };
                    reset_panel.update(cx, |panel, cx| panel.change(change, cx));
                }
            })
        });
        setting_inputs::setting(setting, setting_inputs::ticks(ticks, turn, cx), cx).items_start()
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
        if let Some(millis) = millis_typed(text) {
            self.keep_length(length, millis, cx);
        }
    }

    fn keep_length(&self, length: ClipLength, millis: u32, cx: &mut Context<Self>) {
        let millis = millis.min(length.most_millis());
        if millis != self.clips(cx).length(length) {
            self.change(ClipChange::Length(length, millis), cx);
        }
    }

    /// The left handle is the time before the fight, the right one the
    /// time after the death; neither crosses the point between them.
    fn window_dragged(&mut self, value: SliderValue, cx: &mut Context<Self>) {
        self.keep_length(ClipLength::BeforeFight, millis_of(-value.start()), cx);
        self.keep_length(ClipLength::AfterDeath, millis_of(value.end()), cx);
    }

    fn put_bar_in_place(&self, window: &mut Window, cx: &mut Context<Self>) {
        let kept = bar_value(self.clips(cx));
        let shown = self.window_bar.read(cx).value();
        let moved = |a: f32, b: f32| (a - b).abs() > f32::EPSILON;
        if moved(shown.start(), kept.start()) || moved(shown.end(), kept.end()) {
            self.window_bar
                .update(cx, |bar, cx| bar.set_value(kept, window, cx));
        }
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

    /// The range bar between the two boxes, with what each part stands for.
    fn window_bar(&self, cx: &Context<Self>) -> Div {
        style::column()
            .w(WINDOW_BAR_WIDTH)
            .flex_none()
            .gap(space::LINE_GAP)
            .child(Slider::new(&self.window_bar).horizontal())
            .child(
                style::row()
                    .w_full()
                    .justify_between()
                    .child(setting_inputs::caption("Before the fight", cx))
                    .child(setting_inputs::caption("Fight to death", cx))
                    .child(setting_inputs::caption("After", cx)),
            )
    }

    fn window_setting(&self, cx: &Context<Self>) -> Setting {
        let clips = self.clips(cx);
        let at_first = ClipSettings::default();
        let changed = [ClipLength::BeforeFight, ClipLength::AfterDeath]
            .into_iter()
            .any(|length| clips.length(length) != at_first.length(length));
        let panel = cx.entity();
        Setting::new(
            "Clip window",
            format!(
                "Drag a side, or type seconds: before the fight, and after the death up to {} s.",
                seconds_shown(ClipLength::AfterDeath.most_millis())
            ),
        )
        .tip("A clip always starts 4 to 12 s before the death.")
        .reset_when(changed, || {
            reset_button("reset-clip-window").on_click(move |_, _, cx| {
                panel.update(cx, |panel, cx| {
                    for length in [ClipLength::BeforeFight, ClipLength::AfterDeath] {
                        panel.keep_length(length, at_first.length(length), cx);
                    }
                });
            })
        })
    }

    fn window_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let [before, after] = self.length_boxes(window, cx);
        self.put_bar_in_place(window, cx);
        let control = |state: &Entity<InputState>, name: &'static str| {
            NumberInput::new(state)
                .small()
                .suffix(style::note("s", cx))
                .accessibility_label(name)
                .w(LENGTH_BOX_WIDTH)
                .flex_none()
        };
        let bar = self.window_bar(cx);
        let line = style::row()
            .w_full()
            .gap(space::S16)
            .items_center()
            .child(control(&before, "Before the fight, in seconds"))
            .child(bar)
            .child(control(&after, "After the death, in seconds"));
        let setting = self.window_setting(cx);
        setting_inputs::setting_over(setting, line, cx)
    }

    fn folder_row(&self, folder: ClipFolder, cx: &Context<Self>) -> Div {
        let (name, id) = match folder {
            ClipFolder::Hlae => ("HLAE folder", "hlae-folder"),
            ClipFolder::Game => ("CS2 folder", "game-folder"),
        };
        let place = self.clips(cx).folder(folder).map(str::to_owned);
        let does = match &place {
            Some(place) => place.clone(),
            None => "Found by itself.".to_owned(),
        };
        let does = if self.folder_picker_failed {
            format!("{does} The folder picker didn't open.")
        } else {
            does
        };
        let change = style::small(style::quiet_button((id, 0usize), "Change"))
            .on_click(cx.listener(move |panel, _, _, cx| panel.pick_folder(folder, cx)));
        let panel = cx.entity();
        let setting = Setting::new(name, does).reset_when(place.is_some(), || {
            reset_button((id, 1usize)).on_click(move |_, _, cx| {
                panel.update(cx, |panel, cx| {
                    panel.change(ClipChange::Folder(folder, None), cx)
                });
            })
        });
        setting_inputs::setting(setting, change, cx)
    }

    fn pick_folder(&mut self, folder: ClipFolder, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Use this folder".into()),
        });
        cx.spawn(async move |panel, cx| {
            let picked = match picked.await {
                Ok(Ok(None)) => return,
                Ok(Ok(Some(folders))) => folders.into_iter().next(),
                Ok(Err(_)) | Err(_) => None,
            };
            let _gone = panel.update(cx, |panel, cx| {
                panel.folder_picker_failed = picked.is_none();
                if let Some(picked) = picked {
                    let place = picked.to_string_lossy().into_owned();
                    panel.change(ClipChange::Folder(folder, Some(place)), cx);
                }
                cx.notify();
            });
        })
        .detach();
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
            .gap(space::ITEM_GAP)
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
        let question = format!("{which} You can record them again.");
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
            .gap(space::ITEM_GAP)
            .items_center()
            .child(delete)
            .child(keep);
        style::setting_row("Disk space", question, control, cx)
    }

    fn recording_group(&self, cx: &Context<Self>) -> Div {
        let said = self
            .said
            .clone()
            .map(|said| style::group_row(cx).child(style::note(said, cx)));
        let idle = self.records_by_itself(cx).then(|| self.idle_row(cx));
        style::settings_group(cx)
            .child(style::setting_row(
                "Recording tools",
                "HLAE and FFmpeg record clips in CS2.".to_owned(),
                self.tools_state(cx),
                cx,
            ))
            .children(said)
            .child(self.by_itself_row(cx))
            .children(idle)
            .child(style::setting_row(
                "Find your clips",
                "Open a match, then Deaths & clips (key 3).".to_owned(),
                div(),
                cx,
            ))
    }
}

impl Render for RecordingPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let window_row = self.window_row(window, cx);
        let recording = self.recording_group(cx);
        let moments = style::settings_group(cx)
            .child(self.moments_row(cx))
            .child(self.killer_row(cx))
            .child(self.most_moments_row(cx))
            .child(window_row);
        let looks = style::settings_group(cx)
            .child(self.frame_rate_row(cx))
            .child(self.stretch_row(cx));
        let places = style::settings_group(cx)
            .child(self.folder_row(ClipFolder::Hlae, cx))
            .child(self.folder_row(ClipFolder::Game, cx))
            .child(self.space_row(cx))
            .child(self.delete_after_row(cx))
            .child(self.keep_at_most_row(cx));
        style::column()
            .w_full()
            .gap(space::S12)
            .child(recording)
            .child(setting_inputs::group_head("What gets clipped", cx))
            .child(moments)
            .child(setting_inputs::group_head("How clips look", cx))
            .child(looks)
            .child(setting_inputs::group_head("Player", cx))
            .child(self.player_group(cx))
            .child(setting_inputs::group_head("Folders and disk", cx))
            .child(places)
    }
}

fn step(name: &'static str, done: bool, cx: &App) -> Div {
    let (mark, color) = if done {
        (Ic::Check, style::good_color(cx))
    } else {
        (Ic::TriangleAlert, style::warn_color(cx))
    };
    style::row()
        .gap(space::LINE_GAP)
        .items_center()
        .child(style::small_icon(mark, color))
        .child(style::note(name, cx))
}

fn clip_window_bar() -> SliderState {
    let at_first = ClipSettings::default();
    SliderState::new()
        .min(-seconds_of(ClipLength::BeforeFight.most_millis()))
        .max(seconds_of(ClipLength::AfterDeath.most_millis()))
        .step(LENGTH_STEP_SECONDS as f32)
        .default_value(bar_value(&at_first))
}

fn bar_value(clips: &ClipSettings) -> SliderValue {
    SliderValue::Range(
        -seconds_of(clips.length(ClipLength::BeforeFight)),
        seconds_of(clips.length(ClipLength::AfterDeath)),
    )
}

fn seconds_of(millis: u32) -> f32 {
    (f64::from(millis) / 1000.0) as f32
}

fn millis_of(seconds: f32) -> u32 {
    (f64::from(seconds.max(0.0)) * 1000.0).round() as u32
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
