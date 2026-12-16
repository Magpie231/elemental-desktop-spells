#!/usr/bin/env python3
"""Helper for capture_composite.sh.

drive     runs inside the nested compositor: starts the furniture windows,
          spell-daemon and spell-overlay, replays the seeded gesture, and
          photographs the composited output in real time while the daemon's
          audio is recorded. Every timestamp is CLOCK_MONOTONIC.
assemble  builds capture_composite.mp4, the comp_t_*.png stills and the
          timing report from what `drive` saved.
"""

import array
import json
import math
import os
import subprocess
import sys
import time
import wave

import numpy as np

SUMMON_IFACE = "org.elementalspells.KWinSummon1"
KEYS = (0.0, 0.2, 0.5, 1.0, 2.0)
FIRE = "01_fire"
FIRE_KEYS = (0.0, 0.2, 0.5, 0.8, 1.0, 2.0)
WIND = "02_wind_smoke"
WIND_KEYS = (0.0, 0.3, 0.6, 0.8, 1.2, 2.0)
# The channelled spells: a trail from time zero and a cast inside the timeline.
ELEMENTS = (FIRE, WIND)


def neighbour_rect(spell, width, height):
    """Where capture_composite.sh puts the neighbouring window: x, y, w, h."""
    if spell == WIND:  # spell-ipc windpath::NEIGHBOUR
        return width * 56 // 100, height * 48 // 100, width * 30 // 100, height * 42 // 100
    return width * 64 // 100, height * 18 // 100, width * 30 // 100, height * 55 // 100

STROKE_TO_ONSET_S = 0.79  # where the seeded gesture is recognised; only used to schedule the self-tests
FIRE_STROKE_TO_ZERO_S = 0.02  # the trail ignites on the first replayed sample
PORTAL_TEAR_S = 0.18  # the mixer starts the tear whoosh here (T_WHOOSH), 20 ms ahead of the picture's 0.20 s


def mono_ns():
    return time.monotonic_ns()


def run_json(cmd, env=None):
    return json.loads(subprocess.run(cmd, capture_output=True, text=True, check=True, env=env).stdout)


def drive(work, repo, seed, width, height, spell):
    import dbus
    from dbus.mainloop.glib import DBusGMainLoop
    from gi.repository import GLib

    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    ctx = GLib.MainContext.default()

    def pump():
        while ctx.pending():
            ctx.iteration(False)

    bin_dir = os.path.join(repo, "engine", "target", "release")
    ctl = os.path.join(bin_dir, "spell-ctl")
    assets = os.path.join(repo, "assets")
    procs = []

    def spawn(cmd, log, env=None):
        p = subprocess.Popen(cmd, stdout=open(os.path.join(work, log), "w"), stderr=subprocess.STDOUT, env=env)
        procs.append(p)
        return p

    def status():
        return run_json([ctl, "status", "--json", "--spell", spell])

    def fail(msg):
        for p in reversed(procs):
            p.terminate()
        sys.exit("composite capture: " + msg)

    for _ in range(100):
        try:
            version = int(dbus.Interface(bus.get_object("org.kde.KWin", "/Effects/ElementalSummon"), SUMMON_IFACE).GetVersion())
            break
        except dbus.DBusException:
            time.sleep(0.1)
    else:
        fail("the elemental_summon effect is not loaded")
    shots = dbus.Interface(bus.get_object("org.kde.KWin", "/org/kde/KWin/ScreenShot2"), "org.kde.KWin.ScreenShot2")

    signals = []
    bus.add_signal_receiver(lambda uuid, kind, x, y: signals.append({"signal": "SummonStarted", "monotonic_ns": mono_ns(), "window": str(uuid), "origin_px": [float(x), float(y)]}), "SummonStarted", SUMMON_IFACE)
    bus.add_signal_receiver(lambda uuid, kind: signals.append({"signal": "SummonCompleted", "monotonic_ns": mono_ns(), "window": str(uuid)}), "SummonCompleted", SUMMON_IFACE)

    # Desktop furniture.
    click_log = os.path.join(work, "neighbor_clicks.jsonl")
    open(click_log, "w").close()
    qa_window = os.path.join(repo, "tools", "qa_window.py")
    spawn([sys.executable, qa_window, "backdrop"], "backdrop.log")
    time.sleep(1.5)
    spawn([sys.executable, qa_window, "neighbor", click_log], "neighbor.log")
    time.sleep(1.5)

    # The runtime. Audio goes to the user's real PipeWire (the wrapper passes
    # its sockets in), so the take is audible, like tools/replay_gesture.sh.
    env = dict(os.environ)
    summon_cmd = "konsole --separate --workdir / -p TerminalColumns=96 -p TerminalRows=28 -e env PS1=arcane-rift$ bash --norc --noprofile"
    daemon = spawn([os.path.join(bin_dir, "spell-daemon"), "--no-evdev", "--assets", assets, "--summon-cmd", summon_cmd], "daemon.log", env)
    for _ in range(60):
        try:
            status()
            break
        except Exception:
            time.sleep(0.1)
    else:
        fail("spell-daemon did not start: " + open(os.path.join(work, "daemon.log")).read()[-400:])
    overlay = spawn([os.path.join(bin_dir, "spell-overlay"), "--assets", assets], "overlay.log")
    time.sleep(1.2)
    if overlay.poll() is not None:
        fail("spell-overlay exited: " + open(os.path.join(work, "overlay.log")).read()[-400:])
    st = status()
    if st["inhibited"]:
        fail("the nested daemon is inhibited: %s" % st["reasons"])
    if st["kwin"]["summon_effect_version"] != 1:
        fail("spell-daemon does not see the summon effect")
    setup = {"summon_protocol_version": version, "hero": st["kwin"]["hero"], "windows_before_cast": st["kwin"]["windows"], "active_class_before": st["kwin"]["active_class"]}

    # Open the audio stream (a short silent-ish sweep, no cast) so that it
    # exists as a PipeWire node, then record that node and nothing else.
    subprocess.run([ctl, "sweep", "--spell", spell, "--duration", "0.3"], capture_output=True)
    time.sleep(1.4 if spell in ELEMENTS else 0.4)  # the short trail from that sweep burns out first
    wav = os.path.join(work, "audio.wav")
    rec_name = "spell-composite-capture-%d" % os.getpid()
    recorder = spawn(["pw-record", "-P", "{ node.name=%s node.autoconnect=false }" % rec_name, "--rate", "48000", "--channels", "2", wav], "recorder.log")

    def ports():
        dump = run_json(["pw-dump"])
        nodes = {o["id"]: o["info"]["props"] for o in dump if o.get("type") == "PipeWire:Interface:Node" and "info" in o}
        src = [i for i, p in nodes.items() if str(p.get("application.process.id")) == str(daemon.pid) and "Output" in str(p.get("media.class", ""))]
        dst = [i for i, p in nodes.items() if p.get("node.name") == rec_name]
        found = {}
        for o in dump:
            if o.get("type") != "PipeWire:Interface:Port":
                continue
            p = o["info"]["props"]
            if src and p.get("node.id") == src[0] and o["info"]["direction"] == "output":
                found["out_" + p.get("audio.channel", "?")] = o["id"]
            if dst and p.get("node.id") == dst[0] and o["info"]["direction"] == "input":
                found["in_" + p.get("audio.channel", "?")] = o["id"]
        return found

    for _ in range(40):
        pt = ports()
        if all(k in pt for k in ("out_FL", "out_FR", "in_FL", "in_FR")):
            break
        time.sleep(0.1)
    else:
        fail("could not find the daemon's audio ports to record: %s" % pt)
    for ch in ("FL", "FR"):
        subprocess.run(["pw-link", str(pt["out_" + ch]), str(pt["in_" + ch])], check=True)
    time.sleep(0.5)

    def capture():
        r, w = os.pipe()
        t0 = mono_ns()
        meta = shots.CaptureWorkspace({"native-resolution": True}, dbus.types.UnixFd(w))
        os.close(w)
        t1 = mono_ns()
        chunks = []
        while True:
            chunk = os.read(r, 1 << 20)
            if not chunk:
                break
            chunks.append(chunk)
        os.close(r)
        w_, h_, stride, fmt = int(meta["width"]), int(meta["height"]), int(meta["stride"]), int(meta["format"])
        img = np.frombuffer(b"".join(chunks), dtype=np.uint8)[: stride * h_].reshape(h_, stride)[:, : w_ * 4].reshape(h_, w_, 4)
        if fmt in (4, 5, 6):
            img = img[:, :, [2, 1, 0]]
        elif fmt in (16, 17, 18):
            img = img[:, :, :3]
        else:
            fail("unexpected screenshot pixel format %d" % fmt)
        return t0, t1, np.ascontiguousarray(img)

    # --- the take -------------------------------------------------------------
    frames = []
    t_begin = mono_ns()
    replay_out = open(os.path.join(work, "replay.json"), "w")
    replay = subprocess.Popen([ctl, "replay", "--spell", spell, "--seed", str(seed), "--json"], stdout=replay_out)
    # The click-through test clicks the neighbouring window while the overlay
    # is mapped for the trace preview and before the cast launches Konsole:
    # a click after the launch would be newer user activity than the new
    # window, and KWin's focus-stealing prevention would rightly leave the
    # focus on the clicked window.
    click_xy = (1520, 800)
    if spell in ELEMENTS:  # well inside the neighbouring window
        nx, ny, nw, nh = neighbour_rect(spell, width, height)
        click_xy = (nx + nw // 2, ny + nh // 2)
    # The summon's click waits for the trace preview; the fire's for the
    # trail to be burning (the overlay maps its surface when it ignites).
    mapped_cue, click_delay_ns = (b"TracePreview", 40_000_000) if spell not in ELEMENTS else (b"Sustain", 250_000_000)
    lead_s = FIRE_STROKE_TO_ZERO_S if spell in ELEMENTS else STROKE_TO_ONSET_S
    click_at = None
    watch = subprocess.Popen([ctl, "watch"], stdout=subprocess.PIPE)
    procs.append(watch)
    os.set_blocking(watch.stdout.fileno(), False)
    watched = b""
    focus_at = t_begin + int((lead_s + 2.0) * 1e9)
    end_at = t_begin + int((lead_s + 2.45) * 1e9)
    click = None
    focus = None
    while True:
        t0, t1, img = capture()
        name = "frame_%04d.npy" % len(frames)
        np.save(os.path.join(work, name), img)
        frames.append({"file": name, "request_ns": t0, "reply_ns": t1})
        pump()
        now = mono_ns()
        if click_at is None:
            watched += watch.stdout.read() or b""
            if mapped_cue in watched:
                click_at = now + click_delay_ns
        if click is None and click_at is not None and now >= click_at:
            before = mono_ns()
            subprocess.run([os.path.join(bin_dir, "spell-poke"), "click", str(click_xy[0]), str(click_xy[1])], capture_output=True)
            click = {"sent_ns": before, "done_ns": mono_ns(), "global_xy": list(click_xy)}
        if focus is None and now >= focus_at:
            s = status()
            focus = {"monotonic_ns": mono_ns(), "active_class": s["kwin"]["active_class"], "windows": s["kwin"]["windows"]}
        if now >= end_at:
            break
    replay.wait()
    replay_out.close()
    pump()
    time.sleep(0.8)  # let the overlay go back to sleep and write its telemetry
    st_end = status()
    recorder.send_signal(2)
    recorder.wait()
    overlay_tele = json.load(open(os.path.join(os.environ["XDG_RUNTIME_DIR"], "elemental-spells", "overlay_telemetry.json")))
    clicks = [json.loads(line) for line in open(click_log) if line.strip()]
    json.dump({
        "seed": seed, "size_px": [width, height], "setup": setup, "t_begin_ns": t_begin, "frames": frames, "signals": signals,
        "click": click, "neighbor_clicks": clicks, "focus_check": focus, "status_end": st_end, "overlay": overlay_tele,
        "click_xy": list(click_xy), "spell": spell,
    }, open(os.path.join(work, "drive.json"), "w"), indent=1)
    for p in reversed(procs):
        if p.poll() is None:
            p.terminate()
    for p in procs:
        try:
            p.wait(timeout=3)
        except subprocess.TimeoutExpired:
            p.kill()


def find_onset(path):
    """Index of the sample where the cast's onset hit starts in the recording."""
    w = wave.open(path)
    n, rate = w.getnframes(), w.getframerate()
    pcm = np.frombuffer(w.readframes(n), dtype=np.int16).reshape(-1, 2).astype(np.float32) / 32768.0
    mono = np.abs(pcm).max(axis=1)
    peak = float(mono.max()) if n else 0.0
    if peak < 0.01:
        return None, rate, pcm
    loud = int(np.argmax(mono >= 0.25 * peak))
    # Walk back to where the hit leaves the level of what preceded it.
    floor = max(float(mono[max(loud - rate // 5, 0):max(loud - rate // 50, 1)].max()), 0.02 * peak)
    start = loud
    while start > 0 and loud - start < rate // 50 and mono[start - 1] > floor:
        start -= 1
    return start, rate, pcm


def find_burst(path, burst_at_s):
    """Like find_onset, for a hit that lands on top of the flame roar: the
    steepest rise of the 2 ms peak envelope over the 100 ms before it, looked
    for where the burst is due after the roar began."""
    w = wave.open(path)
    n, rate = w.getnframes(), w.getframerate()
    pcm = np.frombuffer(w.readframes(n), dtype=np.int16).reshape(-1, 2).astype(np.float32) / 32768.0
    mono = np.abs(pcm).max(axis=1)
    peak = float(mono.max()) if n else 0.0
    if peak < 0.01:
        return None, rate, pcm
    win = rate // 500
    env = mono[:len(mono) // win * win].reshape(-1, win).max(axis=1)
    begin = int(np.argmax(env > 0.02 * peak))
    lo, hi = begin + int((burst_at_s - 0.2) * 500), min(begin + int((burst_at_s + 0.2) * 500), len(env))
    if hi - lo < 10:
        return None, rate, pcm
    prior = lambda i: max(float(env[max(i - 50, 0):max(i - 1, 1)].max()), 0.02 * peak)  # noqa: E731
    w_ = max(range(lo, hi), key=lambda i: env[i] / prior(i))
    seg = mono[w_ * win:(w_ + 1) * win]
    return (w_ * win + int(np.argmax(seg > prior(w_))) if (seg > prior(w_)).any() else w_ * win), rate, pcm


def assemble(work, out_dir, fps, spell="00_konsole_summon"):
    d = json.load(open(os.path.join(work, "drive.json")))
    replay = json.load(open(os.path.join(work, "replay.json")))
    if not replay.get("cast"):
        sys.exit("composite capture: the replay did not cast")
    fire = spell in ELEMENTS
    cast_onset = replay["cast_onset_ns"]
    # Time zero of the take: CastOnset for the summon, the trail's ignition for the fire.
    onset = replay["timeline_start_ns"] if fire else cast_onset
    frames = d["frames"]
    # A screenshot shows the scene as composited between its request and its reply.
    stamps = np.array([(f["request_ns"] + f["reply_ns"]) / 2 for f in frames])
    rel = lambda ns: round((ns - onset) * 1e-6, 2)  # noqa: E731

    cache = {}

    def frame(i):
        if i not in cache:
            cache.clear()
            cache[i] = np.load(os.path.join(work, frames[i]["file"]))
        return cache[i]

    height, width = frame(0).shape[:2]
    t_v0 = stamps[0]
    duration = (stamps[-1] - t_v0) * 1e-9
    total = int(duration * fps)

    # Audio: place the recording on the same clock through the cast's onset hit.
    audio = d["status_end"]["audio"]
    first_audio_ns = cast_onset + audio["last_onset_latency_ms"] * 1e6
    wav = os.path.join(work, "audio.wav")
    anchor, rate, pcm = find_burst(wav, replay["burst_at_s"]) if fire else find_onset(wav)
    audio_args, audio_info = [], {"recorded": False}
    if anchor is not None:
        wav_t0_ns = first_audio_ns - anchor / rate * 1e9  # monotonic time of sample 0
        lead = (t_v0 - wav_t0_ns) * 1e-9  # seconds of recording before the first video frame
        trimmed = os.path.join(work, "audio_aligned.wav")
        start = max(int(round(lead * rate)), 0)
        pad = max(int(round(-lead * rate)), 0)
        out = np.concatenate([np.zeros((pad, 2), np.float32), pcm[start:]])[: int(duration * rate)]
        with wave.open(trimmed, "w") as w:
            w.setnchannels(2)
            w.setsampwidth(2)
            w.setframerate(rate)
            w.writeframes((np.clip(out, -1, 1) * 32767).astype(np.int16).tobytes())
        audio_args = ["-i", trimmed]
        audio_info = {
            "recorded": True,
            "source": "spell-daemon's own PipeWire stream, tapped at its output ports",
            "onset_hit_at_recording_sample": int(anchor),
            "recording_peak_dbfs": round(20 * math.log10(float(np.abs(pcm).max())), 1),
            "clock_anchor": "the onset hit in the recording is placed at the monotonic time the mixer rendered its first sample (CastOnset + last_onset_latency_ms)",
        }

    clip = os.path.join(out_dir, "capture_composite.mp4")
    cmd = ["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "%dx%d" % (width, height), "-r", str(fps), "-i", "-"] + audio_args
    cmd += ["-c:v", "libx264", "-preset", "medium", "-crf", "15", "-pix_fmt", "yuv420p"]
    if audio_args:
        cmd += ["-map", "0:v", "-map", "1:a", "-c:a", "aac", "-b:a", "256k", "-af", "apad", "-shortest"]
    cmd += ["-movflags", "+faststart", clip]
    enc = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    for n in range(total):
        t = t_v0 + n / fps * 1e9
        # The newest photograph taken at or before this instant: nothing is shown early.
        i = max(int(np.searchsorted(stamps, t, side="right")) - 1, 0)
        enc.stdin.write(frame(i).tobytes())
    enc.stdin.close()
    if enc.wait() != 0:
        sys.exit("composite capture: ffmpeg could not encode the clip")

    key_dir = os.path.join(out_dir, "keyframes")
    os.makedirs(key_dir, exist_ok=True)
    stills = []
    for k in (WIND_KEYS if spell == WIND else FIRE_KEYS if fire else KEYS):
        i = int(np.argmin(np.abs(stamps - (onset + k * 1e9))))
        path = os.path.join(key_dir, "comp_t_%.1fs.png" % k)
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "%dx%d" % (width, height), "-i", "-", "-frames:v", "1", path],
                       input=frame(i).tobytes(), check=True)
        stills.append({"t_requested_s": k, "t_captured_s": round((stamps[i] - onset) * 1e-9, 4), "file": os.path.relpath(path, out_dir)})

    ov = d["overlay"]
    if fire:
        return assemble_fire(work, out_dir, fps, d, replay, frame, stamps, stills, clip, total, audio, audio_info, spell)
    same_cast = ov.get("last_cast_onset_ns") == onset
    started = next((s for s in d["signals"] if s["signal"] == "SummonStarted"), None)
    completed = next((s for s in d["signals"] if s["signal"] == "SummonCompleted"), None)
    preview = next((e for e in replay["events"] if e["phase"] == "TracePreview"), None)
    gaps = np.diff(stamps) * 1e-6
    click = d["click"]
    hits = [c for c in d["neighbor_clicks"] if click and click["sent_ns"] - 5e6 <= c["monotonic_ns"] <= click["done_ns"] + 50e6]
    first_frame_ms = ov.get("last_cast_onset_to_first_frame_ms") if same_cast else None
    tear_ms = ov.get("last_cast_onset_to_first_tear_frame_ms") if same_cast else None
    audio_ms = audio["last_onset_latency_ms"]
    focus = d["focus_check"]
    timeline = {
        "clock": "CLOCK_MONOTONIC, milliseconds relative to CastOnset",
        "stroke_start": rel(replay["stroke_start_ns"]),
        "trace_preview": rel(preview["timestamp_ns"]) if preview else None,
        "cast_onset": 0.0,
        "first_audio_sample_rendered": round(audio_ms, 2),
        "overlay_first_frame": first_frame_ms,
        "overlay_first_tear_frame": tear_ms,
        "audio_tear_whoosh_rendered": round(audio_ms + PORTAL_TEAR_S * 1000, 2),
        "kwin_summon_started": rel(started["monotonic_ns"]) if started else None,
        "kwin_summon_completed": rel(completed["monotonic_ns"]) if completed else None,
        "overlay_surface_mapped": rel(ov["last_wake_ns"]) if ov.get("last_wake_ns") else None,
        "click_sent": rel(click["sent_ns"]) if click else None,
        "click_received_by_neighbour": rel(hits[0]["monotonic_ns"]) if hits else None,
        "focus_checked": rel(focus["monotonic_ns"]) if focus else None,
    }
    sync = {
        "tear_picture_minus_tear_audio_ms": round(tear_ms - (audio_ms + PORTAL_TEAR_S * 1000), 2) if tear_ms is not None else None,
        "first_frame_minus_first_audio_ms": round(first_frame_ms - audio_ms, 2) if first_frame_ms is not None else None,
        "note": "audio times are when the mixer rendered the sample into the device callback; picture times are when the overlay submitted the frame. "
                "The PipeWire quantum and the display's scan-out come after these and are not in this capture.",
    }
    checks = {
        "trace_preview_before_onset": bool(preview and preview["timestamp_ns"] < onset),
        "summon_started": started is not None,
        "summon_completed": completed is not None,
        "overlay_mapped_before_click": bool(click and ov.get("last_wake_ns") and ov["last_wake_ns"] < click["sent_ns"]),
        "click_reached_window_under_overlay": len(hits) == 1,
        "konsole_focused_at_2s": bool(focus and focus["active_class"] == "org.kde.konsole"),
        "tear_picture_within_25ms_of_tear_audio": sync["tear_picture_minus_tear_audio_ms"] is not None and abs(sync["tear_picture_minus_tear_audio_ms"]) <= 25.0,
        "audio_recorded": audio_info["recorded"],
    }
    report = {
        "what": "one take in a nested kwin_wayland --virtual: elemental_summon effect, spell-daemon, spell-overlay on a real layer-shell surface, "
                "a split light/dark backdrop, a neighbouring window, the seeded replay and the Konsole it summons",
        "seed": d["seed"],
        "size_px": [width, height],
        "asset_tier": {"visual": ov["asset_tier"], "audio": audio["tier"]},
        "setup": d["setup"],
        "checks": checks,
        "pass": all(checks.values()),
        "timeline_ms": timeline,
        "sync": sync,
        "click_through": {
            "method": "org_kde_kwin_fake_input pointer click while the overlay's layer surface is mapped; the neighbouring window logs the presses it receives",
            "global_xy": d["click_xy"],
            "when": "during the trace preview: the overlay's surface is mapped and Konsole has not been launched yet, so the click does not compete with the summon for focus",
            "presses_received_by_neighbour": hits,
            "overlay_input_region": "empty (set in engine/spell-overlay/src/wl.rs)",
        },
        "focus": {"at_ms": timeline["focus_checked"], "active_class": focus["active_class"] if focus else None},
        "picture": {
            "file": os.path.relpath(clip, out_dir),
            "fps": fps,
            "frames": total,
            "source_photographs": len(frames),
            "photograph_interval_ms": {"median": round(float(np.median(gaps)), 2), "p95": round(float(np.percentile(gaps, 95)), 2), "max": round(float(gaps.max()), 2)},
            "note": "real time, not resampled by progress: each output frame is the newest ScreenShot2 photograph taken at or before its instant. "
                    "The nested output is SDR; the photograph rate, not the compositor, limits temporal resolution.",
            "stills": stills,
        },
        "audio": audio_info,
        "overlay": {k: ov.get(k) for k in ("gpu_frame_ms", "frame_interval_ms", "last_swapchain", "last_wake_ms")},
    }
    json.dump(report, open(os.path.join(work, "composite_report.json"), "w"), indent=2)
    print(json.dumps({"pass": report["pass"], "checks": checks, "timeline_ms": timeline, "sync": sync, "picture": {k: report["picture"][k] for k in ("frames", "source_photographs", "photograph_interval_ms")},
                      "stills": [s["t_captured_s"] for s in stills]}, indent=2))


def assemble_wind(v):
    """The 02_wind_smoke half of assemble_fire: `v` is its local scope."""
    frame, at, base, replay, d, ov, of = v["frame"], v["at"], v["base"], v["replay"], v["d"], v["ov"], v["of"]
    nx, ny, nw, nh, width, height = v["nx"], v["ny"], v["nw"], v["nh"], v["width"], v["height"]
    rel, burst, burst_frame_ms, audio_ms, click, focus, hits = v["rel"], v["burst"], v["burst_frame_ms"], v["audio_ms"], v["click"], v["focus"], v["hits"]
    audio, audio_info, stamps, gaps = v["audio"], v["audio_info"], v["stamps"], v["gaps"]
    k = height / 2160.0

    # Deflection, measured: how much the picture changed (mean absolute, 8 bit)
    # in three places at the window's top-left corner: just left of its left
    # edge, just above its top edge, and inside it. Smoke must be in the first
    # two and never in the third: the ribbons and the arc are cut at the
    # window, and the solver's mist cannot enter it.
    def zones(t_s):
        change = np.abs(frame(at(t_s)).astype(np.float32) - base).mean(axis=2)
        g = lambda px: max(int(round(px * k)), 1)  # noqa: E731
        left = change[ny + g(8):ny + g(300), nx - g(240):nx - g(6)]
        above = change[ny - g(200):ny - g(6), nx + g(8):nx + g(360)]
        inside = change[ny + g(70):ny + nh - g(20), nx + g(20):nx + nw - g(20)]
        return {"t_s": t_s, "left_of_left_edge": round(float(left.mean()), 2), "above_top_edge": round(float(above.mean()), 2), "inside_window": round(float(inside.mean()), 3)}

    deflect = [zones(t) for t in (0.3, 0.45, 0.6, 0.8, 1.0, 1.2)]

    # The arc is launched along the stroke: how far ahead of the launch point
    # (along the slash direction) the picture's changes reach, as the 99th
    # percentile of the changed pixels, before the launch and after it.
    sx, sy = replay["slash_origin_px"]
    dx, dy = replay["slash_direction"]

    def reach(t_s):
        a = np.abs(frame(at(t_s)).astype(np.float32) - base).mean(axis=2)
        ys, xs = np.nonzero(a >= 8.0)
        if len(xs) < 50:
            return None
        return round(float(np.percentile((xs - sx) * dx + (ys - sy) * dy, 99)) / k, 1)

    arc = {"t_0.57s": reach(0.57), "t_0.70s": reach(0.70), "t_0.80s": reach(0.80), "t_1.00s": reach(1.00)}
    arc_gain = arc["t_0.80s"] - arc["t_0.57s"] if arc["t_0.80s"] is not None and arc["t_0.57s"] is not None else None

    def lightest_dark_and_darkest_light(t_s):
        img = frame(at(t_s)).astype(np.float32)
        luma = img[..., 0] * 0.2126 + img[..., 1] * 0.7152 + img[..., 2] * 0.0722
        return {"t_s": t_s, "darkest_luma_on_light_half": round(float(luma[:, : width // 2 - 8].min()), 1)}

    measured = {
        "smoke_at_the_window_corner_mean_abs_change_8bit": deflect,
        "reach_ahead_of_launch_point_px_at_2160p": arc,
        "light_backdrop": [lightest_dark_and_darkest_light(t) for t in (0.3, 0.45)] + [{"backdrop": 216}],
        "mean_abs_difference_t2.0s_vs_before_8bit": v["residue"],
    }
    timeline = {
        "clock": "CLOCK_MONOTONIC, milliseconds after the smoke starts streaming (the timeline's zero)",
        "stroke_start": rel(replay["stroke_start_ns"]),
        "trail_lit": 0.0,
        "overlay_surface_mapped": rel(ov["last_wake_ns"]) if ov.get("last_wake_ns") else None,
        "trail_first_frame": of.get("last_trail_onset_to_first_frame_ms"),
        "click_sent": rel(click["sent_ns"]) if click else None,
        "click_received_by_neighbour": rel(hits[0]["monotonic_ns"]) if hits else None,
        "wind_slash": rel(burst),
        "slash_first_audio_sample_rendered": round(rel(burst) + audio_ms, 2),
        "slash_first_frame": round(rel(burst) + burst_frame_ms, 2) if burst_frame_ms is not None else None,
        "events": [{"timeline": e["timeline"], "phase": e["phase"], "t_ms": round(e["t_rel_sec"] * 1e3, 2)} for e in replay["events"]],
        "focus_checked": rel(focus["monotonic_ns"]) if focus else None,
    }
    sync = {
        "slash_picture_minus_slash_audio_ms": round(burst_frame_ms - audio_ms, 2) if burst_frame_ms is not None else None,
        "note": "audio time is when the mixer rendered the onset's first sample into the device callback; picture time is when the overlay submitted the first frame "
                "that draws the arc. The PipeWire quantum and the display's scan-out come after these and are not in this capture.",
    }
    before = d["setup"]["active_class_before"]
    best = lambda key: max(z[key] for z in deflect)  # noqa: E731
    checks = {
        "trail_lit": replay.get("timeline_start_ns") is not None,
        "slash_at_0.60s": abs(replay["burst_at_s"] - 0.60) <= 0.03,
        "slash_along_the_stroke": all(abs(a - b) <= 0.05 for a, b in zip(replay["slash_direction"], replay["path_slash_direction"])),
        "overlay_mapped_before_click": bool(click and ov.get("last_wake_ns") and ov["last_wake_ns"] < click["sent_ns"]),
        "click_reached_window_under_overlay": len(hits) == 1,
        "overlay_never_takes_focus": bool(focus and focus["active_class"] in (before, "org.elementalspells.QaNeighbor")),
        "slash_picture_within_25ms_of_slash_audio": sync["slash_picture_minus_slash_audio_ms"] is not None and abs(sync["slash_picture_minus_slash_audio_ms"]) <= 25.0,
        "smoke_left_of_and_above_the_window_corner": best("left_of_left_edge") >= 4.0 and best("above_top_edge") >= 4.0,
        "no_smoke_inside_the_window": best("inside_window") <= 1.0,
        "arc_flies_ahead_of_the_launch_point": bool(arc_gain is not None and arc_gain >= 150.0),
        "clean_at_2.00s": v["residue"] <= 0.25 and ov.get("state") == "asleep",
        "audio_recorded": audio_info["recorded"],
    }
    out_dir, clip, fps, total, stills = v["out_dir"], v["clip"], v["fps"], v["total"], v["stills"]
    report = {
        "what": "one take in a nested kwin_wayland --virtual: spell-daemon, spell-overlay on a real layer-shell surface, a split light/dark backdrop, "
                "a neighbouring window whose top-left corner the sweep grazes, and the seeded 02_wind_smoke replay (smoke sweep, slash stroke, Wind Slash)",
        "spell": WIND,
        "seed": d["seed"],
        "size_px": [width, height],
        "asset_tier": {"visual": of.get("asset_tier"), "audio": audio["tier"]},
        "setup": d["setup"],
        "neighbour_window_px": [nx, ny, nw, nh],
        "checks": checks,
        "pass": all(checks.values()),
        "timeline_ms": timeline,
        "sync": sync,
        "measured_in_the_pictures": measured,
        "not_measured": "the eddies, the slipstream lensing and the absence of dark fringes are for the eye: see keyframes comp_t_0.3s (sweep over the light half), "
                        "comp_t_0.6s (the launch), comp_t_0.8s / comp_t_1.2s (arc, slivers and the wake at the window corner)",
        "click_through": {
            "method": "org_kde_kwin_fake_input pointer click while the overlay's layer surface is mapped and the smoke is streaming; the neighbouring window logs the presses it receives",
            "global_xy": d["click_xy"],
            "presses_received_by_neighbour": hits,
            "overlay_input_region": "empty (set in engine/spell-overlay/src/wl.rs)",
        },
        "focus": {"at_ms": timeline["focus_checked"], "active_class": focus["active_class"] if focus else None, "active_class_before": before},
        "picture": {
            "file": os.path.relpath(clip, out_dir),
            "fps": fps,
            "frames": total,
            "source_photographs": len(d["frames"]),
            "photograph_interval_ms": {"median": round(float(np.median(gaps)), 2), "p95": round(float(np.percentile(gaps, 95)), 2), "max": round(float(gaps.max()), 2)},
            "note": "real time, not resampled by progress: each output frame is the newest ScreenShot2 photograph taken at or before its instant. "
                    "The nested output is SDR; the photograph rate, not the compositor, limits temporal resolution.",
            "stills": stills,
        },
        "audio": audio_info,
        "overlay": {k: ov.get(k) for k in ("gpu_frame_ms", "frame_interval_ms", "last_swapchain", "last_wake_ms")},
    }
    return report


def assemble_fire(work, out_dir, fps, d, replay, frame, stamps, stills, clip, total, audio, audio_info, spell=FIRE):
    """Report for the 01_fire or 02_wind_smoke take. Times are milliseconds after the trail lights."""
    wind = spell == WIND
    zero, burst = replay["timeline_start_ns"], replay["cast_onset_ns"]
    ov, of = d["overlay"], d["overlay"].get("wind" if wind else "fire") or {}
    rel = lambda ns: round((ns - zero) * 1e-6, 2)  # noqa: E731
    cast_key = "slash" if wind else "burst"
    same_burst = of.get("last_%s_onset_ns" % cast_key) == burst
    burst_frame_ms = of.get("last_%s_onset_to_first_frame_ms" % cast_key) if same_burst else None
    audio_ms = audio["last_onset_latency_ms"]
    click, focus = d["click"], d["focus_check"]
    hits = [c for c in d["neighbor_clicks"] if click and click["sent_ns"] - 5e6 <= c["monotonic_ns"] <= click["done_ns"] + 50e6]
    gaps = np.diff(stamps) * 1e-6
    height, width = frame(0).shape[:2]
    at = lambda t_s: int(np.argmin(np.abs(stamps - (zero + t_s * 1e9))))  # noqa: E731

    # --- what the pictures show, measured -------------------------------------
    # The neighbouring window: where capture_composite.sh's rule puts it.
    nx, ny, nw, nh = neighbour_rect(spell, width, height)
    bx, by = (int(round(v)) for v in replay["burst_origin_px"])
    base = frame(at(-0.05)).astype(np.float32) if stamps[0] < zero else frame(0).astype(np.float32)
    warm = lambda img: img[..., 0] - img[..., 2]  # noqa: E731  red over blue

    def rim_at(t_s):
        """Warmth gained on the window's left border, away from the burst sprite, against the bare backdrop a little further left."""
        img = frame(at(t_s)).astype(np.float32)
        gain = warm(img) - warm(base)
        reach = int(height * 0.19)  # the burst sprite's half size, rounded up
        rows = [y for y in range(ny + 6, ny + nh - 6) if abs(y - by) > reach and abs(y - by) < reach + int(height * 0.12)]
        if not rows:
            return None
        border = float(gain[rows, nx - 3:nx + 4].max(axis=1).mean())
        beside = float(gain[rows, nx - 40:nx - 24].mean())
        return {"t_s": t_s, "border_warmth_gain_8bit": round(border, 2), "backdrop_beside_it_gain_8bit": round(beside, 2)}

    rim = [r for r in (rim_at(t) for t in (0.74, 0.78, 0.82, 0.90)) if r]
    rim_best = max(rim, key=lambda r: r["border_warmth_gain_8bit"] - r["backdrop_beside_it_gain_8bit"]) if rim else None

    # Collision: nothing of the spell's smoke may darken the inside of the
    # window after the fireball itself (a sprite, drawn over it) has cleared.
    def inside_change(t_s):
        img = frame(at(t_s)).astype(np.float32)
        inner = np.abs(img - base)[ny + 40:ny + nh - 12, nx + 12:nx + nw - 12]
        return round(float(inner.mean()), 3)

    # Halos: on the light half of the backdrop, the trail's surroundings must
    # not go darker than soot can explain. Reported as the darkest the light
    # half gets near the path while the trail burns (luma, 8 bit; backdrop is 216).
    def darkest_on_light(t_s):
        img = frame(at(t_s)).astype(np.float32)
        luma = img[..., 0] * 0.2126 + img[..., 1] * 0.7152 + img[..., 2] * 0.0722
        return round(float(luma[:, : width // 2 - 8].min()), 1)

    end = frame(at(2.0)).astype(np.float32)
    residue = round(float(np.abs(end - base).mean()), 4)
    if wind:
        report = assemble_wind(locals())
        json.dump(report, open(os.path.join(work, "composite_report.json"), "w"), indent=2)
        print(json.dumps({"pass": report["pass"], "checks": report["checks"], "timeline_ms": report["timeline_ms"], "sync": report["sync"], "measured": report["measured_in_the_pictures"],
                          "picture": {k: report["picture"][k] for k in ("frames", "source_photographs", "photograph_interval_ms")}, "stills": [s["t_captured_s"] for s in stills]}, indent=2))
        return
    measured = {
        "rim_light_on_neighbour_border": rim,
        "window_interior_mean_abs_change_8bit": {"t_1.4s": inside_change(1.4), "t_1.7s": inside_change(1.7)},
        "darkest_luma_on_light_backdrop_8bit": {"t_0.2s": darkest_on_light(0.2), "t_0.3s": darkest_on_light(0.3), "backdrop": 216},
        "mean_abs_difference_t2.0s_vs_before_8bit": residue,
    }

    timeline = {
        "clock": "CLOCK_MONOTONIC, milliseconds after the trail ignites (the timeline's zero)",
        "stroke_start": rel(replay["stroke_start_ns"]),
        "trail_ignited": 0.0,
        "overlay_surface_mapped": rel(ov["last_wake_ns"]) if ov.get("last_wake_ns") else None,
        "trail_first_frame": of.get("last_trail_onset_to_first_frame_ms"),
        "click_sent": rel(click["sent_ns"]) if click else None,
        "click_received_by_neighbour": rel(hits[0]["monotonic_ns"]) if hits else None,
        "ignition_burst": rel(burst),
        "burst_first_audio_sample_rendered": round(rel(burst) + audio_ms, 2),
        "burst_first_frame": round(rel(burst) + burst_frame_ms, 2) if burst_frame_ms is not None else None,
        "events": [{"timeline": e["timeline"], "phase": e["phase"], "t_ms": round(e["t_rel_sec"] * 1e3, 2)} for e in replay["events"]],
        "focus_checked": rel(focus["monotonic_ns"]) if focus else None,
    }
    sync = {
        "burst_picture_minus_burst_audio_ms": round(burst_frame_ms - audio_ms, 2) if burst_frame_ms is not None else None,
        "note": "audio time is when the mixer rendered the onset's first sample into the device callback; picture time is when the overlay submitted the first frame "
                "that draws the burst. The PipeWire quantum and the display's scan-out come after these and are not in this capture.",
    }
    before = d["setup"]["active_class_before"]
    checks = {
        "trail_ignited": replay.get("timeline_start_ns") is not None,
        "burst_at_0.70s": abs(replay["burst_at_s"] - 0.70) <= 0.03,
        "overlay_mapped_before_click": bool(click and ov.get("last_wake_ns") and ov["last_wake_ns"] < click["sent_ns"]),
        "click_reached_window_under_overlay": len(hits) == 1,
        "overlay_never_takes_focus": bool(focus and focus["active_class"] in (before, "org.elementalspells.QaNeighbor")),
        "burst_picture_within_25ms_of_burst_audio": sync["burst_picture_minus_burst_audio_ms"] is not None and abs(sync["burst_picture_minus_burst_audio_ms"]) <= 25.0,
        "rim_light_on_neighbour_border": bool(rim_best and rim_best["border_warmth_gain_8bit"] - rim_best["backdrop_beside_it_gain_8bit"] >= 4.0),
        "window_interior_untouched_after_fireball": measured["window_interior_mean_abs_change_8bit"]["t_1.7s"] <= 1.0,
        "clean_at_2.00s": residue <= 0.25 and ov.get("state") == "asleep",
        "audio_recorded": audio_info["recorded"],
    }
    report = {
        "what": "one take in a nested kwin_wayland --virtual: spell-daemon, spell-overlay on a real layer-shell surface, a split light/dark backdrop, "
                "a neighbouring window beside the end of the sweep, and the seeded 01_fire replay (flame trail, whip, Ignition Burst)",
        "spell": FIRE,
        "seed": d["seed"],
        "size_px": [width, height],
        "asset_tier": {"visual": of.get("asset_tier"), "audio": audio["tier"]},
        "setup": d["setup"],
        "neighbour_window_px": [nx, ny, nw, nh],
        "checks": checks,
        "pass": all(checks.values()),
        "timeline_ms": timeline,
        "sync": sync,
        "measured_in_the_pictures": measured,
        "not_measured": "heat haze and the absence of matte halos are for the eye: see keyframes comp_t_0.2s / comp_t_0.5s (trail over the light half) and comp_t_0.8s / comp_t_1.0s (burst beside the window)",
        "click_through": {
            "method": "org_kde_kwin_fake_input pointer click while the overlay's layer surface is mapped and the trail is burning; the neighbouring window logs the presses it receives",
            "global_xy": d["click_xy"],
            "presses_received_by_neighbour": hits,
            "overlay_input_region": "empty (set in engine/spell-overlay/src/wl.rs)",
        },
        "focus": {"at_ms": timeline["focus_checked"], "active_class": focus["active_class"] if focus else None, "active_class_before": before},
        "picture": {
            "file": os.path.relpath(clip, out_dir),
            "fps": fps,
            "frames": total,
            "source_photographs": len(d["frames"]),
            "photograph_interval_ms": {"median": round(float(np.median(gaps)), 2), "p95": round(float(np.percentile(gaps, 95)), 2), "max": round(float(gaps.max()), 2)},
            "note": "real time, not resampled by progress: each output frame is the newest ScreenShot2 photograph taken at or before its instant. "
                    "The nested output is SDR; the photograph rate, not the compositor, limits temporal resolution.",
            "stills": stills,
        },
        "audio": audio_info,
        "overlay": {k: ov.get(k) for k in ("gpu_frame_ms", "frame_interval_ms", "last_swapchain", "last_wake_ms")},
    }
    json.dump(report, open(os.path.join(work, "composite_report.json"), "w"), indent=2)
    print(json.dumps({"pass": report["pass"], "checks": checks, "timeline_ms": timeline, "sync": sync, "measured": measured,
                      "picture": {k: report["picture"][k] for k in ("frames", "source_photographs", "photograph_interval_ms")}, "stills": [s["t_captured_s"] for s in stills]}, indent=2))


if __name__ == "__main__":
    if sys.argv[1] == "drive":
        drive(sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5]), int(sys.argv[6]), sys.argv[7] if len(sys.argv) > 7 else "00_konsole_summon")
    elif sys.argv[1] == "assemble":
        assemble(sys.argv[2], sys.argv[3], int(sys.argv[4]), sys.argv[5] if len(sys.argv) > 5 else "00_konsole_summon")
    else:
        sys.exit("usage: composite_capture.py drive|assemble ...")
