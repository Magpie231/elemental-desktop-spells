#!/usr/bin/env python3
"""Area in the transparent SDR plates, plus a model of spark sampling."""

import argparse
import math
import subprocess
from pathlib import Path

import numpy as np


def plate(path):
    raw = subprocess.check_output(
        ["ffmpeg", "-v", "error", "-i", path, "-f", "rawvideo", "-pix_fmt", "rgba", "-"]
    )
    rgba = np.frombuffer(raw, dtype=np.uint8).reshape(2160, 3840, 4)
    alpha = rgba[:, :, 3]
    if np.any(rgba[alpha == 0, :3]):
        raise ValueError(f"{path} has colour in transparent pixels")
    percentages = [100 * np.mean(alpha > threshold) for threshold in (0, 64, 96, 128, 192, 254)]
    print(f"{path.stem:<20}" + "".join(f"{value:8.2f}" for value in percentages))


def variation(width, radius):
    # Long horizontal streak, far from the end caps and camera blur. Sweep
    # through a whole pixel in y. Sample the truncated Gaussian from mote.frag
    # at pixel centres and sum over a column. Power tends to width/radius
    # as reach tends to infinity in mote.vert.
    phase = np.arange(4096) / 4096
    y = (np.arange(-7, 8)[:, None] - phase) / radius
    energy = np.where(abs(y) < 1, np.exp2(-5 * y * y), 0).sum(axis=0) * width / radius
    k = math.sqrt(5 * math.log(2))
    integral = width * math.sqrt(math.pi) * math.erf(k) / k
    if abs(energy.mean() / integral - 1) > 0.001:
        raise ValueError("Unexpected change in integrated brightness")
    return energy.std() / energy.mean()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stills", type=Path)
    args = parser.parse_args()
    print("Area in percent           >0     >64     >96    >128    >192    =255")
    for name in ("Pyre", "Pressure", "Tide", "Gale", "Rift", "Confluence", "Fusion"):
        plate(args.stills / f"{name}-alpha.png")
    print("Spark radius (px)      previous CV   filtered CV")
    for w in (0.25, 0.39, 0.55, 0.78, 1, 1.5, 2, 3):
        old = variation(w, max(w, 0.55))
        new = variation(w, math.sqrt(max(1.45, w * w + 0.58)))
        print(f"{w:<20.2f}{old:14.2%}{new:14.2%}")
