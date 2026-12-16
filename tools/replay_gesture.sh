#!/bin/bash
# Deterministic replay + Stage 2 QA capture.
#
#   tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201 [--out-dir qa/00_konsole_summon]
#   tools/replay_gesture.sh --spell 01_fire --seed 4301 [--out-dir qa/01_fire]
#   tools/replay_gesture.sh --spell 02_wind_smoke --seed 4401 [--out-dir qa/02_wind_smoke]
#   tools/replay_gesture.sh --spell 03_water_refraction --seed 4501 [--out-dir qa/03_water_refraction]
#       [--capture auto|wf-recorder|offscreen] [--summon] [--keep-running]
#       [--gpu-wait SECONDS] [--allow-busy-gpu]
#
# Feeds the spell's seeded 1000 Hz gesture into spell-daemon (replay_synthetic
# samples), records it, and writes into the out dir:
#   capture.mp4            video + the spell's audio
#   keyframes/t_<T>s.png   seconds on the spell's timeline
#   pan_loop_verify.wav    the spell's bed during a 10 % -> 90 % pointer sweep
#   perf_telemetry.json    measurements and pass/fail against the budgets
#
# 00_konsole_summon: a vertical 8; the timeline starts at CastOnset; keyframes
#   at 0.0 0.2 0.5 1.0 2.0 s.
# 01_fire: an S-curve channelling sweep (fire stance chord held) for 0.65 s and
#   a whip-flick that sets off the Ignition Burst at 0.70 s; the timeline starts
#   when the trail ignites; keyframes at 0.0 0.2 0.5 0.8 1.0 2.0 s.
#
# GPU work here and the asset bakes share one machine, so the whole run holds
# /tmp/elemental-spells-gpu.lock (waiting up to --gpu-wait seconds, default
# 3600, for whoever has it) and starts only if no Blender process is running
# outside it. --allow-busy-gpu runs anyway; the telemetry then fails that check.
#
# Capture backends:
#   wf-recorder  records the hero output and the default sink. It needs
#                wlr-screencopy, which KWin does not implement.
#   offscreen    the cast is still replayed live (that is where the GPU,
#                latency and inhibitor numbers come from), but the picture
#                is rendered by `spell-overlay --offscreen`: the same passes
#                at a fixed 120 Hz step, over black, with no desktop in it.
#                Audio is recorded from spell-daemon's own stream only.
#   auto         wf-recorder when the compositor supports it, else offscreen.
#
# Starts spell-daemon and spell-overlay from engine/target/release if they
# are not running, and stops the ones it started. A daemon started here runs
# with --no-spawn unless --summon is given.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
bin="$repo/engine/target/release"
spell=""
seed=4201
out=""
capture=auto
summon=0
keep=0
hero=DP-1
gpu_wait=3600
allow_busy_gpu=0

die() { echo "replay_gesture: $*" >&2; exit 1; }

while [ $# -gt 0 ]; do
    case "$1" in
        --spell) spell=${2:?}; shift 2 ;;
        --seed) seed=${2:?}; shift 2 ;;
        --out-dir) out=${2:?}; shift 2 ;;
        --capture) capture=${2:?}; shift 2 ;;
        --hero) hero=${2:?}; shift 2 ;;
        --summon) summon=1; shift ;;
        --keep-running) keep=1; shift ;;
        --gpu-wait) gpu_wait=${2:?}; shift 2 ;;
        --allow-busy-gpu) allow_busy_gpu=1; shift ;;
        -h|--help) sed -n '2,25p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown argument: $1" ;;
    esac
done
[ -n "$spell" ] || die "--spell is required"
[ -d "$repo/assets/$spell" ] || die "no assets for spell '$spell'"
case "$spell" in
    00_konsole_summon) keys="0.0 0.2 0.5 1.0 2.0" ;;
    01_fire) keys="0.0 0.2 0.5 0.8 1.0 2.0" ;;
    02_wind_smoke) keys="0.0 0.3 0.6 0.8 1.2 2.0" ;;
    03_water_refraction) keys="0.0 0.3 0.6 0.8 1.2 2.0" ;;
    *) die "spell '$spell' is not implemented in the engine" ;;
esac
case "$seed" in ''|*[!0-9]*) die "--seed must be a non-negative integer" ;; esac
case "$capture" in auto|wf-recorder|offscreen) ;; *) die "--capture must be auto, wf-recorder or offscreen" ;; esac
out=${out:-qa/$spell}
case "$out" in /*) ;; *) out="$repo/$out" ;; esac
for tool in ffmpeg ffprobe python3 pw-record pw-link; do
    command -v "$tool" >/dev/null || die "$tool is not installed"
done
for exe in spell-daemon spell-overlay spell-ctl; do
    [ -x "$bin/$exe" ] || die "$bin/$exe is missing: run  cargo build --release  in engine/"
done
ctl="$bin/spell-ctl"
runtime="${XDG_RUNTIME_DIR:?}/elemental-spells"

# --- GPU courtesy lock -----------------------------------------------------------
# Bakes and benchmarks on this machine take turns on /tmp/elemental-spells-gpu.lock.
# Hold it for the whole run (fd 9; the daemon and overlay are started without
# it so --keep-running does not keep the lock), then require a quiet GPU.
gpu_lock=/tmp/elemental-spells-gpu.lock
gpu_busy() { cat /sys/class/drm/card*/device/gpu_busy_percent 2>/dev/null | sort -n | tail -n1; }
exec 9>>"$gpu_lock" || die "cannot open $gpu_lock"
lock_t0=$(date +%s)
if ! flock -n 9; then
    echo "replay_gesture: waiting for $gpu_lock (another GPU job holds it; up to ${gpu_wait}s)" >&2
    flock -w "$gpu_wait" 9 || die "$gpu_lock was still held after ${gpu_wait}s"
fi
lock_waited=$(( $(date +%s) - lock_t0 ))
# Preflight (Lead waiver, dispatch/STATUS.md): the lock is ours and no bake is
# running. The desktop's own GPU load is recorded, not gated.
blender_running=$(pgrep -c -x blender || true)
[ "$blender_running" = 0 ] || [ "$allow_busy_gpu" = 1 ] || die "$blender_running Blender process(es) are running outside the GPU lock; wait for them or pass --allow-busy-gpu"
gpu_idle_max=0
for _ in 1 2 3 4 5; do
    b=$(gpu_busy); b=${b:-0}
    [ "$b" -gt "$gpu_idle_max" ] && gpu_idle_max=$b
    sleep 0.2
done
work=$(mktemp -d "${TMPDIR:-/tmp}/replay_gesture.XXXXXX")
started=()
recorder=""

cleanup() {
    [ -n "$recorder" ] && kill "$recorder" 2>/dev/null || true
    "$ctl" resume >/dev/null 2>&1 || true
    if [ "$keep" = 0 ]; then
        for pid in "${started[@]}"; do kill "$pid" 2>/dev/null || true; done
    fi
    # Debug aid: SPELL_KEEP_WORK=DIR keeps the intermediate logs and JSON.
    if [ -n "${SPELL_KEEP_WORK:-}" ]; then mkdir -p "$SPELL_KEEP_WORK" && cp "$work"/*.json "$work"/*.txt "$work"/*.log "$SPELL_KEEP_WORK"/ 2>/dev/null || true; fi
    rm -rf "$work"
}
trap cleanup EXIT

status() { "$ctl" status --json --spell "$spell"; }
field() { python3 -c 'import json,sys
v = json.load(sys.stdin)
for k in sys.argv[1].split("."):
    v = v[k]
print(json.dumps(v))' "$1"; }
cpu_ticks() { awk '{print $14 + $15}' "/proc/$1/stat"; }
# Per-thread CPU ticks of the daemon and the overlay, "process/thread ticks" per line:
# says who it was when the idle or inhibited CPU check fails.
thread_ticks() {
    local pid t
    for pid in "$daemon_pid" "$overlay_pid"; do
        for t in /proc/"$pid"/task/*; do
            [ -r "$t/stat" ] && echo "$(cat "/proc/$pid/comm")/$(cat "$t/comm") $(awk '{print $14 + $15}' "$t/stat")"
        done
    done 2>/dev/null
}
now() { date +%s.%N; }

# --- processes ---------------------------------------------------------------
daemon_pid=$(pgrep -u "$(id -u)" -x spell-daemon | head -n1 || true)
if [ -z "$daemon_pid" ]; then
    args=(--hero "$hero" --assets "$repo/assets")
    [ "$summon" = 1 ] || args+=(--no-spawn)
    "$bin/spell-daemon" "${args[@]}" >"$work/daemon.log" 2>&1 9>&- &
    daemon_pid=$!
    started+=("$daemon_pid")
fi
for _ in $(seq 50); do status >/dev/null 2>&1 && break; sleep 0.1; done
status >/dev/null 2>&1 || die "spell-daemon did not come up: $(tail -n 3 "$work/daemon.log" 2>/dev/null)"

overlay_pid=$(pgrep -u "$(id -u)" -x spell-overlay | head -n1 || true)
if [ -z "$overlay_pid" ]; then
    "$bin/spell-overlay" --hero "$hero" --assets "$repo/assets" >"$work/overlay.log" 2>&1 9>&- &
    overlay_pid=$!
    started+=("$overlay_pid")
fi
for _ in $(seq 50); do [ "$(status | field clients)" -ge 2 ] && break; sleep 0.1; done
kill -0 "$overlay_pid" 2>/dev/null || die "spell-overlay exited: $(tail -n 3 "$work/overlay.log" 2>/dev/null)"

# The KWin bridge needs a moment to report the active window.
sleep 0.6
if [ "$(status | field inhibited)" = true ]; then
    die "the inhibitor is engaged ($(status | field reasons)): leave fullscreen / the game and run again"
fi

# --- capture backend ---------------------------------------------------------
if [ "$capture" != offscreen ]; then
    probe=""
    command -v wf-recorder >/dev/null && probe=$(timeout 2 wf-recorder -o "$hero" -f "$work/probe.mp4" 2>&1 || true)
    if command -v wf-recorder >/dev/null && [ -s "$work/probe.mp4" ] && ! grep -q "doesn't support" <<<"$probe"; then
        capture=wf-recorder
    elif [ "$capture" = wf-recorder ]; then
        die "wf-recorder cannot record here (the compositor has no wlr-screencopy); use --capture offscreen"
    else
        capture=offscreen
    fi
    rm -f "$work/probe.mp4"
fi

mkdir -p "$out/keyframes"
# tools/capture_composite.sh keeps its report in the same telemetry file: carry it over.
python3 -c 'import json,sys; json.dump(json.load(open(sys.argv[1])).get("composite_capture"), open(sys.argv[2], "w"))' "$out/perf_telemetry.json" "$work/composite_prev.json" 2>/dev/null || echo null >"$work/composite_prev.json"
rm -f "$out/capture.mp4" "$out/perf_telemetry.json" "$out"/keyframes/t_*.png

# --- warm-up cast -------------------------------------------------------------
# Opens the audio stream (so it exists as a PipeWire node that can be
# recorded) and gives the cold-start latency as a separate number.
"$ctl" replay --spell "$spell" --seed "$seed" --json >"$work/warm.json" || die "warm-up replay did not cast: $(cat "$work/warm.json")"
status >"$work/status_warm.json"
sleep 2.6

# --- measured cast ------------------------------------------------------------
if [ "$capture" = wf-recorder ]; then
    wf-recorder -o "$hero" -r 120 -a -f "$work/desktop.mp4" >"$work/recorder.log" 2>&1 &
    recorder=$!
    rec_start=$(now)
    sleep 0.5
else
    pw-record -P '{ node.name=spell-replay-capture node.autoconnect=false }' --rate 48000 --channels 2 "$work/audio.wav" >"$work/recorder.log" 2>&1 &
    recorder=$!
    for _ in $(seq 30); do pw-link -i 2>/dev/null | grep -q '^spell-replay-capture:input_FL$' && break; sleep 0.05; done
    rec_start=$(now)
    linked=0
    while read -r port; do
        case "$port" in
            *"[spell-daemon]:output_FL") pw-link "$port" spell-replay-capture:input_FL && linked=$((linked + 1)) ;;
            *"[spell-daemon]:output_FR") pw-link "$port" spell-replay-capture:input_FR && linked=$((linked + 1)) ;;
        esac
    done < <(pw-link -o)
    [ "$linked" = 2 ] || echo "replay_gesture: could not link spell-daemon's audio ports; capture.mp4 will be silent" >&2
fi

sleeps() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["sleeps"])' "$runtime/overlay_telemetry.json" 2>/dev/null || echo 0; }
wait_asleep() {  # $1 = sleep count before the cast
    for _ in $(seq 80); do
        [ "$(sleeps)" -gt "$1" ] && return 0
        sleep 0.1
    done
    return 1
}
# Load, GPU business, and which processes the GPU time is going to (DRM fdinfo, sampled over 1 s).
contention() { python3 - <<'CONTENTION'
import glob,json,re,time
def gfx():
    r = {}
    for f in glob.glob("/proc/[0-9]*/fdinfo/*"):
        try:
            t = open(f).read()
        except OSError:
            continue
        m = re.search(r"drm-engine-gfx:\s+(\d+)", t)
        c = re.search(r"drm-client-id:\s+(\d+)", t)
        if m:
            r[(f.split("/")[2], c.group(1) if c else f)] = int(m.group(1))
    return r
a = gfx(); time.sleep(1.0); b = gfx()
per = {}
for k, v in b.items():
    per[k[0]] = per.get(k[0], 0) + v - a.get(k, v)
top = []
for pid, ns in sorted(per.items(), key=lambda x: -x[1])[:4]:
    if ns < 5e6:
        continue
    try:
        name = open("/proc/%s/comm" % pid).read().strip()
    except OSError:
        name = "?"
    # Only name what matters here (the desktop itself, a bake, this engine); a
    # telemetry file that gets committed is no place for a list of the user's programs.
    if name not in ("plasmashell", "kwin_wayland", "Xwayland", "blender", "spell-overlay"):
        name = "other application"
    top.append({"process": name, "gpu_time_percent": round(ns / 1e7, 1)})
busy = [int(open(p).read()) for p in glob.glob("/sys/class/drm/card*/device/gpu_busy_percent")]
print(json.dumps({"load_average_1min": float(open("/proc/loadavg").read().split()[0]), "gpu_busy_percent": max(busy) if busy else None, "gpu_clients": top}))
CONTENTION
}
contention >"$work/contention_before.json"
sleeps_before=$(sleeps)
# The graph quantum that is really in force while the cast plays.
if command -v pw-top >/dev/null; then pw-top -b -n 7 >"$work/pwtop.txt" 2>/dev/null & pwtop_pid=$!; else pwtop_pid=""; : >"$work/pwtop.txt"; fi
"$ctl" replay --spell "$spell" --seed "$seed" --json >"$work/replay.json" &
replay_pid=$!
# RTPC snapshots while the gesture is being drawn and the spell plays.
: >"$work/rtpc.jsonl"
for _ in $(seq 16); do
    printf '{"unix": %s, "status": %s}\n' "$(now)" "$(status | python3 -c 'import json,sys; s=json.load(sys.stdin); print(json.dumps({"rtpc": s["audio"]["rtpc"], "voices": s["audio"]["voices"], "pointer_px": s["pointer"]["position_px"]}))')" >>"$work/rtpc.jsonl"
    sleep 0.1
done
wait "$replay_pid" || die "the replay did not produce a cast: $(cat "$work/replay.json")"
status >"$work/status_cast.json"
[ -z "$pwtop_pid" ] || wait "$pwtop_pid" 2>/dev/null || true
pw-dump >"$work/pwdump.json" 2>/dev/null || echo '[]' >"$work/pwdump.json"
# Let the spell play out and the overlay go back to sleep (it writes its
# telemetry when it does).
wait_asleep "$sleeps_before" || die "spell-overlay did not go back to sleep after the cast"
# Keep recording to the end of the audio tail.
sleep 0.6
kill -INT "$recorder" 2>/dev/null || true
wait "$recorder" 2>/dev/null || true
recorder=""
cp "$runtime/overlay_telemetry.json" "$work/overlay.json"

# --- idle ---------------------------------------------------------------------
for _ in $(seq 60); do [ "$(status | field audio.stream)" != '"running"' ] && break; sleep 0.1; done
status >"$work/status_idle.json"
idle_cpu0=$(( $(cpu_ticks "$daemon_pid") + $(cpu_ticks "$overlay_pid") ))
sleep 2
idle_cpu1=$(( $(cpu_ticks "$daemon_pid") + $(cpu_ticks "$overlay_pid") ))

# --- pan and loop-wrap pass --------------------------------------------------------
# Sweep the pointer from 10 % to 90 % of the hero output's width with the trace
# bed held for 3.2 s, which carries it across its loop point, and record what
# the daemon plays.
link_daemon_to() {  # $1 = recorder node name
    for _ in $(seq 30); do pw-link -i 2>/dev/null | grep -q "^$1:input_FL\$" && break; sleep 0.05; done
    while read -r port; do
        case "$port" in
            *"[spell-daemon]:output_FL") pw-link "$port" "$1:input_FL" || true ;;
            *"[spell-daemon]:output_FR") pw-link "$port" "$1:input_FR" || true ;;
        esac
    done < <(pw-link -o)
}
pw-record -P '{ node.name=spell-pan-capture node.autoconnect=false }' --rate 48000 --channels 2 "$work/pan_loop.wav" >/dev/null 2>&1 &
recorder=$!
link_daemon_to spell-pan-capture
sleep 0.2
"$ctl" sweep --spell "$spell" --from 0.10 --to 0.90 --duration 3.2 >"$work/sweep.json" || die "the pan sweep was refused"
sleep 0.5
kill -INT "$recorder" 2>/dev/null || true
wait "$recorder" 2>/dev/null || true
recorder=""
cp "$work/pan_loop.wav" "$out/pan_loop_verify.wav"
sleeps_before=$(sleeps)
for _ in $(seq 60); do [ "$(status | field audio.stream)" != '"running"' ] && break; sleep 0.1; done

# --- inhibitor self-test --------------------------------------------------------
# Engage the manual inhibitor in the middle of a cast: audio must be faded and
# corked, the overlay unmapped, and neither process may use CPU afterwards.
pw-record -P '{ node.name=spell-inhibit-capture node.autoconnect=false }' --rate 48000 --channels 2 "$work/inhibit.wav" >/dev/null 2>&1 &
recorder=$!
for _ in $(seq 30); do pw-link -i 2>/dev/null | grep -q '^spell-inhibit-capture:input_FL$' && break; sleep 0.05; done
while read -r port; do
    case "$port" in
        *"[spell-daemon]:output_FL") pw-link "$port" spell-inhibit-capture:input_FL || true ;;
        *"[spell-daemon]:output_FR") pw-link "$port" spell-inhibit-capture:input_FR || true ;;
    esac
done < <(pw-link -o)
"$ctl" replay --spell "$spell" --seed "$seed" --json >"$work/inhibit_replay.json" &
replay_pid=$!
sleep 1.35
pause_t0=$(now)
"$ctl" pause >/dev/null
cork_ms=null
for _ in $(seq 60); do
    if [ "$(status | field audio.stream)" != '"running"' ]; then
        cork_ms=$(python3 -c "print(round(($(now) - $pause_t0) * 1000, 1))")
        break
    fi
    sleep 0.005
done
wait "$replay_pid" || true
sleep 0.3
kill -INT "$recorder" 2>/dev/null || true
wait "$recorder" 2>/dev/null || true
recorder=""
status >"$work/status_inhibited.json"
cp "$runtime/overlay_telemetry.json" "$work/overlay_inhibited.json"
inh_cpu0=$(( $(cpu_ticks "$daemon_pid") + $(cpu_ticks "$overlay_pid") ))
thread_ticks >"$work/inh_threads0.txt"
sleep 2
inh_cpu1=$(( $(cpu_ticks "$daemon_pid") + $(cpu_ticks "$overlay_pid") ))
thread_ticks >"$work/inh_threads1.txt"
status >"$work/status_inhibited_end.json"
refused=0
"$ctl" replay --spell "$spell" --seed "$seed" --json >"$work/refused.json" 2>&1 || refused=1
"$ctl" resume >/dev/null
sleep 0.3
status >"$work/status_resumed.json"

# --- picture --------------------------------------------------------------------
# Time zero of the capture is the start of the spell's timeline: CastOnset for
# the summon, the moment the trail ignites for the fire.
onset=$(field timeline_start_unix <"$work/replay.json" 2>/dev/null || echo null)
[ "$onset" != null ] || onset=$(field cast_onset_unix <"$work/replay.json")
if [ "$capture" = wf-recorder ]; then
    offset=$(python3 -c "print(max($onset - $rec_start, 0))")
    cp "$work/desktop.mp4" "$out/capture.mp4"
    for t in $keys; do
        ffmpeg -loglevel error -y -ss "$(python3 -c "print($offset + $t)")" -i "$out/capture.mp4" -frames:v 1 "$out/keyframes/t_${t}s.png"
    done
    mkdir -p "$work/offscreen"
    echo '{}' >"$work/offscreen/offscreen.json"
else
    mkdir -p "$work/offscreen"
    mkfifo "$work/video.fifo"
    read -r hw hh < <(python3 -c 'import json,sys; h=json.load(open(sys.argv[1]))["kwin"]["hero"]; print(int(h["w"]), int(h["h"]))' "$work/status_cast.json")
    # The video starts at the timeline's zero. The recorder only receives
    # samples while the daemon's stream runs, so the recording has no usable
    # wall-clock time base: anchor it on the cast's onset hit instead, which
    # the mixer rendered last_onset_latency_ms after CastOnset (for the fire,
    # CastOnset is the Ignition Burst, burst_at_s into the timeline).
    audio_in=()
    audio_map=()
    echo '{"aligned": false}' >"$work/audio_align.json"
    if [ -s "$work/audio.wav" ] && python3 - "$work/audio.wav" "$work/audio_aligned.wav" "$work/status_cast.json" "$work/replay.json" >"$work/audio_align.json" <<'ALIGN'
import json, sys, wave
import numpy as np
src, dst, status, replay = sys.argv[1:5]
latency_ms = json.load(open(status))["audio"]["last_onset_latency_ms"]
onset_at_s = json.load(open(replay)).get("burst_at_s") or 0.0
w = wave.open(src)
rate, n = w.getframerate(), w.getnframes()
pcm = np.frombuffer(w.readframes(n), dtype=np.int16).reshape(-1, 2)
level = np.abs(pcm.astype(np.float32)).max(axis=1) / 32768.0
peak = float(level.max()) if n else 0.0
if peak < 0.01:
    print(json.dumps({"aligned": False, "error": "the recording is silent"}))
    sys.exit(1)
# The onset hit is the first sample within 12 dB of the recording's peak;
# walk back (at most 20 ms) to where it leaves the level of what came before.
loud = int(np.argmax(level >= 0.25 * peak))
before = level[max(loud - rate // 5, 0):max(loud - rate // 50, 1)]
floor = max(float(before.max()) if len(before) else 0.0, 0.02 * peak)
anchor = loud
while anchor > 0 and loud - anchor < rate // 50 and level[anchor - 1] > floor:
    anchor -= 1
if onset_at_s > 0:
    # The fire's roar is already playing when the burst hits, so "first loud
    # sample" would find the roar. The hit is the steepest rise of the 2 ms
    # peak envelope over the 100 ms before it, looked for where the burst is
    # due after the roar began.
    win = rate // 500
    env = level[:len(level) // win * win].reshape(-1, win).max(axis=1)
    begin = int(np.argmax(env > 0.02 * peak))
    lo, hi = begin + int((onset_at_s - 0.2) * 500), min(begin + int((onset_at_s + 0.2) * 500), len(env))
    if hi - lo < 10:
        print(json.dumps({"aligned": False, "error": "the recording ends before the burst"}))
        sys.exit(1)
    rise = [env[i] / max(float(env[max(i - 50, 0):max(i - 1, 1)].max()), 0.02 * peak) for i in range(lo, hi)]
    w = lo + int(np.argmax(rise))
    prior = max(float(env[max(w - 50, 0):max(w - 1, 1)].max()), 0.02 * peak)
    seg = level[w * win:(w + 1) * win]
    anchor = w * win + int(np.argmax(seg > prior)) if (seg > prior).any() else w * win
lead = int(round((onset_at_s + latency_ms / 1000.0) * rate))   # samples between timeline zero and the hit
start = anchor - lead
out = pcm[start:] if start >= 0 else np.concatenate([np.zeros((-start, 2), np.int16), pcm])
with wave.open(dst, "w") as o:
    o.setnchannels(2); o.setsampwidth(2); o.setframerate(rate); o.writeframes(out.tobytes())
print(json.dumps({"aligned": True, "onset_hit_at_recording_s": round(anchor / rate, 4), "recording_s": round(n / rate, 3),
                  "onset_latency_ms": latency_ms, "cast_onset_at_timeline_s": round(onset_at_s, 4), "recording_peak_dbfs": round(20 * float(np.log10(peak)), 1),
                  "aligned_audio_s": round(len(out) / rate, 3)}))
ALIGN
    then
        audio_in=(-i "$work/audio_aligned.wav")
        audio_map=(-map 0:v -map 1:a -af apad -c:a aac -b:a 256k -shortest)
    else
        echo "replay_gesture: no usable audio recording; capture.mp4 will be silent" >&2
    fi
    ffmpeg -loglevel error -y -f rawvideo -pix_fmt rgba -s "${hw}x${hh}" -r 120 -i "$work/video.fifo" "${audio_in[@]}" \
        -c:v libx264 -preset medium -crf 15 -pix_fmt yuv420p "${audio_map[@]}" -movflags +faststart "$out/capture.mp4" 2>"$work/encoder.log" &
    encoder=$!
    # The offscreen picture has no desktop in it. For the fire, one stand-in
    # window rect beside the end of the sweep shows the rim light and the
    # fluid collision (64 % .. 94 % of the width, 18 % .. 73 % of the height).
    off_args=(--spell "$spell")
    [ "$spell" != 01_fire ] || off_args+=(--rects "$((hw * 64 / 100)),$((hh * 18 / 100)),$((hw * 30 / 100)),$((hh * 55 / 100))")
    # 02_wind_smoke: the window whose top-left corner the sweep grazes
    # (spell-ipc windpath::NEIGHBOUR: 56 %, 48 %, 30 % x 42 %).
    [ "$spell" != 02_wind_smoke ] || off_args+=(--rects "$((hw * 56 / 100)),$((hh * 48 / 100)),$((hw * 30 / 100)),$((hh * 42 / 100))")
    # 03_water_refraction: the window whose top border the plunge strikes
    # (spell-ipc waterpath::NEIGHBOUR: 50 %, 56 %, 32 % x 36 %). No picture
    # of a desktop is handed over: this is the transparent-layer path.
    [ "$spell" != 03_water_refraction ] || off_args+=(--rects "$((hw * 50 / 100)),$((hh * 56 / 100)),$((hw * 32 / 100)),$((hh * 36 / 100))" --backdrop-file "$work/no-backdrop.ppm")
    "$bin/spell-overlay" --assets "$repo/assets" --offscreen "$work/offscreen" --size "${hw}x${hh}" --seed "$seed" "${off_args[@]}" --raw-video "$work/video.fifo" >/dev/null \
        || die "offscreen render failed: $(tail -n 5 "$work/encoder.log")"
    wait "$encoder" || die "ffmpeg could not encode capture.mp4"
    for t in $keys; do
        ffmpeg -loglevel error -y -i "$work/offscreen/t_${t}s.ppm" "$out/keyframes/t_${t}s.png"
    done
fi

# --- report ---------------------------------------------------------------------
SPELL_REPO="$repo" python3 - "$work" "$out" "$capture" "$seed" "$spell" "$cork_ms" "$refused" "$idle_cpu0" "$idle_cpu1" "$inh_cpu0" "$inh_cpu1" "$rec_start" "$gpu_idle_max" "$lock_waited" "$blender_running" "$keys" <<'PY'
import array, json, math, os, subprocess, sys, datetime, wave
gpu_idle_max, lock_waited, blender_running = sys.argv[13:16]
keys = [float(k) for k in sys.argv[16].split()]

work, out, capture, seed, spell, cork_ms, refused, idle0, idle1, inh0, inh1, rec_start = sys.argv[1:13]
load = lambda name: json.load(open(os.path.join(work, name)))
replay, warm = load("replay.json"), load("warm.json")
s_warm, s_cast = load("status_warm.json"), load("status_cast.json")
s_inh, s_inh_end, s_res = load("status_inhibited.json"), load("status_inhibited_end.json"), load("status_resumed.json")
ov, ov_inh = load("overlay.json"), load("overlay_inhibited.json")
off = load("offscreen/offscreen.json")
tick = os.sysconf("SC_CLK_TCK")
stroke0 = replay["cast_onset_unix"] - (replay["cast_onset_ns"] - replay["stroke_start_ns"]) * 1e-9
# `fire` marks the channelled spells (a trail with a cast inside its timeline);
# `wind` the one whose cast is the Wind Slash instead of the Ignition Burst.
# `water` the one whose cast is the Crown Splash.
wind = spell == "02_wind_smoke"
water = spell == "03_water_refraction"
fire = spell == "01_fire" or wind or water
cast_name = "Crown Splash" if water else "Wind Slash" if wind else "Ignition Burst"
# Where CastOnset sits on the spell's timeline (the fire's is the Ignition Burst).
onset_at = replay.get("burst_at_s") or 0.0

snaps = []
for line in open(os.path.join(work, "rtpc.jsonl")):
    row = json.loads(line)
    st = row["status"]
    snaps.append({
        "t_timeline_s": round(row["unix"] - replay["cast_onset_unix"] + onset_at, 3),
        "pointer_x_norm": round(st["pointer_px"][0] / s_cast["kwin"]["hero"]["w"], 4),
        "voices": st["voices"],
        **{k: (round(v, 4) if isinstance(v, float) else v) for k, v in st["rtpc"].items()},
    })

gpu = ov["gpu_frame_ms"]
latency = s_cast["audio"]["last_onset_latency_ms"]
callbacks_frozen = s_inh_end["audio"]["callbacks"] == s_inh["audio"]["callbacks"]
inh_cpu_ms = (int(inh1) - int(inh0)) * 1000.0 / tick
def by_thread(a, b):
    def read(name):
        d = {}
        try:
            for line in open(os.path.join(work, name)):
                k, v = line.rsplit(" ", 1)
                d[k] = d.get(k, 0) + int(v)
        except Exception:
            pass
        return d
    x, y = read(a), read(b)
    return {k: round((y[k] - x.get(k, 0)) * 1000.0 / tick, 1) for k in y if y[k] - x.get(k, 0) > 0}
idle_cpu_ms = (int(idle1) - int(idle0)) * 1000.0 / tick
cork = None if cork_ms == "null" else float(cork_ms)

def fade_from_recording(path):
    """Length of the final fade in the daemon's own audio: from the last
    moment its 5 ms peak envelope was within 3 dB of the level it held just
    before, to the last non-silent sample."""
    import array, wave
    try:
        w = wave.open(path)
        n, ch, width, rate = w.getnframes(), w.getnchannels(), w.getsampwidth(), w.getframerate()
        if width != 2 or n == 0:
            return None
        pcm = array.array("h", w.readframes(n))
    except Exception:
        return None
    win = rate // 200
    env = [max(abs(v) for v in pcm[i * win * ch:(i + 1) * win * ch]) for i in range(n // win)]
    floor = 8  # about -72 dBFS
    last = max((i for i, v in enumerate(env) if v > floor), default=None)
    if last is None:
        return None
    # Level held before the fade: the loudest 5 ms window in the 150..60 ms before the end.
    ref = max(env[max(last - 30, 0):max(last - 12, 1)] or [0])
    if ref <= floor:
        return None
    start = max(i for i in range(last + 1) if env[i] >= ref * 0.707)
    return {
        "fade_ms_upper_bound": round((last - start) * 5.0, 1),
        "silent_after_fade": all(v <= floor for v in env[last + 1:]),
        "level_before_fade_dbfs": round(20 * __import__("math").log10(ref / 32768.0), 1),
        "recorded_after_fade_ms": round((len(env) - 1 - last) * 5.0, 1),
        "resolution_ms": 5.0,
    }

fade = fade_from_recording(os.path.join(work, "inhibit.wav"))
# The engine counts the frames it rendered between the inhibit command and
# exact silence; that is the measurement. The recording of its output only
# has to agree that sound was playing and that nothing follows the fade
# (its own fade estimate is an upper bound: it cannot tell the gain ramp
# from the natural decay of the sound underneath).
engine_fade = s_inh["audio"].get("last_inhibit_fade_ms")
engine_peak = s_inh["audio"].get("last_inhibit_fade_peak")
fade_ok = bool(engine_fade and 45.0 <= engine_fade <= 55.0 and engine_peak and engine_peak > 0.001 and fade is not None and fade["silent_after_fade"])

inhibitor = {
    "method": "spell-ctl pause 1.35 s after starting a replay (mid-spell), observed for 2 s, then resume",
    "inhibited": s_inh["inhibited"],
    "reasons": s_inh["reasons"],
    "poll": s_inh["poll"],
    "audio_fade_ms_designed": 50,
    "audio_fade_ms": engine_fade,
    "audio_fade_peak_level": engine_peak,
    "audio_fade_source": "spell-audio mixer: frames rendered from the inhibit command to exact silence",
    "recording_of_daemon_output": fade,
    "pause_to_stream_corked_ms_upper_bound": cork,
    "pause_to_stream_corked_note": "polled by spawning spell-ctl, so it includes process start-up time and grows with system load; the fade itself is audio_fade_ms",
    "audio_stream_state": s_inh["audio"]["stream"],
    "audio_voices": s_inh["audio"]["voices"],
    "audio_callbacks_during_2s": s_inh_end["audio"]["callbacks"] - s_inh["audio"]["callbacks"],
    "overlay_state": ov_inh["state"],
    "cpu_ms_daemon_plus_overlay_during_2s": inh_cpu_ms,
    "cpu_ms_by_thread": by_thread("inh_threads0.txt", "inh_threads1.txt"),
    "replay_refused_while_inhibited": refused == "1",
    "resumed": not s_res["inhibited"],
}
inhibitor["pass"] = bool(
    inhibitor["inhibited"] and fade_ok and callbacks_frozen and inhibitor["audio_voices"] == 0
    and inhibitor["overlay_state"] == "asleep" and inh_cpu_ms <= 20.0 and inhibitor["replay_refused_while_inhibited"] and inhibitor["resumed"]
)

# --- audio of capture.mp4 ---------------------------------------------------------
def muxed_audio():
    """Decode capture.mp4 and check that the onset hit sits at CastOnset + the measured latency and that the tail is there."""
    align = load("audio_align.json")
    if capture == "wf-recorder":
        return {"pass": True, "note": "desktop recording: audio and picture come from one recorder"}
    if not align.get("aligned"):
        return dict(align, **{"pass": False})
    try:
        raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-i", os.path.join(out, "capture.mp4"), "-vn", "-f", "s16le", "-ac", "2", "-ar", "48000", "-"],
                             capture_output=True, check=True).stdout
    except Exception as e:
        return dict(align, **{"pass": False, "error": "cannot decode capture.mp4: %s" % e})
    pcm = array.array("h", raw)
    level = [max(abs(pcm[i]), abs(pcm[i + 1])) for i in range(0, len(pcm) - 1, 2)]
    peak = max(level) if level else 0
    if peak < 300:
        return dict(align, **{"pass": False, "error": "capture.mp4 audio is silent"})
    hit = next(i for i, v in enumerate(level) if v >= 0.25 * peak)
    if fire:
        # Same detector as the alignment: the steepest 2 ms rise where the burst is due.
        win = 96
        env = [max(level[i:i + win]) for i in range(0, len(level) - win, win)]
        lo, hi = int((onset_at - 0.2) * 500), min(int((onset_at + 0.2) * 500), len(env))
        prior = lambda i: max(max(env[max(i - 50, 0):max(i - 1, 1)]), 0.02 * peak)
        w = max(range(lo, hi), key=lambda i: env[i] / prior(i))
        hit = next((i for i in range(w * win, (w + 1) * win) if level[i] > prior(w)), w * win)
    def dbfs(t0, t1):
        seg = level[int(t0 * 48000):int(t1 * 48000)]
        return round(20 * math.log10(max(max(seg) if seg else 0, 1) / 32768.0), 1)
    r = dict(align)
    r.update({
        "method": "the recording of spell-daemon's stream is cut so that its onset hit lands cast_onset_at_timeline_s + onset_latency_ms after file time 0 "
                  "(= the timeline's zero, the first video frame); verified by decoding capture.mp4",
        "muxed_onset_hit_at_s": round(hit / 48000.0, 4),
        "expected_onset_hit_at_s": round(onset_at + align["onset_latency_ms"] / 1000.0, 4),
        "muxed_peak_dbfs_by_window": {"0.0-0.3s": dbfs(0.0, 0.3), "0.3-0.6s": dbfs(0.3, 0.6), "0.9-1.1s": dbfs(0.9, 1.1), "1.5-1.9s": dbfs(1.5, 1.9), "2.05-2.3s": dbfs(2.05, 2.3)},
    })
    # AAC adds a little pre-echo and the decoder may shift by a frame: allow 25 ms.
    w = r["muxed_peak_dbfs_by_window"]
    r["pass"] = bool(abs(r["muxed_onset_hit_at_s"] - r["expected_onset_hit_at_s"]) <= 0.025 and w["0.9-1.1s"] > -50 and w["1.5-1.9s"] > -70 and w["2.05-2.3s"] < -60)
    if fire:
        # The roar is there before the burst (the trail is being channelled).
        r["pass"] = bool(r["pass"] and w["0.3-0.6s"] > -50)
    return r

mux = muxed_audio()

# --- pan / loop -----------------------------------------------------------------
def pan_loop():
    sweep = load("sweep.json")
    try:
        w = wave.open(os.path.join(work, "pan_loop.wav"))
        rate = w.getframerate()
        pcm = array.array("h", w.readframes(w.getnframes()))
    except Exception as e:
        return {"pass": False, "error": "no recording: %s" % e, "sweep": sweep}
    left, right = pcm[0::2], pcm[1::2]
    n = len(left)
    def db(x):
        return 20 * math.log10(math.sqrt(sum(v * v for v in x) / max(len(x), 1)) / 32768 + 1e-12)
    sounding = [i for i in range(0, n, 16) if abs(left[i]) + abs(right[i]) > 6]
    if not sounding or sounding[-1] - sounding[0] < rate:
        return {"pass": False, "error": "the recording is silent", "sweep": sweep}
    # The bed starts with the sweep's first sample. Only the sweep itself is
    # analysed: once it ends the real pointer steers the pan again.
    a = sounding[0]
    b = min(sounding[-1], a + int((sweep.get("duration_s") or 3.2) * rate) - int(0.05 * rate))
    win = int(0.4 * rate)
    head = (db(left[a:a + win]), db(right[a:a + win]))
    tail = (db(left[b - win:b]), db(right[b - win:b]))
    profile = []
    for k in range(8):
        i = a + (b - a - win) * k // 7
        profile.append({"t_s": round((i - a) / rate, 2), "left_dbfs": round(db(left[i:i + win]), 1), "right_dbfs": round(db(right[i:i + win]), 1),
                        "left_minus_right_db": round(db(left[i:i + win]) - db(right[i:i + win]), 1)})
    # Click scan: a discontinuity (such as a bad loop splice) is a sample step far
    # above the steps around it. Compare every step of the mono mix with the RMS
    # step of the 20 ms around it, over the whole sustained part.
    def step_ratios(mono, rate):
        steps = [abs(mono[i + 1] - mono[i]) for i in range(len(mono) - 1)]
        w20 = int(0.02 * rate)
        acc = [0.0]
        for v in steps:
            acc.append(acc[-1] + v * v)
        return [steps[i] / (math.sqrt((acc[i + w20] - acc[i - w20]) / (2 * w20)) + 1e-9) for i in range(w20, len(steps) - w20)]
    # A bed with transients of its own (the fire's crackle) reaches such ratios
    # with no splice at all: the same scan of the stem itself, away from its
    # loop point, gives what the material does, and a click is a step clearly
    # above that.
    stem_worst = None
    try:
        sw = wave.open(os.path.join(os.environ["SPELL_REPO"], "assets", spell, "audio", "loop_bed.wav"))
        ch, width = sw.getnchannels(), sw.getsampwidth()
        raw = sw.readframes(sw.getnframes())
        vals = [int.from_bytes(raw[i:i + width], "little", signed=True) for i in range(0, len(raw), width)]
        stem_worst = max(step_ratios([sum(vals[i:i + ch]) / ch for i in range(0, len(vals), ch)], sw.getframerate()))
    except Exception:
        pass
    limit = max(8.0, 1.25 * (stem_worst or 0.0))
    ratios = step_ratios([(left[i] + right[i]) * 0.5 for i in range(a, b)], rate)
    worst, clicks = max(ratios), sum(r > limit for r in ratios)
    start_lr = head[0] - head[1]
    end_rl = tail[1] - tail[0]
    r = {
        "file": "pan_loop_verify.wav",
        "what": "spell-ctl sweep: pointer moved in a straight line (eased in and out) from 10 % to 90 % of the hero output's width in 3.2 s with "
                + ("the stance chord held, so the stream (loop_bed.wav) is channelled throughout; " if water else "the stance chord held, so the gale (loop_bed.wav) is channelled throughout; " if wind else "the fire stance chord held, so the flame roar (loop_bed.wav) is channelled throughout; " if fire else "the trace bed (loop_bed.wav) held; ") +
"recorded from spell-daemon's own PipeWire stream. Levels are measured inside the sweep only; the file runs on a little past it.",
        "sustained_s": round((b - a) / rate, 3),
        "bed_loop_wraps_during_sweep": sweep.get("bed_wraps"),
        "bed_loop_length_s": 2.4,
        "casts_during_sweep": sweep.get("casts_during_sweep"),
        "left_minus_right_db_at_start": round(start_lr, 2),
        "right_minus_left_db_at_end": round(end_rl, 2),
        "left_right_swing_db": round(start_lr + end_rl, 2),
        "level_profile": profile,
        "rtpc_snapshots": sweep.get("snapshots"),
        "click_scan": {
            "method": "every sample step of the mono mix divided by the RMS step of the surrounding 40 ms; a click is a ratio above the limit: 8, or 1.25 x the largest ratio inside loop_bed.wav itself (not across its loop point) when the stem's own transients go higher",
            "largest_ratio": round(worst, 2),
            "largest_ratio_inside_the_stem": round(stem_worst, 2) if stem_worst else None,
            "limit": round(limit, 2),
            "clicks": int(clicks),
        },
    }
    r["pass"] = bool(r["sustained_s"] >= 3.0 and (r["bed_loop_wraps_during_sweep"] or 0) >= 1 and start_lr >= 6.0 and end_rl >= 6.0 and clicks == 0 and r["casts_during_sweep"] == 0)
    return r

pan = pan_loop()

# --- audio latency ----------------------------------------------------------------
def graph():
    """The daemon stream's row and its driver's row from pw-top, last sample taken during the cast."""
    rows, driver, found = [], None, None
    for line in open(os.path.join(work, "pwtop.txt"), errors="replace"):
        f = line.split()
        if len(f) < 10 or f[0] not in ("R", "S", "I", "C"):
            continue
        # Columns: S ID QUANT RATE WAIT BUSY W/Q B/Q ERR FORMAT(3 fields) [+] NAME
        follower = len(f) > 12 and f[12] == "+"
        if not follower:
            driver = f
        elif "[spell-daemon]" in line and f[0] == "R" and driver and driver[2].isdigit() and int(driver[2]) > 0:
            found = {"driver": " ".join(driver[12:]), "driver_quantum_frames": int(driver[2]), "rate_hz": int(driver[3]),
                     "stream_quantum_frames": int(f[2]), "stream_xruns": int(f[8]) if f[8].isdigit() else None}
    return found

def sink_headroom(name):
    try:
        for o in json.load(open(os.path.join(work, "pwdump.json"))):
            p = o.get("info", {}).get("props", {})
            if o.get("type") == "PipeWire:Interface:Node" and p.get("node.name") == name:
                return p.get("api.alsa.headroom")
    except Exception:
        pass
    return None

g = graph()

def pw_meta():
    try:
        r = subprocess.run(["pw-metadata", "-n", "settings"], capture_output=True, text=True, timeout=3).stdout
        return {k: int(line.split("value:'")[1].split("'")[0]) for line in r.splitlines() for k in ("clock.quantum", "clock.min-quantum", "clock.rate") if "key:'%s'" % k in line}
    except Exception:
        return None

pw_quantum = pw_meta()

def probe(path):
    try:
        r = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "stream=codec_type,codec_name,width,height,r_frame_rate,duration,nb_frames", "-of", "json", path], capture_output=True, text=True, check=True)
        return json.loads(r.stdout)["streams"]
    except Exception as e:
        return str(e)

rate = s_cast["audio"]["sample_rate_hz"]
callback_ms = round(s_cast["audio"]["buffer_frames"] * 1000.0 / rate, 3) if s_cast["audio"]["buffer_frames"] else None
quantum_frames = g["driver_quantum_frames"] if g else (pw_quantum or {}).get("clock.quantum")
quantum_ms = round(quantum_frames * 1000.0 / (g["rate_hz"] if g else rate), 3) if quantum_frames else None
headroom = sink_headroom(g["driver"]) if g else None
headroom_ms = round(headroom * 1000.0 / rate, 3) if isinstance(headroom, int) else None
total_ms = round(latency + quantum_ms + (headroom_ms or 0.0), 2) if quantum_ms is not None else None

budgets = {
    "gpu_frame_p99_ms_max": 4.0,
    "idle_gpu_ms": 0.0,
    "gesture_to_audio_onset_ms_max": 25.0,
    "requested_node_latency": "128/48000",
    "pan_left_right_db_min": 6.0,
    "gpu_preflight": "courtesy lock held and no Blender process running",
}
checks = {
    "gpu_preflight": int(blender_running) == 0,
    "gpu_frame_p99": gpu["p99"] is not None and gpu["p99"] <= 4.0,
    "idle_zero_frames": ov["state"] == "asleep" and idle_cpu_ms <= 20.0,
    "audio_onset_latency": 0.0 < latency <= 25.0,
    "audio_latency_request": s_cast["audio"].get("requested_node_latency") == "128/48000",
    "capture_audio_aligned": mux["pass"],
    "pan_and_loop": pan["pass"],
    "inhibitor_self_test": inhibitor["pass"],
    "replay_cast": bool(replay["cast"]),
}
ov_fire = ov.get("water" if water else "wind" if wind else "fire") or {}
if water:
    ov_fire = dict(ov_fire, last_burst_onset_to_first_frame_ms=ov_fire.get("last_splash_onset_to_first_frame_ms"))
    # SPEC 03 section 3: the splash goes off at 0.60 s, on the window's top
    # border, and everything is gone by 2.00 s.
    checks["splash_at_0.60s"] = replay.get("burst_at_s") is not None and abs(replay["burst_at_s"] - 0.60) <= 0.02
    budgets["splash_at_s"] = "0.60 +- 0.02"
    # The live desktop has no window where the replay strikes, so there the
    # splash stays where the plunge stopped (8 px, at 2160p, above where the
    # border would be); with a window there it is on the border.
    want, got = replay.get("path_splash_origin_px") or [0, 0], replay.get("splash_origin_px") or [1e9, 1e9]
    checks["splash_where_the_plunge_stopped"] = abs(got[0] - want[0]) <= 2.0 and -10.0 * hh / 2160.0 <= got[1] - want[1] <= 1.0
elif wind:
    ov_fire = dict(ov_fire, last_burst_onset_to_first_frame_ms=ov_fire.get("last_slash_onset_to_first_frame_ms"))
    # SPEC 02 section 3: the slash launches at 0.60 s and everything is gone by 2.00 s.
    checks["slash_at_0.60s"] = replay.get("burst_at_s") is not None and abs(replay["burst_at_s"] - 0.60) <= 0.02
    budgets["slash_at_s"] = "0.60 +- 0.02"
elif fire:
    # SPEC 01 section 3: the burst lands at 0.70 s and everything is gone by 2.00 s.
    checks["burst_at_0.70s"] = replay.get("burst_at_s") is not None and abs(replay["burst_at_s"] - 0.70) <= 0.02
    budgets["burst_at_s"] = "0.70 +- 0.02"
if fire:
    if off.get("idle_at_s") is not None:
        checks["idle_by_2.00s"] = off["idle_at_s"] <= 2.0
        budgets["idle_by_s"] = 2.0
report = {
    "spell": spell,
    "seed": int(seed),
    "generated_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "asset_tier": {"visual": ov_fire.get("asset_tier") if fire else ov["asset_tier"], "audio": s_cast["audio"]["tier"]},
    "gpu": ov["gpu"],
    "system_contention_before_cast": load("contention_before.json"),
    "gpu_courtesy_lock": {"file": "/tmp/elemental-spells-gpu.lock", "held_for_whole_run": True, "waited_s": int(lock_waited),
                          "blender_processes_at_start": int(blender_running),
                          "gpu_busy_percent_max_over_1s_before_start": int(gpu_idle_max)},
    "lead_waivers": {
        "source": "dispatch/STATUS.md, Lead Stage 2 adjudication",
        "audio": "the host pins clock.min-quantum = 1024, so the audio gate is gesture_to_audio_onset_ms <= 25 and requested_node_latency == 128/48000; "
                 "estimated_total_latency_ms is reported but not gated",
        "gpu": "the desktop session's own GPU load is not contention; the preflight gate is the courtesy lock held with no Blender process running; "
               "gpu_busy_percent is reported but not gated",
    },
    "hero_output": s_cast["kwin"]["hero"],
    "budgets": budgets,
    "checks": checks,
    "pass": all(checks.values()),
    "overlay": {
        "source": "live replay on the hero output, Vulkan timestamp queries around each frame's command buffer",
        "gpu_frame_ms": gpu,
        "frame_interval_ms": ov["frame_interval_ms"],
        "swapchain": ov.get("last_swapchain"),
        "wake_ms": ov["last_wake_ms"],
        "cast_onset_to_first_frame_ms": ov_fire.get("last_burst_onset_to_first_frame_ms") if fire else ov["last_cast_onset_to_first_frame_ms"],
        **({"trail_ignition_to_first_frame_ms": ov_fire.get("last_trail_onset_to_first_frame_ms"),
            "trail_ignition_note": "includes waking the overlay: the layer surface and swapchain are created when the trail ignites"} if fire else {}),
        "idle": {
            "gpu_frame_ms": 0.0,
            "state": ov["state"],
            "frames_rendered": 0 if ov["state"] == "asleep" else None,
            "cpu_ms_daemon_plus_overlay_during_2s": idle_cpu_ms,
            "note": "asleep = no layer surface and no swapchain exist; nothing is submitted to the GPU",
        },
    },
    "audio": {
        "engine": s_cast["audio"]["engine"],
        "sample_rate_hz": s_cast["audio"]["sample_rate_hz"],
        "buffer_frames": s_cast["audio"]["buffer_frames"],
        "gesture_to_audio_onset_ms": latency,
        "gesture_to_audio_onset_ms_warmup_cast": s_warm["audio"]["last_onset_latency_ms"],
        "latency_definition": "cast recognised -> first onset sample handed to the audio device callback; what follows is not included: one device period (buffer_frames), the PipeWire graph quantum and the DAC (the ALSA route reports an output delay of %s ms, i.e. it does not report one)" % s_cast["audio"]["output_delay_ms"],
        "pipewire_quantum": pw_quantum,
        "requested_node_latency": s_cast["audio"].get("requested_node_latency"),
        "callback_ms": callback_ms,
        "pipewire_quantum_ms": quantum_ms,
        "graph_during_cast": {k: v for k, v in g.items() if k != "driver"} if g else None,
        "sink_headroom_ms": headroom_ms,
        "estimated_total_latency_ms": total_ms,
        "estimated_total_latency_definition": "gesture_to_audio_onset_ms (cast recognised -> mixer renders the first onset sample, measured) + one PipeWire graph quantum actually in force on the "
            "driver during the cast (pw-top) + the sink's ALSA headroom where it has one. The DAC's own conversion and USB transfer are not included.",
        "quantum_note": None if quantum_frames is None or not pw_quantum or quantum_frames <= 128 else (
            "spell-daemon asks for %s; the graph ran at %d frames because this system's clock.min-quantum is %s (set in the user's PipeWire configuration). "
            "The engine cannot go below it and this harness does not change system audio settings." % (s_cast["audio"].get("requested_node_latency"), quantum_frames, pw_quantum.get("clock.min-quantum"))),
        "pan_loop_verify": pan,
        "rtpc_snapshots": snaps,
    },
    "gesture": ({
        "what": ("flowing arc with the stance chord (BTN_EXTRA) held, 0.00-0.48 s, across the middle of the output, then a plunge straight down "
                 "(0.49-0.59 s, about 3700 px/s at 2160p) that stops dead where the neighbouring window's top border is in the composite take; "
                 "its end sets off the Crown Splash") if water else
                ("curved channelling sweep with the stance chord (BTN_EXTRA) held, 0.00-0.48 s, grazing the top-left corner of the neighbouring window, "
                 "then a straight diagonal stroke (0.49-0.59 s, about 4000 px/s at 2160p) whose end launches the Wind Slash along it") if wind else
                "S-curve channelling sweep with the fire stance chord (BTN_EXTRA) held, 0.00-0.65 s, then a whip-flick whose reversal sets off the Ignition Burst",
        **({"slash_direction": replay.get("slash_direction"), "neighbour_window_px": replay.get("neighbour_window_px")} if wind else {}),
        **({"splash_origin_px": replay.get("splash_origin_px"), "window_top_border_there_in_the_composite_take_px": replay.get("path_splash_origin_px"),
            "neighbour_window_px_in_the_composite_take": replay.get("neighbour_window_px")} if water else {}),
        "samples": replay["samples"],
        "rate_hz": replay["rate_hz"],
        "trail_ignited_at_stroke_s": round((replay["timeline_start_ns"] - replay["stroke_start_ns"]) * 1e-9, 4),
        "burst_at_timeline_s": round(replay["burst_at_s"], 4),
        "burst_origin_px": [round(v, 1) for v in replay["burst_origin_px"]],
        "path_apex_px": [round(v, 1) for v in replay["path_apex_px"]],
        "events": [{"timeline": e["timeline"], "phase": e["phase"], "t_s": round(e["t_rel_sec"], 4), "origin_px": [round(v, 1) for v in e["origin_px"]]} for e in replay["events"]],
        "burst_time_delta_vs_warmup_ms": round((replay["burst_at_s"] - warm["burst_at_s"]) * 1e3, 3),
    } if fire else {
        "samples": replay["samples"],
        "rate_hz": replay["rate_hz"],
        "centre_px": replay["centre_px"],
        "height_px": replay["height_px"],
        "cast_at_stroke_s": round(replay["cast_onset_unix"] - stroke0, 4),
        "events": [{"phase": e["phase"], "t_rel_s": round(e["t_rel_sec"], 4), "confidence": round(e["confidence"], 4), "origin_px": [round(v, 1) for v in e["origin_px"]]} for e in replay["events"]],
        "cast_time_delta_vs_warmup_cast_ms": round(((replay["cast_onset_ns"] - replay["stroke_start_ns"]) - (warm["cast_onset_ns"] - warm["stroke_start_ns"])) * 1e-6, 3),
    }),
    "kwin_summon_effect_version": s_cast["kwin"]["summon_effect_version"],
    "inhibitor_self_test": inhibitor,
    "capture": {
        "backend": capture,
        "file": "capture.mp4",
        "streams": probe(os.path.join(out, "capture.mp4")),
        "audio_alignment": mux,
        "keyframes_s": keys,
        "timeline_zero": "the trail ignites (first Sustain event)" if fire else "CastOnset",
        "note": (
            "Desktop recording of the hero output." if capture == "wf-recorder" else
            "Not a desktop recording: the compositor has no wlr-screencopy, so wf-recorder cannot run. The picture is the overlay alone, "
            "rendered offscreen over black through the SDR path at a fixed 120 Hz step for the same seed; windows, the Konsole summon and HDR "
            "are not in it. The audio is what spell-daemon played during the live replay, recorded from its own PipeWire stream and anchored "
            "on its onset hit (see audio_alignment)" + ("; the window whose border catches the rim light is a stand-in rect given to the renderer "
            "(offscreen_render.window_rects_px), drawn by nothing, so only its lit border shows." if fire and not wind and not water else
            "; the window the splash stands on is a stand-in rect given to the renderer (offscreen_render.window_rects_px), drawn by nothing: "
            "it shows as the line the crown stands on, the droplets bounce off and the ripple reflection runs along. No picture of a desktop is "
            "handed to the renderer here, so the liquid bends only the spell's own layers; desktop pixels bent by the water are in capture_composite.mp4." if water else
            "; the window the smoke goes around is a stand-in rect given to the renderer (offscreen_render.window_rects_px), drawn by nothing: "
            "it shows as the straight edges where the smoke stops." if wind else "; what sounded before CastOnset is not in the file.")
        ),
        "offscreen_render": off or None,
    },
}
# tools/capture_composite.sh keeps its report in the same file; carry it over.
if load("composite_prev.json"):
    report["composite_capture"] = load("composite_prev.json")
json.dump(report, open(os.path.join(out, "perf_telemetry.json"), "w"), indent=2)
print(json.dumps({"pass": report["pass"], "checks": checks, "gpu_frame_ms": gpu, "frame_interval_ms": ov["frame_interval_ms"], "gesture_to_audio_onset_ms": latency,
                  "pipewire_quantum_ms": quantum_ms, "estimated_total_latency_ms": total_ms,
                  "pan": {k: pan.get(k) for k in ("left_minus_right_db_at_start", "right_minus_left_db_at_end", "bed_loop_wraps_during_sweep", "click_scan", "error")}, "capture": capture}, indent=2))
sys.exit(0 if report["pass"] else 3)
PY
