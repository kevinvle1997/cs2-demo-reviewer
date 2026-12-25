#!/usr/bin/env bash
# Run CsMango on a Linux box with no screen (a cloud dev box, CI) and drive it:
# start it under Xvfb with software Vulkan, take screenshots, click, type, stop.
#
#   scripts/headless.sh start [app binary] [app args...]
#   scripts/headless.sh shot out.png [resize%]
#   scripts/headless.sh click X Y          # in screen pixels (2x the layout)
#   scripts/headless.sh key ctrl+k         # xdotool key names
#   scripts/headless.sh type "Mango Night"
#   scripts/headless.sh stop
#
# The binary defaults to target/preview/csmango (cargo build --profile preview
# -p csmango). Set CSMANGO_DATA to use a data folder other than the usual
# ~/.local/share/CsMango. State lives in /tmp/csmango-headless.
set -euo pipefail

display=:99
state=/tmp/csmango-headless
size=${CSMANGO_SCREEN:-2880x1800}
packages=(xvfb openbox xdotool imagemagick mesa-vulkan-drivers)

need_packages() {
    local missing=()
    for package in "${packages[@]}"; do
        dpkg -s "$package" >/dev/null 2>&1 || missing+=("$package")
    done
    if [ ${#missing[@]} -gt 0 ]; then
        apt-get update -qq && apt-get install -y -qq "${missing[@]}" >/dev/null
    fi
}

running() {
    [ -f "$state/$1.pid" ] && kill -0 "$(cat "$state/$1.pid")" 2>/dev/null
}

# Polls instead of sleeping a fixed time: returns as soon as the window has
# drawn its first frame (the screen is no longer all black).
drawn() {
    DISPLAY=$display xdotool search --name CsMango >/dev/null 2>&1 || return 1
    local mean
    mean=$(DISPLAY=$display import -window root png:- 2>/dev/null |
        convert png:- -scale 72x45 -format '%[fx:mean]' info: 2>/dev/null) || return 1
    awk -v m="$mean" 'BEGIN { exit !(m > 0.02) }'
}

wait_for_window() {
    for _ in $(seq 1 120); do
        if drawn; then
            return 0
        fi
        if ! running app; then
            echo "the app exited; its log is $state/app.log" >&2
            tail -20 "$state/app.log" >&2
            return 1
        fi
        sleep 0.25
    done
    echo "no CsMango window after 30 s; its log is $state/app.log" >&2
    return 1
}

start() {
    need_packages
    mkdir -p "$state"
    if ! running xvfb; then
        Xvfb $display -screen 0 "${size}x24" >"$state/xvfb.log" 2>&1 &
        echo $! >"$state/xvfb.pid"
        for _ in $(seq 1 40); do
            DISPLAY=$display xdotool getdisplaygeometry >/dev/null 2>&1 && break
            sleep 0.25
        done
    fi
    if ! running openbox; then
        DISPLAY=$display openbox >"$state/openbox.log" 2>&1 &
        echo $! >"$state/openbox.pid"
    fi
    if running app; then
        kill "$(cat "$state/app.pid")" 2>/dev/null || true
    fi
    local binary=${1:-target/preview/csmango}
    shift || true
    local data=()
    if [ -n "${CSMANGO_DATA:-}" ]; then
        data=(env XDG_DATA_HOME="$CSMANGO_DATA" LOCALAPPDATA="$CSMANGO_DATA")
    fi
    DISPLAY=$display \
        VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
        GPUI_X11_SCALE_FACTOR=2 \
        "${data[@]}" "$binary" "$@" >"$state/app.log" 2>&1 &
    echo $! >"$state/app.pid"
    wait_for_window
    echo "CsMango is up on $display ($size)"
}

case "${1:-}" in
    start) shift; start "$@" ;;
    shot)
        if [ -n "${3:-}" ]; then
            DISPLAY=$display import -window root -resize "$3%" "$2"
        else
            DISPLAY=$display import -window root "$2"
        fi
        ;;
    click) DISPLAY=$display xdotool mousemove "$2" "$3" click 1 ;;
    key) shift; DISPLAY=$display xdotool key "$@" ;;
    type) DISPLAY=$display xdotool type --delay 20 "$2" ;;
    stop)
        for name in app openbox xvfb; do
            if running "$name"; then kill "$(cat "$state/$name.pid")" 2>/dev/null || true; fi
            rm -f "$state/$name.pid"
        done
        ;;
    *) sed -n '2,15p' "$0"; exit 2 ;;
esac
