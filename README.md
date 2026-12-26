# CsMango

A desktop app for reviewing your own Counter-Strike 2 demos. It imports a
demo, flags the moments worth a second look, and replays them on the map.
It runs locally, targets Windows first, and is written in Rust on
[GPUI](https://gpui.rs) and GPUI Kit.

![Reviewing a match on Mirage](docs/img/review.png)

## What it does

- **Import**: drop `.dem` files on the window, or let it watch CS2's replays
  folder, or switch on **Settings > Premier** and it downloads your new
  Premier and Competitive demos from Valve by itself. Each demo is parsed
  once and stored compressed, with every tick, so a match opens without
  parsing it again. With a free FACEIT API key, Matches lists your FACEIT
  matches that aren't imported yet: Get demo opens the match room, and the
  file you download there imports from Downloads.
- **Review**: a fixed list of rules flags untraded deaths, team flashes,
  wasted utility, whiffed duels, spray drift and more. Each flag
  shows what was measured, and you mark it right or wrong. Your jiggle
  peeks, tight swings and wide swings are counted per match, with the
  fights each one led to, and listed on a Peeks screen with a clip for
  each peek that starts a fight.
- **Replay**: a 2D radar replay with grenades, the bomb, a kill feed and an
  aim view for duels.
- **Clips**: records your deaths in CS2 through HLAE, from your view and the
  killer's, when the game is closed and the PC is idle.

Your demos and stats never leave the PC. The app asks Valve for your
matches only when Premier downloads are on, and FACEIT, by your Steam ID,
only when you give a FACEIT key. Logs hold numbers, never names or paths.

## Building

Install [rustup](https://rustup.rs). `rust-toolchain.toml` pins the toolchain.

- **Windows**: Visual Studio Build Tools with "Desktop development with C++".
  GPUI compiles its shaders with the Windows SDK's `fxc.exe`; set
  `GPUI_FXC_PATH` if it isn't found.
- **Linux**: `libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
  libfontconfig-dev libasound2-dev` and a Vulkan driver.
- **macOS**: Xcode command line tools.

```
cargo run -p csmango                                  # the app
cargo run --release -p csmango_worker -- parse match.dem
```

The first debug build takes a few minutes, since GPUI pulls in about 550
crates.

To run the app at release speed while changing it, use the `preview`
profile. It skips whole-program optimisation and builds incrementally, so a
one-line change rebuilds in about 7 seconds instead of about 3 minutes.
Measure and ship with `--release`.

```
cargo run --profile preview -p csmango
```

## Checks

CI runs the same command:

```
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

Tests that read a real demo are ignored until the fixtures are downloaded:

```
cargo xtask fixtures
cargo test --workspace -- --include-ignored
```

One of them compares what each rule finds in a fixture demo with its file in
`fixtures/pinned`. When a change moves a flag, the test fails and prints the
file as it would be now.

`cargo bench -p csmango_engine` runs the frame-path benchmarks.

## Layout

| Crates | Role |
| --- | --- |
| `csmango_engine` | Domain logic: the match model, rules, planners and driver traits. No I/O. |
| `csmango_driver_*` | One crate per outside dependency: OS, demoparser2, SQLite, Parquet, library files, downloads. |
| `csmango_feature_*` | One crate per feature: import, library, replay, review, clips, habits, notes. |
| `csmango` | The GPUI app. |
| `csmango_worker` | The command-line worker that parses demos in a separate process. |
| `xtask` | Fixture downloads and the test that enforces the layering. |

[CONVENTIONS.md](CONVENTIONS.md) explains the layering and the rules the code
follows. `third_party/demoparser` is demoparser2 vendored at a pinned commit,
so a build needs no network or protobuf compiler.
[docs/history](docs/history) holds the design notes written before each part
was built.

## Licence

[MIT](LICENSE). The vendored demoparser2 and the Phosphor icons in
`crates/csmango/icons` keep their own MIT licences, and so does
[boiler-writter](https://github.com/akiver/boiler-writter), the Steam helper
that Settings > Premier downloads. CsMango isn't made by or
affiliated with Valve.
