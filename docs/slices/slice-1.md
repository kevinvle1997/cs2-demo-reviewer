# Slice 1: one demo, end to end

The design note for slice 1 of the [architecture spec](https://claude.ai/artifact/8wC7B5vPo3LuxzrayZEYFv).
The slice was built in two parts, and both are in this pull request. Part 2
has its own section below, after the tests of part 1.

| Part | Holds |
| --- | --- |
| 1. Store, decode, read back | The library folder, the fact tables, the validation gate, the Parquet files, the manifest, and `csmango_worker import` |
| 2. Index and window | The SQLite index, the job queue that supervises one worker, the three feature crates, the library list, the drop target and the radar replay |

## At the end of part 1 you can

- Run `csmango_worker import <demo>` and find the demo compressed in the
  library with its tables beside it, checked by reading them back.
- Run it again and be told the match is already there.
- Read the report: what was stored, how large it is, and how long each
  stage and each read took.

```
valve-de_mirage-472514809.dem
  Match       01fdf65659abd603d3149661813ce9b65a56e05d568709c7921685760051a088
  Map         de_mirage
  Game build  14169
  Stored      13 rounds, 10 players, 78 kills, 413470 tick rows
  Demo        80.3 MB, kept as 48.2 MB (60.1%)
  Tables      1.0 MB (1.3% of the demo)
  Timings     read 50 ms, store 2218 ms, decode 207 ms, write 51 ms, check 12 ms, total 2538 ms
  Read back   round 1 in 0.8 ms, the whole match in 8.6 ms
```

## Crates

| Crate | Layer | Holds in this part | Depends on |
| --- | --- | --- | --- |
| `csmango_engine` | Engine | Match ID, ticks, slots and teams. The decoded demo, the fact tables and their declarations, the gate, the manifest, the import plan, and the entries `import_demo`, `stored_match` and `stored_round` | Nothing of ours |
| `csmango_driver_demoparser` | Driver | `decode`: round markers and kills in an event pass, seven per-tick columns in a tick pass | Engine, demoparser2 |
| `csmango_driver_library` | Driver | The library folder: match ID, the zstd demo store with read-back, staging, and the commit by rename | Engine, `zstd`, `blake3` |
| `csmango_driver_parquet` | Driver | Writes and reads columns and row groups as the engine declares them | Engine, `parquet` |
| `csmango_worker` | Shell | The `import` command | Engine, the four drivers |

## The library folder

```
library/
  demos/01/01fd…a088.dem.zst      every demo, zstd level 9, named by its match ID
  bundles/01/01fd…a088/
    manifest.json                 schema version, decode stamp, and each table's columns, rows, size and digest
    players.parquet  rounds.parquet  kills.parquet
    ticks.parquet                 one row group per round
  staging/                        a bundle or a demo while it is being written
```

Without `--library`, the worker uses `library` inside CsMango's data folder
(`%LOCALAPPDATA%\CsMango` on Windows).

## Tables and columns

| Table | One row per | Columns |
| --- | --- | --- |
| `players` | Player | `slot`, `steam_id`, `name`, `team` |
| `rounds` | Scored round | `number`, `start`, `freeze_end`, `end`, `last`, `winner`, `reason` |
| `kills` | Kill inside a scored round | `round`, `tick`, `victim`, `attacker`, `assister`, `weapon`, `headshot` |
| `ticks` | Player at each tick | `round`, `player`, `tick`, `x`, `y`, `z`, `yaw`, `health`, `alive`, `presence` |

Every file also opens with a `match_id` column. Slice 2 widens `ticks` and
adds the other event tables.

## The import, stage by stage

1. **Plan.** The demo's size is checked, its match ID is its BLAKE3 hash,
   and its header gives the game build. If the library holds a bundle with
   today's schema version, driver version, parser commit and that game
   build, the plan is to keep it and nothing else happens.
2. **Store.** The demo is compressed into staging, read back and hashed
   again, then moved into place.
3. **Decode.** The driver decodes events and tick columns in two passes.
   The engine builds rounds, the roster, kills and the per-round tick
   tables, and the gate checks them.
4. **Write.** Each table is written into staging, and the manifest lists
   each file as the disk has it.
5. **Check.** Every table is read back from staging and compared with what
   was decoded. Only if they are equal is the manifest written and the
   bundle moved into place.

The gate's seven checks: at least one scored round, a winner for each,
rounds counted from 1, round ticks in order, one to five players a team, at
least one player present in each round, and no position outside the world.

## Measurements

Release build on a 4-core cloud machine, one run each. The demos are public
ones from awpy-fixtures. Only the first is downloaded by CI.

| Demo | Size | Rounds | Tick rows | Demo kept as | Tables | Store | Decode | Write | Check | Read round 1 | Read whole match |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Valve matchmaking, Mirage, 13-0 | 80.3 MB | 13 | 413,470 | 48.2 MB (60.1%) | 1.0 MB (1.3%) | 2.2 s | 0.21 s | 0.05 s | 0.01 s | 0.8 ms | 8.6 ms |
| FACEIT, Mirage, 16-14 | 417.9 MB | 30 | 1,951,190 | 256.8 MB (61.5%) | 6.8 MB (1.6%) | 10.1 s | 1.00 s | 0.24 s | 0.05 s | 1.4 ms | 46.6 ms |
| Tournament, Inferno, 13-10 | 513.8 MB | 23 | 2,294,200 | 321.7 MB (62.6%) | 9.3 MB (1.8%) | 12.3 s | 1.01 s | 0.30 s | 0.07 s | 1.8 ms | 46.6 ms |

Against the spec's budgets:

- **Import a local demo to ready**, 10 s per 100 MB on four cores: 2.7 to
  3.2 s per 100 MB on one core. Compressing the demo and reading it back is
  about 87% of it.
- **Open a stored match to the first replay frame**, 100 ms: reading one
  round takes under 2 ms.
- **Whole match in memory**, 300 ms: 47 ms for the two long matches.
- **Disk per match**, bundle under 15% of the demo: under 2% with seven
  tick columns. Slice 2 adds columns and measures again.
- **Demo stored at about 74%**: 60 to 63% on these three.

Frame time and scrub need a real graphics card, so they are yours to read
off the frame-time panel. Open time and memory are measured in part 2.

## Tests

- The fact tables: rounds, the roster and teams, tick rows found by slot
  and tick, kills, restarts, knife rounds, a late joiner, and three gate
  failures, each from a small demo written out by hand.
- The import entry against a library and tables kept in memory: a match
  reads back as decoded, a second import does nothing, another driver
  build decodes again, tables that read back differently are never
  committed, and a missing match or round is reported as damaged.
- The Parquet driver: every kind of column and every packing reads back
  as written, whole or one group at a time, and a damaged, missing or
  wrongly declared file fails in the right way.
- The library driver, on a scratch folder: a demo is stored once and
  smaller, a bundle has no manifest until it is committed, and a second
  commit replaces the first.
- The worker's `import` against the fixture demo, twice. CI runs it.
- The manifest reads back, and a stored match is stale once the schema,
  the driver, the parser or the game build differs.

## Part 2: the index, the job queue and the window

### At the end of part 2 you can

- Drop demo files anywhere on the window, or onto `csmango.exe`. Each
  becomes an import in the library panel that names its stage as it runs:
  storing the demo, reading it, writing its tables, checking them.
- See each finished match in the library list with its map and score, and
  see a file that could not be imported with the reason in a sentence.
- Close the app in the middle of an import and find it picked up again
  when the app starts.
- Click a match and watch it on the radar: play and pause, five speeds,
  a scrub bar across the round, and the previous and next round.

![A round of a stored match playing in the window](img/slice-1-window.png)

The picture shows the plain grid the replay draws on until a map's radar
image has arrived. Radar images are not in this repository: the app
downloads them the first time one is missing (call 26).

### Crates added

| Crate | Layer | Holds | Depends on |
| --- | --- | --- | --- |
| `csmango_driver_sqlite` | Driver | The index file: the list of matches and the jobs | Engine, `rusqlite` |
| `csmango_driver_download` | Driver | One zip archive fetched over HTTPS and unpacked in memory | Engine, `ureq`, `zip` |
| `csmango_feature_import` | Feature | `ImportDemosController`, `ClearFailedImportsController`, and the job `run_import_job` | Engine |
| `csmango_feature_library` | Feature | `ListMatchesController` and the job `list_match` | Engine |
| `csmango_feature_replay` | Feature | `OpenMatchController`, the job `load_round`, and `Replay`, the state of a match on show, and `FetchRadarImagesController` | Engine |

The engine gained the index stage (`index_match`, `plan_index`,
`refresh_index`), jobs and worker supervision (`JobRow`, `supervise`),
playback (`Playback`, `advance`, `apply`), the map numbers, and the replay
scene. `csmango_driver_os` gained the worker process.

### How the app is wired

```
UI thread            store thread                      job thread            worker process
---------            ------------                      ----------            --------------
drop, click  --Ask-> controllers and jobs
                     library, tables, index (SQLite)
                     starts a job ------------------>  run_import_job  ----> csmango_worker import --lines
panels      <-Told-- matches, imports, sentences  <--  progress, end   <---- one JSON line per stage
frame: Replay::fill (memory only)
```

- One **store thread** owns the library, the table files and the index, so
  the index has one writer and nothing on the UI thread touches the disk.
  The window sends it an `Ask` and is told what happened.
- One **job thread** per running import does nothing but wait on the
  worker process and pass its lines on. One import runs at a time.
- The **frame path** reads what is already in memory: `Replay` holds the
  open match and one round's ticks, and a frame calls the engine's
  `fill_replay_draw_list`. Moving to another round asks the store thread
  for its ticks, and the replay waits the millisecond or two that takes.

### The index

`index.sqlite` in CsMango's data folder, with two tables. `matches` has a
row per match: map, game build, rounds, score, players, kills, the digest
of the bundle's manifest, and when it was added. `jobs` has a row per
import that is not done. Every field of a match row is a copy of what the
bundle says, so the index can be deleted: at start the app lists the
library's bundles, adds the ones the index lacks or holds stale, and
removes rows whose bundle is gone.

### Jobs and the worker

A job is `Queued`, `Running` with its stage, `Done` or `Failed` with its
Problem. The app starts the worker as
`csmango_worker import --lines --library <folder> <demo>` and reads one
line of JSON per stage, then a last line:

```
{"line":"stage","stage":"store"}
{"line":"stage","stage":"decode"}
{"line":"stage","stage":"write"}
{"line":"stage","stage":"check"}
{"line":"imported","match_id":"01fd…a088"}
```

A job ends as the last line says. A worker that ends without one, or that
is stopped after five quiet minutes, fails its job with a sentence that
says so. Because a bundle only counts once its manifest is written, a
worker killed mid-import leaves no match behind, and the same demo
imported again goes through.

### The replay

- 64 ticks a second, times the speed: 0.25, 0.5, 1, 2 or 4.
- Between two ticks a player is drawn part of the way from one to the
  other, so motion is smooth at any refresh rate.
- A dot per player in the side's colour with a small mark where the
  player looks. A dead player is a smaller, faded dot.
- World positions land on the 1024-pixel radar by the game's own overview
  numbers, which the engine holds for fourteen maps. A map it does not
  know is fitted around where the players stood.

### Measurements, part 2

Release build, same 4-core cloud machine, software rendering.

| Demo | Import through the app | Open (match and round 1 from disk) |
| --- | --- | --- |
| Valve matchmaking, Mirage, 13-0 | 2.2 s | 1.7 ms |
| FACEIT, Mirage, 16-14 | 10.3 s | 3.2 ms |
| Tournament, Inferno, 13-10 | 12.3 s | 2.2 to 3.1 ms |

- **Open a stored match**, budget 100 ms: about 3 ms to read it. Decoding
  the radar image and the first frame come on top and are not measured
  here.
- **The engine's share of a replay frame**: 117 ns for ten players
  (`cargo bench -p csmango_engine`), against a budget of 2.1 ms at 240 Hz.
- **Memory**: 257 MB for the whole app after opening all three matches in
  turn, software renderer included.
- **Index**: 4 KB for three matches.
- **Frame time and scrub**: not measurable without a graphics card. The
  frame-time panel shows both while a replay plays, and its check button
  now measures whatever the window is drawing.

### Tests, part 2

- Index stage: a match is listed with what its bundle says, the plan adds
  what is new or stale and removes what is gone, a deleted index is built
  again, and one unreadable match does not stop the rest.
- Jobs: numbering, the oldest queued job runs next, a job left running is
  queued again, a job's state reads back from its stored text, and
  supervision in every direction: progress, the last word, a worker that
  ends without one, a reported problem, five quiet minutes, and noise.
- The SQLite driver on real files: order, replace, remove, jobs, and a
  file that is not an index.
- The worker as a real process (`tests/supervised.rs`): a file that is not
  a demo fails its job, a program that is not there does not start, and a
  worker killed while it writes tables leaves no match and the job run
  again stores it.
- Playback: speed, running into the next round, stopping at the end,
  scrubbing, round buttons, and the lead-in before a round goes live.
- The replay scene: the map numbers, a fitted map, a player between two
  ticks, the dead and the absent.
- Radar images: which files of the archive are kept, a failed download
  is one sentence with the network's text kept aside, and a map name
  that is not a plain word gets no file. The download driver unpacks
  archives built in its tests, refuses a file over the limit and an
  address that is not HTTPS, and one test that runs only when asked
  fetches the real archive.
- The three feature crates against stores kept in memory.
- The window has no tests of its own. It was run here on a virtual
  display: three demos imported through the queue, each opened and played.

## Calls this note makes

Each is a choice the spec left open, or one where this part departs from
its sketch. Say so if one should go the other way.

1. **The table driver knows columns, not tables.** The engine declares a
   table once (`TableSpec`: file, columns, kinds, packing) beside the
   functions that save and load it. The Parquet driver builds the schema,
   the encodings and the reader from that declaration alone. A new table
   is engine code only.
2. **Five kinds of column**: floats, 32-bit and 64-bit whole numbers,
   flags and text. No column holds nulls: "the world" is `-1` in a column
   that names a player.
3. **Sides and teams are stored as short text** (`t`, `ct`, `a`, `b`), so
   a file reads sensibly in another tool. Per-tick presence is a number
   (0 absent, 1 T, 2 CT), because it has a row for every tick.
4. **The tick table stores `round`, `player` and `tick` in every row**,
   though each follows from the row's place. They cost almost nothing
   packed, and they let DuckDB or Polars query the file as it is.
5. **Packing**: byte-split floats, deltas for ticks, dictionaries for the
   columns with few values, zstd level 3 over all of it. A dictionary is
   used only where a column asks for one.
6. **A re-decode replaces the whole bundle folder.** Between removing the
   old folder and moving in the new one the match has no bundle, which
   reads as not decoded yet. Writing a single table beside the old ones,
   which the spec describes for rule results, arrives with slice 3.
7. **A table file's digest is checked when it is written, not each time
   it is read.** Hashing every file on open would be paid on every match
   opened. The digest is in the manifest for a repair job to use.
8. **The engine times the import's stages with a clock the shell passes
   in.** The engine still reads no clock of its own.
9. **Team A is the team that starts on the T side.** Slots run team A
   then team B, each by Steam ID, so a slot is the same on every decode.
10. **Bots are left out of the roster**, and so is a kill whose victim is
    not in it. A match with a bot filling in for a player who left is
    stored without that bot's rows.
11. **A round is a scored round.** Warm-up and knife rounds are not
    stored, and when a restart replays a round number the later one
    counts. `last` is the tick before the next round starts, so every
    tick from the first round's start belongs to exactly one round.
12. **A demo that fails the gate stores no tables**, but the demo itself
    is kept, so a later driver can read it.
13. **A missing or unreadable manifest is reported as a damaged match**,
    with the same sentence as a damaged table: import the demo again.
14. **One crate per feature**, named `csmango_feature_<feature>`, as you
    asked on December 15, 2026. The layer test holds it from this pull
    request on: a feature crate depends on the engine alone, so one
    feature never reaches into another.

Part 2 adds these:

15. **A round stores which team plays T** (`t_team`), so a score and a
    player's side are known without reading a tick. The score is shown
    team A first, and team A is the team that started on T.
16. **Threads live in the app shell, and no shared crate was needed.** The
    store thread and the job thread are in `crates/csmango/src/store_thread.rs`.
    A feature crate holds controllers and job functions that take the
    drivers they need. A shared crate can still come when a second
    feature needs the same scheduling.
17. **The worker is told its job on the command line**, and answers in
    lines of JSON. The spec has a job file. That arrives when a job
    carries more than a demo and a library, which is rule thresholds in
    slice 3 or 4.
18. **A job's outcome is its worker's last line and nothing else.** A
    stage line is progress, never an outcome.
19. **A worker is stopped after five quiet minutes.** The slowest stage
    measured took 13 s. A job whose worker crashed or was stopped is not
    run again on its own: the demo can be dropped again.
20. **One import at a time for now.** The resource plan already says how
    many workers this PC could run. Running them side by side comes with
    the hands-off library in slice 5.
21. **A done import leaves the list, and a failed one stays** with its
    sentence until "Clear failed imports" is pressed.
22. **The index is emptied when its schema version changes** and filled
    again from the library. Imports still waiting at that moment are lost.
23. **A controller's reply is `Reply<T>`**: the answer, and sentences for
    whatever else the user should be told.
24. **One new library in the app, `futures-channel`.** The store thread
    tells the window what happened through it, and GPUI's own executor
    waits on it. It is a channel, not a runtime.
25. **A replay enters a round three seconds before it goes live**, also
    when it plays on from the round before. The buy time is still there
    to scrub back into.
26. **No radar image is in the repository. The app downloads them on
    first use.** When a match is opened and `maps\<map>.png` is not in the
    data folder, the app fetches the radar archive of the awpy-data
    project from GitHub once (3 MB, every map), keeps each image in the
    maps folder, and shows the one it was waiting for. The match opens on
    the grid meanwhile. An image you put there yourself is never
    replaced. A PC that is offline is told once and asked again on the
    next start. The request carries nothing about you or your matches.
    This is the option recommended on the card in the project thread and
    it is easy to change: the choice is still yours. The download uses
    Windows' own TLS and trusted certificates (`ureq` with `native-tls`),
    so nothing is compiled in for it on Windows.
27. **A map with two levels is drawn flat for now**: players on the lower
    level of Nuke, Vertigo or Train are drawn where they stand on the
    upper image.
28. **The scrub bar is GPUI Kit's slider**, moved every frame while a
    replay plays. If the frame-time panel on your PC says that costs too
    much, it becomes a bar the canvas draws.
29. **What the worker logs is dropped when the app runs it.** The app logs
    the end of each import itself. Keeping a crashed worker's output
    beside its job comes with the activity view.
30. **Demos named on the app's command line are imported**, which is what
    dropping demos onto `csmango.exe` does.
31. **`--spike-a` keeps the slice 0 window**, test scene and all, so the
    frame-time check you have not run yet measures what it was built to.

## Glossary and how-to-add rows

- Glossary: *match ID*, *library*, *bundle*, *manifest*, *staging*, *fact
  table*, *table declaration*, *row group*, *gate*, *decode stamp*, *slot*,
  and from part 2 *index*, *match row*, *job*, *worker line*, *open match*,
  *playback*, *replay*, *map projection*, *store thread*, *reply*.
- How to add: a stored table, a column, a check of the gate, a user
  action, a map, and a table of the index.

## Not in this slice

Compressed demo files (`.dem.bz2`, `.dem.zst`), more than
one worker at a time, a date or a name for a match in the list, removing a
match, keyboard control of the replay, and every table and column that
slice 2 adds.

## Done when (the whole slice)

You drop one of your demos on the window, restart the app, open the match
in under 100 ms, and scrub at display rate with the frame-time display
inside its budget. Before that: CI is green, and three of your own demos
have gone through the window or `Import a demo.cmd` on the Windows PC.
