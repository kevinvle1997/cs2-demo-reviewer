# Declutter: one screen at a time

You asked on December 16, 2026 to make the window "way less cluttered",
picked all four steps of the proposal that followed, and asked for the
left sidebar to carry more scoped options. This is that build. It
changes how the window is laid out and nothing about what the app
knows: no stored table, rule or threshold changed, and the schema
version stays where it was.

The proposal, with before and after pictures of each idea, is the
project doc "CsMango declutter: ideas with before and after". The
numbers below refer to its twelve ideas.

**None of this has run on Windows.** It was built and tried on the
cloud box, in a window drawn in software. Frame time with the new
layout, the Tab key and the menus are yours to try on your PC.

## At the end of this build you can

- Open the app on **Matches**, a page of its own: one row a match with
  its map as players say it ("Inferno"), the score and the rounds.
- Open a match and see it on most of the window. The sidebar grows
  three entries for it: **Review** with the number of flags, **Deaths**
  with the number of your deaths, and **Scoreboard**.
- Under Review in the sidebar, pick **Positioning**, **Utility** or
  **Aim** to see the flags on that topic alone, each with its count.
- Read who is where without looking away from the map: every living
  player's name is beside the dot, and your own dot has a ring.
- Move the replay with one row: scrub bar, previous and next round,
  play, a square for every round, players, speed.
- Press **Tab**, or the players button, to lay both teams over the map
  with weapon, armor, money and health, and again to take them away.
- Review from a list of the gravest five flags with "Show N more", or
  one flag at a time with its place in the queue ("3 of 34").
- Find the look, this PC's numbers and the frame-time check in
  **Settings**, each also on its own from the sidebar.

Screenshots are in the project files under `declutter/build/` and not
in the repository, because they show Valve's radar art.

## What changed, idea by idea

| Idea | Before | Now |
| --- | --- | --- |
| 1 One job per screen | A dock of seven panels, all on show | A sidebar and one screen: Matches, Review, Deaths, Scoreboard, Settings |
| 2 Diagnostics out of the way | This PC and Frame time held the right third | Both are cards in Settings |
| 3 The map is the stage | About 300 px across in a 2880 px window | About 1,330 px across; about 910 px while the Aim view is open under it |
| 4 One playback row | Buttons for five speeds, rounds as a number | One row, a strip of rounds to click, one speed menu |
| 5 Names on the dots | Rosters beside the map, always | Names beside the dots; rosters over the map on request |
| 6 A calmer queue | Every flag listed, three buttons a flag | Five flags, "Show N more", the open flag as a card, thumbs, one filled Next |
| 7 One at a time | Not there | A button over the list swaps it for one flag with a progress bar |
| 8 Deaths | A "Clips" tab, two buttons a row | A Deaths screen, one "Record clips", a film icon a row that lights once recorded |
| 9 Keys in one place | Key names on the buttons | One line of key hints under the list |
| 10 Leaner Aim view | Step buttons and four lines of text | The chart, one quiet line, "Replay slowly" |
| 11 Fewer borders, own fonts | Borders around every panel, system font | Surfaces on one background; DM Sans, Bricolage Grotesque and IBM Plex Mono built in |
| 12 Matches page | A list in a narrow panel | The opening page |

## How it is built

**The shell** (`workspace.rs`) no longer holds a dock. It holds which
screen is on show and draws the Kit's `Sidebar` beside it. The panels
are the same entities as before, without their dock and focus
plumbing: a screen places them. The frame-time check's window
(`--spike-a`) keeps the test scene with the two panels beside it.

**The engine** gained three small things, each with tests:

- `stack_labels` moves name labels apart so that none covers another.
- `map_title` turns a map's file name into what players call it.
- `FlagTopic` and `flag_topic` say what a flag is about, and
  `FindingFilter` can show one topic alone.

**The review feature** gained the short list (`listed`), the place of
the selected flag (`place`), the rounds a list's flags are in
(`flagged_rounds`) and a count of flags on a topic (`count_on`).

**Fonts** are nine static files in `crates/csmango/fonts/`, 0.7 MB
together, compiled into the program. Their licence is the SIL Open
Font License; the texts are beside them and in the Windows folder.

## The calls made here

All of these are proposals until you have used it.

1. **The sidebar's scopes.** The library, then the open match's own
   screens under its map and score, then Settings. The match's entries
   appear only while a match is open. This is my reading of "more
   scoped options".
2. **Three topics of flags**: Positioning (deaths nobody traded, the
   same spot again), Utility (the four grenade flags) and Aim (the four
   aim flags). Every flag has one topic. They are not stored: a topic
   is worked out from the flag.
3. **A count follows the player shown**, not the kind picked in the
   menu, so the sidebar's numbers do not jump while you filter.
4. **Picking a topic lets go of the kind**, and the kind menu then
   lists that topic's kinds only.
5. **The list is the default**, and one at a time is a button away. It
   opens on five flags because a pro match raises about thirty a
   player until the volume is tuned.
6. **One at a time and the look are for the session.** Neither is kept
   in `settings.json` yet. The look opens on the system's.
7. **No header over the match.** The map and score are in the sidebar
   and over the list, which gives the row back to the map.
8. **Rosters keep everything they showed** (weapon, armor, money,
   health), and cover the lower part of the map while they are up.
9. **The Aim view shows only for a fight.** The step buttons are gone;
   the comma and the full stop still step a tick. The time to the first
   bullet is said only where the demo knows it.
10. **Tab shows the players.** It is a key binding in the screens that
    play the match, and the window keeps the keyboard focus for it.
11. **Thumbs for right and wrong**, with R and W as before.
12. **One filled button a screen**: Review on the newest match, Next on
    the open flag. Everything else is outlined or plain.
13. **"Clips" is called Deaths**, since the list is of deaths and a
    clip is something a death may have.
14. **Settings is one page of three cards**, and each card is also a
    sidebar entry of its own.
15. **How long a match took to open is no longer on screen.** It is
    still in the log.
16. **Fonts are built in.** This reverses call 8 of slice 0, which
    waited for the look to be picked.

## Tests

The engine and feature tests added here: labels that overlap are moved
apart and labels that do not are left alone; a map is titled as players
say it; a topic filter shows that topic's flags alone; a list opens on
the gravest five and holds the whole queue when asked or stepped past
them; the strip marks the rounds of the flags a list holds; a count on
a topic follows the player shown and not the kind picked. The window
itself has no tests, as before; it was tried by hand in both looks.

## Not in this build

- A command palette (Ctrl+K). The proposal's step 4 named it.
- Review and Deaths as one list. That was an open question, not an
  idea of the twelve.
- Keeping the look and the review mode between runs.
- Recent matches in the sidebar, and search.

## Done when

You have opened a match of yours on the Windows PC and said whether
the screens read calmer, whether Tab, Space, N and P work, whether the
menus open, and what the frame time in Settings says with the map this
large.
