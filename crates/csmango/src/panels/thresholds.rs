use std::cell::RefCell;
use std::rc::Rc;

use csmango_engine::{
    Distances, Language, PRESETS, Preset, RULES, ReviewChange, RuleWeight, SettingsChange,
    ThresholdOf, Tuning, UNTUNED, Words, threshold_rows, words_in,
};
use csmango_feature_replay::Replay;
use csmango_feature_review::{
    RuleThresholds, ThresholdLine, ThresholdsAsked, box_step, box_text, raises_flags,
    rule_thresholds, threshold_step, typed_limit, unit_word,
};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{InputEvent, InputState, MaskPattern, NumberInput};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, Focusable as _, IntoElement, ParentElement as _,
    Render, Stateful, Styled as _, Subscription, Window, div, px,
};

use crate::panels::review_options::review_options;
use crate::panels::{FindingsChanged, ReplayPanel};
use crate::setting_inputs::{Choice, choice, reset_button, segmented};
use crate::space;
use crate::store_thread::StoreHandle;
use crate::style;
use crate::style::TypeScale as _;
use crate::user_state::UserState;

/// Wide enough to drag a slider in fine steps, narrow enough to keep the
/// value beside it in view.
const SLIDER_WIDTH: f32 = 200.0;
/// Room for "1500 units" typed, with its unit after it.
const VALUE_WIDTH: f32 = 120.0;
/// Room for "default 750 units" under a moved limit's box, and its reset.
const DEFAULT_WIDTH: f32 = 152.0;

pub(crate) struct ThresholdsPanel {
    store: StoreHandle,
    replay: Rc<RefCell<Option<Replay>>>,
    user: Entity<UserState>,
    sliders: Vec<ThresholdSlider>,
    sliders_are_stale: bool,
    /// One box per slider, made at the first draw, which has the window a
    /// text box needs.
    boxes: Vec<Entity<InputState>>,
    /// What the boxes were made to show distances in: their step follows.
    boxes_in: Distances,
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
            boxes_in: Distances::GameUnits,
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

    fn distances(&self, cx: &App) -> Distances {
        self.user.read(cx).settings().review.distances
    }

    fn make_boxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let distances = self.distances(cx);
        if !self.boxes.is_empty() && self.boxes_in == distances {
            return;
        }
        self.boxes.clear();
        self._typed.clear();
        self.boxes_in = distances;
        let thresholds: Vec<ThresholdOf> =
            self.sliders.iter().map(|slider| slider.threshold).collect();
        for threshold in thresholds {
            let state = cx.new(|cx| {
                // Typed text is read by `typed_limit`, which takes a comma
                // for a point, as the number mask would not.
                InputState::new(window, cx)
                    .mask_pattern(MaskPattern::None)
                    .step(f64::from(box_step(threshold.spec.unit, distances)))
            });
            let typed = cx.subscribe_in(
                &state,
                window,
                move |panel, state, event: &InputEvent, _, cx| {
                    if let InputEvent::Change = event {
                        let text = state.read(cx).value();
                        if let Some(value) = typed_limit(&text, threshold.spec, distances) {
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
                self.boxes_in,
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
        let count = rule.flags_in_match.filter(|_| rule.on).map(|flags| {
            style::row()
                .gap(space::LINE_GAP)
                .items_center()
                .child(style::count(flags, cx).small_text())
                .child(style::note("this match", cx).caption_text())
        });
        let flags = raises_flags(rule.rule);
        let head = style::row()
            .w_full()
            .items_center()
            .gap(space::S12)
            .child(style::fact_name(rule.title.clone(), cx).flex_1())
            .children(count)
            .children((flags && rule.on).then(|| self.weight_pick(rule.rule, cx)))
            .children(flags.then(|| self.rule_switch(rule, cx)));
        // A rule turned off folds its limits away: they change nothing.
        let lines = rule
            .thresholds
            .iter()
            .filter(|_| rule.on)
            .map(|line| self.threshold_row(rule.rule, line, cx));
        style::column()
            .w_full()
            .px(space::INSET)
            .py(space::S16)
            .gap(space::S12)
            .border_t_1()
            .border_color(style::line_color(cx))
            .child(head)
            .children(lines)
    }

    fn rule_switch(&self, rule: &RuleThresholds, cx: &Context<Self>) -> Switch {
        let (key, on) = (rule.rule, rule.on);
        let panel = cx.entity();
        Switch::new(("rule-on", rule_place(key)))
            .checked(on)
            .on_click(move |on, _, cx| {
                let on = *on;
                panel.update(cx, |panel, cx| {
                    panel.change(SettingsChange::RuleOn { rule: key, on }, cx);
                });
            })
    }

    /// How much the rule's flags count in the costliest-first order.
    fn weight_pick(&self, rule: &'static str, cx: &Context<Self>) -> Stateful<Div> {
        let picked = self.user.read(cx).settings().review.weight(rule);
        let choices = vec![
            choice(RuleWeight::Low, "Low"),
            choice(RuleWeight::Normal, "Normal"),
            choice(RuleWeight::High, "High"),
        ];
        let panel = cx.entity();
        let pick = move |weight, cx: &mut App| {
            panel.update(cx, |panel, cx| {
                let change = ReviewChange::Weight { rule, weight };
                panel.change(SettingsChange::Review(change), cx);
            });
        };
        segmented(("rule-weight", rule_place(rule)), choices, picked, pick, cx)
    }

    fn preset_pick(&self, cx: &Context<Self>) -> Stateful<Div> {
        let picked = self.tuning(cx).preset(RULES);
        let choices: Vec<Choice<Option<Preset>>> = PRESETS
            .into_iter()
            .map(|preset| choice(Some(preset), preset_name(preset)))
            .chain([choice(None, "Custom")])
            .collect();
        let panel = cx.entity();
        let pick = move |preset: Option<Preset>, cx: &mut App| {
            let Some(preset) = preset else {
                return;
            };
            panel.update(cx, |panel, cx| {
                panel.sliders_are_stale = true;
                panel.change(SettingsChange::Preset(preset), cx);
            });
        };
        segmented("rule-preset", choices, picked, pick, cx)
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
                .h(space::CONTROL)
                .suffix(style::note(unit_word(spec.unit, self.boxes_in), cx))
                .accessibility_label(line.meaning.clone())
                .w(px(VALUE_WIDTH))
                .flex_none()
        });
        let after = self.reset_slot(ThresholdOf { rule, spec }, line, place, cx);
        let control = style::row()
            .flex_none()
            .gap(space::S12)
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
            .gap(space::SECTION_GAP)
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
        let default = line
            .moved
            .then(|| style::note(format!("default {}", line.default_text), cx).caption_text());
        style::row()
            .w(px(DEFAULT_WIDTH))
            .flex_none()
            .gap(space::ITEM_GAP)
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
            rule_thresholds(&ThresholdsAsked {
                tuning: self.tuning(cx),
                findings,
                words: &self.words,
                distances: self.distances(cx),
            })
        };
        let blocks: Vec<Div> = rules.iter().map(|rule| self.rule_block(rule, cx)).collect();
        let head = style::row()
            .w_full()
            .gap(space::S16)
            .items_center()
            .justify_between()
            .child(style::note(
                "Updates this match now, others when you leave.",
                cx,
            ))
            .child(
                style::row()
                    .gap(space::ITEM_GAP)
                    .items_center()
                    .child(self.preset_pick(cx))
                    .child(self.reset_button(cx)),
            );
        style::column()
            .w_full()
            .gap(space::S12)
            .child(head)
            .child(style::settings_group(cx).children(blocks))
            .child(review_options(&self.user, &self.store, cx))
    }
}

pub(crate) fn preset_name(preset: Preset) -> &'static str {
    match preset {
        Preset::Relaxed => "Relaxed",
        Preset::Standard => "Standard",
        Preset::Strict => "Strict",
    }
}

/// Where the rule stands in the list, which tells its controls apart.
fn rule_place(rule: &str) -> usize {
    RULES
        .iter()
        .position(|known| known.spec().key == rule)
        .unwrap_or_default()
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
