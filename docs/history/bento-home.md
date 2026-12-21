# Home and Settings, Bento style

On December 21, 2026 you asked for a more modern dashboard, with mocks.
Three directions were mocked (Coach, Bento, Feed) and you picked
**B, Bento**. You then asked to rework the Settings page too; a Settings
mock in the same style was made and you picked **Build it with Bento**.
This is that build. No stored table, rule or threshold changed.

**None of this has run on Windows.** It was built and tried on the
cloud box, in a window drawn in software.

![Home in Mango Cream](img/bento-home-cream.jpg)

## At the end of this build you can

- Open the app on **Home**, a new first item on the rail (key **0**).
  The panel beside the rail folds away on Home and Settings.
- See the match to review next in the biggest tile: its map on the dark
  stage, the score, the result for you, how many flags are left, and
  **Start review** (or **Enter**). When every flag of yours is judged it
  says so; with no matches it says how to add some.
- See **your flags per 10 rounds**, a bar a match over your last 20,
  with **your usual** (the mean of the matches before the newest) as a
  line across, and whether the newest is under, over or the same.
- See **your focus**: the habit, its cue, and how many times its flag
  was your mistake in those matches. Change it in one click.
- See **your record** over the same matches: won – lost, K/D, ADR.
- See **your mistakes, by kind**: each kind of flag you judged as
  My mistake, as bars, the kind your focus watches in orange.
- See the **newest matches** with result, day and how much you judged;
  one click opens one.
- Open **Settings** as one page that scrolls, a section per part, with
  the list of parts beside it. A click brings a part to the top; the
  list marks the part on show. **Find a setting** filters the parts by
  name or by words in them ("theme", "fps", "hlae").
- Read how each part stands in four tiles over the page: Steam account,
  Library, Clips, CsMango. A click goes to the part.
- Pick a theme or a font from cards: each theme shows a small window in
  its colours, "Match the system" shows both halves; each font shows
  "Aa 13:10" in its own letters.
- Turn things on and off with switches (CS2's replays folder, Record by
  itself, Fill 16:9), and read states as pills ("Watching", "Ready").

![Settings, Appearance in Mango Night](img/bento-appearance-night.jpg)

## What the mock had that this does not

- **Where you die**, the map of your deaths: the index keeps no death
  positions, only the open match does. It needs a column in the index.
- **Review streak calendar**: judgments carry no time, so there is no
  day to count. It needs a time on each judgment.
- **The 10 / 20 / all switch** on the trend: it is fixed at 20.
- The trend's name: the mock said "fixable deaths"; the app counts
  flags, so it says **your flags per 10 rounds**.

## Calls made (all Claude's, change any)

1. **Mistakes by kind counts My mistake verdicts**, not raw flags: the
   index keeps a flag count per player, not per kind, and a verdict is
   what you agreed was yours.
2. "Your usual" is the mean over up to 10 matches before the newest,
   shown once you have two matches.
3. The trend's newest bar is orange (the thing under review), the usual
   line blue; better reads green, worse red.
4. Settings opens at the top (the tiles), not at the part used last.
   Ctrl , and the palette still go to a part.
5. This PC and Performance keep their own cards: the frame-time check
   window shares them.
6. Flag rules keep their sliders as they were, inside one grouped card.

## Code

- `crates/csmango_engine/src/progress.rs`: `flag_rates`, `usual_rate`,
  `mistakes_by_kind` (tests in `tests/index.rs`).
- `crates/csmango/src/workspace/home.rs`: the Home board and its tiles.
- `crates/csmango/src/workspace/settings.rs`: `SettingsPage` (scroll,
  find box), the nav, tiles, sections, theme and font cards.
- `workspace.rs`: `Screen::Home`, `SETTINGS_PARTS`; `keys.rs`: key 0.
- `style.rs`: `this_color`, `usual_color`, `settings_group`,
  `group_row`, `switch`, `pill`, `theme_swatch`.
