# Crafted look: ten fixes so the app stops reading as a template

On December 19, 2026 you tried main on Windows and said the app "looks
ultra vibecoded". A proposal followed with ten ranked fixes and two
before and after mocks, and you picked all ten in one PR. This is that
build. It changes how things look, and the one new piece of data the
window gets is each map's radar image for the Matches table. No stored
table, rule or threshold changed, and the schema version stays where
it was. The clips code is untouched.

**None of this has run on Windows.** It was built and tried on the
cloud box, in a window drawn in software.

## The ten fixes as built

1. **Map stage.** The map plays on a dark ground in both themes (Mango
   Night's own colours). Names sit on a small dark patch with a bar of
   the side's colour, not in a framed box. A heads-up display in the top
   left says the round, its clock, and one square a player, lit while
   they live. The kill feed reads "revolver · HS".
2. **One timeline.** A numbered box a round, tinted with the colour of
   the side that won it, the one on show filled, a violet dot on rounds
   with a flag. The round's flags, kills and bomb lie across the scrub
   bar itself, not in a row of dots under it.
3. **Review queue.** A capital label over each run of flags of one kind,
   with how many of that kind the queue holds. A row is "R1, Dren, 0:36".
   An opened flag shows why it matters in one sentence, its numbers as
   tiles ("783 u, to the nearest teammate, limit 750 u") and the rest as
   short lines ("Killed by darkness01."). Fair and Not a mistake are
   labelled buttons; Next stays the one filled button.
4. **Numbers.** Scores, clocks, counts and every column of numbers use
   IBM Plex Mono, so "13 : 0" never reads "13 : O" and columns line up.
5. **Shapes.** Corners are 6 and 8 px, surfaces have a hairline border
   and no shadow, and every screen of an open match has the same top
   bar: Matches / map, score, rounds.
6. **Matches.** A table with a header: the map's radar image, its name,
   score, rounds, kills and the day it was added. The filled Review
   button on the first row is gone; the row is the way in.
7. **Shorter words.** The evidence numbers have short tile labels
   (`tile_*` in `words/en.toml`); the Settings intro is one line.
8. **Aim view.** Each strip has a ground, a midline and its range beside
   it ("0 to 85°"); the series are step lines with the area under them
   filled, not dotted points.
9. **Sidebar.** A search field under the app's name opens the palette;
   group labels are capitals; the open match's group is its map with the
   score beside it.
10. **Scoreboard and Settings.** Each team sits under a band in the
    colour of the side it started on, your row is marked once the app
    knows you, and every number is in fixed-width digits. A threshold is
    a row: what it means on the left, slider and value on the right.

## Calls made in this build (all mine until you review)

- The Matches table shows what the index already holds. Win or loss,
  your K–D, ADR, flags per match and review progress, as in the mock,
  need the index to keep them per match, and are left for later.
- The stage is dark in Mango Cream too. That is the biggest change to
  the chosen look; Mango Night is untouched apart from the stage's line.
- A group label repeats if the queue's order comes back to a kind later.
  The order stays the gravest first, so N and P walk it as before.
- Letter spacing is not something GPUI 0.3 can set, so the capital
  labels are plain capitals.
