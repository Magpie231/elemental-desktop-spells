"""Render the picture reference directly from the linear Cycles frames."""

import sys
from pathlib import Path
import subprocess
import OpenEXR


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

    with subprocess.Popen(cmd, stdin=subprocess.PIPE) as ff:
        for i in range(1, 65):
            f = OpenEXR.File(str(folder / f"rift_vortex_{i:03}.exr"))
            passes = {k: v.pixels.astype("f") for p in f.parts for k, v in p.channels.items()}
            rgb = passes["Bake.Emission"][..., :3] + passes["Bake.Combined"][..., :3] * [
                0.055,
                0.042,
                0.105,
            ]
            rgb *= min(1, (64 - i) / 22) ** 2
            rgb = cv2.resize(rgb, (384, 384))
            ff.stdin.write((255 * (rgb / (1 + rgb)) ** (1 / 2.2)).astype("uint8").tobytes())
    if ff.returncode:
        raise RuntimeError("ffmpeg failed")


if __name__ == "__main__":
    movie(Path(sys.argv[1]))
