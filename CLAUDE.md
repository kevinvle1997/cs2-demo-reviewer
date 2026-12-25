# Notes for coding agents

Read [CONVENTIONS.md](CONVENTIONS.md) for how the code is laid out and the
rules it follows. This file is about not waiting longer than you have to.
Most of an agent's time in this repo goes to compiling Rust, so these numbers
come from a 4-core cloud box.

## Building

- A fresh box starts cold. `cargo test --workspace --no-run` takes about
  4.5 minutes the first time, and a release build of the app about 9. After
  that, builds are incremental.
- To run the app (screenshots, clicking through screens), build with the
  `preview` profile, not `--release`. After a one-line change it rebuilds in
  about 7 s, against about 170 s for release.

  ```
  cargo build --profile preview -p csmango -p csmango_worker
  ```

  Keep `--release` for timings that decide something, and for builds Kevin
  runs.
- While you iterate, test the crate you changed: `cargo test -p <crate>`.
  Run the full check from the README once, before you push.
- For a before and after comparison, use one checkout. A second checkout or
  worktree has its own empty `target` and starts a cold build again. Build
  the base commit, copy the binary out of `target/preview/`, switch back and
  build again.

## Waiting

- Run a build in the foreground with a long enough Bash timeout (up to
  600000 ms), not in the background with a fixed `sleep` after it. A cold
  release build is the one thing that can need longer than that.
- If something does run in the background, wait with a loop that ends as
  soon as it is done, such as `until grep -q Finished build.log; do sleep 5;
  done`, never `sleep 240`.

## Running the app with no screen

`scripts/headless.sh` starts the app under Xvfb with software Vulkan, waits
until it has drawn its first frame, and drives it. It installs the packages
it needs the first time.

```
scripts/headless.sh start target/preview/csmango
scripts/headless.sh shot /tmp/home.png 25    # 25% size, enough to look at
scripts/headless.sh key 1                    # Matches
scripts/headless.sh click 1400 900           # screen pixels, 2x the layout
scripts/headless.sh stop
```

Frame times from this box mean nothing: it renders in software. Timings that
matter come from Kevin's PC.

## CI

A pull request run takes about 8 minutes, and the Windows release build is
about half of that. A change that touches only Markdown or `docs/` runs no
CI.
