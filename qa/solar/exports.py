#!/usr/bin/env python3
"""Verify raw frame boundaries and random access at both output rates."""

import os
import struct
import subprocess
import sys
from pathlib import Path

player = Path(sys.argv[1]).resolve()
args = [player, "--renderer", "solar", "--grid", "336", "--width", "336"]
size = 336 * 189 * 4


def frame(*flags, hz="60", n=0):
    raw = subprocess.check_output([*args, *flags, "--hz", hz, "--frame", str(n)])
    assert len(raw) == size
    return raw


def sequence(spell, index, count, *flags):
    options = ["--spell", spell, *flags]
    exact = frame(*options, n=index)
    between = frame(*options, hz="120", n=2 * index + 1)
    assert exact != between
    with subprocess.Popen([*args, *options, "--hz", "120", "--render"], stdout=subprocess.PIPE) as proc:
        for i in range(count):
            data = proc.stdout.read(size)
            assert len(data) == size, (spell, i, len(data))
            if i == 2 * index:
                assert data == exact
            if i == 2 * index + 1:
                assert data == between
        assert not proc.stdout.read(1)
        assert proc.wait() == 0


sequence("fire", 201, 780, "--stage", "--ceremony")
sequence("water", 131, 540, "--transparent")
sequence("wind", 133, 540, "--stage")
sequence("konsole", 133, 540, "--stage")
sequence("confluence", 192, 960)
assert set(frame("--transparent", "--ceremony", n=389)) == {0}


def check_composition():
    # A dark background can hide excess smoke. Measure the actual alpha
    # delivered to a desktop at peak charge, before the full-screen blast.
    shot = [
        player,
        "--renderer",
        "solar",
        "--volume",
        "high",
        "--spirits",
        "on",
        "--grid",
        "1280",
        "--width",
        "1920",
        "--ceremony",
        "--seed",
        "4301",
        "--transparent",
        "--frame",
        "201",
    ]
    raw = subprocess.check_output(shot)
    assert len(raw) == 1920 * 1080 * 4
    alpha = raw[3::4]
    coverage = sum(a > 128 for a in alpha) / len(alpha)
    assert 0.42 < coverage < 0.58, f"Pyre at half opacity covers {coverage:.2%}"
    assert alpha.count(255) < 0.065 * len(alpha)


def check_scrgb():
    # Compare packed fp16 with the linear input used for the HDR reel. These
    # values exceed 1.0, so a normalized RGB intermediate would lose highlights.
    shot = [*args, "--stage", "--ceremony", "--frame", "201", "--scrgb"]
    rgba = subprocess.check_output(shot)
    assert len(rgba) == size * 2
    pixel = list(struct.iter_unpack("<eeee", rgba))
    assert all(a == 1 and 0 <= min(r, g, b) <= max(r, g, b) <= 12.5 for r, g, b, a in pixel)
    assert max(b for _, _, b, _ in pixel) > 4
    planar = subprocess.check_output([*shot, "--planar"])
    assert planar == subprocess.check_output([*shot, "--planar"], env={**os.environ, "SPELL_AVX2": "1"})
    for channel, index in enumerate([1, 2, 0]):
        floats = struct.iter_unpack("<f", planar[channel * size : (channel + 1) * size])
        assert all(value == p[index] for (value,), p in zip(floats, pixel, strict=True))
    limited = subprocess.check_output([*shot, "--peak-nits", "400"])
    assert limited != rgba and max(c[0] for c in struct.iter_unpack("<e", limited)) <= 5
    clear = subprocess.check_output([*args, "--scrgb", "--transparent", "--frame", "269"])
    assert clear == bytes(2 * size)


check_composition()
check_scrgb()
# Environment settings tune live playback without changing the raw file format.
env = {**os.environ, "SPELL_HZ": "120"}
assert (
    subprocess.run([*args, "--frame", "270"], env=env, check=False, stderr=subprocess.DEVNULL).returncode != 0
)
# Test fallback on systems without a working Vulkan ICD, even on the GPU lab host.
env = {**os.environ, "VK_DRIVER_FILES": "/dev/null", "VK_ICD_FILENAMES": "/dev/null"}
single = [*args, "--frame", "77", "--transparent"]
cpu = subprocess.check_output([*single, "--renderer", "cpu"])
auto = subprocess.check_output([*single, "--renderer", "auto"], env=env)
assert auto == cpu and any(cpu)
assert (
    subprocess.run(
        single, env=env, check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    ).returncode
    != 0
)
print("Frame counts, midpoint seek, replay, scRGB, planar HDR and automatic CPU fallback passed.")
