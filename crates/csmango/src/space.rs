//! Every padding, margin and gap in the app, in screen pixels on a 4 px grid.
//!
//! GPUI's `p_4()`, `gap_3()` and the rest are counted in rems, and the
//! app's rem is its 14 px type size, so they land on 3.5 px steps: 10.5,
//! 17.5, 8.75. Those round to different pixels from one box to the next,
//! and two panels that both say `p_5` still sit a pixel apart. A value here
//! is the same number of pixels everywhere.
//!
//! The roles below are the ones to reach for first; the steps are for
//! spacing inside a control.

use gpui_kit::{Pixels, px};

/// Inside a chip or a badge, and a thin bar's breathing room.
pub(crate) const S2: Pixels = px(2.);
pub(crate) const S4: Pixels = px(4.);
/// A small icon beside its label.
pub(crate) const S6: Pixels = px(6.);
pub(crate) const S8: Pixels = px(8.);
/// Above and below a line of text in a list row: a one-line row is 40 px.
pub(crate) const S10: Pixels = px(10.);
pub(crate) const S12: Pixels = px(12.);
pub(crate) const S16: Pixels = px(16.);
pub(crate) const S20: Pixels = px(20.);
pub(crate) const S24: Pixels = px(24.);
pub(crate) const S32: Pixels = px(32.);
pub(crate) const S40: Pixels = px(40.);
pub(crate) const S48: Pixels = px(48.);

/// From the edge of a card, a list or a side column to what is in it, on
/// every side. A row in a list starts its text this far in, so a card's
/// heading and the rows under it share one left edge.
pub(crate) const INSET: Pixels = S16;
/// Between cards or tiles that sit side by side or in a grid.
pub(crate) const GRID_GAP: Pixels = S16;
/// Between the blocks of a page: the title, a card, a list, the next card.
pub(crate) const SECTION_GAP: Pixels = S24;
/// Between a group's small label and the card it names.
pub(crate) const LABEL_GAP: Pixels = S8;
/// Between a name and the line under it that says more.
pub(crate) const LINE_GAP: Pixels = S4;
/// Between buttons, chips or facts on one line.
pub(crate) const ITEM_GAP: Pixels = S8;
/// How far a clickable row's hover fill reaches past the text on each
/// side. Its list moves out by as much, so the row's text still starts at
/// `INSET` from the column's edge, in line with the text above the list.
pub(crate) const ROW_BLEED: Pixels = S8;
/// An open row is raised into a card the row's width: its padding is the
/// row's, less the card's 1 px border, so the text does not move.
pub(crate) const RAISED_ROW_PAD: Pixels = px(7.);

/// A page's left and right margin, the space above its title, and below
/// its last block.
pub(crate) const PAGE_SIDE: Pixels = S40;
pub(crate) const PAGE_TOP: Pixels = S32;
pub(crate) const PAGE_BOTTOM: Pixels = S40;
/// One width for every page that reads top to bottom (Matches, Focus,
/// Activity, the scoreboard, Settings), so a title or a card's edge stays
/// put when you move between them.
pub(crate) const PAGE_WIDTH: Pixels = px(1040.);
/// Home is a grid of tiles with no side panel beside it, so it is wider.
pub(crate) const HOME_WIDTH: Pixels = px(1240.);
