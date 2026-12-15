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
came late. Each number comes from GPUI's own frame trace.

## Reading the report

```
CsMango frame-time check (Spike A)
App           0.1.0, release build
System        windows x86_64
This PC       16 threads, 32.0 GB memory (20.0 GB free), 400.0 GB disk free
Display       144.0 Hz, 6.94 ms a refresh, reported by the system
Frame budget  3.47 ms, half a refresh

Redrawing every refresh
  Frames      2880 in 20.0 s
  Frame cost  p50 0.90 ms, p99 0.90 ms, worst 0.90 ms
  Present     p50 0.20 ms, p99 0.20 ms
  Frame gap   p50 6.94 ms, p99 6.94 ms, 0 late

Result        Within budget. The 99th percentile frame cost is 26% of the budget.
```

The numbers above are made up to show the layout. The every-second-refresh
phase follows in the same shape.

- **Within budget** means the slow frame (1 in 100) fits in half a refresh.
  The plan stands: GPUI Kit widgets around our own canvas.
- **Over budget** means it does not. The report still says by how much and
  whether the every-second-refresh fallback holds, which decides between
  trimming the panels' redraws and rethinking the widget layer.
- "Frames" well under refresh rate times 20 means the window was hidden or
  the PC was busy, and the run is worth repeating.

The report holds numbers about the PC and nothing else: no user name, no
paths, no file names.
