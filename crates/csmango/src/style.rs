//! The one place that names GPUI Kit's widgets, themes and colours. Panels
//! ask for "a heading" or "the T side's colour" here, so the look of the app
//! is changed in this file and nowhere else.

use csmango_engine::{GrenadeKind, Side};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, ThemeRegistry, h_flex, v_flex};
use gpui_kit::{
    App, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, ParentElement as _,
    SharedString, Stateful, Styled as _, Window, div, px, rgb,
};

pub(crate) mod dock {
    pub(crate) use gpui_kit::component::dock::{
        BasePanel, DockArea, DockLayout, DockPlacement, DockSkin, Panel, PanelEvent, panel_handle,
    };
}

const MANGO_CREAM: &str = include_str!("../themes/csmango-warm-cream.json");
const MANGO_NIGHT: &str = include_str!("../themes/csmango-warm-night.json");
const LIGHT_THEME: &str = "Mango Cream";
const DARK_THEME: &str = "Mango Night";

const HEADING_FONT: &str = "Bricolage Grotesque";

// "This duel" orange and "your usual" blue from the palette: the two colours
// measured to stay apart from each other and from both backgrounds.
const T_ON_CREAM: u32 = 0x00e0_6d00;
const T_ON_NIGHT: u32 = 0x00e1_7f20;
const CT_ON_CREAM: u32 = 0x0020_6ea6;
const CT_ON_NIGHT: u32 = 0x004b_99d7;
const GOOD_ON_CREAM: u32 = 0x0014_764a;
const GOOD_ON_NIGHT: u32 = 0x0057_bc80;
const WARN_ON_CREAM: u32 = 0x008f_5d04;
const WARN_ON_NIGHT: u32 = 0x00e4_b750;
// A flagged moment is violet: the one hue left that is neither side's,
// nor the bomb's red, nor the green and amber of good and warn.
const FLAG_ON_CREAM: u32 = 0x007b_3fa8;
const FLAG_ON_NIGHT: u32 = 0x00b9_8ee6;

// What a grenade does where it lands, and the bomb, as flat colours that
// read on both themes and over any radar image: grey smoke, orange-red
// fire, pale yellow flash, dark red explosion, and the red the game's own
// radar gives the bomb.
const SMOKE: u32 = 0x009a_a0a6;
const FIRE: u32 = 0x00e2_531f;
const FLASH: u32 = 0x00f7_e27a;
const EXPLOSION: u32 = 0x00c0_392b;
const DECOY: u32 = 0x007a_7a7a;
const BOMB: u32 = 0x00d7_2638;

/// A panel that lies over the radar lets a little of it show through.
const OVERLAY_OPACITY: f32 = 0.85;

/// Mango Cream by day and Mango Night by night, following the system.
pub(crate) fn install_themes(cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    for theme_file in [MANGO_CREAM, MANGO_NIGHT] {
        registry
            .load_themes_from_str(theme_file)
            .expect("the theme files built into the app parse");
    }
    let themes = registry.themes();
    let light = themes.get(LIGHT_THEME).cloned();
    let dark = themes.get(DARK_THEME).cloned();
    Theme::update(cx, |theme| {
        theme.light_theme = light.expect("the light theme file names Mango Cream");
        theme.dark_theme = dark.expect("the dark theme file names Mango Night");
    });
    Theme::sync_system_appearance(None, cx);
}

pub(crate) fn follow_system_theme(window: &mut Window, cx: &mut App) {
    Theme::sync_system_appearance(Some(window), cx);
}

pub(crate) fn switch_theme(cx: &mut App) {
    let other = if cx.theme().is_dark() {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(other, None, cx);
}

/// The label for the button that switches to the other theme.
pub(crate) fn other_theme_name(cx: &App) -> &'static str {
    if cx.theme().is_dark() {
        LIGHT_THEME
    } else {
        DARK_THEME
    }
}

fn by_theme(on_cream: u32, on_night: u32, cx: &App) -> Hsla {
    let hex = if cx.theme().is_dark() {
        on_night
    } else {
        on_cream
    };
    rgb(hex).into()
}

pub(crate) fn side_color(side: Side, cx: &App) -> Hsla {
    match side {
        Side::T => by_theme(T_ON_CREAM, T_ON_NIGHT, cx),
        Side::Ct => by_theme(CT_ON_CREAM, CT_ON_NIGHT, cx),
    }
}

pub(crate) fn grenade_color(kind: GrenadeKind) -> Hsla {
    let hex = match kind {
        GrenadeKind::Smoke => SMOKE,
        GrenadeKind::Fire => FIRE,
        GrenadeKind::Flash => FLASH,
        GrenadeKind::He => EXPLOSION,
        GrenadeKind::Decoy => DECOY,
    };
    rgb(hex).into()
}

pub(crate) fn bomb_color() -> Hsla {
    rgb(BOMB).into()
}

/// A moment a rule flagged, on the timeline and in the queue.
pub(crate) fn flag_color(cx: &App) -> Hsla {
    by_theme(FLAG_ON_CREAM, FLAG_ON_NIGHT, cx)
}

/// What is said quietly beside the thing it belongs to.
pub(crate) fn quiet_color(cx: &App) -> Hsla {
    cx.theme().muted_foreground
}

/// The background of a list that lies over the radar.
pub(crate) fn overlay_color(cx: &App) -> Hsla {
    cx.theme().background.opacity(OVERLAY_OPACITY)
}

pub(crate) fn good_color(cx: &App) -> Hsla {
    by_theme(GOOD_ON_CREAM, GOOD_ON_NIGHT, cx)
}

pub(crate) fn warn_color(cx: &App) -> Hsla {
    by_theme(WARN_ON_CREAM, WARN_ON_NIGHT, cx)
}

/// The window's own background, behind every panel.
pub(crate) fn background_color(cx: &App) -> Hsla {
    cx.theme().background
}

pub(crate) fn line_color(cx: &App) -> Hsla {
    cx.theme().border
}

/// The ring around a player dot, so a dot stays readable on any map colour.
pub(crate) fn dot_outline_color(cx: &App) -> Hsla {
    cx.theme().background
}

/// One filled button a screen: the thing to do next.
pub(crate) fn main_button(id: &'static str, label: impl Into<SharedString>) -> Button {
    Button::new(id).primary().label(label)
}

pub(crate) fn quiet_button(id: &'static str, label: impl Into<SharedString>) -> Button {
    Button::new(id).outline().label(label)
}

pub(crate) fn top_bar(cx: &App) -> Div {
    h_flex()
        .w_full()
        .px_4()
        .py_2()
        .gap_3()
        .items_center()
        .bg(cx.theme().background)
        .border_b_1()
        .border_color(cx.theme().border)
}

pub(crate) fn app_name(cx: &App) -> Div {
    div()
        .font_family(HEADING_FONT)
        .font_weight(FontWeight::BOLD)
        .text_xl()
        .text_color(cx.theme().foreground)
        .child("CsMango")
}

pub(crate) fn column() -> Div {
    v_flex()
}

pub(crate) fn row() -> Div {
    h_flex()
}

pub(crate) fn panel_body(cx: &App) -> Div {
    v_flex()
        .size_full()
        .p_4()
        .gap_2()
        .bg(cx.theme().background)
        .text_color(cx.theme().foreground)
}

pub(crate) fn heading(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .pt_2()
        .font_family(HEADING_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

pub(crate) fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(crate) fn fact_name(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().foreground)
        .child(text.into())
}

pub(crate) fn fact_value(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A row of a list that can be clicked: a name on the left, a value on the
/// right, and a tint under the pointer.
pub(crate) fn list_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let under_pointer = cx.theme().muted;
    h_flex()
        .id(id)
        .w_full()
        .px_2()
        .py_1()
        .gap_4()
        .justify_between()
        .rounded_md()
        .cursor_pointer()
        .hover(move |row| row.bg(under_pointer))
}

/// A row of the review queue: what was flagged over whom and when, with
/// the flag's colour down its left edge. The selected row stays tinted.
pub(crate) fn flag_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    let tint = cx.theme().muted;
    let row = v_flex()
        .id(id)
        .w_full()
        .px_2()
        .py_1()
        .border_l_4()
        .border_color(flag_color(cx))
        .rounded_md()
        .cursor_pointer()
        .hover(move |row| row.bg(tint));
    if selected { row.bg(tint) } else { row }
}

/// The sentences behind the selected flag, set in under its row.
pub(crate) fn evidence(sentences: Vec<String>, cx: &App) -> Div {
    let block = v_flex().w_full().pl_4().pr_2().pb_2().gap_1();
    sentences
        .into_iter()
        .fold(block, |block, sentence| block.child(note(sentence, cx)))
}

/// A name on the left and its value on the right.
pub(crate) fn fact(name: &'static str, value: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .gap_4()
        .child(div().text_color(cx.theme().muted_foreground).child(name))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().foreground)
                .child(value.into()),
        )
}

/// A short status in the colour that carries its meaning, with the words
/// saying the same thing for anyone who cannot tell the colours apart.
pub(crate) fn status(text: impl Into<SharedString>, color: Hsla) -> Div {
    h_flex()
        .gap_2()
        .items_center()
        .child(div().size(px(10.)).rounded_full().bg(color))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(text.into()),
        )
}
