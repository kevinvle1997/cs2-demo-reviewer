# Sidebar: a rail and a match panel

On December 21, 2026 you asked for ways to clean up and reorganize the
sidebar, with modern apps in mind. Three layouts were mocked over
screenshots of the real app (Trim, Match card, Rail + panel), and you
picked **C, Rail + panel**. This is that build. It changes how the
window is laid out and nothing about what the app knows: no stored
table, rule or threshold changed.

**None of this has run on Windows.** It was built and tried on the
cloud box, in a window drawn in software.

## At the end of this build you can

- See the app's places on a thin **rail** on the far left, an icon over
  its name: **Matches**, **Focus** and **Activity** at the top,
  **Search** (the palette) and **Settings** at the foot. Activity gets a
  dot while an import waits, runs or failed. Matches stays lit on every
  screen of the open match.
- See the open match as a **card** at the top of the panel beside the
  rail: the map's tile, its name, the score, the day and the rounds, and
  a bar of how many of its flags you have judged ("0 of 132 judged").
- Under the card, **This match**: Review (its count on an orange pill),
  Deaths & clips, Scoreboard and Notes. Review's topics (Positioning,
  Utility, Aim, Decisions) only show while you are on Review.
- Under that, **Recent**: the five newest other matches, with score and
  day. One click opens one.
- Fold the panel away with the button at the rail's foot or Ctrl B. The
  rail stays, so the places are one click away.
- Open **Settings** and pick a card by its tab: Library, Clips,
  Thresholds, Appearance, This PC, Performance, Updates. One card at a
  time. Ctrl , opens the tab you used last; the palette still goes to
  each card directly.

## What went away

- The sidebar's own search box and the app's name beside its mark. The
  rail's Search opens the same palette.
- The **Keys** row. ? still opens the sheet of keys, the palette lists
  it, and every match screen says "? all keys" under its list.
- The LIBRARY, APP and map-name group labels.
- Settings' seven rows in the sidebar (now tabs), and the view of every
  Settings card at once.
- A zero beside Notes or Deaths & clips.

## Calls made (all Claude's, change any)

1. Rail 64 px, panel 208 px: the panel is the old sidebar's width, so
   the map is 64 px narrower than before with the panel open, and 144 px
   wider than before with it folded.
2. Deaths & clips has a video camera icon; before, it and Scoreboard
   both read as tables.
3. The card's progress counts the flags of the player the Review list
   is on (everyone by default), set-aside ones included as judged.
4. The open match is left out of Recent rather than marked in it, so
   only one row of the panel is ever lit.
5. The switcher arrows and the close button of the mock were not built:
   Recent switches matches, and there is no "close match" in the app.
6. The panel's background is the window's; the rail keeps the old
   sidebar colour, so the two read as two layers.
7. Settings' card heading went away: the tab names it.

## Code

- `crates/csmango/src/workspace.rs`: `rail`, `rail_entry`, `panel`,
  `match_card`, `match_group`, `recent_group`, `settings_tabs`, the
  `RailEntry` table (`RAIL_TOP`, `RAIL_SEARCH`, `RAIL_SETTINGS`).
- `panels/library.rs`: `map_thumb` (the map tile, shared by the list and
  the card) and `LibraryPanel::map_art`.
- `panels/review.rs`: `ReviewPanel::judged_count`.
- `style.rs`: `count_badge`.
