use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{
    Language, RULES, SettingsChange, ThresholdOf, Tuning, UNTUNED, Words, threshold_rows, words_in,
};
use csmango_feature_replay::Replay;
use csmango_feature_review::{
    RuleThresholds, ThresholdLine, box_text, rule_thresholds, threshold_step, typed_limit,
    unit_word,
};
use gpui_kit::component::input::{InputEvent, InputState, MaskPattern, NumberInput};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, Focusable as _, IntoElement, ParentElement as _,
    Render, Styled as _, Subscription, Window, div, px,
};

use crate::panels::{FindingsChanged, ReplayPanel};
use crate::setting_inputs::reset_button;
use crate::store_thread::StoreHandle;
use crate::style;
use crate::user_state::UserState;

/// Wide enough to drag a slider in fine steps, narrow enough to keep the
/// value beside it in view.
const SLIDER_WIDTH: f32 = 200.0;
/// Room for "1500 units" typed, with its unit after it.
const VALUE_WIDTH: f32 = 118.0;
/// Room for "default 750 units" under a moved limit's box, and its reset.
const DEFAULT_WIDTH: f32 = 150.0;

pub(crate) struct ThresholdsPanel {
    store: StoreHandle,
    replay: Rc<RefCell<Option<Replay>>>,
    user: Entity<UserState>,
    sliders: Vec<ThresholdSlider>,
    sliders_are_stale: bool,
    /// One box per slider, made at the first draw, which has the window a
    /// text box needs.
    boxes: Vec<Entity<InputState>>,
    words: Words,
    _moved: Vec<Subscription>,
    _typed: Vec<Subscription>,
}

struct ThresholdSlider {
    threshold: ThresholdOf,
    state: Entity<SliderState>,
}

impl ThresholdsPanel {
    pub(crate) fn new(
        replay_panel: &Entity<ReplayPanel>,
        user: Entity<UserState>,
        store: StoreHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let replay = replay_panel.read(cx).shared_replay();
        cx.observe(&user, |_, _, cx| cx.notify()).detach();
        // Each row counts the open match's flags under its limit.
        cx.subscribe(replay_panel, |_, _, _: &FindingsChanged, cx| cx.notify())
            .detach();
        let sliders = make_sliders(cx);
        let moved = sliders
            .iter()
            .map(|slider| {
                let threshold = slider.threshold;
                cx.subscribe(&slider.state, move |panel, _, event: &SliderEvent, cx| {
                    let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                    panel.moved(threshold, value.start(), cx);
                })
            })
            .collect();
        Self {
            store,
            replay,
            user,
            sliders,
            sliders_are_stale: true,
            boxes: Vec::new(),
            words: words_in(Language::English),
            _moved: moved,
            _typed: Vec::new(),
        }
    }

    fn tuning<'a>(&self, cx: &'a App) -> &'a Tuning {
        &self.user.read(cx).settings().thresholds
    }

    fn moved(&mut self, threshold: ThresholdOf, value: f32, cx: &mut Context<Self>) {
        let was = self.tuning(cx).value(threshold.rule, threshold.spec);
        if was.to_bits() == value.to_bits() {
            return;
        }
        self.change(SettingsChange::Threshold { threshold, value }, cx);
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.sliders_are_stale = true;
        self.change(SettingsChange::ResetThresholds, cx);
    }

    fn change(&self, change: SettingsChange, cx: &mut Context<Self>) {
        let store = &self.store;
        self.user
            .update(cx, |user, cx| user.change_settings(change, store, cx));
    }

    fn make_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.boxes.is_empty() {
            return;
        }
        let thresholds: Vec<ThresholdOf> =
            self.sliders.iter().map(|slider| slider.threshold).collect();
        for threshold in thresholds {
            let state = cx.new(|cx| {
                // Typed text is read by `typed_limit`, which takes a comma
                // for a point, as the number mask would not.
                InputState::new(window, cx)
                    .mask_pattern(MaskPattern::None)
                    .step(f64::from(threshold_step(threshold.spec.unit)))
            });
            let typed = cx.subscribe_in(
                &state,
                window,
                move |panel, state, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        let text = state.read(cx).value();
                        if let Some(value) = typed_limit(&text, threshold.spec) {
                            panel.sliders_are_stale = true;
                            panel.moved(threshold, value, cx);
                        }
                    }
                },
            );
            self.boxes.push(state);
            self._typed.push(typed);
        }
    }

    /// A box nobody is typing into shows the limit as it is kept.
    fn show_kept_limits(&self, window: &mut Window, cx: &mut Context<Self>) {
        for (slider, state) in self.sliders.iter().zip(&self.boxes) {
            let spec = slider.threshold.spec;
            let kept = box_text(
                self.tuning(cx).value(slider.threshold.rule, spec),
                spec.unit,
            );
            let typing = state.focus_handle(cx).is_focused(window);
            if !typing && state.read(cx).value() != kept.as_str() {
                state.update(cx, |state, cx| state.set_value(kept, window, cx));
            }
        }
    }

    fn put_sliders_in_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sliders_are_stale {
            return;
        }
        self.sliders_are_stale = false;
        for slider in &self.sliders {
            let value = self
                .tuning(cx)
                .value(slider.threshold.rule, slider.threshold.spec);
            slider
                .state
                .update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }

    fn rule_block(&self, rule: &RuleThresholds, cx: &Context<Self>) -> Div {
        let count = rule.flags_in_match.map(|flags| {
            style::row()
                .gap_1()
                .items_center()
                .child(style::count(flags, cx).text_sm())
                .child(style::note("this match", cx).text_size(style::CAPTION))
        });
        let head = style::row()
            .w_full()
            .items_center()
            .gap_3()
            .child(style::fact_name(rule.title.clone(), cx).flex_1())
            .children(count);
        let lines = rule
            .thresholds
            .iter()
            .map(|line| self.threshold_row(rule.rule, line, cx));
        style::column()
            .w_full()
            .px_5()
            .py_4()
            .gap_3()
            .border_t_1()
            .border_color(style::line_color(cx))
            .child(head)
            .children(lines)
    }

    fn threshold_row(&self, rule: &'static str, line: &ThresholdLine, cx: &Context<Self>) -> Div {
        let place = self.sliders.iter().position(|slider| {
            slider.threshold.rule == rule && slider.threshold.spec.key == line.spec.key
        });
        let slider = place.and_then(|place| self.sliders.get(place));
        let typed = place.and_then(|place| self.boxes.get(place));
        let spec = line.spec;
        let value = typed.map(|state| {
            NumberInput::new(state)
                .small()
                .suffix(style::note(unit_word(spec.unit), cx))
                .accessibility_label(line.meaning.clone())
                .w(px(VALUE_WIDTH))
                .flex_none()
        });
        let after = self.reset_slot(ThresholdOf { rule, spec }, line, place, cx);
        let control = style::row()
            .flex_none()
            .gap_3()
            .items_center()
            .children(slider.map(|slider| {
                div()
                    .w(px(SLIDER_WIDTH))
                    .child(Slider::new(&slider.state).horizontal())
            }))
            .children(value)
            .child(after);
        style::row()
            .w_full()
            .gap_6()
            .items_center()
            .child(style::note(line.meaning.clone(), cx).flex_1().min_w_0())
            .child(control)
    }

    /// The row's reset and its default, once it is moved off it; the slot
    /// keeps its width either way so the sliders line up.
    fn reset_slot(
        &self,
        threshold: ThresholdOf,
        line: &ThresholdLine,
        place: Option<usize>,
        cx: &Context<Self>,
    ) -> Div {
        let spec = threshold.spec;
        let panel = cx.entity();
        let reset = line.moved.then(|| {
            reset_button(("reset-threshold", place.unwrap_or_default())).on_click(
                move |_, _, cx| {
                    panel.update(cx, |panel, cx| {
                        panel.sliders_are_stale = true;
                        panel.moved(threshold, spec.default, cx);
                    });
                },
            )
        });
        let default = line.moved.then(|| {
            style::note(format!("default {}", line.default_text), cx).text_size(style::CAPTION)
        });
        style::row()
            .w(px(DEFAULT_WIDTH))
            .flex_none()
            .gap_2()
            .items_center()
            .children(reset)
            .children(default)
    }

    fn reset_button(&self, cx: &mut Context<Self>) -> Div {
        let button = style::small(style::ghost_button("reset-thresholds", "Reset all"))
            .disabled(self.tuning(cx).is_untuned())
            .on_click(cx.listener(|panel, _, _, cx| panel.reset(cx)));
        style::row().child(button)
    }
}

impl Render for ThresholdsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.make_boxes(window, cx);
        self.put_sliders_in_place(window, cx);
        self.show_kept_limits(window, cx);
        let rules = {
            let replay = self.replay.borrow();
            let findings = replay
                .as_ref()
                .map(|replay| replay.open().findings.as_slice());
            rule_thresholds(self.tuning(cx), findings, &self.words)
        };
        let blocks: Vec<Div> = rules.iter().map(|rule| self.rule_block(rule, cx)).collect();
        let head = style::row()
            .w_full()
            .gap_4()
            .items_center()
            .justify_between()
            .child(style::note(
                "Updates this match now, others when you leave.",
                cx,
            ))
            .child(self.reset_button(cx));
        style::column()
            .w_full()
            .gap_3()
            .child(head)
            .child(style::settings_group(cx).children(blocks))
    }
}

/// One slider for every limit of every rule, at its default until the
/// kept settings move it.
fn make_sliders(cx: &mut Context<ThresholdsPanel>) -> Vec<ThresholdSlider> {
    threshold_rows(RULES, &UNTUNED)
        .into_iter()
        .map(|row| ThresholdSlider {
            threshold: ThresholdOf {
                rule: row.rule,
                spec: row.spec,
            },
            state: cx.new(|_| {
                SliderState::new()
                    .min(row.spec.min)
                    .max(row.spec.max)
                    .step(threshold_step(row.spec.unit))
                    .default_value(row.spec.default)
            }),
        })
        .collect()
}
