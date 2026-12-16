"""Render the picture reference directly from the linear Cycles frames."""

import sys
from pathlib import Path
import subprocess
import OpenEXR
import numpy as np


from rift_layers import RiftLayers


def movie(folder, name="rift_vortex"):
    fire = name == "fire_burst"
    wind = name == "wind_slash"
    water = name == "water_splash"
    path = folder / (f"{name}_preview.mp4" if fire or wind or water else "rift_preview.mp4")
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
            f = OpenEXR.File(str(folder / f"{name}_{i:03}.exr"))
            passes = {k: v.pixels.astype("f") for p in f.parts for k, v in p.channels.items()}
            if layers is None:
                size = len(passes["Bake.Combined"])
                if water:
                    from water_layers import WaterLayers

                    layers = WaterLayers(name, size)
                elif wind:
                    from wind_layers import WindLayers

                    layers = WindLayers(name, size)
                elif fire:
                    from fire_layers import FireLayers

                    layers = FireLayers(name, size)
                else:
                    layers = RiftLayers(size)
            frame = {k.removeprefix("Bake."): v for k, v in passes.items()}
            _, light, hdr = layers.compose(frame, i)[:3]
            tint = [0.145, 0.076, 0.035] if fire else [0.055, 0.042, 0.105]
            if wind:
                tint = [0.19, 0.22, 0.24]
            if water:
                tint = [0.10, 0.40, 0.54]
            rgb = hdr + light.sum(axis=2, keepdims=True) * tint
            rgb = cv2.resize(np.maximum(rgb, 0.0), (384, 384), interpolation=cv2.INTER_AREA)
            ff.stdin.write((255 * (rgb / (1 + rgb)) ** (1 / 2.2)).astype("uint8").tobytes())
    if ff.returncode:
        raise RuntimeError("ffmpeg failed")


if __name__ == "__main__":
    movie(Path(sys.argv[1]))
