# demoparser2, vendored

The Rust core of [demoparser2](https://github.com/LaihoE/demoparser) (MIT, see
`LICENSE`): the `parser` crate and its protobuf crate `csgoproto`.

- Upstream commit: `2e83bd2b0308d7e04e45067b476441b2026ad3c4` (v0.42.2 plus 13 commits, December 12, 2026).
- Taken from `src/parser` and `src/csgoproto`.

## What differs from upstream

Upstream's build scripts clone SteamDatabase/GameTracking-CS2 at its newest
commit on every clean build and regenerate `csgoproto/src/protobuf.rs` and the
maps from it. That needs the network and the protobuf compiler, and two builds
of one commit can differ. The generated files are committed upstream, so this
copy keeps them and removes the step:

- `parser/build.rs` and `csgoproto/build.rs` are removed, with `prost-build`.
- The generator itself is removed: `csgoproto/src/main.rs`,
  `csgoproto/src/parser.rs`, `csgoproto/update_protos.py`, and `winnow`, which
  only the generator used.
- `parser/src/bin`, `parser/src/e2e_test.rs` (and its `mod` line in `lib.rs`)
  and `parser/test_demo.dem` are removed: upstream's own tools and tests.

- Both manifests gain `license = "MIT"` and `publish = false`, so the licence
  check reads what `LICENSE` says.

No source line is changed otherwise. `rustfmt.toml` turns formatting off here, so
`cargo fmt --all` leaves the code as upstream wrote it.

## Updating

Copy the two crates from the new upstream commit, apply the removals above,
and change the commit here and in `csmango_driver_demoparser`: a test holds the
two together. Then run the fixture tests. If the `decode` line of a file in
`fixtures/pinned` moved, the new copy reads a demo otherwise than the old one
did: raise `DECODE_VERSION` in the engine's `constants.rs`, and every stored
match is decoded again in the background. Only `csmango_driver_demoparser` may
depend on these crates.
