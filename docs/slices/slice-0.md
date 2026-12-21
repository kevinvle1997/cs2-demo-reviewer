# Slice 0: skeleton and toolchain

The design note for slice 0 of the [architecture spec](https://claude.ai/artifact/8wC7B5vPo3LuxzrayZEYFv).
It says what this slice adds and which calls it makes that the spec left open.

## At the end you can

- Start `csmango` and see an empty app window in Mango Cream or Mango Night,
  with ten dots moving over a radar image, the frame-time reading, and the
  cores, memory and free disk the app found on the PC.
- Run `csmango_worker parse <demo>` and read a demo's map, game build,
  rounds, players and timings.
- Run the Spike A frame-time check on the Windows PC and paste its report back.

![The slice 0 window in Mango Cream](img/slice-0-window.png)

The window on a cloud machine with no graphics card, drawn in software, so
its frame numbers say nothing about a real PC. Mango Night is
[here](img/slice-0-window-night.png).

## Crates

Five crates, each with real code, under the `csmango_` prefix.

| Crate | Layer | Holds in this slice | Depends on |
| --- | --- | --- | --- |
| `csmango_engine` | Engine | Types, Problems, the words file, the log door, the two driver seams, the resource and frame planners, frame times, the frame-time check, the test scene builder | Nothing of ours |
| `csmango_driver_os` | Driver | The data folder, and the machine facts: hardware threads, total and free memory, free disk | Engine, `sysinfo`, `dirs` |
| `csmango_driver_demoparser` | Driver | A demo's header, and its rounds and players, with demoparser2's failures mapped to our reasons | Engine, demoparser2 |
| `csmango` | Shell | The window: dock, styling module with both themes, test scene canvas, frame loop, the This PC and Frame time panels | Engine, OS driver, GPUI Kit |
| `csmango_worker` | Shell | The command line: `parse` | Engine, demo driver |

`xtask` holds the layer test and the fixture download (`cargo xtask fixtures`). No `features`,
Parquet or SQLite crate exists yet: each appears with its first code in slice 1.

## Pins

- Rust 1.100.1, by `rust-toolchain.toml`. Official GPUI 0.3.0 needs 1.100.
- GPUI Kit `=1.0.0`, released December 14, 2026. It is the first Kit release
  built on Zed's official `gpui` 0.3.0, so the Kit and official GPUI are now
  one dependency and the `gpui-pre` snapshot is gone.
- demoparser2 by commit, built without its build-time clone of the game
  tracking repository and without the protobuf compiler.

## What the engine holds

- **Problems.** Seven: `demo_unreadable`, `not_a_demo`, `demo_truncated`,
  `demo_too_large`, `data_folder_missing`, `disk_not_found`, `unexpected`.
  One exhaustive match gives each its failure class.
- **Words.** `words/en.toml`, one sentence per Problem key.
- **Log door.** `write_log_line` writes one `LogEvent` as one line of JSON.
  Four events: `machine_read`, `demo_summarized`, `demo_rejected`,
  `frames_measured`.
- **Driver seams.** `DemoDriver` (build, header, outline) and `MachineDriver`
  (data folder, facts). The shells build each driver once and pass it in.
- **Planners.** `plan_resources(&MachineFacts) -> ResourcePlan` and
  `plan_frames(refresh, cost_p99) -> FramePlan`.
- **Frame times.** A holder of the last 600 frames. It reads the display's
  refresh interval as the median gap between frames, and the frame cost at
  the 50th and 99th percentile.
- **Frame-time check.** Spike A as code: `check_step` says what the check
  does at each moment (2 s to settle, 20 s redrawing every refresh, 10 s
  every second refresh), a holder keeps every frame of the run, and
  `write_check_report` writes the plain-text report.
- **Scene builder.** `fill_draw_list` turns a time and a view into a draw
  list of the radar image and ten dots, reusing its buffer.

## Tests and budgets

- Structural tests: every Problem has a sentence that takes exactly its facts,
  every language has every key, a Problem key is never renamed, every log
  event is one JSON line with its level and outcome, frame times and the
  frame-time check forget.
- The planners on CS2's minimum PC, on a large PC, and short of memory.
- The frame-time check: its steps, its verdict either side of the budget,
  late frames, and the exact text of the report.
- Driver failures: each reason means one Problem, through the engine's entries.
- The demo driver and the worker against a real 84 MB Premier demo from the
  awpy fixtures, whole and cut short. CI downloads it; `cargo test` alone
  skips those two tests.
- The OS driver runs for real on every CI system.
- The layer test reads `cargo metadata` and fails a crate that depends the
  wrong way, links GPUI outside the app, or brings an async runtime below the
  shells.
- Benchmarks (criterion): the scene builder, a frame reading, the resource
  planner. First numbers on a 4-core cloud machine: 0.2 µs, 9 µs and 5 ns.
  Cold start to a usable window gets its first number on the Windows PC.

## Calls this note makes

Each is a choice the spec left open or one where this slice departs from its
sketch. Say so if one should go the other way.

1. **The `csmango_` prefix is confirmed**, and the programs are `csmango` and
   `csmango_worker`.
2. **A resource plan has two worker plans**, one for while the app is in use
   and one for idle. Each has a worker count and the threads per worker. The
   count is one worker per core in the budget, capped by how many 1.5 GB
   workers free memory holds. When memory is the cap, each worker gets the
   spare cores as threads. The spec's sketch had one flat struct.
3. **A frame plan's redraw is an enum**, every refresh or every second
   refresh, where the sketch had a number.
4. **An unclaimed library failure** becomes the `unexpected` Problem, and the
   library's own text goes to a diagnostics list beside the result. It is
   never written to the log.
5. **The log door writes JSON lines itself.** No logging crate is wrapped
   yet, because every line is already a typed event.
6. **The words file holds the Problem sentences.** Labels in the window and
   in the worker's output stay in the shells until a second language asks
   for them.
7. **The radar image is a placeholder drawn by the app.** No Valve image is
   in the repository. Real map data arrives in slice 1.
8. **Fonts are not bundled yet.** The themes name DM Sans, and the window
   falls back to the system font until the font choice is confirmed.
9. **Only the demo parser is optimized in the dev profile.** Optimizing all
   550 GPUI crates would slow every clean build, so the edit-to-run budget is
   measured in slice 1 before that changes.
10. **demoparser2 is vendored in the repository** under `third_party/`,
    with the one change that removes its build-time clone, in place of a fork
    under your account. Moving it to a fork later is a one-line change.
11. **Rounds are the game's own count of rounds played**, read at the last
    round end. Counting round-end events gives two too many on FACEIT and
    tournament demos, which replay a round end after a restart.
12. **A cut-short demo is caught before parsing**, from the size the file's
    own header states. demoparser2 reads a truncated demo without complaint.
13. **A frame's cost is the time GPUI spent drawing it**, taken from GPUI's
    own frame trace. Handing the frame to the display is measured and
    reported apart, because some systems wait for the display inside it.
14. **The display's refresh interval is the system's figure.** Where a system
    reports none (X11), it is the usual gap between frames, and the window
    says so.
15. **The app crate has no tests of its own.** Every decision it shows is an
    engine function with a test, and the window is checked by running it.
16. **CI checks Windows and Linux on pull requests and main; macOS only by hand.**
    Linux covers everything below the window. Only Windows builds the
    release app, which is the artifact you download.

## Glossary and how-to-add rows

- Glossary: *machine facts* (what the OS driver reports about the PC),
  *resource plan* (every limit worked out from them), *frame reading* (the
  refresh interval and frame cost the frame loop measured).
- How to add: a log line is one `LogEvent` variant and one arm each in
  `outcome` and `level`. A machine-dependent limit is one field of the
  resource plan.

## Not in this slice

The library, import, Parquet, SQLite, the job scheduler, real replay, rules,
packaging and auto-update. The window's panels are the test scene, the
machine facts and the frame reading only.

## Done when

CI is green on Windows, the window has run on the Windows PC and shows the
cores, memory and refresh rate it found beside its first frame-time reading,
and three of your own demos have been parsed with `csmango_worker parse`.
