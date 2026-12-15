"""Measure the two Hero silhouette changes from decoded mip zero, after verify_assets."""

import json
from pathlib import Path
import sys

import cv2
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from verify_assets import FLIP, decode


def tiles(folder, info, key):
    n = info["atlas_grid"]["rows"]
    size, g = info["tile_px"], info["gutter_px"]
    data = (folder / info["files"][key]).read_bytes()
    atlas = decode(data, FLIP[key], size * n, info["hdr_peak_radiance"])
    for y in range(0, len(atlas), size):
        for x in range(0, len(atlas), size):
            yield atlas[y + g : y + size - g, x + g : x + size - g]


def burst(folder, info):
    size = info["tile_px"] - 2 * info["gutter_px"]
    axis = (np.arange(size) + 0.5) / size - 0.5
    radius = np.hypot(axis[:, None], axis)
    core = radius < 0.08
    ring = (radius >= 0.12) & (radius < 0.24)
    means = []
    for tile in tiles(folder, info, "emissive_hdr"):
        energy = tile.max(axis=2)
        means.append((energy[core].mean(), energy[ring].mean(), energy.mean()))
    # One-based frames as in the EXR filenames. Pool dim frames with bright
    # ones so a near-zero denominator during cooldown cannot dominate.
    center, annulus, full = np.array(means).T
    middle = slice(15, 44)
    print(
        f"Frames 16–44, center / annulus {center[middle].mean():.4f} / "
        f"{annulus[middle].mean():.4f} = {center[middle].sum() / annulus[middle].sum():.2f}"
    )
    print(
        f"Peak mean radiance at frame {full.argmax() + 1}, "
        f"last frame above 10% of peak {np.flatnonzero(full > 0.1 * full.max())[-1] + 1}"
    )


def cinders(folder, info):
    ratios, counts = [], []
    for tile in tiles(folder, info, "rlt_a"):
        mask = (tile[..., 3] > 0.5).astype("u1")
        _, labels, stats, _ = cv2.connectedComponentsWithStats(mask)
        areas = stats[1:, cv2.CC_STAT_AREA]
        counts.append((areas >= 4).sum())
        main = (labels == 1 + areas.argmax()).astype("u1")
        dims = cv2.minAreaRect(cv2.findNonZero(main))[1]
        ratios.append(max(dims) / min(dims))
    print(
        f"Cinders, components ≥4 px at alpha >0.5: {min(counts)}–{max(counts)}, "
        f"median long/short axis {np.median(ratios):.2f}"
    )


if __name__ == "__main__":
    folder = Path("assets/01_fire")
    books = json.loads((folder / "manifest.json").read_text())["flipbooks"]
    burst(folder, books["fire_burst"])
    cinders(folder, books["fire_embers"])
