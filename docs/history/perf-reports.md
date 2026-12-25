# Performance reports from your PC

On December 25, 2026 you asked for detailed logging that writes reports
on your computer, for Claude to read and find what to make faster. This
is that build.

**None of this has run on Windows yet.** It was built and tried on the
cloud box.

## Where they are

| File | What it is |
| --- | --- |
| `%LOCALAPPDATA%\CsMango\reports\latest.md` | The newest report |
| `%LOCALAPPDATA%\CsMango\reports\perf-YYYY-MM-DD-HHMM.md` | Every report, the last 60 kept |
| `%LOCALAPPDATA%\CsMango\logs\csmango.log` | The raw log the reports are read from, one JSON line each |
| `%LOCALAPPDATA%\CsMango\logs\csmango.old.log` | The log before it, once the log passes 8 MB |

On Linux the folder is `~/.local/share/CsMango`.

## When a report is written

- Each time CsMango starts, of everything logged since the last report:
  the runs before this one, crashes included.
- Every 24 hours for an app left open.
- When you press **Settings > Performance > Write a report now**.
  **Open folder** beside it opens the reports folder.

Nothing is sent anywhere. Logs and reports hold numbers and names the
program wrote (screens, requests, source files), never player names or
paths.

## What is measured

| Log line | Measured | How often |
| --- | --- | --- |
| `app_started`, `window_shown` | Version, build, OS; time to the first frame, display refresh, scale, window size | Once a run |
| `times_measured` `frame` | Window-thread time to draw a frame, by screen | Summed every 5 minutes |
| `times_measured` `frame_wait` | From a click or a store reply asking for a frame to that frame drawn, by screen | Same |
| `times_measured` `store_request` / `store_wait` | Store thread time per request and per message, and how long each request waited in line | Same |
| `times_measured` `clip_decode` / `clip_first_frame` | One clip frame decoded, by size; from a clip asked for to its first frame | Same |
| `window_hung` | GPUI's own hang monitor: any window-thread work of 50 ms or more, with the four longest pieces of work (task source file and line, view, action or input) | Each one |
| `program_measured` | The app's memory, processor time, minutes in active use, frames GPUI counted late | Every 5 minutes |
| `demo_imported`, `match_analyzed_again`, ... | The worker's import timings (read, pack, decode, analyze, write, check). These were thrown away before; the worker's log lines now go to the same log | Each import |

Each 5-minute line has the count, total, 50th, 90th and 99th percentile
and the slowest time. The report puts a "Worth a look" list first,
worst first, against limits in `crates/csmango_engine/src/constants.rs`:
freezes of 100 ms or more while in use, frames over half a refresh,
changes taking over 100 ms to show, store requests over 250 ms, clip
frames over 33 ms, the window up after 1.5 s, memory over 1.5 GB, more
than 2% of a core while nobody uses the app, and imports slower than
10 s per 100 MB.

## For Claude

With this thread linked to Kevin's PC, read `reports\latest.md` first,
then the log for detail. A report covers only lines after the last
`report_written` line. The percentiles across periods are a
count-weighted middle of each period's percentile (usual, 1 in 10) and
the worst period's 99th, since percentiles cannot be merged exactly.
