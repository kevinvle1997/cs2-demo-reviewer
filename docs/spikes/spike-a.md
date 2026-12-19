# Spike A: does a GPUI Kit window hold the frame budget?

The spec gives the UI thread half of one display refresh to produce a frame:
3.47 ms at 144 Hz, 2.08 ms at 240 Hz. Spike A measures whether a GPUI Kit
window with a dock, two live panels and a replay-like scene stays inside that
on a real gaming PC. It cannot be answered from CI or a cloud machine, which
draw in software.

## Run it

1. Close CS2 and anything else that draws a lot.
2. Get the Windows build: on the pull request, open the latest green run of
   the **CI** workflow, and download the `csmango-windows-x64` artifact. Unzip
   it anywhere.
3. Double-click **Run Spike A.cmd**. Windows may warn that the program is
   unsigned: choose "More info", then "Run anyway".
4. Leave the window visible and in front. It closes itself after about 30
   seconds.
5. The report appears in the console and is already on the clipboard. Paste it
   into the project chat.

From source it is the same check: `cargo run --release -p csmango -- --spike-a`,
then read `%LOCALAPPDATA%\CsMango\spike-a-report.txt`. Inside the window, the
**Run frame-time check** button in the Frame time panel runs it without
closing, and **Copy report** copies the text.

## What it measures

- 2 seconds to settle, which are thrown away.
- 20 seconds redrawing the scene on every refresh. The verdict is judged here.
- 10 seconds redrawing on every second refresh, the fallback the app uses
  when a PC cannot hold the budget.

For each phase the report gives the frame cost (the time GPUI spent drawing a
frame) at the 50th and 99th percentile and at its worst, the time spent
handing the frame to the display, the gap between frames, and how many frames
came late (a gap of more than one and a half refreshes, or three at every
second refresh). "Expected" is how many frames the phase would have drawn
had none come late. Each number comes from GPUI's own frame trace.

## Reading the report

```
CsMango frame-time check (Spike A)
App           0.1.0, release build
System        windows x86_64
This PC       16 threads, 32.0 GB memory (20.0 GB free), 400.0 GB disk free
Display       144.0 Hz, 6.94 ms a refresh, reported by the system
Frame budget  3.47 ms, half a refresh

Redrawing every refresh
  Frames      2880 in 20.0 s, 2880 expected
  Frame cost  p50 0.90 ms, p99 0.90 ms, worst 0.90 ms
  Present     p50 0.20 ms, p99 0.20 ms
  Frame gap   p1 6.94 ms, p50 6.94 ms, p99 6.94 ms, 0 late, 0 early

Result        Within budget. The 99th percentile frame cost is 26% of the budget, and frames kept pace with the display.
```

The numbers above are made up to show the layout. The every-second-refresh
phase follows in the same shape.

- **Within budget** means the slow frame (1 in 100) fits in half a refresh,
  and at most 1 frame in 100 came late in either phase. The plan stands:
  GPUI Kit widgets around our own canvas.
- **Over budget** means it does not. The report still says by how much and
  whether the every-second-refresh fallback holds, which decides between
  trimming the panels' redraws and rethinking the widget layer.
- **Frames late** means drawing fits the budget, but more than 1 frame in 100
  reached the display late. The cost is not the problem; how frames are
  scheduled is, and the report says how many came late in each phase.
- A **Note** line says frames were drawn while the window was not in front,
  or while the PC was saving power (energy saver, battery saver). Either can
  slow the window down for reasons outside the app, so run the check again
  with the window in front and energy saver off before reading the result.
- "Frames" well under "expected" means frames came late; the verdict says so.
- "Early" frames were drawn less than half a refresh after the one before:
  two draws inside one refresh. They cost work but not pace, so they don't
  fail the check. Many of them explain "Frames" above "expected".

## What the first Windows run found (2026-12-18)

On a 240 Hz display the frames were cheap (p99 0.59 ms of a 2.08 ms budget),
yet only 1860 of about 4800 frames were drawn, 425 of them 33 ms apart, and
the every-second-refresh phase ran at 15 fps. The report still said "Within
budget", because the verdict looked at frame cost alone.

33.3 ms is GPUI's default limit for a window that is not in front
(`WindowOptions::inactive_frame_interval`, about 30 fps). The numbers fit it
exactly: 1435 frames at 4.2 ms plus 425 at 33.3 ms is 20 s, and two throttled
frames per redraw at every second refresh is the 66.7 ms gap measured. So the
window was not in front for most of the run (most likely the console that
started it kept the foreground, or a click went elsewhere), and GPUI held it
to 30 fps while it was behind.

The fix: the window turns that limit off (an idle window asks for no frames
anyway, and a replay on a second monitor has to stay smooth), the check
brings its window to the front when it starts, the verdict fails a run with
more than 1 late frame in 100, and the report names frames drawn behind
another window or while saving power. GPUI's energy-saver limit is kept on
purpose: the person chose to save power.

The report holds numbers about the PC and nothing else: no user name, no
paths, no file names.

## The second Windows run (2026-12-19)

Run on a build of main, without this fix, with the window in front: 5265
frames at every refresh (1 late) and 1199 at every second refresh (0 late).
That confirms the first run's late frames came from the window being behind.
5265 is about 470 more than 240 Hz gives in 20 s, so about 1 frame in 11
came less than a refresh after the one before. The report did not say how
short those gaps were; the "p1" gap and the "early" count were added for
that. Our guess, unconfirmed: GPUI's Windows vsync thread (`DwmFlush`, then
an invalidate) sometimes wakes twice inside one refresh.
