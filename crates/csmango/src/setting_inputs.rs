//! What a row of Settings is made of: its name, its line, its tip, the mark
//! and the reset of a setting moved off its default, and the inputs that
//! pick a value.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _};
use gpui_kit::{
    App, Div, ElementId, Global, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    SharedString, Stateful, Styled as _, div, px,
};

use crate::space;
use crate::style::{self, Ic};

/// The changed mark: small enough to sit beside a name without moving it.
const CHANGED_DOT: Pixels = px(6.);
/// A row whose name matches the search is lit this much in the accent, a
/// different colour from the trays of its controls.
const FOUND_TINT: f32 = 0.10;
/// The tray of a segmented choice shows this much around its buttons.
const SEGMENT_INSET: Pixels = px(2.);
/// A row under a main switch starts this far in, so it reads as part of it.
const SUB_SETTING_INDENT: Pixels = px(24.);

pub(crate) struct Setting {
    pub(crate) name: &'static str,
    pub(crate) does: SharedString,
    pub(crate) tip: Option<SharedString>,
    /// Shown, with the changed mark, while the setting is off its default.
    pub(crate) reset: Option<Button>,
}

impl Setting {
    pub(crate) fn new(name: &'static str, does: impl Into<SharedString>) -> Self {
        Self {
            name,
            does: does.into(),
            tip: None,
            reset: None,
        }
    }

    pub(crate) fn tip(self, tip: impl Into<SharedString>) -> Self {
        Self {
            tip: Some(tip.into()),
            ..self
        }
    }

    pub(crate) fn reset_when(self, changed: bool, reset: impl FnOnce() -> Button) -> Self {
        Self {
            reset: changed.then(reset),
            ..self
        }
    }
}

/// What is typed in Find a setting, so the rows it names stand out.
#[derive(Default)]
pub(crate) struct SettingFound {
    query: String,
}

impl Global for SettingFound {}

pub(crate) fn show_setting_found(query: &str, cx: &mut App) {
    cx.set_global(SettingFound {
        query: query.trim().to_lowercase(),
    });
}

fn is_found(name: &str, cx: &App) -> bool {
    cx.try_global::<SettingFound>()
        .is_some_and(|found| !found.query.is_empty() && name.to_lowercase().contains(&found.query))
}

pub(crate) fn setting(setting: Setting, control: impl IntoElement, cx: &App) -> Div {
    let (row, words, reset) = parts_of(setting, cx);
    let controls = style::row()
        .flex_none()
        .gap(space::ITEM_GAP)
        .items_center()
        .children(reset)
        .child(control);
    row.justify_between().child(words).child(controls)
}

/// A setting whose input is too wide to sit beside its name: the input
/// goes under it, across the row.
pub(crate) fn setting_over(setting: Setting, control: impl IntoElement, cx: &App) -> Div {
    let (row, words, reset) = parts_of(setting, cx);
    let head = style::row()
        .w_full()
        .gap(space::ITEM_GAP)
        .items_center()
        .justify_between()
        .child(words)
        .children(reset);
    row.flex_col()
        .items_start()
        .gap(space::S12)
        .child(head)
        .child(control)
}

fn parts_of(setting: Setting, cx: &App) -> (Div, Div, Option<Button>) {
    let Setting {
        name,
        does,
        tip,
        reset,
    } = setting;
    let changed = reset.is_some().then(|| changed_dot(cx));
    let head = style::row()
        .gap(space::S6)
        .items_center()
        .child(style::fact_name(name, cx))
        .children(tip.map(|tip| style::info_mark(name, tip, cx)))
        .children(changed);
    let words = style::column()
        .flex_1()
        .min_w_0()
        .gap(space::LINE_GAP)
        .child(head)
        .children((!does.is_empty()).then(|| style::note(does, cx)));
    let row = style::group_row(cx);
    let row = if is_found(name, cx) {
        row.bg(style::this_color(cx).opacity(FOUND_TINT))
    } else {
        row
    };
    (row, words, reset)
}

/// A row that only matters while the main switch above it is on.
pub(crate) fn sub_setting(row: Div) -> Div {
    row.pl(SUB_SETTING_INDENT)
}

fn changed_dot(cx: &App) -> Div {
    div()
        .size(CHANGED_DOT)
        .flex_none()
        .rounded_full()
        .bg(style::this_color(cx))
}

pub(crate) fn reset_button(id: impl Into<ElementId>) -> Button {
    style::small_icon_button(id, Ic::RotateCcw, "Back to the default")
}

/// One choice among a few, all in view.
pub(crate) struct Choice<T> {
    pub(crate) value: T,
    pub(crate) label: SharedString,
}

pub(crate) fn choice<T>(value: T, label: impl Into<SharedString>) -> Choice<T> {
    Choice {
        value,
        label: label.into(),
    }
}

/// Up to five choices side by side, the picked one raised.
pub(crate) fn segmented<T: Copy + PartialEq + 'static>(
    id: impl Into<ElementId>,
    choices: Vec<Choice<T>>,
    picked: T,
    pick: impl Fn(T, &mut App) + 'static,
    cx: &App,
) -> Stateful<Div> {
    let pick = Rc::new(pick);
    let raised = cx.theme().background;
    let buttons = choices.into_iter().enumerate().map(|(place, choice)| {
        let (pick, value, on) = (pick.clone(), choice.value, choice.value == picked);
        // Named within the tray, which has the id.
        let button = Button::new(place)
            .ghost()
            .small()
            .label(choice.label)
            .selected(on)
            .on_click(move |_, _, cx| pick(value, cx));
        if on {
            button.bg(raised).shadow_xs()
        } else {
            button
        }
    });
    style::row()
        .id(id)
        .flex_none()
        .p(SEGMENT_INSET)
        .gap(SEGMENT_INSET)
        .rounded(cx.theme().radius)
        .bg(style::tint_color(cx))
        .children(buttons)
}

/// More choices than fit side by side: a button that names the picked one
/// and opens the list.
pub(crate) fn pick_menu<T, F>(
    id: &'static str,
    choices: Vec<Choice<T>>,
    picked: T,
    pick: F,
) -> impl IntoElement + use<T, F>
where
    T: Copy + PartialEq + 'static,
    F: Fn(T, &mut App) + Clone + 'static,
{
    let shown = choices
        .iter()
        .find(|choice| choice.value == picked)
        .map_or_else(
            || SharedString::from("Pick one"),
            |choice| choice.label.clone(),
        );
    Button::new(id)
        .outline()
        .small()
        .label(shown)
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            choices.iter().fold(menu, |menu, choice| {
                let (pick, value) = (pick.clone(), choice.value);
                let item = PopupMenuItem::new(choice.label.clone())
                    .checked(value == picked)
                    .on_click(move |_, _, cx| pick(value, cx));
                menu.item(item)
            })
        })
}

/// A box to tick for each of a few things that can each be on.
pub(crate) struct Tick {
    pub(crate) id: ElementId,
    pub(crate) label: SharedString,
    pub(crate) on: bool,
    /// How many of them the open match has, said beside the label.
    pub(crate) count: Option<usize>,
}

pub(crate) fn ticks(
    ticks: Vec<Tick>,
    turn: impl Fn(usize, bool, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    let boxes = ticks.into_iter().enumerate().map(|(place, tick)| {
        let turn = turn.clone();
        let count = tick
            .count
            .map(|count| style::note(count.to_string(), cx).text_size(style::CAPTION));
        style::row()
            .gap(space::ITEM_GAP)
            .items_center()
            .child(
                Checkbox::new(tick.id)
                    .label(tick.label)
                    .checked(tick.on)
                    .on_click(move |on, _, cx| turn(place, *on, cx)),
            )
            .children(count)
    });
    style::column()
        .gap(space::ITEM_GAP)
        .items_start()
        .children(boxes)
}

/// A small label over a group of settings within a section.
pub(crate) fn group_head(text: &'static str, cx: &App) -> Div {
    style::group_label(text, cx).pt(space::S8)
}

pub(crate) fn caption(text: &'static str, cx: &App) -> Div {
    style::note(text, cx).text_size(style::CAPTION)
}

/// A Paste button that hands on the text the clipboard holds, for keys
/// that are long and only ever copied from a web page.
pub(crate) fn paste_button(
    id: impl Into<ElementId>,
    paste: impl Fn(String, &mut App) + 'static,
) -> Button {
    style::small(style::quiet_button(id, "Paste")).on_click(move |_, _, cx| {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            paste(text, cx);
        }
    })
}
