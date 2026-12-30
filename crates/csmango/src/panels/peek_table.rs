//! The player's peeks over one match, as a small table: one row a kind,
//! one column a count.

use csmango_feature_review::{PEEK_HEADINGS, PeekLine};
use gpui_kit::{App, Div, ParentElement as _, Styled as _, div, px};

use crate::space;
use crate::style;
use crate::style::TypeScale as _;

/// Wide enough for "Shot at" in caption type and for "12/14", narrow
/// enough for five beside a kind's name on the review card.
const CELL_WIDTH: f32 = 44.0;

/// Nothing when the player made no peek.
pub(crate) fn peek_table(lines: &[PeekLine], cx: &App) -> Option<Div> {
    if lines.is_empty() {
        return None;
    }
    let cell = || div().w(px(CELL_WIDTH)).flex_none().flex().justify_end();
    let headings = PEEK_HEADINGS.map(|heading| {
        cell().child(
            div()
                .caption_text()
                .text_color(style::quiet_color(cx))
                .child(heading),
        )
    });
    let head = style::row()
        .w_full()
        .items_end()
        .child(style::fact_name("Peeks", cx).flex_1())
        .children(headings);
    let rows = lines.iter().map(|line| {
        let cells = line
            .cells
            .iter()
            .map(|value| cell().child(style::digits(value.clone(), cx).small_text()));
        style::row()
            .w_full()
            .child(
                style::fact_value(line.name.clone(), cx)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .children(cells)
    });
    Some(
        style::column()
            .w_full()
            .gap(space::S8)
            .pt(space::S12)
            .child(head)
            .children(rows),
    )
}
