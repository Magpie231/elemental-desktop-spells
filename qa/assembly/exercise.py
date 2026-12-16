"""Run from desktop.sh inside a temporary KWin session."""

import json
import os
import signal
import socket
import struct
import subprocess
import time
from itertools import pairwise
from pathlib import Path

base = Path(os.environ["SESSION"])
assert Path(os.environ["XDG_RUNTIME_DIR"]) == base / "run"
runtime = base / "run/elemental-spells"
image = os.environ["IMAGE"]
report = []


def ctl(*args):
    child = subprocess.run([image, "--ctl", *args], capture_output=True, timeout=10, text=True, check=False)
    assert child.returncode == 0, (args, child.stdout, child.stderr)
    return child.stdout


def stats():
    path = runtime / "overlay_telemetry.json"
    for attempt in range(8):
        try:
            return json.loads(path.read_text())
        except (FileNotFoundError, json.JSONDecodeError):
            if attempt == 7:
                raise
            time.sleep(0.005)


def verify(spell):
    for _ in range(35):
        state = stats()
        if state["state"] == "awake" and state["spell"] == spell:
            report.append(state)
            return
        time.sleep(0.05)
    raise AssertionError(state)


def spell_wheel():
    def state():
        return json.loads(ctl("status", "--json"))

    def displayed(expected):
        for _ in range(60):
            try:
                view = stats()
            except json.JSONDecodeError:
                continue
            if expected is False:
                if view["wheel"] is None:
                    return view
            elif view["wheel"] and view["wheel"]["hover"] == expected:
                return view
            time.sleep(0.03)
        raise AssertionError((expected, view))

    with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as sock:
        sock.connect(str(runtime / "overlay.sock"))

        def send(kind, body):
            sock.sendall(struct.pack("<IHHII", 0x5350454C, 1, kind, len(body), 1) + body)

        def mouse(dx, dy, buttons):
            body = struct.pack(
                "<Q8fII8x", time.monotonic_ns(), 1920 + dx, 1080 + dy, *([0.0] * 6), buttons, 8
            )
            send(1, body)

        send(5, b'{"cmd":"inject_replay_start"}')
        for dx, dy, spell, name in [
            (300, 0, 3, "03_water_refraction"),
            (0, 300, 2, "02_wind_smoke"),
            (0, -300, 1, "01_fire"),
            (-300, 0, 4, "04_confluence"),
        ]:
            old = state()["element"]
            mouse(0, 0, 4)
            opened = displayed(None)
            assert opened["state"] == "awake"
            time.sleep(0.1)
            mouse(dx, dy, 4)
            choice = displayed(spell)
            assert choice["frames"] > opened["frames"]
            assert state()["element"] == old
            mouse(dx, dy, 0)
            assert displayed(False)["state"] == "asleep"
            assert state()["element"] == name
        # Cancel by returning to the hub. Neither selecting nor canceling casts.
        mouse(0, 0, 4)
        mouse(300, 0, 4)
        displayed(3)
        mouse(0, 0, 0)
        closed = displayed(False)
        assert closed["casts"] == 0 and state()["element"] == "04_confluence"
        mouse(0, 0, 4)
        displayed(None)
        mouse(0, 0, 0)
        displayed(False)
        mouse(0, 0, 16)
        mouse(0, 0, 0)
        verify(4)
        mouse(0, 0, 4)
        mouse(0, -300, 4)
        displayed(1)
        assert state()["orbiting"]
        mouse(0, -300, 0)
        displayed(False)
        assert not state()["orbiting"] and state()["element"] == "01_fire"
        mouse(0, 0, 4)
        displayed(None)
        ctl("pause")
        assert displayed(False)["state"] == "asleep"
        send(5, b'{"cmd":"inject_replay_stop"}')
        ctl("resume")
        ctl("element", "fire")


def sustained_fire():
    """A slow 6-second chord sweep on the isolated 4K output."""
    import math

    ctl("element", "fire")
    with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as sock:
        sock.connect(str(runtime / "overlay.sock"))

        def send(kind, body):
            sock.sendall(struct.pack("<IHHII", 0x5350454C, 1, kind, len(body), 1) + body)

        send(5, b'{"cmd":"inject_replay_start","spell":"01_fire"}')
        start = time.monotonic()
        for i in range(721):
            time.sleep(max(0.0, start + i / 120 - time.monotonic()))
            x = 1920 + 214 * math.sin(i * 0.012)
            y = 1170 + 148 * math.cos(i * 0.009)
            send(1, struct.pack("<Q8fII8x", time.monotonic_ns(), x, y, *([0.0] * 6), 16 if i < 720 else 0, 8))
            if i == 90:
                verify(1)
        time.sleep(0.1)
        send(5, b'{"cmd":"inject_replay_stop"}')
        time.sleep(0.1)


def fusion():
    ctl("element", "confluence")
    with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as sock:
        sock.connect(str(runtime / "overlay.sock"))

        def send(kind, body):
            sock.sendall(struct.pack("<IHHII", 0x5350454C, 1, kind, len(body), 1) + body)

        send(5, b'{"cmd":"inject_replay_start","spell":"04_confluence"}')
        for i, mask in enumerate([0, 16, 0, 0, 4, 0, 2, 2, 0]):
            send(1, struct.pack("<Q8fII8x", time.monotonic_ns(), 580 + 18 * i, 360, *([0.0] * 6), mask, 8))
            time.sleep(0.25)
            state = json.loads(ctl("status", "--json"))
            assert state["orbiting"] == (1 <= i < 6), (i, state)
            if i == 5:
                verify(4)
                before = stats()["casts"]
        send(5, b'{"cmd":"inject_replay_stop"}')
    time.sleep(0.45)
    verify(4)
    assert stats()["casts"] == before + 1


# Never configure a physical output. This test has a private runtime,
# connection, KWin and DBus session created by desktop.sh.
hero = "Virtual-1"
if os.getenv("SPELL_TEST_HZ") == "120":
    if (
        os.environ.get("WAYLAND_DISPLAY") != "wayland-elemental-test"
        or os.environ.get("XDG_CONFIG_HOME") != str(base / "config")
        or os.environ.get("XDG_RUNTIME_DIR") != str(base / "run")
    ):
        raise RuntimeError("120 Hz test requires the private virtual KWin session")
    outputs = json.loads(subprocess.check_output(["kscreen-doctor", "-j"]))["outputs"]
    if len(outputs) != 1 or not outputs[0]["name"].startswith("Virtual-"):
        raise RuntimeError("expected exactly one virtual output")
    hero = outputs[0]["name"]
    subprocess.run(["kscreen-doctor", f"output.{hero}.addCustomMode.3840.2160.120000.reduced"], check=True)
    subprocess.run(["kscreen-doctor", f"output.{hero}.mode.3840x2160@120"], check=True)
    time.sleep(0.2)

player = os.getenv("SPELL_TEST_PLAYER")
if player:
    args = [image]
    if player == "fullscreen":
        args += ["--once", "--fullscreen", "--stage", "--ceremony"]
        if os.getenv("SPELL_TEST_PRESENT") == "hdr":
            args += ["--scrgb"]
    elif player != "resize":
        raise ValueError("expected SPELL_TEST_PLAYER=resize or fullscreen")
    result = subprocess.run(
        args,
        check=False,
        env={
            **os.environ,
            "SDL_VIDEODRIVER": "wayland",
            "SPELL_VERBOSE": "1",
            "SPELL_RENDERER": "solar",
            "SPELL_WINDOW": "vulkan",
        },
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        timeout=35,
    )
    assert result.returncode == 0, result.stdout
    if player == "fullscreen":
        rate = os.getenv("SPELL_TEST_HZ", "60")
        assert f"Player | Vulkan direct | 3840x2160 | {rate} Hz output" in result.stdout, result.stdout
        if os.getenv("SPELL_TEST_PRESENT") == "hdr":
            assert "FP16 scRGB" in result.stdout, result.stdout
    assert "VUID-" not in result.stdout and "Validation Error" not in result.stdout, result.stdout
    (base / "passed").write_text(result.stdout)
    raise SystemExit(0)

options = ["--no-audio", "--no-spawn"]
full = os.environ.get("SPELL_TEST_KONSOLE") == "1"
if full:
    config = base / "asound.conf"
    config.write_text("pcm.!default { type null }\n")
    os.environ["ALSA_CONFIG_PATH"] = str(config)
    options = ["--summon-cmd", f"konsole --separate -e /usr/bin/touch {base}/summoned"]
desktop = subprocess.Popen(
    [image, "--desktop", "--no-evdev", *options, "--hero", hero], start_new_session=True
)
try:
    for _ in range(90):
        if (runtime / "overlay_telemetry.json").exists():
            break
        time.sleep(0.1)
    time.sleep(0.4)
    timed = os.getenv("SPELL_TEST_HOLD") == "1"
    if timed:
        sustained_fire()
        if os.getenv("SPELL_TEST_SETTLE") == "1":
            # A completed cast must retire without explicit cancellation,
            # inhibition or shutting the compositor down.
            for _ in range(110):
                final = stats()
                if final["state"] == "asleep":
                    break
                time.sleep(0.05)
            assert final["state"] == "asleep" and not final["inhibited"], final
            # Synthetic input follows the freehand policy. The deliberate
            # slow sweep can decay without the jerk that triggers a burst.
            assert final["frames"] > report[-1]["frames"], final
    else:
        spell_wheel()
    for index, spell in enumerate(
        [] if timed else ["00_konsole_summon", "01_fire", "02_wind_smoke", "03_water_refraction"]
    ):
        result = ctl("replay", "--spell", spell, "--json")
        assert json.loads(result)["cast"], result
        verify(index)
        if index == 0:
            time.sleep(1.65)  # allow the daemon’s summon timeline to finish
    if full:
        assert (base / "summoned").is_file()
        sound = json.loads(ctl("status", "--json"))["audio"]
        assert len(sound["tiers"]) == 4 and all(sound["tiers"].values()), sound
        assert sound["callbacks"] > 0, sound
    if not timed:
        fusion()
    ctl("pause")
    time.sleep(0.3)
    asleep = stats()
    assert asleep["state"] == "asleep" and asleep["inhibited"]
    if "render_hz" in asleep:
        assert asleep["render_hz"] == 0
    ctl("resume")
    time.sleep(0.2)
    assert not stats()["inhibited"]
    if os.getenv("SPELL_TEST_HZ") == "120":
        assert all(state["output_mhz"] >= 119000 for state in report), report
        if os.getenv("SPELL_HZ") != "60" and report[-1]["direct"]:
            assert report[-1]["target_hz"] == 120 and asleep["subframes"] > 0, report
    expected = os.environ.get("SPELL_TEST_PRESENT")
    if expected:
        for state in report:
            cpu = os.getenv("SPELL_RENDERER") == "cpu"
            assert state["renderer"] == ("assembly" if cpu else "solar"), state
            assert state["direct"] == (expected != "shm" and not cpu), state
            assert state["hdr"] == (expected == "hdr"), state
            if os.getenv("SPELL_TEST_TARGET_NITS"):
                assert state["output_target_nits"] == int(os.environ["SPELL_TEST_TARGET_NITS"]), state
            width = 1280 if cpu or expected == "shm" else int(os.getenv("SPELL_WIDTH", "3840"))
            assert state["render_px"] == [width, width * 9 // 16], state
            requested = os.getenv("SPELL_HZ", "auto")
            target = 120 if state["output_mhz"] >= 119000 else 60
            if requested != "auto":
                target = int(requested)
            if not state["direct"]:
                target = 60
            assert state["target_hz"] == target and state["render_hz"] in (60, target), state
            if requested != "auto" or target == 60:
                assert state["rate_changes"] == 0 and state["render_hz"] == target, state
            if target == 60:
                assert state["subframes"] == 0, state
            if os.getenv("SPELL_TEST_NATIVE") is not None:
                assert state["native"] == (os.environ["SPELL_TEST_NATIVE"] == "1"), state
            if state["native"]:
                assert state["hdr"] and state["direct"] and width == 3840, state
        if os.getenv("SPELL_HZ") == "120" and expected != "shm" and not timed:
            assert report[-1]["subframes"] > 0
    assert all(a["frames"] < b["frames"] for a, b in pairwise(report))
finally:
    if desktop.poll() is None:
        os.killpg(desktop.pid, signal.SIGTERM)
    desktop.wait(timeout=6)
time.sleep(0.4)
assert not (runtime / "overlay.sock").exists()
(base / "passed").write_text(json.dumps(report, indent=1))
