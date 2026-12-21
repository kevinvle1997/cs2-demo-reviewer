# CsMango

A desktop app for reviewing your own Counter-Strike 2 demos: it reads a demo,
finds the moments worth a second look, and plays them back. Local-first,
Windows first, written in Rust on [GPUI](https://gpui.rs) and GPUI Kit.

This repository is at **slice 0, the skeleton**: the workspace, the rules it
is built by, a window that draws a test scene and measures what a frame
costs, and a worker that reads a demo's map, game build, rounds and players.
The plan is in the [architecture spec](https://claude.ai/artifact/8wC7B5vPo3LuxzrayZEYFv),
and each slice starts from a short note in [`docs/slices`](docs/slices).

## Layout

| Crate | Layer | What it is |
| --- | --- | --- |
| [`csmango_engine`](crates/csmango_engine) | Engine | Pure logic: types, Problems, words, the log door, planners, the driver seams. No window, no file, no clock. |
| [`csmango_driver_os`](crates/csmango_driver_os) | Driver | The one crate that asks the operating system anything. |
| [`csmango_driver_demoparser`](crates/csmango_driver_demoparser) | Driver | The one crate that links demoparser2. |
| [`csmango`](crates/csmango) | Shell | The app window, and the one crate that knows GPUI. |
| [`csmango_worker`](crates/csmango_worker) | Shell | The command-line worker that parses demos. |
| [`xtask`](crates/xtask) | Tooling | The layer test and the fixture download. |

`third_party/demoparser` is demoparser2, vendored at a pinned commit so a
build needs no network and no protobuf compiler. Its README says what changed.

How the code is written, and why, is in [CONVENTIONS.md](CONVENTIONS.md).

## Build and run

You need [rustup](https://rustup.rs); the toolchain is pinned in
`rust-toolchain.toml` and installs itself.

- **Windows**: Visual Studio Build Tools with "Desktop development with C++",
  which brings the MSVC linker and the Windows SDK. GPUI compiles its shaders
  with the SDK's `fxc.exe`; set `GPUI_FXC_PATH` if it is not found.
- **Linux**: `libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev
  libfontconfig-dev libasound2-dev` and a Vulkan driver.
- **macOS**: Xcode command line tools.

```
cargo run -p csmango                          # the window
cargo run -p csmango -- --spike-a             # the frame-time check, then quit
cargo run --release -p csmango_worker -- parse path\to\match.dem
```

A first debug build of the window takes a few minutes: GPUI is about 550
crates.

## Done

A change is done when this passes, locally and in CI, as the same command:

```
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

Two tests read a real demo and are skipped until it is downloaded:

```
cargo xtask fixtures
cargo test -p csmango_driver_demoparser -p csmango_worker -- --ignored
```

`cargo nextest run --workspace` works too if you have nextest.
`cargo bench -p csmango_engine` runs the frame-path benchmarks.

## What the app writes

Everything goes under one data folder (`%LOCALAPPDATA%\CsMango` on Windows):
`logs\csmango.log`, which holds numbers and never a name or a path, and
`spike-a-report.txt`, the last frame-time report. Nothing leaves the PC.

## Licence

CsMango's own code is under the [MIT licence](LICENSE). The vendored
demoparser2 in `third_party/demoparser` and the Phosphor icons in
`crates/csmango/icons` keep their own MIT licences, in the `LICENSE` file
next to each. CsMango is not made by or affiliated with Valve.
