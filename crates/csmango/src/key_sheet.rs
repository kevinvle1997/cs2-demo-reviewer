use gpui_kit::component::kbd::Kbd;
use gpui_kit::{
    App, Div, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use crate::keys::{
    AppCommand, SHEET_SCOPES, SHORTCUTS, Scope, key_in, key_label, keys_now, scope_name,
};
use crate::space;
use crate::style;
use crate::style::TypeScale as _;

const SHEET_WIDTH: f32 = 760.0;
const LEFT_SCOPES: usize = 3;

fn scope_keys(scope: Scope, cx: &App) -> Div {
    let rows = SHORTCUTS
        .iter()
        .filter(|shortcut| shortcut.scope == scope)
        .map(|shortcut| {
            let keys = keys_now(shortcut)
                .into_iter()
                .map(|keys| Kbd::label(key_label(&keys)));
            style::row()
                .w_full()
                .gap(space::S8)
                .items_center()
                .child(div().flex_1().min_w_0().child(shortcut.does))
                .children(keys)
        });
    style::column()
        .w_full()
        .gap(space::S8)
        .child(
            div()
                .caption_text()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(style::quiet_color(cx))
                .child(scope_name(scope)),
        )
        .children(rows)
}

fn column(scopes: &[Scope], cx: &App) -> Div {
    let groups = scopes.iter().map(|scope| scope_keys(*scope, cx));
    style::column()
        .flex_1()
        .min_w_0()
        .gap(space::S24)
        .children(groups)
}

/// The sheet is as tall as its keys, and no taller than the room under the
/// top of the overlay: past that its keys scroll.
pub(crate) fn key_sheet(cx: &App) -> Div {
    let (left, right) = SHEET_SCOPES.split_at(LEFT_SCOPES);
    style::floating(cx)
        .w(px(SHEET_WIDTH))
        .max_h_full()
        .min_h_0()
        .p(space::S24)
        .flex()
        .flex_col()
        .gap(space::S24)
        .small_text()
        .child(
            style::row()
                .w_full()
                .flex_none()
                .items_center()
                .gap(space::S12)
                .child(style::subtitle("Keys", cx))
                .children(
                    key_in(Scope::Anywhere, AppCommand::Palette)
                        .map(|key| style::note(format!("More in the palette: {key}"), cx)),
                ),
        )
        .child(
            style::row()
                .id("key-sheet-keys")
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .gap(space::S32)
                .items_start()
                .child(column(left, cx))
                .child(column(right, cx)),
        )
}
