# gpui-radar (spike)

Throwaway prototype to judge Rust + [GPUI](https://gpui.rs) for the demo reviewer.
Loads a CS2 `.dem` with demoparser2's Rust core and replays player positions on a 2D radar.

## Run

```sh
# Linux build deps (Ubuntu): protobuf-compiler libxkbcommon-dev libxkbcommon-x11-dev
#   libwayland-dev libvulkan-dev libfontconfig-dev libxcb1-dev libssl-dev
./scripts/fetch_assets.sh          # sample demo (84 MB) + radar PNGs + map offsets into ./assets
cargo run -- assets/mirage.dem     # or run with no args and use "Open…"
```

Flags: `--tick N` start tick, `--play` autoplay, `--speed X`, `--parse-only <demo>` (no window, prints stats).

Keys: space play/pause, left/right seek 5 s (shift 30 s), up/down speed, `[` `]` previous/next round.
Drag the bar at the bottom to scrub. Ticks on the bar are round starts.

## Layout

- `src/demo.rs`: our layer over demoparser2. Turns its column store into `Replay`
  (per-tick frames of player state, rounds, kills) and holds the world-to-radar transform.
- `src/main.rs`: the GPUI app. One `Render` view, two `canvas` elements (radar overlay, scrub bar).
- `patches/xattr`: one-line fix so `gpui 0.2.2`'s dependency tree builds on current `libc`.

## Things that bit us

- `gpui 0.2.2` (Oct 2025) is the latest official crates.io release and does not build out of the
  box today: its transitive `xattr 0.2.3` references `libc::ENOATTR`, which newer `libc` removed
  on Linux. Fixed with `[patch.crates-io]`.
- demoparser2's Rust core is not on crates.io (git dependency, crate is named `parser`), has no
  documented Rust API (we copied the settings struct from its Python binding), needs `protoc`
  and clones a Valve protobuf repo from its `build.rs`, and panics in debug builds unless
  `overflow-checks = false` is set for it in *our* profile.
- demoparser2's `build.rs` also runs a nested `cargo run`, which deadlocks if `CARGO_TARGET_DIR` is
  set in the environment. Use `--target-dir` instead.
- Asking demoparser2 for events and per-tick props in one pass silently returns no tick data,
  so we parse twice (in parallel).
- On X11, GPUI only starts its frame loop after the window manager maps the window. Under bare
  Xvfb (CI, screenshots) nothing renders until you run a WM such as openbox.

Asset sources: demo from [awpy-fixtures](https://github.com/pnxenopoulos/awpy-fixtures), radar
images and `map_data.json` (`pos_x`, `pos_y`, `scale`) from
[awpy-data](https://github.com/pnxenopoulos/awpy-data). Radar art is Valve's, so it is fetched,
not committed.
