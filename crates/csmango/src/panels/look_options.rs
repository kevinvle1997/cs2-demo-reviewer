//! The look past the theme and the font, under them in Settings >
//! Appearance: the accent colour, the text size, and the screen CsMango
//! opens on.

use std::rc::Rc;

use csmango_engine::{ACCENTS, Accent, Look, LookChange, OPEN_ON, OpenOn, TEXT_SIZES, TextSize};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::Button;
use gpui_kit::{
    App, Div, InteractiveElement as _, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, px, rgb,
};

use crate::accents::{accent_mark, accent_name};
use crate::setting_inputs::{self, Setting, choice, reset_button, segmented, setting};
use crate::space;
use crate::style;

/// What keeps a look change, from any row's control.
pub(crate) type KeepLook = Rc<dyn Fn(LookChange, &mut App)>;

/// A swatch is a dot the size of a small button, so the row keeps the
/// height of the rows around it.
const SWATCH: f32 = 22.0;
/// The ring around the picked swatch, and the gap inside it.
const SWATCH_RING: f32 = 2.0;

fn reset_to(keep: &KeepLook, id: &'static str, change: LookChange) -> Button {
    let keep = keep.clone();
    reset_button(id).on_click(move |_, _, cx| keep(change, cx))
}

pub(crate) fn look_options(look: Look, keep: &KeepLook, cx: &App) -> Div {
    style::column()
        .w_full()
        .gap(space::LABEL_GAP)
        .child(setting_inputs::group_head("More", cx))
        .child(
            style::settings_group(cx)
                .child(accent_row(look, keep, cx))
                .child(text_size_row(look, keep, cx))
                .child(open_on_row(look, keep, cx)),
        )
}

fn accent_row(look: Look, keep: &KeepLook, cx: &App) -> Div {
    let dark = cx.theme().is_dark();
    let swatches = ACCENTS.iter().map(|accent| {
        let (accent, keep) = (*accent, keep.clone());
        let ring = if accent == look.accent {
            cx.theme().foreground
        } else {
            gpui_kit::transparent_black()
        };
        div()
            .id(("accent", accent as usize))
            .p(px(SWATCH_RING))
            .rounded_full()
            .border(px(SWATCH_RING))
            .border_color(ring)
            .cursor_pointer()
            .child(
                div()
                    .size(px(SWATCH))
                    .rounded_full()
                    .bg(rgb(hex_of(accent_mark(accent, dark)))),
            )
            .on_click(move |_, _, cx| keep(LookChange::Accent(accent), cx))
    });
    let at_first = Accent::default();
    let row = Setting::new("Accent colour", format!("{}.", accent_name(look.accent)))
        .tip("Buttons, switches, sliders and the focus ring. T and CT keep their colours.")
        .reset_when(look.accent != at_first, || {
            reset_to(keep, "reset-accent", LookChange::Accent(at_first))
        });
    setting(
        row,
        style::row().gap(space::LINE_GAP).children(swatches),
        cx,
    )
}

fn hex_of(mark: &str) -> u32 {
    u32::from_str_radix(mark.trim_start_matches('#'), 16).expect("accent marks are #rrggbb")
}

fn text_size_row(look: Look, keep: &KeepLook, cx: &App) -> Div {
    let choices = TEXT_SIZES
        .map(|size| choice(size, format!("{}", size.pixels())))
        .into();
    let pick = {
        let keep = keep.clone();
        move |size, cx: &mut App| keep(LookChange::TextSize(size), cx)
    };
    let at_first = TextSize::default();
    let row = Setting::new("Text size", "In pixels, for body text.")
        .tip("Captions and headings grow and shrink with it.")
        .reset_when(look.text_size != at_first, || {
            reset_to(keep, "reset-text-size", LookChange::TextSize(at_first))
        });
    setting(
        row,
        segmented("text-size", choices, look.text_size, pick, cx),
        cx,
    )
}

pub(crate) fn open_on_name(screen: OpenOn) -> &'static str {
    match screen {
        OpenOn::Home => "Home",
        OpenOn::Matches => "Matches",
        OpenOn::Focus => "Focus",
    }
}

fn open_on_row(look: Look, keep: &KeepLook, cx: &App) -> Div {
    let choices = OPEN_ON
        .map(|screen| choice(screen, open_on_name(screen)))
        .into();
    let pick = {
        let keep = keep.clone();
        move |screen, cx: &mut App| keep(LookChange::OpenOn(screen), cx)
    };
    let at_first = OpenOn::default();
    let row = Setting::new("Open on", "The screen CsMango shows when it starts.")
        .reset_when(look.open_on != at_first, || {
            reset_to(keep, "reset-open-on", LookChange::OpenOn(at_first))
        });
    setting(
        row,
        segmented("open-on", choices, look.open_on, pick, cx),
        cx,
    )
}
