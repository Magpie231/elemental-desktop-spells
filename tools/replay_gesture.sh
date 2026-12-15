#!/bin/bash
# Deterministic replay + Stage 2 QA capture.
#
#   tools/replay_gesture.sh --spell 00_konsole_summon --seed 4201 [--out-dir qa/00_konsole_summon]
#       [--capture auto|wf-recorder|offscreen] [--summon] [--keep-running]
#
# Draws the seeded 1000 Hz vertical 8 into spell-daemon (replay_synthetic
# samples), records it, and writes into the out dir:
#   capture.mp4            video + the spell's audio
#   keyframes/t_<T>s.png   T = 0.0 0.2 0.5 1.0 2.0 s after CastOnset
#   perf_telemetry.json    measurements and pass/fail against the budgets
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
        -h|--help) sed -n '2,25p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) die "unknown argument: $1" ;;
    esac
done
[ -n "$spell" ] || die "--spell is required"
[ -d "$repo/assets/$spell" ] || die "no assets for spell '$spell'"
[ "$spell" = 00_konsole_summon ] || die "only 00_konsole_summon is implemented in the engine"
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
work=$(mktemp -d "${TMPDIR:-/tmp}/replay_gesture.XXXXXX")
started=()
recorder=""

cleanup() {
    [ -n "$recorder" ] && kill "$recorder" 2>/dev/null || true
    "$ctl" resume >/dev/null 2>&1 || true
    if [ "$keep" = 0 ]; then
        for pid in "${started[@]}"; do kill "$pid" 2>/dev/null || true; done
    fi
    rm -rf "$work"
}
trap cleanup EXIT

status() { "$ctl" status --json; }
field() { python3 -c 'import json,sys
v = json.load(sys.stdin)
for k in sys.argv[1].split("."):
    v = v[k]
print(json.dumps(v))' "$1"; }
cpu_ticks() { awk '{print $14 + $15}' "/proc/$1/stat"; }
now() { date +%s.%N; }

# --- processes ---------------------------------------------------------------
daemon_pid=$(pgrep -u "$(id -u)" -x spell-daemon | head -n1 || true)
if [ -z "$daemon_pid" ]; then
    args=(--hero "$hero" --assets "$repo/assets")
    [ "$summon" = 1 ] || args+=(--no-spawn)
    "$bin/spell-daemon" "${args[@]}" >"$work/daemon.log" 2>&1 &
    daemon_pid=$!
    started+=("$daemon_pid")
fi
for _ in $(seq 50); do status >/dev/null 2>&1 && break; sleep 0.1; done
status >/dev/null 2>&1 || die "spell-daemon did not come up: $(tail -n 3 "$work/daemon.log" 2>/dev/null)"

overlay_pid=$(pgrep -u "$(id -u)" -x spell-overlay | head -n1 || true)
if [ -z "$overlay_pid" ]; then
    "$bin/spell-overlay" --hero "$hero" --assets "$repo/assets" >"$work/overlay.log" 2>&1 &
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
rm -f "$out/capture.mp4" "$out/perf_telemetry.json" "$out"/keyframes/t_*.png

# --- warm-up cast -------------------------------------------------------------
# Opens the audio stream (so it exists as a PipeWire node that can be
# recorded) and gives the cold-start latency as a separate number.
"$ctl" replay --seed "$seed" --json >"$work/warm.json" || die "warm-up replay did not cast: $(cat "$work/warm.json")"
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
contention() { python3 -c 'import glob,json
busy = [int(open(p).read()) for p in glob.glob("/sys/class/drm/card*/device/gpu_busy_percent")]
print(json.dumps({"load_average_1min": float(open("/proc/loadavg").read().split()[0]), "gpu_busy_percent": max(busy) if busy else None}))'; }
contention >"$work/contention_before.json"
sleeps_before=$(sleeps)
"$ctl" replay --seed "$seed" --json >"$work/replay.json" &
replay_pid=$!
# RTPC snapshots while the gesture is being drawn and the spell plays.
: >"$work/rtpc.jsonl"
for _ in $(seq 16); do
    printf '{"unix": %s, "status": %s}\n' "$(now)" "$(status | python3 -c 'import json,sys; s=json.load(sys.stdin); print(json.dumps({"rtpc": s["audio"]["rtpc"], "voices": s["audio"]["voices"], "pointer_px": s["pointer"]["position_px"]}))')" >>"$work/rtpc.jsonl"
    sleep 0.1
done
wait "$replay_pid" || die "the replay did not produce a cast: $(cat "$work/replay.json")"
status >"$work/status_cast.json"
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
"$ctl" replay --seed "$seed" --json >"$work/inhibit_replay.json" &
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
sleep 2
inh_cpu1=$(( $(cpu_ticks "$daemon_pid") + $(cpu_ticks "$overlay_pid") ))
status >"$work/status_inhibited_end.json"
refused=0
"$ctl" replay --seed "$seed" --json >"$work/refused.json" 2>&1 || refused=1
"$ctl" resume >/dev/null
sleep 0.3
status >"$work/status_resumed.json"

# --- picture --------------------------------------------------------------------
onset=$(field cast_onset_unix <"$work/replay.json")
if [ "$capture" = wf-recorder ]; then
    offset=$(python3 -c "print(max($onset - $rec_start, 0))")
    cp "$work/desktop.mp4" "$out/capture.mp4"
    for t in 0.0 0.2 0.5 1.0 2.0; do
        ffmpeg -loglevel error -y -ss "$(python3 -c "print($offset + $t)")" -i "$out/capture.mp4" -frames:v 1 "$out/keyframes/t_${t}s.png"
    done
    mkdir -p "$work/offscreen"
    echo '{}' >"$work/offscreen/offscreen.json"
else
    mkdir -p "$work/offscreen"
    mkfifo "$work/video.fifo"
    read -r hw hh < <(python3 -c 'import json,sys; h=json.load(open(sys.argv[1]))["kwin"]["hero"]; print(int(h["w"]), int(h["h"]))' "$work/status_cast.json")
    offset=$(python3 -c "print(max($onset - $rec_start, 0))")
    audio_in=()
    audio_map=()
    if [ -s "$work/audio.wav" ]; then
        audio_in=(-ss "$offset" -i "$work/audio.wav")
        audio_map=(-map 0:v -map 1:a -af apad -c:a aac -b:a 256k -shortest)
    fi
    ffmpeg -loglevel error -y -f rawvideo -pix_fmt rgba -s "${hw}x${hh}" -r 120 -i "$work/video.fifo" "${audio_in[@]}" \
        -c:v libx264 -preset medium -crf 15 -pix_fmt yuv420p "${audio_map[@]}" -movflags +faststart "$out/capture.mp4" 2>"$work/encoder.log" &
    encoder=$!
    "$bin/spell-overlay" --assets "$repo/assets" --offscreen "$work/offscreen" --size "${hw}x${hh}" --seed "$seed" --raw-video "$work/video.fifo" >/dev/null \
        || die "offscreen render failed: $(tail -n 5 "$work/encoder.log")"
    wait "$encoder" || die "ffmpeg could not encode capture.mp4"
    for t in 0.0 0.2 0.5 1.0 2.0; do
        ffmpeg -loglevel error -y -i "$work/offscreen/t_${t}s.ppm" "$out/keyframes/t_${t}s.png"
    done
fi

# --- report ---------------------------------------------------------------------
python3 - "$work" "$out" "$capture" "$seed" "$spell" "$cork_ms" "$refused" "$idle_cpu0" "$idle_cpu1" "$inh_cpu0" "$inh_cpu1" "$rec_start" <<'PY'
import json, os, subprocess, sys, datetime

work, out, capture, seed, spell, cork_ms, refused, idle0, idle1, inh0, inh1, rec_start = sys.argv[1:13]
load = lambda name: json.load(open(os.path.join(work, name)))
replay, warm = load("replay.json"), load("warm.json")
s_warm, s_cast = load("status_warm.json"), load("status_cast.json")
s_inh, s_inh_end, s_res = load("status_inhibited.json"), load("status_inhibited_end.json"), load("status_resumed.json")
ov, ov_inh = load("overlay.json"), load("overlay_inhibited.json")
off = load("offscreen/offscreen.json")
tick = os.sysconf("SC_CLK_TCK")
stroke0 = replay["cast_onset_unix"] - (replay["cast_onset_ns"] - replay["stroke_start_ns"]) * 1e-9

snaps = []
for line in open(os.path.join(work, "rtpc.jsonl")):
    row = json.loads(line)
    st = row["status"]
    snaps.append({
        "t_rel_cast_s": round(row["unix"] - replay["cast_onset_unix"], 3),
        "pointer_x_norm": round(st["pointer_px"][0] / s_cast["kwin"]["hero"]["w"], 4),
        "voices": st["voices"],
        **{k: (round(v, 4) if isinstance(v, float) else v) for k, v in st["rtpc"].items()},
    })

gpu = ov["gpu_frame_ms"]
latency = s_cast["audio"]["last_onset_latency_ms"]
callbacks_frozen = s_inh_end["audio"]["callbacks"] == s_inh["audio"]["callbacks"]
inh_cpu_ms = (int(inh1) - int(inh0)) * 1000.0 / tick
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
    "method": "spell-ctl pause 1.35 s after starting a replay (mid-cast), observed for 2 s, then resume",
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
    "replay_refused_while_inhibited": refused == "1",
    "resumed": not s_res["inhibited"],
}
inhibitor["pass"] = bool(
    inhibitor["inhibited"] and fade_ok and callbacks_frozen and inhibitor["audio_voices"] == 0
    and inhibitor["overlay_state"] == "asleep" and inh_cpu_ms <= 20.0 and inhibitor["replay_refused_while_inhibited"] and inhibitor["resumed"]
)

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

budgets = {
    "gpu_frame_p99_ms_max": 4.0,
    "idle_gpu_ms": 0.0,
    "gesture_to_audio_onset_ms_max": 25.0,
}
checks = {
    "gpu_frame_p99": gpu["p99"] is not None and gpu["p99"] <= 4.0,
    "idle_zero_frames": ov["state"] == "asleep" and idle_cpu_ms <= 20.0,
    "audio_onset_latency": 0.0 < latency <= 25.0,
    "inhibitor_self_test": inhibitor["pass"],
    "replay_cast": bool(replay["cast"]),
}
report = {
    "spell": spell,
    "seed": int(seed),
    "generated_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "asset_tier": {"visual": ov["asset_tier"], "audio": s_cast["audio"]["tier"]},
    "gpu": ov["gpu"],
    "system_contention_before_cast": load("contention_before.json"),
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
        "cast_onset_to_first_frame_ms": ov["last_cast_onset_to_first_frame_ms"],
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
        "rtpc_snapshots": snaps,
    },
    "gesture": {
        "samples": replay["samples"],
        "rate_hz": replay["rate_hz"],
        "centre_px": replay["centre_px"],
        "height_px": replay["height_px"],
        "cast_at_stroke_s": round(replay["cast_onset_unix"] - stroke0, 4),
        "events": [{"phase": e["phase"], "t_rel_s": round(e["t_rel_sec"], 4), "confidence": round(e["confidence"], 4), "origin_px": [round(v, 1) for v in e["origin_px"]]} for e in replay["events"]],
        "cast_time_delta_vs_warmup_cast_ms": round(((replay["cast_onset_ns"] - replay["stroke_start_ns"]) - (warm["cast_onset_ns"] - warm["stroke_start_ns"])) * 1e-6, 3),
    },
    "kwin_summon_effect_version": s_cast["kwin"]["summon_effect_version"],
    "inhibitor_self_test": inhibitor,
    "capture": {
        "backend": capture,
        "file": "capture.mp4",
        "streams": probe(os.path.join(out, "capture.mp4")),
        "keyframes_s": [0.0, 0.2, 0.5, 1.0, 2.0],
        "note": (
            "Desktop recording of the hero output." if capture == "wf-recorder" else
            "Not a desktop recording: the compositor has no wlr-screencopy, so wf-recorder cannot run. The picture is the overlay alone, "
            "rendered offscreen over black through the SDR path at a fixed 120 Hz step for the same seed; windows, the Konsole summon and HDR "
            "are not in it. The audio is what spell-daemon played during the live replay, recorded from its own PipeWire stream and aligned "
            "to the cast onset by wall clock (within a few tens of ms)."
        ),
        "offscreen_render": off or None,
    },
}
json.dump(report, open(os.path.join(out, "perf_telemetry.json"), "w"), indent=2)
print(json.dumps({"pass": report["pass"], "checks": checks, "gpu_frame_ms": gpu, "gesture_to_audio_onset_ms": latency, "capture": capture}, indent=2))
sys.exit(0 if report["pass"] else 3)
PY
