# Consistency: one scale for space, type, corners and controls

On December 29, 2026 you asked for a consistency-first pass: audit every
component, colour, state and hierarchy, put spacing on a strict 4/8 scale
(4, 8, 12, 16, 24, 32, 48) with nothing arbitrary left, propose token
upgrades, a type scale and an icon style, apply Norman and Krug, and delete
aggressively.

**None of this has run on Windows.** It was built and tried on the cloud
box, in a window drawn in software.

## What the audit found

1. **Spacing off the scale.** After the spacing pass, 60 calls still used
   2, 6, 10, 20 or 40 px, a 7 px raised row, and 25 rem helpers for
   positions (`top_3` = 10.5 px, `bottom_6` = 21 px, `bottom_20` = 70 px,
   `size_6` = 21 px).
2. **Seven text sizes, two of them half pixels.** `text_sm` was 12.25 px
   and the caption 11.5; titles 22 and 17; big numbers 21, 34 and 40; the
   rail's labels 11. Line heights were set on two of them.
3. **Controls on no grid.** The Kit sizes buttons and inputs in rems: 21
   and 28 px tall at 14 px text, so a small button beside a 24 px chip or a
   32 px segmented tray sat a pixel off.
4. **Four tint strengths** (0.10, 0.12, 0.14, 0.22) for the one idea "this
   colour, laid under its text"; **corners of 2, 3, 4, 6 and 8 px** with no
   rule for which; **two icon boxes** (13 and 16) for the same drawing.
5. **Hover looked like selected** on the rail: the same fill for both.
6. **The same fact said twice, one glance apart.** The match screens' top
   bar repeated the panel card (map, score, rounds). Home's Up next stage
   repeated the day and score printed under it, and had a second "All
   matches" button. Matches and Home both led with Up next. On Matches with
   no match open, the panel's Recent list repeated the table.
7. **The score flipped.** The open match's card showed team A first, so a
   match Home called a 16 : 14 win read 14 : 16 on Review.
8. **Noise.** A grey film mark on every Deaths row with no clip; an empty
   "No focus yet" card; your own name in each of your flags' bylines; an
   orange badge on Review's count beside plain counts; the match table's
   card stretched to the bottom of the page round nothing.

## The system

### Spacing (`space.rs`)

Only 4, 8, 12, 16, 24, 32 and 48. Roles first:

| Role | px | Where |
| --- | --- | --- |
| `LINE_GAP` | 4 | A name and the line under it; an inline mark and its text |
| `ITEM_GAP`, `LABEL_GAP`, `ROW_BLEED` | 8 | Items on a line, icon and label, a label and its card, a row's hover bleed |
| `S12` | 12 | Inside a control, between a row's cells |
| `INSET`, `GRID_GAP` | 16 | Inside every card, list and side column; between tiles |
| `SECTION_GAP` | 24 | Between the blocks of a page |
| `PAGE_SIDE`, `PAGE_TOP` | 32 | Page margins (was 40 at the sides) |
| `PAGE_BOTTOM` | 48 | Below a page's last block (was 40) |

Heights: small control 24, control 32, one-line list row 36 (20 px line
and 8 above and below), setting row 56, match table row 64.

The one length under 4 is the 1 px border (`HAIRLINE` in `style.rs`).
Drawings on the map and the charts keep their own geometry: they are
pictures, not layout.

### Type (`style::TypeScale`)

| Role | Size | Line | Weight | For |
| --- | --- | --- | --- | --- |
| caption | 12 | 16 | 400/500 | Units, key hints, rail labels, meta |
| small | 13 | 20 | 400/500 | Notes, secondary lines, table heads |
| body | 14 | 20 | 400/500 | Everything else (the theme's size) |
| heading | 16 | 24 | 600 | A card's or section's title, an evidence number |
| title | 24 | 32 | 600 | A page's title, a stat tile's number |
| display | 32 | 40 | 600 | One hero number on Home |

Sizes are whole pixels at 14 px text and rems of it, so Settings > Text
size moves them all. Three weights; the one Bold (your name on the map) is
Semibold now.

### Corners

4 px for chips, badges, round cells, rows inside a card and bars; 8 px for
buttons, inputs, menu items, tiles and thumbnails; 12 px for cards, the map
stage, menus, dialogs and toasts. Corners nest: a 12 px card with an 8 px
bleed holds 4 px rows. The theme files carry 8 and 12, so the Kit's own
controls match.

### Elevation

| Level | Look | For |
| --- | --- | --- |
| Ground | The page colour | Pages, side columns |
| Card | Card fill, 1 px border, no shadow | Cards, tiles, tables |
| Raised | Popover fill, small shadow, no border | The one open row of a list |
| Floating | Popover fill, border, large shadow | Toasts, the palette, the key sheet, dialogs |

The raised row used to be a bordered card with 7 px padding to make up for
the border; now its text sits exactly where the row's was.

### States

| State | Look |
| --- | --- |
| Hover | The tint at half strength on the rail; the tint on list rows |
| Selected / shown | The tint at full strength, text in the strong colour |
| Pressed, disabled, focus | The Kit's own, from the theme (ring colour for focus) |

One tint strength, `style::TINT` = 0.12, for chips, bands, found settings,
rounds on the other side and result chips.

### Icons

Phosphor, regular weight, never scaled: one 16 px box beside every size of
text, 20 px in the rail, 32 px for an empty state. The 13 px "small" box is
gone. The Kit's own icons (carets, checks) keep the 12 and 14 px boxes it
lays out.

## What was cut

- The match screens' top bar, while the panel shows the match card. Hide
  the panel and it comes back. (Was crafted-look's "one top bar".)
- The Up next card on Matches; Home keeps it.
- On Matches with no match open, the panel (its only content was Recent,
  the table's first rows).
- On Home's Up next stage, the day and the score (both in the card under
  it) and the card's own "All matches" button.
- The grey film mark on Deaths rows with no clip, the "No focus yet" card,
  your own name in your flags' bylines, the orange Review badge.

## Left for later

- An open flag's title repeats its group's header just above it.
- Settings' four summary tiles repeat each section's first row (they came
  with the one-page Settings you approved, so they stay until you say).
- "Add one in Settings > Library" on Activity names a path instead of
  being a button that goes there.
