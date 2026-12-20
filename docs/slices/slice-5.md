# Slice 5: the hands-off library (design note, not built)

This is the one-page note the plan asks for before a slice is built. It
says what slice 5 adds on top of today's main, and the calls it makes.
Every call is a proposal until you answer it.

Much of what the architecture spec put in slice 5 is already on main:
stored matches catch up on their own after an app update or a threshold
move (slice 4, PR 8), clips of a new match are queued and recorded by
themselves when CS2 is closed and the PC is idle (clips part 2, PR 10),
and a job left running when the app stopped is queued again at start.
Slice 5 is what is left between "a demo appears on disk" and "the match
is analyzed and its clips are recorded" with no click.

## Done when

You download a match inside CS2, close the game, and find the match
analyzed and its whiffed duels recorded without touching the app.

## What it adds

1. **Watched folders.** CsMango looks in CS2's own replays folder
   (found the way the recorder finds the game, through Steam's library
   folders) and in any folder you add under **Settings > Library**. A
   new demo there is queued as if you had dropped it.
2. **Packed demos.** A demo can arrive as `.dem`, `.dem.bz2` (Valve's
   downloads), `.dem.gz`, `.dem.zst` or a `.zip` holding demos. Each is
   unpacked in the helper program, never in the window, and the library
   keeps its own zstd copy as today.
3. **Run conditions.** Imports and catch-ups that CsMango started by
   itself wait while CS2 runs, so nothing heavy competes with the game.
   A demo you drop yourself runs at once.
4. **Failures that sort themselves out.** Each failure class gets its
   own handling (table below), so a demo that failed for a passing
   reason is tried again, and one the parser cannot read yet waits for
   the next app update instead of failing for good.
5. **Activity.** A screen under App in the sidebar: what runs now, what
   waits and why ("Waiting for CS2 to close"), the last 50 results, and
   each failure with its sentence and a **Try again** button. The
   Matches page keeps one line that links to it.
6. **Search, filter and sort** on Matches: type a map or a player's
   name; filter by map, by win or loss, and by "has flags to review";
   sort by any column of the table by clicking its head.
7. **A library that stays fast at 5,000 matches,** checked against a
   generated library (an `xtask` command that writes 5,000 index rows
   and small bundles).

## Calls (all proposals)

| # | Call | Why |
|---|------|-----|
| 1 | Folders are polled every 30 seconds, not watched through OS events. | A few folders cost nothing to list; polling works the same on every system, survives network drives and needs no new thread type. |
| 2 | A file is taken once its size and change time have not moved for 10 seconds and it opens for reading. | CS2 and browsers write a demo over many seconds; reading it early gives a truncated demo. |
| 3 | Every file seen is remembered by path, size and change time in a new `seen_files` index table. | A demo you deleted from the library is not imported again, and a restart does not queue the whole folder again. The match ID still collapses the same demo found twice. |
| 4 | CS2's replays folder is watched from the first run; your own folders are added in Settings. Downloads is not watched unless you add it. | The replays folder only ever holds demos; Downloads holds everything else too. |
| 5 | Background parse work waits while `cs2.exe` runs, checked with the same `tasklist` call the recorder uses, and also while clips record. | "Nothing heavy runs while CS2 is open" is the slice's first proof. |
| 6 | Failure handling by class: **Transient** is retried after 1 minute, 10 minutes and 1 hour, then shown; **NotReady** is retried when the file stops changing; **NeedsUser** waits for **Try again**; **Unsupported** waits for the next app update and is retried then; **Corrupt** is shown and never retried; **Bug** is retried once, then shown with **Copy details**. | One rule per class keeps the retry logic in the engine and testable. |
| 7 | Retry state is kept on the job row (attempts, next try), not in memory. | A retry survives closing the app. |
| 8 | The stale-match scan reads stamps kept in the index instead of opening every manifest. | At 5,000 matches, 5,000 manifest reads at each start is too slow; one query is not. |
| 9 | Budgets at 5,000 matches: Matches page lists in under 50 ms from the index, app start under 1 s to the first frame, stale scan under 100 ms. | Measurable in CI with the generated library, on the 4-core runner. |
| 10 | A crash mid-import is proved by a test that kills the helper during its write: staging is cleaned at the next open and the job runs again. | The job and staging pieces exist; this is the proof the spec asks for. |
| 11 | HLTV's `.rar` archives are not unpacked. | No pure-Rust RAR reader with a licence we accept; you can unpack them by hand. |

## What is assumed

- CS2 keeps downloaded matches as `.dem` files in
  `game\csgo\replays` under its install folder. To be confirmed on your
  PC: download one match in CS2's Watch tab and look there.
- Valve's share-code downloads and FACEIT's downloads are `.dem.bz2`,
  `.dem.gz` or `.dem.zst`. Unknown kinds are refused with a sentence.

## Not in this slice

Fetching matches from Steam or FACEIT (slice 7), first-run setup
(slice 7), pruning old demos (later), and anything that needs your
Windows PC to build. The watched-folder path to CS2 and the `tasklist`
check run only on Windows and are tested through their seams here.

## How it would be built

One pull request, in the usual layers: engine (watch plan, unpack
kinds, retry plan per failure class, seen-file rows, run conditions),
`driver_os` (folder listing, CS2 replays folder), `driver_library`
(unpacking), `driver_sqlite` (`seen_files`, retry columns, stamps),
a `csmango_feature_activity` crate, and the window (Activity screen,
Library card in Settings, search and sort on Matches).
