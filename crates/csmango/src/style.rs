//! The one place that names GPUI Kit's widgets, themes and colours. Panels
//! ask for "a heading" or "the T side's colour" here, so the look of the app
//! is changed in this file and nowhere else.

use std::borrow::Cow;

use csmango_engine::{GrenadeKind, Side};
pub(crate) use gpui_kit::assets::IconName as Ic;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, Theme, ThemeMode, ThemeRegistry, h_flex, v_flex,
};
use gpui_kit::{
    App, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Stateful, Styled as _, Window, div, px, rgb,
};

const MANGO_CREAM: &str = include_str!("../themes/csmango-warm-cream.json");
const MANGO_NIGHT: &str = include_str!("../themes/csmango-warm-night.json");
const LIGHT_THEME: &str = "Mango Cream";
const DARK_THEME: &str = "Mango Night";

const HEADING_FONT: &str = "Bricolage Grotesque";

/// DM Sans for text, Bricolage Grotesque for headings and IBM Plex Mono for
/// numbers that line up, each in the weights the app sets.
const FONT_FILES: [&[u8]; 9] = [
    include_bytes!("../fonts/DMSans-Regular.ttf"),
    include_bytes!("../fonts/DMSans-Medium.ttf"),
    include_bytes!("../fonts/DMSans-SemiBold.ttf"),
    include_bytes!("../fonts/DMSans-Bold.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-Regular.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-Medium.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-SemiBold.ttf"),
    include_bytes!("../fonts/BricolageGrotesque-Bold.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Regular.ttf"),
];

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

// The map's stage is dark in both themes: the radar art is dark, and a
// dark ground makes it the one thing the eye goes to. These are Mango
// Night's background, raised surface, text, quiet text and line.
const STAGE: u32 = 0x0017_120d;
const STAGE_RAISED: u32 = 0x0020_1b15;
const STAGE_TEXT: u32 = 0x00f2_e5da;
const STAGE_QUIET: u32 = 0x00b0_a295;
const STAGE_LINE: u32 = 0x0033_2c26;
/// A list or a name over the stage lets the map show through a little.
const STAGE_OVERLAY_OPACITY: f32 = 0.72;
/// The two sides on the dark stage: Mango Night's own, in both themes.
const T_ON_STAGE: u32 = T_ON_NIGHT;
const CT_ON_STAGE: u32 = CT_ON_NIGHT;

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

/// The look's own typefaces travel with the program, so headings, text and
/// numbers keep their voices on a PC that has none of them installed.
pub(crate) fn install_fonts(cx: &mut App) {
    let fonts = FONT_FILES.iter().map(|file| Cow::Borrowed(*file)).collect();
    cx.text_system()
        .add_fonts(fonts)
        .expect("the font files built into the app load");
}

/// Which of the two themes the window wears.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThemeChoice {
    /// Mango Cream by day and Mango Night by night, as the system says.
    System,
    Cream,
    Night,
}

pub(crate) fn theme_choice_name(choice: ThemeChoice) -> &'static str {
    match choice {
        ThemeChoice::System => "Match the system",
        ThemeChoice::Cream => LIGHT_THEME,
        ThemeChoice::Night => DARK_THEME,
    }
}

/// Wears the chosen theme now. The window calls this again when the system
/// changes its appearance, which only the first choice follows.
pub(crate) fn show_theme(choice: ThemeChoice, window: &mut Window, cx: &mut App) {
    match choice {
        ThemeChoice::System => Theme::sync_system_appearance(Some(window), cx),
        ThemeChoice::Cream => Theme::change(ThemeMode::Light, Some(window), cx),
        ThemeChoice::Night => Theme::change(ThemeMode::Dark, Some(window), cx),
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

/// A lost match.
pub(crate) fn loss_color(cx: &App) -> Hsla {
    cx.theme().danger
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

pub(crate) fn quiet_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).outline().label(label)
}

/// One of a few choices side by side, the one in use outlined.
pub(crate) fn choice_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    chosen: bool,
) -> Button {
    let button = if chosen {
        quiet_button(id, label)
    } else {
        ghost_button(id, label)
    };
    small(button)
}

/// The app's mark: a crosshair on the look's one loud colour.
pub(crate) fn app_mark(cx: &App) -> Div {
    div()
        .size_7()
        .flex_none()
        .rounded(cx.theme().radius)
        .bg(cx.theme().primary)
        .flex()
        .items_center()
        .justify_center()
        .child(icon(Ic::Crosshair, cx.theme().primary_foreground).size_4())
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

/// A row of a list that can be clicked. It has no line around it: the
/// tint under the pointer is what says it can be picked.
pub(crate) fn list_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let under_pointer = cx.theme().sidebar_accent;
    h_flex()
        .id(id)
        .w_full()
        .flex_none()
        .px_4()
        .py_2()
        .gap_3()
        .items_center()
        .rounded(cx.theme().radius_lg)
        .cursor_pointer()
        .hover(move |row| row.bg(under_pointer))
}

/// What the app has to say about the thing above it, once, where it applies.
pub(crate) fn said_note(said: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .mx_4()
        .px_3()
        .py_2()
        .rounded(cx.theme().radius)
        .bg(cx.theme().sidebar_accent)
        .child(note(said, cx))
}

/// A setting's name and what it does on the left, its control on the right.
pub(crate) fn setting_row(
    name: &'static str,
    does: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    row()
        .w_full()
        .gap_4()
        .items_center()
        .justify_between()
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(fact_name(name, cx))
                .child(note(does, cx)),
        )
        .child(control)
}

/// A name on the left and its value on the right.
pub(crate) fn fact(name: impl Into<SharedString>, value: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .w_full()
        .justify_between()
        .gap_4()
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(name.into()),
        )
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().foreground)
                .child(value.into()),
        )
}

/// What looks like a search field and opens the palette when clicked.
pub(crate) fn search_box(
    id: &'static str,
    key: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .w_full()
        .h_8()
        .px_2()
        .gap_2()
        .items_center()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().input)
        .bg(cx.theme().group_box)
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .cursor_pointer()
        .child(icon(Ic::Search, cx.theme().muted_foreground).size_4())
        .child(div().flex_1().child("Search"))
        .child(key_cap(key))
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

/// The surface the thing under review sits on: the one raised area a screen has.
pub(crate) fn surface(cx: &App) -> Div {
    div()
        .bg(cx.theme().group_box)
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
}

/// The dark ground the map is played on, in both themes. In Mango Night
/// the window is as dark as the stage, so the stage keeps a line of its
/// own around it.
pub(crate) fn stage(cx: &App) -> Div {
    div()
        .bg(stage_color())
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(stage_line_color())
        .text_color(stage_text_color())
}

pub(crate) fn stage_color() -> Hsla {
    rgb(STAGE).into()
}

pub(crate) fn stage_raised_color() -> Hsla {
    rgb(STAGE_RAISED).into()
}

pub(crate) fn stage_text_color() -> Hsla {
    rgb(STAGE_TEXT).into()
}

pub(crate) fn stage_quiet_color() -> Hsla {
    rgb(STAGE_QUIET).into()
}

pub(crate) fn stage_line_color() -> Hsla {
    rgb(STAGE_LINE).into()
}

/// What lies over the map: a kill feed line, a roster, a name.
pub(crate) fn stage_overlay_color() -> Hsla {
    stage_color().opacity(STAGE_OVERLAY_OPACITY)
}

/// A side's colour on the dark stage.
pub(crate) fn stage_side_color(side: Side) -> Hsla {
    match side {
        Side::T => rgb(T_ON_STAGE).into(),
        Side::Ct => rgb(CT_ON_STAGE).into(),
    }
}

/// A small capital label over a group: "UNTRADED DEATHS", "OPEN MATCH".
pub(crate) fn group_label(text: impl Into<SharedString>, cx: &App) -> Div {
    let text: SharedString = text.into();
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(SharedString::from(text.to_uppercase()))
}

/// A match's score in fixed-width digits, the winner's number in full
/// colour and the other's quiet: "13 : 0" never reads "13 : O".
pub(crate) fn score(won: u16, lost: u16, cx: &App) -> Div {
    let (first, second) = if won >= lost {
        (cx.theme().foreground, cx.theme().muted_foreground)
    } else {
        (cx.theme().muted_foreground, cx.theme().foreground)
    };
    h_flex()
        .flex_none()
        .gap_1()
        .font_family(cx.theme().mono_font_family.clone())
        .child(div().text_color(first).child(won.to_string()))
        .child(div().text_color(cx.theme().muted_foreground).child(":"))
        .child(div().text_color(second).child(lost.to_string()))
}

/// A measure's number in fixed-width digits, its unit after it in quieter
/// type: "777 u" reads as a measure, not as two words.
pub(crate) fn measure(value: &str, cx: &App) -> Div {
    let (number, unit) = value.split_once(' ').unwrap_or((value, ""));
    h_flex()
        .gap_1()
        .items_baseline()
        .child(
            digits(number.to_owned(), cx)
                .font_weight(FontWeight::MEDIUM)
                .text_sm(),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(unit.to_owned()),
        )
}

/// A number in a row of numbers: fixed-width digits, in the text's colour.
pub(crate) fn digits(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(cx.theme().mono_font_family.clone())
        .text_color(cx.theme().foreground)
        .child(text.into())
}

pub(crate) fn tint_color(cx: &App) -> Hsla {
    cx.theme().sidebar_accent
}

pub(crate) fn text_color(cx: &App) -> Hsla {
    cx.theme().foreground
}

/// A screen's own title.
pub(crate) fn title(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(HEADING_FONT)
        .font_weight(FontWeight::BOLD)
        .text_size(px(26.))
        .text_color(cx.theme().foreground)
        .child(text.into())
}

/// The title of the thing a panel is about.
pub(crate) fn subtitle(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(HEADING_FONT)
        .font_weight(FontWeight::BOLD)
        .text_size(px(20.))
        .line_height(px(26.))
        .text_color(cx.theme().foreground)
        .child(text.into())
}

/// A number that has to line up or be read while it changes.
pub(crate) fn mono(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(cx.theme().mono_font_family.clone())
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

pub(crate) fn icon(name: Ic, color: Hsla) -> Icon {
    Icon::new(name).text_color(color)
}

/// A control that is only its icon; its name is in its tooltip.
pub(crate) fn icon_button(id: &'static str, name: Ic, tip: &'static str) -> Button {
    Button::new(id).ghost().icon(name).tooltip(tip)
}

/// A control that steps back until it is wanted: words, no outline.
pub(crate) fn ghost_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id).ghost().label(label)
}

pub(crate) fn small(button: Button) -> Button {
    button.small()
}

/// A key and what it does, for the one line of hints a screen has.
pub(crate) fn key_hint(key: &'static str, does: &'static str, cx: &App) -> Div {
    h_flex()
        .gap_1()
        .items_center()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(Kbd::label(key).outline())
        .child(does)
}

/// One key as a small cap, for the palette and the sheet of keys.
pub(crate) fn key_cap(key: impl Into<SharedString>) -> Kbd {
    Kbd::label(key).outline()
}

/// How many things a sidebar entry leads to, said quietly beside it.
pub(crate) fn count(count: usize, cx: &App) -> Div {
    div()
        .font_family(cx.theme().mono_font_family.clone())
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(count.to_string())
}

/// A panel's content when the screen, not the panel, owns the padding.
pub(crate) fn plain_body(cx: &App) -> Div {
    v_flex().w_full().gap_2().text_color(cx.theme().foreground)
}
