#!/usr/bin/env python3
"""Measure half-step motion balance in seeded 120 Hz exports. Requires NumPy."""

import argparse
import subprocess
from pathlib import Path

import numpy as np


def measure(player, spell, ticks, width):
    n = width * (width * 9 // 16) * 4
    cmd = [
        player,
        "--renderer",
        "solar",
        "--grid",
        "1280",
        "--width",
        str(width),
        "--spell",
        spell,
        "--hz",
        "120",
        "--render",
    ]
    with subprocess.Popen(cmd, stdout=subprocess.PIPE) as proc:

        def read():
            frame = proc.stdout.read(n)
            if len(frame) != n:
                raise ValueError(f"Truncated {spell} frame")
            return np.frombuffer(frame, dtype=np.uint8).astype(np.int16)

        start = read()
        imbalance = []
        for _ in range(ticks - 1):
            mid, end = read(), read()
            left, right = np.abs(mid - start).mean(), np.abs(end - mid).mean()
            if left + right > 0.078:
                imbalance.append(abs(left - right) / (left + right))
            start = end
        read()  # last half frame has no successor
        if proc.stdout.read(1) or proc.wait() or not imbalance:
            raise ValueError(f"Unexpected stream from {player}")
    print(f"{spell:13} {len(imbalance):4} intervals, median imbalance {np.median(imbalance):.2%}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("player", type=Path)
    parser.add_argument("--width", default=480, type=int)
    options = parser.parse_args()
    for spell in ["fire", "wind", "water", "konsole", "confluence"]:
        measure(options.player.resolve(), spell, 480 if spell == "confluence" else 270, options.width)
