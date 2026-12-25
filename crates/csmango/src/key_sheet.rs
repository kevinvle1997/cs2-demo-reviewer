use gpui_kit::component::kbd::Kbd;
use gpui_kit::{App, Div, FontWeight, ParentElement as _, Styled as _, div, px};

use crate::keys::{AppCommand, SHEET_SCOPES, SHORTCUTS, Scope, key_in, key_label, scope_name};
use crate::style;

const SHEET_WIDTH: f32 = 760.0;
const LEFT_SCOPES: usize = 3;

fn scope_keys(scope: Scope, cx: &App) -> Div {
    let rows = SHORTCUTS
        .iter()
        .filter(|shortcut| shortcut.scope == scope)
        .map(|shortcut| {
            let keys = shortcut.keys.iter().map(|keys| Kbd::label(key_label(keys)));
            style::row()
                .w_full()
                .gap_2()
                .items_center()
                .child(div().flex_1().min_w_0().child(shortcut.does))
                .children(keys)
        });
    style::column()
        .w_full()
        .gap_2()
        .child(
            div()
                .text_size(style::CAPTION)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(style::quiet_color(cx))
                .child(scope_name(scope)),
        )
        .children(rows)
}

fn column(scopes: &[Scope], cx: &App) -> Div {
    let groups = scopes.iter().map(|scope| scope_keys(*scope, cx));
    style::column().flex_1().min_w_0().gap_5().children(groups)
}

pub(crate) fn key_sheet(cx: &App) -> Div {
    let (left, right) = SHEET_SCOPES.split_at(LEFT_SCOPES);
    style::surface(cx)
        .w(px(SHEET_WIDTH))
        .p_6()
        .flex()
        .flex_col()
        .gap_5()
        .text_sm()
        .child(
            style::row()
                .w_full()
                .items_center()
                .gap_3()
                .child(style::subtitle("Keys", cx))
                .children(
                    key_in(Scope::Anywhere, AppCommand::Palette)
                        .map(|key| style::note(format!("More in the palette: {key}"), cx)),
                ),
        )
        .child(
            style::row()
                .w_full()
                .gap_8()
                .items_start()
                .child(column(left, cx))
                .child(column(right, cx)),
        )
}
