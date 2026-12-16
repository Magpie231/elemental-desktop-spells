#!/bin/bash
# One synchronized take of the whole spell: gesture, overlay, KWin summon of a
# real Konsole and audio, on one clock.
#
#   tools/capture_composite.sh [--spell 00_konsole_summon] [--seed 4201]
#   tools/capture_composite.sh --spell 01_fire [--seed 4301]
#   tools/capture_composite.sh --spell 02_wind_smoke [--seed 4401]
#   tools/capture_composite.sh --spell 03_water_refraction [--seed 4501]
#       [--out-dir qa/<spell>] [--plugin PATH/elemental_summon.so]
#       [--size 1920x1080]
#
# Writes  <out-dir>/capture_composite.mp4
#         <out-dir>/keyframes/comp_t_<T>s.png   (the spell's keyframe times)
# and puts its timing report under "composite_capture" in
# <out-dir>/perf_telemetry.json (creating the file if needed).
#
# Everything runs in a nested, invisible compositor (kwin_wayland --virtual)
# with its own D-Bus session, runtime and config directories: the summon
# effect, spell-daemon (--no-evdev: it never sees the real mouse),
# spell-overlay on a real layer-shell surface, a split #D8D8D8 / #181818
# backdrop and a neighbouring window. The user's session is not touched; the
# only thing shared with it is PipeWire, so the cast is audible and its
# stream can be recorded.
#
# The picture is real time: the composited output is photographed through
# org.kde.KWin.ScreenShot2 as fast as it answers and every photograph is
# stamped with CLOCK_MONOTONIC, the clock spell-daemon stamps its events with.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
spell=00_konsole_summon
seed=""
out=""
plugin=""
size=1920x1080

die() { echo "capture_composite: $*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --spell) spell=${2:?}; shift 2 ;;
        --seed) seed=${2:?}; shift 2 ;;
        --out-dir) out=${2:?}; shift 2 ;;
        --plugin) plugin=${2:?}; shift 2 ;;
        --size) size=${2:?}; shift 2 ;;
        -h|--help) sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown argument: $1" ;;
    esac
done
case "$size" in *x*) width=${size%x*}; height=${size#*x} ;; *) die "--size must be WxH" ;; esac
# The neighbouring window: right of where the Konsole appears for the summon;
# beside the end of the flame sweep for the fire (the same place, in
# proportion, as the stand-in rect of tools/replay_gesture.sh).
case "$spell" in
    00_konsole_summon) seed=${seed:-4201}; nb_x=$((width / 2 + 220)); nb_y=200; nb_w=460; nb_h=680 ;;
    01_fire) seed=${seed:-4301}; nb_x=$((width * 64 / 100)); nb_y=$((height * 18 / 100)); nb_w=$((width * 30 / 100)); nb_h=$((height * 55 / 100)) ;;
    # 02_wind_smoke: the window whose top-left corner the sweep grazes (spell-ipc windpath::NEIGHBOUR).
    02_wind_smoke) seed=${seed:-4401}; nb_x=$((width * 56 / 100)); nb_y=$((height * 48 / 100)); nb_w=$((width * 30 / 100)); nb_h=$((height * 42 / 100)) ;;
    # 03_water_refraction: the window whose top border the plunge strikes (spell-ipc waterpath::NEIGHBOUR).
    03_water_refraction) seed=${seed:-4501}; nb_x=$((width * 50 / 100)); nb_y=$((height * 56 / 100)); nb_w=$((width * 32 / 100)); nb_h=$((height * 36 / 100)) ;;
    *) die "spell '$spell' is not implemented in the engine" ;;
esac
case "$seed" in ''|*[!0-9]*) die "--seed must be a non-negative integer" ;; esac
out=${out:-qa/$spell}
case "$out" in /*) ;; *) out="$repo/$out" ;; esac
bin="$repo/engine/target/release"
for tool in kwin_wayland dbus-run-session konsole ffmpeg python3 cmake pw-record pw-link pw-dump; do
    command -v "$tool" >/dev/null || die "$tool is not installed"
done
for exe in spell-daemon spell-overlay spell-ctl spell-poke; do
    [ -x "$bin/$exe" ] || die "$bin/$exe is missing: run  cargo build --release  in engine/"
done
python3 -c 'import dbus, numpy, gi; gi.require_version("Gtk", "4.0")' 2>/dev/null || die "python3 needs the dbus, numpy and gi (GTK 4) modules"

if [ -z "$plugin" ]; then
    build="${XDG_CACHE_HOME:-$HOME/.cache}/elemental-spells/kwin_effect-build"
    cmake -S "$repo/kwin_effect" -B "$build" -DCMAKE_BUILD_TYPE=Release ${CMAKE_PREFIX_PATH:+-DCMAKE_PREFIX_PATH="$CMAKE_PREFIX_PATH"} >"$build.log" 2>&1 \
        && cmake --build "$build" --parallel >>"$build.log" 2>&1 \
        || die "could not build kwin_effect (see $build.log and kwin_effect/README.md)"
    plugin="$build/bin/elemental_summon.so"
fi
[ -f "$plugin" ] || die "plugin not found: $plugin"

# Take turns on the GPU with the asset bakes (see tools/replay_gesture.sh).
exec 9>>/tmp/elemental-spells-gpu.lock
flock -n 9 || { echo "capture_composite: waiting for /tmp/elemental-spells-gpu.lock" >&2; flock -w 3600 9 || die "the GPU lock was still held after an hour"; }

real_runtime=${XDG_RUNTIME_DIR:?}
work=$(mktemp -d "${TMPDIR:-/tmp}/spell_composite.XXXXXX")
mkdir -p "$work/plugins/kwin/effects/plugins" "$work/run" "$work/config" "$work/take"
chmod 700 "$work/run"
cp "$plugin" "$work/plugins/kwin/effects/plugins/elemental_summon.so"

# The furniture: a desktop-type backdrop filling the output, and a
# neighbouring window just right of where the Konsole will appear.
cat >"$work/config/kwinrulesrc" <<RULES
[General]
count=2
rules=backdrop,neighbor

[backdrop]
Description=QA backdrop
wmclass=org.elementalspells.QaBackdrop
wmclassmatch=1
type=1
typerule=2
position=0,0
positionrule=2
size=$width,$height
sizerule=2
noborder=true
noborderrule=2
below=true
belowrule=2
acceptfocus=false
acceptfocusrule=2
skiptaskbar=true
skiptaskbarrule=2

[neighbor]
Description=QA neighbour
wmclass=org.elementalspells.QaNeighbor
wmclassmatch=1
position=$nb_x,$nb_y
positionrule=2
size=$nb_w,$nb_h
sizerule=2
RULES

cleanup() {
    for pid in $(pgrep -u "$(id -u)" || true); do
        if { tr "\\0" "\\n" <"/proc/$pid/environ"; } 2>/dev/null | grep -qx "XDG_RUNTIME_DIR=$work/run"; then
            kill "$pid" 2>/dev/null || true
        fi
    done
    rm -rf "$work"
}
trap cleanup EXIT

env -u WAYLAND_DISPLAY -u DISPLAY \
    XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config" \
    PIPEWIRE_RUNTIME_DIR="$real_runtime" PULSE_SERVER="unix:$real_runtime/pulse/native" \
    QT_PLUGIN_PATH="$work/plugins" ELEMENTAL_SPELLS_ASSETS="$repo/assets" GDK_BACKEND=wayland \
    KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 \
    timeout 150 dbus-run-session -- kwin_wayland --virtual --width "$width" --height "$height" \
        --no-lockscreen --no-global-shortcuts --socket wayland-spell-composite --exit-with-session \
        "$(command -v python3) $repo/tools/composite_capture.py drive $work/take $repo $seed $width $height $spell" \
    >"$work/kwin.log" 2>&1 </dev/null || true
if [ ! -f "$work/take/drive.json" ]; then
    grep -h "composite capture:" "$work/kwin.log" >&2 || tail -n 15 "$work/kwin.log" >&2
    [ -n "${SPELL_KEEP_WORK:-}" ] && { mkdir -p "$SPELL_KEEP_WORK"; cp "$work"/kwin.log "$work"/take/*.log "$SPELL_KEEP_WORK"/ 2>/dev/null || true; }
    die "the nested run did not complete"
fi
[ -n "${SPELL_KEEP_WORK:-}" ] && { mkdir -p "$SPELL_KEEP_WORK"; cp "$work"/kwin.log "$work"/take/*.log "$work"/take/*.json "$work"/take/*.jsonl "$SPELL_KEEP_WORK"/ 2>/dev/null || true; }
# SPELL_KEEP_TAKE=DIR keeps the whole take (every photograph: about 1 GB) to run  composite_capture.py assemble  on again.
[ -n "${SPELL_KEEP_TAKE:-}" ] && { rm -rf "$SPELL_KEEP_TAKE"; cp -r "$work/take" "$SPELL_KEEP_TAKE"; }

mkdir -p "$out/keyframes"
rc=0
python3 "$repo/tools/composite_capture.py" assemble "$work/take" "$out" 60 "$spell" || rc=$?
[ -f "$work/take/composite_report.json" ] || exit "${rc:-1}"
python3 - "$work/take/composite_report.json" "$out/perf_telemetry.json" <<'PY'
import json, os, sys
report = json.load(open(sys.argv[1]))
path = sys.argv[2]
doc = json.load(open(path)) if os.path.exists(path) else {}
doc["composite_capture"] = report
json.dump(doc, open(path, "w"), indent=2)
PY
[ "$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["pass"])' "$work/take/composite_report.json")" = True ] || exit 3
