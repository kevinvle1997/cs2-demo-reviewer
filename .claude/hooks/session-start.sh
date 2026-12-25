#!/usr/bin/env bash
# Cloud sessions start in a fresh box with an empty target folder, so the
# first build costs about 4.5 minutes. This starts that build in the
# background as the session opens, while the agent is still reading. Cargo
# locks the target folder, so an agent's own cargo command waits for the warm
# build and then reuses it, instead of building the same things twice.
#
# It does nothing outside a Claude Code cloud session.
set -euo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" != "true" ]; then
    exit 0
fi

cd "${CLAUDE_PROJECT_DIR:-$(dirname "$0")/../..}"

# The toolchain that rust-toolchain.toml pins. Installing it here, before
# anything else runs cargo, keeps two rustup installs from racing. About 10 s
# in a fresh box, nothing once it is there.
rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install

# One warm build at a time, whatever starts the session (startup, resume,
# clear, compact). When target is already up to date it finishes in seconds.
log=/tmp/csmango-warm-build.log
pid=/tmp/csmango-warm-build.pid
if ! { [ -f "$pid" ] && kill -0 "$(cat "$pid")" 2>/dev/null; }; then
    setsid nohup nice -n 10 cargo test --workspace --no-run >"$log" 2>&1 </dev/null &
    echo $! >"$pid"
fi

exit 0
