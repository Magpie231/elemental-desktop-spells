"""Run from desktop.sh inside a temporary KWin session."""
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess
import time

base = Path(os.environ["SESSION"])
assert Path(os.environ["XDG_RUNTIME_DIR"]) == base / "run"
runtime = base / "run/elemental-spells"
image = os.environ["IMAGE"]
report = []


def ctl(*args):
    child = subprocess.run([image, "--ctl", *args], capture_output=True, timeout=10, text=True)
    assert child.returncode == 0, (args,child.stdout,child.stderr)
    return child.stdout


def stats():
    return json.loads((runtime / "overlay_telemetry.json").read_text())


def verify(spell):
    for _ in range(35):
        state = stats()
        if state["state"] == "awake" and state["spell"] == spell:
            report.append(state)
            return
        time.sleep(.05)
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
            time.sleep(.03)
        raise AssertionError((expected, view))

    with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as sock:
        sock.connect(str(runtime / "overlay.sock"))

        def send(kind, body):
            sock.sendall(struct.pack("<IHHII", 0x5350454c, 1, kind, len(body), 1) + body)

        def mouse(dx, dy, buttons):
            body = struct.pack("<Q8fII8x", time.monotonic_ns(), 1920+dx, 1080+dy, *([0.]*6), buttons, 8)
            send(1, body)

        send(5, b'{"cmd":"inject_replay_start"}')
        for dx,dy,spell,name in [(300,0,3,"03_water_refraction"), (0,300,2,"02_wind_smoke"),
                                 (0,-300,1,"01_fire"), (-300,0,4,"04_confluence")]:
            old = state()["element"]
            mouse(0,0,4)
            opened = displayed(None)
            assert opened["state"] == "awake"
            time.sleep(.1)
            mouse(dx,dy,4)
            choice = displayed(spell)
            assert choice["frames"] > opened["frames"]
            assert state()["element"] == old
            mouse(dx,dy,0)
            assert displayed(False)["state"] == "asleep"
            assert state()["element"] == name
        # Cancel by returning to the hub. Neither selecting nor canceling casts.
        mouse(0,0,4)
        mouse(300,0,4)
        displayed(3)
        mouse(0,0,0)
        closed = displayed(False)
        assert closed["casts"] == 0 and state()["element"] == "04_confluence"
        mouse(0,0,4)
        displayed(None)
        mouse(0,0,0)
        displayed(False)
        mouse(0,0,16)
        mouse(0,0,0)
        verify(4)
        mouse(0,0,4)
        mouse(0,-300,4)
        displayed(1)
        assert state()["orbiting"]
        mouse(0,-300,0)
        displayed(False)
        assert not state()["orbiting"] and state()["element"] == "01_fire"
        mouse(0,0,4)
        displayed(None)
        ctl("pause")
        assert displayed(False)["state"] == "asleep"
        send(5, b'{"cmd":"inject_replay_stop"}')
        ctl("resume")
        ctl("element","fire")


def fusion():
    ctl("element", "confluence")
    with socket.socket(socket.AF_UNIX, socket.SOCK_SEQPACKET) as sock:
        sock.connect(str(runtime / "overlay.sock"))

        def send(kind, body):
            sock.sendall(struct.pack("<IHHII", 0x5350454c, 1, kind, len(body), 1) + body)

        send(5, b'{"cmd":"inject_replay_start","spell":"04_confluence"}')
        for i, mask in enumerate([0, 16, 0, 0, 4, 0, 2, 2, 0]):
            send(1, struct.pack("<Q8fII8x", time.monotonic_ns(), 580 + 18*i, 360, *([0.]*6), mask, 8))
            time.sleep(.25)
            state = json.loads(ctl("status", "--json"))
            assert state["orbiting"] == (1 <= i < 6), (i, state)
            if i == 5:
                verify(4)
                before = stats()["casts"]
        send(5, b'{"cmd":"inject_replay_stop"}')
    time.sleep(.45)
    verify(4)
    assert stats()["casts"] == before + 1


options = ["--no-audio", "--no-spawn"]
full = os.environ.get("SPELL_TEST_KONSOLE") == "1"
if full:
    config = base / "asound.conf"
    config.write_text("pcm.!default { type null }\n")
    os.environ["ALSA_CONFIG_PATH"] = str(config)
    options = ["--summon-cmd", f"konsole --separate -e /usr/bin/touch {base}/summoned"]
desktop = subprocess.Popen([image, "--desktop", "--no-evdev", *options,
                            "--hero", "Virtual-1"], start_new_session=True)
try:
    for _ in range(90):
        if (runtime / "overlay_telemetry.json").exists():
            break
        time.sleep(.1)
    time.sleep(.4)
    spell_wheel()
    for index, spell in enumerate(["00_konsole_summon", "01_fire", "02_wind_smoke", "03_water_refraction"]):
        result = ctl("replay", "--spell", spell, "--json")
        assert json.loads(result)["cast"], result
        verify(index)
        if index == 0:
            time.sleep(1.65)  # allow the daemon’s summon timeline to finish
    if full:
        assert (base / "summoned").is_file()
        sound = json.loads(ctl("status", "--json"))["audio"]
        assert len(sound["tiers"])==4 and all(sound["tiers"].values()),sound
        assert sound["callbacks"] > 0,sound
    fusion()
    ctl("pause")
    time.sleep(.3)
    assert stats()["state"] == "asleep" and stats()["inhibited"]
    ctl("resume")
    time.sleep(.2)
    assert not stats()["inhibited"]
    assert all(a["frames"] < b["frames"] for a,b in zip(report,report[1:]))
finally:
    if desktop.poll() is None:
        os.killpg(desktop.pid,signal.SIGTERM)
    desktop.wait(timeout=6)
time.sleep(.4)
assert not (runtime / "overlay.sock").exists()
(base / "passed").write_text(json.dumps(report,indent=1))
