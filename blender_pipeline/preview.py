"""Render the picture reference directly from the linear Cycles frames."""

import sys
from pathlib import Path
import subprocess
import OpenEXR
import numpy as np


from rift_layers import RiftLayers


def movie(folder):
    path = folder / "rift_preview.mp4"
    cmd = [
        "ffmpeg",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-s",
        "384x384",
        "-r",
        "30",
        "-i",
        "-",
        "-c:v",
        "libx264",
        "-crf",
        "15",
        "-pix_fmt",
        "yuv420p",
        str(path),
    ]
    import cv2

    layers = None
    with subprocess.Popen(cmd, stdin=subprocess.PIPE) as ff:
        for i in range(1, 65):
            f = OpenEXR.File(str(folder / f"rift_vortex_{i:03}.exr"))
            passes = {k: v.pixels.astype("f") for p in f.parts for k, v in p.channels.items()}
            if layers is None:
                layers = RiftLayers(len(passes["Bake.Combined"]))
            _, light, hdr = layers.compose(
                {k.removeprefix("Bake."): v for k, v in passes.items()}, i
            )
            rgb = hdr + light.sum(axis=2, keepdims=True) * [0.055, 0.042, 0.105]
            rgb = cv2.resize(np.maximum(rgb, 0.0), (384, 384), interpolation=cv2.INTER_AREA)
            ff.stdin.write((255 * (rgb / (1 + rgb)) ** (1 / 2.2)).astype("uint8").tobytes())
    if ff.returncode:
        raise RuntimeError("ffmpeg failed")


if __name__ == "__main__":
    movie(Path(sys.argv[1]))
