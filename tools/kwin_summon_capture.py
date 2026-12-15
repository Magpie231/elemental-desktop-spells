#!/usr/bin/env python3
"""Helper for capture_kwin_summon.sh.

drive     runs inside the nested compositor's private D-Bus session: checks
          the KWinSummon1 contract, times one summon at the real duration,
          then photographs a slowed one through org.kde.KWin.ScreenShot2.
assemble  turns those photographs into the clip and the stills.
"""

import json
import os
import subprocess
import sys
import time

import numpy as np

SERVICE = "org.kde.KWin"
SUMMON_PATH = "/Effects/ElementalSummon"
SUMMON_IFACE = "org.elementalspells.KWinSummon1"
EFFECT = "arcane_rift_v1"
WM_CLASS = "org.kde.konsole"
BACKDROP = np.array([14, 15, 20], dtype=np.float32)  # dark desktop stand-in, sRGB 8-bit


def drive(work, seed, duration, slow, origin_x, origin_y):
    import dbus
    from dbus.mainloop.glib import DBusGMainLoop
    from gi.repository import GLib

    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    ctx = GLib.MainContext.default()

    def pump(seconds=0.0):
        end = time.monotonic() + seconds
        while True:
            while ctx.pending():
                ctx.iteration(False)
            if time.monotonic() >= end:
                return
            time.sleep(0.002)

    summon = None
    for _ in range(100):
        try:
            summon = dbus.Interface(bus.get_object(SERVICE, SUMMON_PATH), SUMMON_IFACE)
            version = int(summon.GetVersion())
            break
        except dbus.DBusException:
            summon = None
            time.sleep(0.1)
    if summon is None:
        sys.exit("the elemental_summon effect is not loaded in the nested compositor")
    shots = dbus.Interface(bus.get_object(SERVICE, "/org/kde/KWin/ScreenShot2"), "org.kde.KWin.ScreenShot2")

    events = []
    bus.add_signal_receiver(lambda uuid, kind, x, y: events.append(("started", time.monotonic(), str(uuid))), "SummonStarted", SUMMON_IFACE)
    bus.add_signal_receiver(lambda uuid, kind: events.append(("completed", time.monotonic(), str(uuid))), "SummonCompleted", SUMMON_IFACE)

    def wait_for(kind, timeout):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            pump()
            for e in events:
                if e[0] == kind:
                    return e
            time.sleep(0.001)
        sys.exit("timed out waiting for Summon%s" % kind.capitalize())

    def capture():
        r, w = os.pipe()
        t0 = time.monotonic()
        meta = shots.CaptureWorkspace({"native-resolution": True}, dbus.types.UnixFd(w))
        os.close(w)
        t1 = time.monotonic()
        chunks = []
        while True:
            chunk = os.read(r, 1 << 20)
            if not chunk:
                break
            chunks.append(chunk)
        os.close(r)
        width, height, stride, fmt = int(meta["width"]), int(meta["height"]), int(meta["stride"]), int(meta["format"])
        img = np.frombuffer(b"".join(chunks), dtype=np.uint8)[: stride * height].reshape(height, stride)[:, : width * 4].reshape(height, width, 4)
        if fmt in (4, 5, 6):  # QImage RGB32 / ARGB32 / ARGB32_Premultiplied: B G R A in memory
            img = img[:, :, [2, 1, 0, 3]]
            if fmt == 4:
                img = img.copy()
                img[:, :, 3] = 255
        elif fmt not in (16, 17, 18):  # RGBX8888 / RGBA8888 / RGBA8888_Premultiplied
            sys.exit("unexpected screenshot pixel format %d" % fmt)
        return (t0 + t1) / 2, np.ascontiguousarray(img)

    def konsole():
        # A plain shell with a fixed prompt: no user or host name ends up in the capture.
        return subprocess.Popen(["konsole", "--separate", "--workdir", "/", "-e", "env", "PS1=arcane-rift $ ", "bash", "--norc", "--noprofile"],
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    report = {"protocol_version": version, "seed": seed, "origin_px": [origin_x, origin_y]}
    report["unknown_effect_type_refused"] = not bool(summon.ArmNextWindowSummon(WM_CLASS, "no_such_effect", origin_x, origin_y, duration, 3.0, dbus.UInt32(seed)))

    # 1. The summon at its real duration: timing only.
    if not summon.ArmNextWindowSummon(WM_CLASS, EFFECT, origin_x, origin_y, duration, 3.0, dbus.UInt32(seed)):
        sys.exit("ArmNextWindowSummon was refused")
    proc = konsole()
    started = wait_for("started", 10)
    completed = wait_for("completed", duration + 5)
    report["realtime"] = {"duration_requested_s": duration, "started_to_completed_s": round(completed[1] - started[1], 4), "same_window": started[2] == completed[2]}
    proc.terminate()
    proc.wait()
    pump(0.6)
    events.clear()

    # 2. The same summon slowed down, photographed as fast as the compositor answers.
    if not summon.ArmNextWindowSummon(WM_CLASS, EFFECT, origin_x, origin_y, slow, 3.0, dbus.UInt32(seed)):
        sys.exit("ArmNextWindowSummon was refused")
    proc = konsole()
    t_start = wait_for("started", 10)[1]
    frames = []
    done_at = None
    while True:
        t, img = capture()
        pump()
        if done_at is None:
            done = [e for e in events if e[0] == "completed"]
            if done:
                done_at = done[0][1]
        u = (t - t_start) / slow
        if done_at is not None and t >= done_at:
            u = 1.0
        name = "frame_%04d.npy" % len(frames)
        np.save(os.path.join(work, name), img)
        frames.append({"file": name, "u": min(u, 1.0)})
        if done_at is not None and t >= done_at + 0.3:
            break
        if t - t_start > slow + 10:
            sys.exit("the slowed summon never completed")
    proc.terminate()
    proc.wait()
    report["slow"] = {"duration_s": slow, "frames": len(frames), "started_to_completed_s": round(done_at - t_start, 4)}
    report["frames"] = frames
    json.dump(report, open(os.path.join(work, "drive.json"), "w"), indent=1)


def over_backdrop(img):
    """Premultiplied RGBA8 over the backdrop; the result is opaque RGB8."""
    rgb = img[:, :, :3].astype(np.float32)
    alpha = img[:, :, 3:4].astype(np.float32) / 255.0
    return np.clip(rgb + (1.0 - alpha) * BACKDROP, 0, 255).astype(np.uint8)


def assemble(work, out_dir, duration, hold, fps):
    report = json.load(open(os.path.join(work, "drive.json")))
    frames = report["frames"]
    us = np.array([f["u"] for f in frames])
    cache = {}

    def frame_at(u):
        i = int(np.argmin(np.abs(us - u)))
        if i not in cache:
            cache.clear()
            cache[i] = over_backdrop(np.load(os.path.join(work, frames[i]["file"])))
        return i, cache[i]

    height, width = frame_at(0.0)[1].shape[:2]
    clip = os.path.join(out_dir, "kwin_summon_capture.mp4")
    enc = subprocess.Popen(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "%dx%d" % (width, height), "-r", str(fps), "-i", "-",
         "-c:v", "libx264", "-preset", "medium", "-crf", "15", "-pix_fmt", "yuv420p", "-movflags", "+faststart", clip],
        stdin=subprocess.PIPE,
    )
    total = round((duration + hold) * fps)
    used = set()
    for n in range(total):
        i, img = frame_at(min(n / fps / duration, 1.0))
        used.add(i)
        enc.stdin.write(img.tobytes())
    enc.stdin.close()
    if enc.wait() != 0:
        sys.exit("ffmpeg could not encode the clip")

    stills = []
    key_dir = os.path.join(out_dir, "keyframes")
    os.makedirs(key_dir, exist_ok=True)
    for u in (0.15, 0.45, 0.75, 1.00):
        i, img = frame_at(u)
        path = os.path.join(key_dir, "kwin_u_%.2f.png" % u)
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "%dx%d" % (width, height), "-i", "-", "-frames:v", "1", path],
                       input=img.tobytes(), check=True)
        stills.append({"u_requested": u, "u_captured": round(float(us[i]), 4), "file": os.path.relpath(path, out_dir)})

    gaps = np.diff(np.sort(us[us < 1.0])) if (us < 1.0).sum() > 1 else np.array([0.0])
    print(json.dumps({
        "clip": os.path.relpath(clip, out_dir),
        "size_px": [width, height],
        "fps": fps,
        "clip_frames": total,
        "distinct_source_frames_used": len(used),
        "source_frames_captured": len(frames),
        "largest_gap_in_u": round(float(gaps.max()), 4),
        "stills": stills,
        "contract": {k: report[k] for k in ("protocol_version", "unknown_effect_type_refused", "realtime", "slow")},
    }, indent=2))


if __name__ == "__main__":
    if sys.argv[1] == "drive":
        drive(sys.argv[2], int(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5]), float(sys.argv[6]), float(sys.argv[7]))
    elif sys.argv[1] == "assemble":
        assemble(sys.argv[2], sys.argv[3], float(sys.argv[4]), float(sys.argv[5]), int(sys.argv[6]))
    else:
        sys.exit("usage: kwin_summon_capture.py drive|assemble ...")
