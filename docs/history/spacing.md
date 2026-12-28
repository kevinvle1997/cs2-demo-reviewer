# Spacing: one set of values across the app

On December 28, 2026 you asked to "double check all padding and etc to
ensure uniformity and alignment across the app". This pass covers every
screen except Settings, which is being rebuilt in another branch at the
same time and takes the same values there.

**None of this has run on Windows.** It was built and tried on the cloud
box, in a window drawn in software.

## What was wrong

1. **Every padding was on a 3.5 px step.** GPUI's `p_4()`, `gap_3()` and
   the rest are counted in rems, and the app's rem is its 14 px type size.
   So `p_5` was 17.5 px, `gap_3` 10.5, `py_2p5` 8.75 and `px_10` 35. Each
   box rounds to whole pixels on its own, so two panels that both said
   `p_5` could sit a pixel apart, and nothing lined up exactly.
2. **Five page widths.** Home was 1240 px wide, Matches and the scoreboard
   1040, Settings 920, Activity 880 and Focus 640, each centred. A page's
   title and card edges jumped between 336 and 536 px from the window's
   left edge as you moved between screens.
3. **Side columns with two insets.** On the match screens the Review list
   started its text 22 px from the column's edge, Deaths & clips and Peeks
   32 px (the column's padding plus their own), Notes 16 px.
4. **Home tiles out of line.** "Newest matches" had its label 7 px higher
   than "Your mistakes" beside it; some tiles had 8 px between label and
   text, others 12; tiles side by side had different heights.
5. **The scoreboard did not line up with the bar above it.** It was centred
   in its own 24 px margin, while the breadcrumb and the map on the other
   match screens start 16 px in.

## What changed

- **`crates/csmango/src/space.rs`** holds every padding, margin and gap in
  screen pixels on a 4 px grid (2 and 6 px for chips and icon gaps, 10 px
  above and below a row's text), and the roles to reach for first:

  | Role | px | Where |
  | --- | --- | --- |
  | `INSET` | 16 | Inside every card, list and side column, on every side |
  | `GRID_GAP` | 16 | Between tiles side by side |
  | `SECTION_GAP` | 24 | Between the blocks of a page |
  | `LABEL_GAP` | 8 | A group's label to its card |
  | `LINE_GAP` | 4 | A name to the line under it |
  | `ITEM_GAP` | 8 | Buttons or chips on one line |
  | `PAGE_SIDE`, `PAGE_TOP`, `PAGE_BOTTOM` | 40, 32, 40 | A page's margins |
  | `PAGE_WIDTH` | 1040 | Matches, Focus, Activity, the scoreboard, Settings |
  | `HOME_WIDTH` | 1240 | Home, which has no side panel |
  | `ROW_BLEED` | 8 | How far a row's hover fill reaches past its text |

- Every rem helper outside the Settings files became its nearest pixel
  value: `1` to 4, `2` to 8, `3` to 12, `4` and `5` to 16, `6` to 24, `8`
  to 32, `10` to 40. Spacing grows a little where 14 became 16 and 10.5
  became 12.
- **`style::page_frame`** is the one frame of every page that reads top to
  bottom, so the title sits at the same place on Matches, Focus and
  Activity.
- **Side columns:** text starts at `INSET` from the column's edge. A
  clickable row keeps its text there and lets its hover fill reach 8 px
  into the margin; the list moves out by as much. An open row is raised
  into a card of the row's width, with padding that keeps its text where
  the row's was. Ghost buttons line up by their words, filled ones by their
  edge.
- **Home tiles** share one label line 24 px tall, with or without a button
  at its end, 8 px to the text under it, and tiles in a row are one height.
  With no mistakes or habits tile under Up next, the newest matches move
  up beside it, so the page has no empty half row.
- **The scoreboard** starts 16 px in, under the breadcrumb, up to 1040 px.
- `said_note` no longer carries its own side margin, so a sentence in a
  side column sits in the column's inset.
- Focus is 1040 wide like the other pages; its goal and cue boxes stay 640.

Pairs of before and after screenshots are in the project files under
`spacing/pairs/`.

## Left for later

- The Settings files still use rem helpers until the Settings rebuild
  moves them onto `space.rs`. After that, a test can refuse a rem spacing
  helper anywhere in the app crate.
- The GPUI Kit's own controls (buttons, inputs, the sidebar menu) pad
  themselves in rems. They are drawn the same everywhere, so they are left.
