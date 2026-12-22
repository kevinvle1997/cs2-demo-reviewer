# Clean and modern: why the UI looked dated, and the fix

On December 22, 2026 you asked to "make all UI elements clean and modern,
look into why". Three web research passes looked at how current pro tools
(Linear, Zed, Raycast, Vercel's Geist, Apple's and Microsoft's design
guides, Radix colours), stats products (Leetify, Stripe, shadcn and Tremor
charts and badges) and warm-neutral themes (Anthropic, Notion, Radix Sand,
Tailwind stone) are built, and compared that with screenshots of main.

**None of this has run on Windows.** It was built and tried on the cloud
box, in a window drawn in software.

## Why it looked dated

1. **Web-sized text.** The theme's base size was 15 px. Desktop pro tools
   set body text at 13 to 14 px and controls at 24 to 32 px tall, so the
   app read like a web page blown up to fill a window.
2. **A code font for every number.** Scores, clocks and table columns were
   in JetBrains Mono, with its slashed zero and a different x-height from
   the text next to it. It made the app look like a terminal. Tools today
   use the text face with tabular figures (`tnum`): same width per digit,
   no code look.
3. **Capital labels without letter spacing.** Capitals need a little extra
   tracking to read well, and GPUI 0.3 cannot space letters. "YOUR FLAGS
   PER 10 ROUNDS" read cramped and shouty.
4. **Too much colour in the neutrals.** Mango Cream's ground had about
   2.5 times the colour of Anthropic's ivory (OKLCH chroma 0.014 against
   0.005), so it read beige. Mango Night had the same chroma at low
   lightness, which reads brown. Linear's own 2026 refresh warns that
   going too warm "risks a muddy look".
5. **Lines around everything.** Cards had borders, tiles inside the cards
   had borders, round tags had borders, secondary buttons had borders and
   key hints had borders. Modern tools separate with spacing and one step
   of surface colour, and keep hairlines for real structure.
6. **Solid colour badges.** The W/L chip was white on solid green and the
   "Up next" chip was solid orange. Today's default is a tinted chip:
   colour at 10 to 15 % behind text in the full colour. Solids are kept
   for the one main button and tiny dots.
7. **Heavy headings.** Page titles were 26 px bold and section titles 20 px
   bold. Pro tools use semibold at 22 and 17 px.

## What changed

- **Both themes** are rebuilt from one 12-step neutral ramp each, made in
  OKLCH at hue 75 with low chroma (0.004 to 0.014 light, 0.003 to 0.010
  dark), using Radix's step meanings: ground, sidebar, card, hover,
  selected, borders, then text. Secondary text is 6.1:1 on the light ground
  and 9.5:1 on the dark one; main text is above 15:1 on both. Accents,
  side colours, flag violet and the main button are unchanged.
- **Base size 14 px** (was 15). Captions are 11.5 px (`style::CAPTION`),
  because GPUI's `text_xs` at a 14 px base would be 10.5 px.
- **Numbers** are in the text face with tabular figures. A font choice
  whose text face has no `tnum` (DM Sans) still falls back to its numbers
  face.
- **Labels** are sentence case, medium weight, muted ("This match",
  "Your flags per 10 rounds", table headers).
- **Titles** 22 px semibold, subtitles 17 px semibold.
- **Secondary buttons** are a soft fill with no border; the main button is
  still the one filled orange button per view. Key hints are filled, not
  outlined.
- **Chips**: W/L, Up next, round tags and counts are tinted, 4 px corners,
  medium weight. The record tile's match dots are small solid squares.
- **Evidence tiles** in an open flag and round tags lost their borders and
  sit on a soft fill instead.
- **Rows**: list rows and settings rows are a little tighter (rows 52 px
  min in Settings, was 60).
- **Map stage** uses the new near-neutral dark, so it reads black, not
  brown, in both themes.
- **Round strip** tint is lighter (10 % behind each round, was 16 %).

## Left alone on purpose

- Icons: another thread owns the fuzzy icons fix.
- Where the Settings section list sits: another thread owns that.
- Layouts, words and behaviour: unchanged.
- The clip player's controls sit on video and keep their outline.

## Sources

- Linear, design refresh (2026): https://linear.app/now/behind-the-latest-design-refresh
- Linear, how we redesigned the Linear UI: https://linear.app/now/how-we-redesigned-the-linear-ui
- Radix colours, the 12-step scale: https://www.radix-ui.com/colors/docs/palette-composition/understanding-the-scale
- Vercel Geist typography: https://vercel.com/geist/typography
- Apple HIG typography (macOS body 13 px): https://developer.apple.com/design/human-interface-guidelines/typography
- Fluent 2 shapes and layout: https://fluent2.microsoft.design/shapes
- Tremor badge: https://tremor.so/docs/ui/badge
- Matt Strom on tables: https://mattstromawn.com/writing/tables/
- Superhuman, dark themes: https://blog.superhuman.com/how-to-design-delightful-dark-themes/
