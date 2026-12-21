# Pixel mango mark, font choices and centering

Kevin, 2026-12-21: "redo the logo with a pixel mango for now make 16x16",
"make sure centering is all good", "let's update font to something new",
and "have some more UI options".

## What changed

- **Mark.** The crosshair tile at the top of the rail is now a 16 by 16
  pixel mango (`MANGO` in `style.rs`, one letter per square). It is drawn
  as boxes, not an image, and each square is fitted to whole screen
  pixels at the display's scale (2 px at 100 %, 3 px at 150 %), so its
  edges stay sharp at Windows' 125 % and 150 %.
- **Fonts.** Settings > Appearance has a Font row with five choices,
  each button written in its own heading typeface. The palette lists
  them too ("Font: Geist"). The new default is Figtree text, Outfit
  headings and JetBrains Mono numbers. The old set (DM Sans, Bricolage
  Grotesque, IBM Plex Mono) stays as the last choice. Like the theme, the
  choice lasts until the app closes.
- **Centering.** Matches, Activity, Focus, Settings and the scoreboard
  were pinned to the left edge with empty space on the right of a wide
  window; their columns now sit in the middle, title included. Rows that
  set a big and a small text side by side (a title and its count, the
  scoreboard's team line, the replay's round and clock, wins and losses)
  used baseline alignment, which GPUI 0.3 lays out by the bottom of each
  box, so the small text sat low. They are centred now.

## Calls made (Claude's, until Kevin reviews)

1. Mango drawn with a dark brown outline, lit from the top left, a green
   leaf at the stem. Four other drafts (ripe, hedgehog cut, crosshair,
   flat) are in the project files, not in the app.
2. Square size 2 logical px (a 32 px mark, up from 28 px).
3. Figtree + Outfit as the default: rounder and warmer than DM Sans, fits
   Mango Cream. Geist (plain), Barlow (the narrow letters of a game HUD)
   and Pixel (Pixelify Sans headings to go with the mark) are the others.
4. The font choice is not kept between runs, as the theme is not. Keeping
   both is a small follow-up.
5. Fonts add about 2.5 MB of TTF files to the program.
