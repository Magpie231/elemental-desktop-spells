#!/usr/bin/env bash
# Exercise only an isolated KWin compositor. Never inject into an existing daemon.
set -eu
ulimit -c 0
export IMAGE=$(realpath "${1:-build/Elemental-Desktop-Spells-x86_64.AppImage}")
export SESSION=$(mktemp -d)
trap 'rm -rf "$SESSION"' EXIT
mkdir -m700 "$SESSION/run" "$SESSION/config" "$SESSION/data" "$SESSION/cache" "$SESSION/state"
# Never let a virtual session invalidate or rebuild the user's KDE service
# database. Prime its private cache before collecting presentation timings.
export XDG_CACHE_HOME="$SESSION/cache" XDG_DATA_HOME="$SESSION/data" XDG_STATE_HOME="$SESSION/state"
unset DISPLAY WAYLAND_DISPLAY SPELL_SOCKET
export XDG_RUNTIME_DIR="$SESSION/run" XDG_CONFIG_HOME="$SESSION/config" SPELL_HDR=${SPELL_HDR:-auto}
if command -v kbuildsycoca6 >/dev/null; then
    dbus-run-session -- kbuildsycoca6 --noincremental >"$SESSION/build-cache.log" 2>&1
fi
timeout 75 dbus-run-session -- kwin_wayland --virtual --width 3840 --height 2160 --no-lockscreen \
    --no-global-shortcuts --socket wayland-elemental-test --exit-with-session \
    "python3 $(realpath "$(dirname "$0")/exercise.py")" >"$SESSION/log" 2>&1 || true
if [[ ! -e "$SESSION/passed" ]]; then tail -60 "$SESSION/log";exit 1;fi
cat "$SESSION/passed"
