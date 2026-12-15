# Slice 1: one demo, end to end

The design note for slice 1 of the [architecture spec](https://claude.ai/artifact/8wC7B5vPo3LuxzrayZEYFv).
The slice lands in two pull requests. This note covers the first and says
what the second adds.

| Part | Holds | State |
| --- | --- | --- |
| 1. Store, decode, read back | The library folder, the fact tables, the validation gate, the Parquet files, the manifest, and `csmango_worker import` | This pull request |
| 2. Index and window | The SQLite index, the job queue that supervises one worker, the library list, the drop target and the radar replay | Next |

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

Frame time, scrub and memory are measured in part 2, with the window.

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
    feature never reaches into another. The first feature crate arrives
    in part 2, with the import controller and its job. Where the workers
    and the scheduler live is decided there.

## Glossary and how-to-add rows

- Glossary: *match ID*, *library*, *bundle*, *manifest*, *staging*, *fact
  table*, *table declaration*, *row group*, *gate*, *decode stamp*, *slot*.
- How to add: a stored table, a column, and a check of the gate.

## Not in this part

The SQLite index, the job queue and worker supervision, the window's
library list, drop target and replay, map images, compressed demo files
(`.dem.bz2`, `.dem.zst`), and every table and column that slice 2 adds.

## Done when (the whole slice)

You drop one of your demos on the window, restart the app, open the match
in under 100 ms, and scrub at display rate with the frame-time display
inside its budget. For part 1: CI is green, and `Import a demo.cmd` has
stored three of your own demos on the Windows PC.
