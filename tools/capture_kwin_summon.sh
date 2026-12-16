#!/bin/bash
# Evidence of the elemental_summon KWin effect materialising a real Konsole.
#
#   tools/capture_kwin_summon.sh [--spell 00_konsole_summon] [--seed 4201]
#       [--out-dir qa/00_konsole_summon] [--plugin PATH/elemental_summon.so]
#       [--duration 0.80] [--hold 0.40] [--slow 8.0] [--size 1920x1080]
#
# Writes  <out-dir>/kwin_summon_capture.mp4  and
#         <out-dir>/keyframes/kwin_u_{0.15,0.45,0.75,1.00}.png
#
# Everything runs in a nested, invisible compositor (kwin_wayland --virtual)
# with its own D-Bus session, runtime and config directories. The user's
# running KWin is never touched and the plugin is not installed anywhere.
#
# How the clip is made: the nested compositor can only be photographed a few
# dozen times per second (org.kde.KWin.ScreenShot2), not at 60 fps. The effect
# is a pure function of u = elapsed / duration, so one summon is run slowed to
# --slow seconds and photographed throughout; the clip then shows, for every
# 60 fps frame of a --duration summon, the photograph taken nearest that u,
# followed by --hold seconds of the settled window. The summon at the real
# duration is run first and timed from its D-Bus signals.
#
# Without --plugin the effect is built from kwin_effect/ into a cache
# directory; that needs the packages listed in kwin_effect/README.md (set
# CMAKE_PREFIX_PATH if they are unpacked somewhere else).
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
spell=00_konsole_summon
seed=4201
out=""
plugin=""
duration=0.80
hold=0.40
slow=8.0
size=1920x1080

die() { echo "capture_kwin_summon: $*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --spell) spell=${2:?}; shift 2 ;;
        --seed) seed=${2:?}; shift 2 ;;
        --out-dir) out=${2:?}; shift 2 ;;
        --plugin) plugin=${2:?}; shift 2 ;;
        --duration) duration=${2:?}; shift 2 ;;
        --hold) hold=${2:?}; shift 2 ;;
        --slow) slow=${2:?}; shift 2 ;;
        --size) size=${2:?}; shift 2 ;;
        -h|--help) sed -n '2,24p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown argument: $1" ;;
    esac
done
case "$seed" in ''|*[!0-9]*) die "--seed must be a non-negative integer" ;; esac
case "$size" in *x*) width=${size%x*}; height=${size#*x} ;; *) die "--size must be WxH" ;; esac
[ -f "$repo/assets/$spell/rift_burn_mask.ktx2" ] || die "assets/$spell/rift_burn_mask.ktx2 is missing"
out=${out:-qa/$spell}
case "$out" in /*) ;; *) out="$repo/$out" ;; esac
for tool in kwin_wayland dbus-run-session konsole ffmpeg python3 cmake; do
    command -v "$tool" >/dev/null || die "$tool is not installed"
done
python3 -c 'import dbus, numpy, gi' 2>/dev/null || die "python3 needs the dbus, gi and numpy modules"

if [ -z "$plugin" ]; then
    build="${XDG_CACHE_HOME:-$HOME/.cache}/elemental-spells/kwin_effect-build"
    cmake -S "$repo/kwin_effect" -B "$build" -DCMAKE_BUILD_TYPE=Release ${CMAKE_PREFIX_PATH:+-DCMAKE_PREFIX_PATH="$CMAKE_PREFIX_PATH"} >"$build.log" 2>&1 \
        && cmake --build "$build" --parallel >>"$build.log" 2>&1 \
        || die "could not build kwin_effect (see $build.log and kwin_effect/README.md)"
    plugin="$build/bin/elemental_summon.so"
fi
[ -f "$plugin" ] || die "plugin not found: $plugin"

work=$(mktemp -d "${TMPDIR:-/tmp}/kwin_summon.XXXXXX")
mkdir -p "$work/plugins/kwin/effects/plugins" "$work/run" "$work/config" "$work/frames"
chmod 700 "$work/run"
cp "$plugin" "$work/plugins/kwin/effects/plugins/elemental_summon.so"

cleanup() {
    # Helpers D-Bus activated inside the nested session outlive it; they are
    # recognisable by its private runtime directory.
    for pid in $(pgrep -u "$(id -u)" || true); do
        if { tr "\\0" "\\n" <"/proc/$pid/environ"; } 2>/dev/null | grep -qx "XDG_RUNTIME_DIR=$work/run"; then
            kill "$pid" 2>/dev/null || true
        fi
    done
    rm -rf "$work"
}
trap cleanup EXIT

origin_x=$((width / 2))
origin_y=$((height / 2))
env -u WAYLAND_DISPLAY -u DISPLAY \
    XDG_RUNTIME_DIR="$work/run" XDG_CONFIG_HOME="$work/config" \
    QT_PLUGIN_PATH="$work/plugins" ELEMENTAL_SPELLS_ASSETS="$repo/assets" \
    KWIN_SCREENSHOT_NO_PERMISSION_CHECKS=1 \
    timeout 120 dbus-run-session -- kwin_wayland --virtual --width "$width" --height "$height" \
        --no-lockscreen --no-global-shortcuts --socket wayland-summon-capture --exit-with-session \
        "$(command -v python3) $repo/tools/kwin_summon_capture.py drive $work/frames $seed $duration $slow $origin_x $origin_y" \
    >"$work/kwin.log" 2>&1 </dev/null || true
[ -f "$work/frames/drive.json" ] || { tail -n 15 "$work/kwin.log" >&2; die "the nested compositor run produced no frames"; }
if grep -q "rift_burn_mask.ktx2 not found\|procedural burn pattern\|failed to compile" "$work/kwin.log"; then
    grep "rift_burn\|procedural\|compile" "$work/kwin.log" >&2
    die "the effect did not use the spell's rift_burn_mask.ktx2"
fi

mkdir -p "$out/keyframes"
python3 "$repo/tools/kwin_summon_capture.py" assemble "$work/frames" "$out" "$duration" "$hold" 60
