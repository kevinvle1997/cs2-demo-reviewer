# CsMango conventions

How this app's Rust is structured. Each rule says what to do and why, so it
isn't reopened. Breaking one is a design change, not a tweak.

## The process

The app is a pipeline, and every feature fits into it rather than beside it.

1. **Read once.** Decoding a demo builds a stored match of what the demo
   states, with ids that never move. Never rebuild it in place: a change to
   how it's kept bumps a format version, and the demo is decoded again in the
   background.
2. **Facts and judgments stay apart.** The stored match holds only what the
   demo says. What we think of it (was this duel a whiff?) is computed by
   rules and kept separately, stamped with the rule and thresholds that made
   it, so what invalidates a judgment never touches the facts.
3. **One ordered list of rules.** Every rule is one entry in one explicit
   list, and a review queue is that list applied in order. The app never
   changes a demo, so there is no edit list and no undo.
4. **A view is rebuilt from the stored match.** No hidden state between
   operations. A cache waits for a measurement that asks for it.
5. **Say what will happen before it happens.** The check that predicts and
   the code that performs share one plan value (`ResourcePlan`, `FramePlan`),
   so the prediction describes exactly what gets done.
6. **Verify by re-reading the output**, never by trusting the write.
7. **Never skip silently.** A fallback, refusal or dropped item says why, in
   a plain sentence that reaches the user.
8. **A fast preview may be optimistic; the engine's result replaces it,
   visibly.** A preview that quietly lies is worse than one that settles.

## Layout and seams

- The layers are crates, so Cargo enforces them, and a test over
  `cargo metadata` (`crates/xtask/tests/layers.rs`) holds what Cargo can't:
  - `csmango_engine`: pure Rust, no UI framework, no foreign library, no
    file, no clock.
  - `csmango_driver_<lib>`: the only crate that depends on that library.
    `sysinfo` and `dirs` belong to `csmango_driver_os`, demoparser2 to
    `csmango_driver_demoparser`, `zstd` and `blake3` to
    `csmango_driver_library`, `parquet` to `csmango_driver_parquet`,
    `rusqlite` to `csmango_driver_sqlite`, `ureq` and `zip` to
    `csmango_driver_download`.
  - `csmango_feature_<feature>`: one crate per feature, each owning its
    commands, types, errors and constants. A feature depends on the engine
    alone, and only through what its `lib.rs` re-exports. Why: one feature
    never reaches into another, and the engine can move its insides.
  - `csmango`: the app shell, the only crate that depends on GPUI. It never
    links the demo driver: a demo is parsed in another process.
  - `csmango_worker`: the worker shell, the only one that links the demo
    driver. It links no GPUI and no async runtime.
- No async runtime below the shells. The app shell uses GPUI's own executor.
- Inside the engine, modules depend in one order, lowest first, as `lib.rs`
  lists them: types and constants, plumbing (problems, words, log), the
  driver traits, domain modules, the planners, then the entries. Why: no cycle.
- The engine's `lib.rs` offers each module whole (`pub use module::*;`), so
  `pub` on an item is what offers it and `pub(crate)` is what keeps it in.
  Why: a second list of every name was the file every change met in.
- **A trait waits for its second implementation.** Two exceptions: a seam a
  shell injects at its edge (a driver), so a test double plugs in at one
  place, and `Rule`, which is a trait from the first rule because the rule
  list is built to be extended.

```rust
pub trait DemoDriver { /* plain methods, our types in and out */ }
pub fn demo_header(demo: &[u8], driver: &dyn DemoDriver) -> Result<DemoHeader, Failed>;
```

- The driver's contract, so a second driver needn't copy the first's quirks:
  - It fails one way: `DriverError` carrying the `Reason`.
  - The library's types and strings stop at the driver, mapped to our enums.
  - It reports what the file or the PC says. The engine makes the decisions.
  - Its crate gives the engine a fixed, small set of things (open, its error
    mapping, its build id) and does none of the engine's work.
- A hard-to-read API (FFI, a raw C binding) sits behind one small wrapper
  with plain methods, one module per concern. A load/free pair is a `Drop`
  guard, never cleanup at each caller. `unsafe` lives only there.

## All code

- Mostly pure functions over immutable data. I/O and mutation at the edges.
- A struct with methods is for state that has to stay consistent, or to be
  the one place a job is done (a controller). Anything else is a function
  over plain data.
- Share behaviour through functions or a trait, never a base-type hierarchy
  faked with `Deref`.
- YAGNI: build what the current slice calls for.
- Rule of three: don't share code until the third caller. A helper that only
  names a step is fine with one caller: it's for reading, not sharing.
- No `utils` or `helpers` modules. A helper lives next to its callers.
- Remove code with no caller, unless a comment says what will call it and
  when.

## Names

- Say what the thing is in plain words a newcomer would search for.
- Name a value for what it holds, and name what an index means before using
  it.
- Name a type for what it is, not its place in the architecture:
  `Demoparser2Driver`, not `Backend`. The one exception is
  `<Action>Controller`, named for its place on purpose.
- A function that returns something is named for what it returns
  (`view_fitting(panel)`). A yes/no function reads as its question. State
  facts, not judgments.
- One term per idea, kept in the glossary below: the code's name, the user's
  word, and what it is. Add a row the first time two names for one idea turn
  up. Why: synonyms breed.

## Comments

- The default is none. Write one only for what names, types and code can't
  say: why, an outside constraint (a file format, a library's quirk), a
  surprise, or the reason for a bound. One line.
- A comment that restates its name, its signature or the line below it goes.
  So does a `///` that only says what a type, field or function is: no item
  gets a doc comment just for being there. `missing_docs` stays off: it asks
  for a doc everywhere and gets the restating kind.
- What always stays: `// SAFETY:` on every `unsafe` block, a `reason = "..."`
  on every `#[expect]` or `#[allow]`, a tuning constant's why, and an early
  exit's why when its condition doesn't say it.
- A comment that needs a paragraph usually means a name or a helper is
  missing.

## Branches, functions, calls

- A choice over a closed set of kinds is an `enum` and a `match` with **no
  `_` arm**, each arm one call. Why: a new kind is a compile error at every
  place that must handle it. A wildcard drops it silently.
- A foreign `#[non_exhaustive]` enum needs its `_`: `#[expect(..., reason)]`
  in that library's mapping function, and nowhere else.
- No logic in match guards. If an arm needs a condition, its helper holds it.
- Flat, not nested: return early, one case per block, no `else` after a
  return.
- Name a compound condition before testing it.
- A loop that builds one result per item and branches to do it becomes a
  helper that returns one result, called from `.map()`.
- A function reads as its steps, each a call. Past about 40 lines it's doing
  several jobs, and each becomes a helper named for its result.
- More than three parameters become a struct of named fields, so a call reads
  without its signature. The app crate allows five: a GPUI callback already
  takes the window and the context, and the count includes `self`.
- Numbers that mean different things are newtypes (`SteamId(u64)`,
  `GameBuild(u32)`). A number that takes only a few values is an enum.

## Data

Three kinds of struct, and each one is plainly one of them.

- **A value:** `#[derive(Clone, Debug, PartialEq)]`, public fields, no
  getters.
- **A holder of changing state:** private fields, `Default + PartialEq`, and
  every change through its own `&mut self` methods. Why: the holder alone
  shows every way it changes.
- **Made of parts:** built once by a function named for what it makes,
  everything worked out there, no field filled in later, no `PartialEq`.
  Outside its layer, call its methods, not its parts.

More:

- Nothing replaces a part to reset it. A holder forgets through its own
  method, named for what it forgets, and a test holds that it then equals a
  fresh one. Destructure `Self { .. }` in the method with every field named,
  so a field added later is a compile error until it's handled.
- **Per-tick data is columns, not records.** Positions for every player at
  every tick are stored and read as one column per field. Why: a match is
  millions of rows, and a replay reads a few fields of all of them.
- Process-wide state is a holder too, never a `static` map functions fill.
- A library's tuple or loose map becomes a named struct where it enters our
  code. Why: code reads fields by name, so a new field breaks nothing.
- One map of records, not parallel maps with the same keys.
- Related state is one small struct per concern, not a row of fields.
- A type kept on disk is saved and loaded beside its definition.
- **A bundle is made from the demo, the decode and the rules, and from
  nothing else**, so it can be made again at any time. What else is known
  of a match (the day it arrived, the file it came from) is kept beside the
  demo in its demo record, which is written once and never made again. The
  index is a copy of both, so emptying it loses neither.
- **A stored table is declared once**: a `TableSpec` naming its file and
  each column's name, kind and packing, with the two functions that turn
  rows into columns and back right under it. The table driver builds the
  file from the declaration alone and knows nothing of what a table means.
  Why: the writer, the reader and the manifest cannot drift apart.
- A field that can grow large (a demo, a cache) gets a short `Debug`.
- No wrapper that adds nothing over a std type or a public field.

## Errors and words

- A helper that can fail for several reasons returns one error type carrying
  the reason, handled once. `Option` only when `None` has one meaning.
- A `Problem` is a failure the user is told about: an enum variant with a
  stable snake_case key and the facts its sentence takes. Never rename a key.
- User-facing sentences live in a catalog file by key (`words/en.toml`).
  Below the UI, code names a sentence by key, `Message { key, facts }`, never
  by its text. Another language is a sibling file with the same keys and
  placeholders.
- A foreign library's errors become reasons in one function per library,
  beside its driver. Its error types never cross the seam. Why: a new failure
  is one arm, not another handler somewhere.
- An error nothing claims is a bug: the user gets the generic sentence, and
  the library's own text rides on the error, `Failed { problem, said }`, for
  the report. It is the one free text the app keeps, and it never goes to the
  log. A caller with nowhere to keep it lets `?` turn the `Failed` into its
  `Problem`. Why: a `&mut Vec<String>` on 27 functions, filled only on the
  way out with an error, was the error's own payload carried beside it.
- Don't guard against states that can't happen. Let them fail loudly, with
  `expect("why this holds")`, not a quiet `if let` that skips. `Result` is
  for what can really happen.
- A panic in a job takes that job, not the app: the worker boundary turns it
  into a Problem. A demo comes from someone else's server, so it is parsed
  where a crash or a hang can be contained: a size cap before parsing, a
  timeout, and a process of its own.

## Logging

- One door: `write_log_line` in the engine. Nothing else writes a log line or
  prints.
- Every line is a `LogEvent` variant with its outcome (noted, skipped,
  failed) and usual level, plus typed fields. Why: every line the app can
  write is listed in one place.
- A field is a number, a bool, one of our enums, or `&'static str` for text
  the program wrote itself. Never a `String`: it may be a player's name or a
  path, and the user's content never reaches a log.
- What one operation did on the way (waits, counts) is tallied onto its one
  summary line, not written as lines of its own. Why: a slow operation
  explains itself, and reading the log is a group-by with no joins.
- A failure's own words go to `logs/failures.txt`, through
  `write_failure_down`, and never to the log: a panic's text, what a library
  said about an error, what the worker prints about a demo. They may name a
  file or a player. The log gets one typed line that says when to look
  there. Why: with no console in a release build, those words went nowhere,
  and the log has to stay safe to paste anywhere.
- A thread the app starts is named, and a panic on it ends with a message
  to whoever waits for it: `start_job` for the store's jobs, `Stopped` for
  the store itself. Why: a thread that dies silently leaves a window that
  paints and answers nothing.

## Controllers and jobs

- One struct per user action, `<Action>Controller`, in its feature. It owns
  the action end to end: checks the request, sends the work to the workers,
  shapes the reply with every sentence in the user's language. Callers hand
  it the job and never do part of it themselves.
- It imports no UI framework. Its fields are the workers and the store.
- Every controller returns the same shape, `Result<Reply<T>, Problem>`.
- An action that only reads one of the user's files, changes it and writes it
  back is not a controller. The change is a method on the kept type (or one
  `SettingsChange` arm), and the store thread applies it with `change_kept`
  or `change_settings`. Why: seven controllers that each read, changed and
  saved one file were the same code seven times.
- A UI command or handler is as thin as it can be: read the input, call the
  controller, hand back what it returns. No shaping in the handler.
- The user's settings, judgments, notes and habits live once in the app, in
  `UserState`. A panel holds the entity and reads it when it draws; it never
  keeps its own copy. A panel whose own state follows from a change
  subscribes to that change's event. Why: eleven panels kept copies, and the
  window had to hand every new value to each of them.
- **Nothing on the frame path goes through a controller**, and neither does
  plain view state (which panel is open, play or pause). A frame reads what
  is already in memory and calls engine functions.
- The job is a free function beside its controller, named for what it does:
  the store, paths and plain data in, plain data out, nothing borrowed from
  the controller.
- Nothing blocking runs on the UI thread. Engine work goes to the workers,
  and disk goes to a background thread.
- A CLI calls engine functions directly, not controllers.

## Constants and caches

- Each crate keeps its tuning in `constants.rs`: thresholds, limits, timings,
  versions, each with a comment saying what it bounds and why that value.
- A limit that depends on the PC is not a constant: it is a field of the
  resource plan, worked out from the machine facts. Nothing is tuned to one
  machine.
- Any other constant stays in the module that reads it. A table one module
  reads is part of its logic.
- A number in a comparison is always named.
- Every padding, margin and gap in the app crate comes from `space.rs`, in
  pixels, on the scale 4, 8, 12, 16, 24, 32, 48. GPUI's `p_4()`-style
  helpers are rems, and at a 14 px rem they land on half pixels. Text sizes
  come from `style::TypeScale`, corners from `style::RADIUS_SM/MD/LG`, and
  control heights from `space::SMALL_CONTROL`/`CONTROL`. A test in
  `space.rs` reads the crate's source and refuses anything else.
- A table's rows are a small struct named for one row, not bare tuples.
- A cache is keyed by what its value is worked out from, never by a name
  another value could take. Bound it, and say what it holds and how much.
- **Stored flags, stats and tags are a cache of judgments**, kept per match
  so a library of matches opens without re-running every rule. Each is
  stamped with the rule and thresholds that made it, and a changed stamp
  recomputes it.
- **One function says whether a stored match is up to date**: `standing`
  in the engine's `bundle.rs`. It compares three things, in this order: the
  schema version (another one cannot be read at all), the decode version
  (another one is decoded again from the demo) and the stamps (other ones
  have the flags made again over the stored facts, and no fact table is
  rewritten). The import, the catch-up, opening a match and the index all
  ask it, and the index keeps the digest of exactly what it compares. A
  new thing that can make a stored match stale goes into that function, or
  into a stamp, and nowhere else.
- A version that a person has to raise is held by a test that fails when
  it was forgotten: `SCHEMA_VERSION` by what the tables are declared as,
  `DECODE_VERSION`, a rule's `version` and the model's by the lines in
  `fixtures/pinned`. Where the version can be worked out, it is: the weapon
  table's is taken from the table.
- A lookup that can fail remembers the value or the reason, once.

## How to add one

| To add | Do | Held by |
| --- | --- | --- |
| A Problem | One variant with its facts, one sentence under the same key, one arm in `failure_class` | Tests: every Problem has a sentence that takes exactly its facts, and no key is renamed |
| A sentence | A key in every language file; code names it by key | A test: every language has every key, with the same placeholders |
| A log line | One `LogEvent` variant, one arm each in `outcome` and `level` | A test: every event is one line of JSON with its level and outcome |
| A library failure | One `Reason` if it is new, one arm in that library's mapping function | A test of what each reason means, through the engine's entries |
| A foreign library | A driver crate that alone depends on it, and a row in the layer test's table | The layer test |
| A limit that depends on the PC | One field of the resource plan, worked out in `plan_resources` | The planner's tests on a small PC, a large one, and one short of memory |
| A constant | In the crate's `constants.rs`, with its why | The compiler: an unread constant is a warning, and a warning fails the build |
| A fixture demo | One row in `crates/xtask/src/fixtures.rs` with its SHA-256, and what the rules find in it as a file in `fixtures/pinned`, which the fixture test prints | The download checks the digest, and the fixture test holds the file on Windows and on Linux |
| A stored table | Its `TableSpec` in the engine, its two functions under it, one entry where the bundle's tables are listed and one where they are read | The import's read-back: a table that does not read back as it was built is never committed |
| A column | One line in the table's `TableSpec` and one in each of its two functions, in the same place in all three. Bump `SCHEMA_VERSION`: every stored match is then decoded again | The same read-back, the driver refuses a table that does not hold its declared columns, and a test fails when a declaration changed and `SCHEMA_VERSION` did not |
| A newer copy of the parser | The two crates in `third_party/demoparser`, the commit in its README and in the demo driver. Bump `DECODE_VERSION` in the engine if it reads a demo an earlier copy could read otherwise | Tests: the README and the driver name one commit, and the `decode` line of each file in `fixtures/pinned` fails when the facts of a fixture demo moved and the version did not |
| A join of the model | A field of `MatchModel`, built in `match_joins`, or in `match_model` if it needs a limit, which then goes into the `model` stamp. Bump `MODEL_VERSION` when a join would give something else for the same facts | The `model` line of each file in `fixtures/pinned` |
| A check of the gate | One `GateCheck` variant and the function that fails with it, called from `check_facts` | A test that builds the smallest demo that fails it |
| A user action | One that only changes a kept file: see "A setting". Any other: an `<Action>Controller` in its feature crate with its job beside it, one `StoreRequest` and the `StoreEvent` it answers with in the app's store thread, and a handler that only sends the request | The feature's tests against stores kept in memory |
| A map | One row of the engine's projection table, from the game's overview file | A test that a known position lands on its pixel |
| A rule | A `rules/<key>.rs` in the engine with its `RuleSpec` (key, version, tables it reads, thresholds each with its why, metrics, and each flag as a `FlagSpec`: a mistake with its topic and weight, or a highlight) and its `run`, one line in `RULES` in `rules/mod.rs`, its flags in `Flag`, its words, its scenarios in the engine's `tests/rules.rs`, and its line in each file of `fixtures/pinned`. Bump the `version` in its spec when it would flag a match differently | Tests: every rule has a scenario it flags, one it does not and one on each side of every threshold; every flag belongs to one rule; every rule, flag, threshold and kind of evidence has its words; a rule that finds something else in a fixture demo at the version it had fails the fixture test |
| A metric | One `MetricKind` variant with its key and its name in the words, named in its rule's `metrics()` and counted in its `measure()` as a part of a whole | Tests: every kind belongs to one rule, every rule measures only what it declares, every kind has its words |
| A gun, or a patch that changes one | One line of `data/weapons.toml` in the engine, in the newest block, or a new block with the build it holds `since`. Nothing to bump: stored flags are stamped with a number taken from the table | The weapon table's test, and the `weapons` line of each file in `fixtures/pinned` |
| A clip trigger | One line in `TRIGGERS` in the engine's `clips.rs`, with its key and what it follows, and its name in the words | Tests: every trigger has its own key and its words, and a rule in the list raises the flag it follows |
| A kind of evidence | One `EvidenceKind` variant, its sentence around `{value}` (and `{limit}`) under its name in snake case, and the label of its tile under `tile_<key>` | The same words test |
| A setting | One field of `Settings` with a serde default, so an older file still reads. If the user changes it in the app, one `SettingsChange` arm and its line in `Settings::change`, sent as `StoreRequest::ChangeSettings` | The settings driver's test, and the engine's `user_data` tests against a file kept in memory |
| A table of the index | Its SQL in the SQLite driver beside the functions that write and read it, a method on `IndexDriver`, and a bump of the driver's `INDEX_VERSION` with the steps that bring the version before up in place: the jobs, the taken files and the day each match was added are kept nowhere else | The driver's tests on a real file, one of them on a file as the version before left it |
| A key | One row of `SHORTCUTS` in the app's `keys.rs`: its keys, its scope and what it does in words. Something the app could not do yet is one variant of `AppCommand` and its arm in `run`. A hint or a tooltip that names the key asks the table for it (`key_on`, `key_in`), and is never written by hand | Tests: no key does two things on one screen, every key is one GPUI reads, every key is on the sheet of keys, every hint under a list names a key that works on its screen |
| A screen | One variant of `Screen` and its row in `SCREENS` in the app's `workspace/screen_table.rs`: its name in the log, the rail entry it is lit under, its line in the match's panel if it has one, and the scopes of its keys. Then its `Go to` row in `SHORTCUTS` and its arm wherever the compiler asks for one | Tests: every screen has one row and a name of its own, and a key leads to every screen |
| A panel that shows the open match | Where the panel is made, it subscribes to the replay panel's `MatchOpened`, and to `FindingsChanged` if it shows flags. The replay panel is the one writer of the open match and says when it has written | The window test of what the lists of a match hear |
| A text box or a menu | Nothing. While one holds the keyboard a key is its own, and only the keys that work anywhere run: the window is asked when the key arrives | The window tests that type into every text box of every screen, and under an open menu |

A new pattern worth following gets a row here.

## Tests

- Test behaviour through the public entry points, once, at the highest layer
  that shows it. No second copy one layer down.
- A branch gets its own test only if it's a user promise or a past bug.
- Structural tests are the exception: a holder's forget test, and every
  registry's "every X has Y" test, so a registry can't drift from its
  catalog. A new registry comes with its test.
- Check the real output: re-read what was written.
- A double comes in through the injected driver. Never a patch, never a mock
  of internals.
- **A driver that cannot run in CI gets a recorded double.** Steam, CS2 and
  FACEIT are not there, so the driver's real replies are recorded once and
  replayed behind the same trait.
  The recorder shows how. All it asks of the PC goes through one private
  trait (`Pc` in `csmango_driver_os`): each program it runs, each file it
  reads or moves, each wait. A run on a real PC is written down beside the
  log as a run transcript, and `replay_recorder_driver` takes the same code
  through such a file, with the job from its first line. The replay fails
  at the first line where the code no longer asks what it asked then, so a
  changed script says that its text has not met the game. The transcripts
  in `csmango_driver_os/tests/transcripts` were written by a person and say
  so in their first line. A `recorder-run-*.jsonl` from a real run goes
  beside them and is replayed the same way, and it also holds what the
  real programs answer. What a transcript's first line and names hold is
  the engine's (`run_transcript.rs`), since JSON is.
- A test that needs a real demo reads a fixture, is marked `#[ignore]` with
  the command that downloads it, and runs in CI.
- Tests use public names only.
- **The window is tested as a window.** `workspace/window_tests.rs` opens the
  app's own window with no screen, on a store that is a double. A test
  presses keys and clicks in it, says what the store would say, and reads
  what the window asked the store for. A cached view is drawn with
  `window.draw`: the Kit's `render_frame`, `click` and `press` draw every
  cached view anew, which hides a view that was never told.
- **The store's sequences are tested on the real store**, opened in a folder
  of the test's own (`store_thread/sequences.rs`). A test calls `start` and
  `handle` as the store's loop does, and hands on what a job sends back.
- What only Windows does (a file that cannot be renamed over while it is
  open, the task list) is tested under `#[cfg(windows)]` and run by the
  Windows job. Where Windows may answer either way, the test holds what
  must be true after both.
- Tests are named as sentences, and every assertion carries a message saying
  what was expected.
- No tests for fallbacks nothing real reaches, or races faked by patching.
- A new warning fails the build. Fix it. Don't allow it.

## Done

Done means this passes, locally and in CI, as the same command:

```
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

A written rule a lint can hold is in `[workspace.lints]` in the root
`Cargo.toml`, with a comment naming the rule it holds. The thresholds are in
`clippy.toml`: three parameters and 40 lines. A crate's own `clippy.toml`
replaces the workspace one, so `crates/csmango/clippy.toml` states both: five
parameters and 40 lines.

Review holds what no lint can: named numbers, comment discipline, the
glossary, and a `_` hidden in a tuple, a nested pattern or `matches!`.

## Glossary

| In the code | To the user | What it is |
| --- | --- | --- |
| engine | | The pure crate every other crate builds on |
| driver | | The one crate that talks to one outside library or system |
| shell | | A program: the app window or the worker |
| demo | demo | The `.dem` file a match was recorded to |
| demo header | | The map and game build a demo states |
| demo outline | | A demo's rounds and players, read without storing it |
| `Problem` | | A failure the user is told about, by a stable key |
| words file | | The catalog of user-facing sentences, by key |
| `LogEvent` | | One kind of line the app can log |
| time tally | | Times measured since the last summary, by what they were spent on and of which screen or request. Summed into the log every 5 minutes |
| performance report | performance report | Markdown written from the log since the last report: what is worth a look, then each area's numbers |
| machine facts | This PC | What the OS driver reports: threads, memory, free disk |
| resource plan | What CsMango will use | Every limit worked out from the machine facts |
| frame cost | frame time | UI-thread time spent drawing one frame |
| frame budget | frame budget | Half of one display refresh |
| frame reading | | The refresh interval and frame cost measured over recent frames |
| redraw | | How often the replay redraws: every refresh, or every second one |
| side | T, CT | Which side a player is on, which swaps at half time |
| team | team | The five players together, which stays fixed |
| fixture demo | | A public demo that tests read, downloaded and never committed |
| match ID | | The BLAKE3 hash of a demo's bytes, which names the match everywhere |
| library | library | The folder that holds every stored demo and its bundle |
| demo record | | What is known of a stored demo that the demo does not hold: the day it arrived and the file it came from. Written once beside the demo |
| bundle | | One match's table files and their manifest, in a folder of its own |
| manifest | | The file that lists a bundle's tables and what decoded them. Writing it is the commit |
| staging | | Where a demo or a bundle is written before it is moved into place |
| decoded demo | | What the demo driver hands over: the demo's own rows, typed and unjudged |
| fact table | | A table of what the demo says: players, rounds, kills, ticks, and the event tables |
| table declaration | | A `TableSpec`: a stored table's file and columns, stated once |
| row group | | Rows of a table file that are read together. The tick table has one a round |
| gate | | The checks decoded facts pass before anything is stored |
| decode stamp | | The decode version a bundle's facts were made under, which is compared, and the driver version, parser commit and game build, which are a record |
| standing | | Where a stored match stands against today's build and limits: current, flags to make again, to decode again, or unreadable |
| flags pass | | Making a stored match's flags again over its stored facts. It writes the two flag tables beside the pair in use, under names that carry the pass's number, and then a manifest that names them |
| shared stamp | | A stamp that is no rule's and that every rule answers to: `places`, `model`, `weapons` |
| match stat | | One count a rule made for one player in one match, kept in the index with the stamp of that rule, so that it can be summed over the matches today's rule made |
| slot | | A player's place in the match roster: one byte where a Steam ID is eight |
| round | round | A scored round. Warm-up and knife rounds are not rounds |
| index | | The SQLite file that lists matches and imports. It can be rebuilt from the library |
| match row | a match in the library list | The index's copy of what a bundle says about its match |
| job | import | One demo on its way into the library: queued, running, done or failed |
| worker line | | One line of JSON the worker prints for the app: a stage, or how the demo ended |
| open match | | A stored match in memory: everything but its ticks |
| playback | | Where a replay is: a round, a moment in it, a speed, playing or paused |
| replay | replay | An open match with its playback and the ticks of the round on show |
| map projection | | How a map's world lies on its radar image |
| store thread | | The app's one thread that touches the library and the index |
| reply | | What a controller returns: the answer and sentences to show beside it |
| lineup | | Who was in a round when it went live, one bit a slot |
| event table | | A fact table of things that happen: damages, shots, blinds, grenades, bomb, purchases |
| grenade path | | Where a thrown grenade was at each tick until it went off |
| round events | | The rows of the event tables that belong to one round |
| timeline mark | the marks under the scrub bar | A kill, a bomb moment or a turning point of a round, placed as the bar places it |
| roster line | roster | One player at one moment: side, health, armor, money, weapon in hand |
| kill feed | kill feed | The round's latest kills at the moment on show |
| mark | | One thing the radar canvas draws: a player's dot, a grenade, the bomb |
| score line | scoreboard | One player's counts over the match. Shares are worked out from the counts |
| trade | traded | A death whose killer dies to the victim's team within five seconds |
| KAST | KAST | The share of rounds with a kill, an assist, a survival or a traded death |
| player round | | What one player did in one round: the row the scoreboard sums |
| model | | The fact tables joined into the rows rules ask about. Built in memory, never stored |
| death | | A kill seen from the player who died, with where both stood, the teammates alive and whether it was traded |
| grenade effect | | A flash or HE grenade that went off, with whom it blinded or hurt |
| rule | | Pure code that reads one match's facts and model and returns findings. One line of the rule list |
| flag | flag | What a finding says happened. Each belongs to one rule; its key is never renamed |
| highlight | good play | A flag that says something went well. Kept apart from the mistakes from the rule run on: never queued, judged, counted or offered as a habit |
| finding | flag (one of them) | One flagged moment for one player: flag, round, tick, severity, evidence. The flag, the player, the round and the tick of its event name it for good. Its place in a list (`event`) only orders it |
| evidence | the sentences under a flag | A measured value behind a finding, with the threshold it was held against |
| threshold | | A number a rule compares against, declared with its default, range and unit |
| severity | the order of the queue | A flag's weight, raised in a round the player's team lost |
| review queue | review queue | A match's findings that the filter shows, the gravest first |
| shot | bullet | One bullet from a gun: who fired, how fast they moved, whom it was meant for, how far it passed from them, what it hit |
| spray | spray | Bullets by one player a quarter second apart or less |
| engagement | fight | Every bullet two enemies meant for each other with no pause over three seconds, ended by one killing the other |
| metric | the numbers over the queue | One count a rule makes for one player over a match, kept as a part of a whole |
| aim view | Aim view | One fight seen from one of its players, tick by tick: crosshair error, speed, keys, spray, time to the first bullet. Built from one round, never stored |
| judgment | right, wrong | The user's word on one flag, kept with the evidence it was made on, outside the library. It names its flag as a finding is named, with the Steam ID for the player, so it finds the flag again after another decode |
| judgment changes | | The verdicts given since `judgments.json` was last written whole, one line each in `judgments.changes.jsonl` beside it, each naming the whole write it follows. The store holds the judgments in memory, adds a line for a verdict, and writes the file whole again a moment after the last one and at quit |
| weapon table | | Each gun's class and top speeds as a data file, keyed by game build |
| clip | clip | A recording of some ticks of a demo through one player's eyes, kept as one video file named by match, player, round, kill and view |
| trigger | | A kind of moment that gets clips without being asked: every death, or one flag |
| recording plan | | Every clip of one match for one player, with first and last ticks |
| pass | | One run forwards through a demo by the recorder. Two clips of the same ticks need two |
| take | | One clip of a run as it came out: recorded, missing or skipped |
| recorder | | The driver that starts the game and records a plan's clips in it |
| run transcript | | A recorder's run written down beside the log: the job, then one line for each thing asked of the PC with its answer. Folders are names in it and players are slots |
| need | | One thing the PC must be doing before work starts by itself: CS2 closed, Steam open, idle for a while, nothing in full screen. Asked before a run, so an unmet need spends no try |
| screen | | What the window shows beside the sidebar, one at a time: Home, Matches, Review, Deaths, Peeks, Scoreboard, Notes, Focus, Activity or Settings |
| table of screens | | Every screen, with its name in the log, where the sidebar shows it and the scopes of its keys. The sidebar, the keys of a screen and the log's name for it are read from it |
| sidebar | | The way around the app at the left: the library, the open match's own screens with their counts, and Settings. It folds down to its icons |
| stage | | The map and the one row that moves it, on the screens that play the match |
| strip of rounds | | A square for every round in the colour of the side that won it, with a dot over a round that holds a listed flag |
| short list | | The gravest five flags a list opens on, until the user asks for the rest or steps past them |
| flag topic | Positioning, Utility, Aim | What a flag is about. Every flag has one, and the queue's filter can show one alone |
| one at a time | | The review queue shown as one flag with its place in the queue, in place of the list |
| table of keys | | Every key the app answers to, with where it works and what it does. The bindings, the sheet of keys, the palette and every hint or tooltip that names a key are made from it |
| scope (of a key) | Anywhere, Screens, Lists, Replay, Review, Deaths | Where a key works. A screen has the keys of its scopes, and none of them while something lies over it. While a text box or a menu holds the keyboard, only the keys of Anywhere run |
| palette | | The field that Ctrl K opens over the screen, to search everything the app can do and every match by typing |
| sheet of keys | | The card that the question mark opens over the screen, listing every key by scope |
| Premier look | a look (Settings > Premier) | Asking Steam for the player's new Premier and Competitive matches and downloading each one's demo into the Premier downloads folder, from where it imports like a dropped demo |
| Steam helper | Steam helper | boiler-writter, the program that asks the game coordinator through the Steam app already running on the PC. Downloaded at setup, never shipped |
| game coordinator | CS2's servers | Valve's service that lists a player's matches and where their demos are |
| share code | share code | The `CSGO-…` text that names one match: its id, outcome id and token |
| chain | | Asking Steam's Web API for the share code after a known one, over and over, to reach matches older than the last eight |
| Premier record | | `premier.json`: what the looks have done, so a demo is downloaded once and the chain goes on from where it stopped |

## Keeping these rules

- A rule is a short rule, its example, and the why that stops it reopening.
  No history, no dates, no work to come: that's the commit and its PR.
- Each rule has one home. Another file that needs it points there.
- A design choice a PR shouldn't move is written down with its why and what
  was rejected. Reopen one only with evidence, and say what it is.
- A correction made twice goes into the matching rule.
- Work not merged yet lives in an issue, nowhere else.
