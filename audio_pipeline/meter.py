"""Measure delivered samples with FFmpeg's BS.1770 meter, including true peaks."""

import re
import subprocess
import numpy as np

RATE = 48000


def measure(a):
    # Integrated gating uses 400 ms blocks. Pad only the analysis of short SFX.
    buf = np.pad(a, ((0, max(0, RATE * 2 // 5 - len(a))), (0, 0)))
    result = subprocess.run(
        [
            "ffmpeg",
            "-hide_banner",
            "-nostats",
            "-f",
            "f32le",
            "-ar",
            str(RATE),
            "-ac",
            str(a.shape[1]),
            "-i",
            "pipe:0",
            "-af",
            "ebur128=peak=true",
            "-f",
            "null",
            "-",
        ],
        input=buf.astype("<f4").tobytes(),
        capture_output=True,
        check=True,
    )
    summary = result.stderr.decode().split("Summary:")[-1]
    return tuple(
        float(re.search(pattern, summary).group(1))
        for pattern in [r"I:\s*([-\d.]+) LUFS", r"Peak:\s*([-\d.]+) dBFS"]
    )


def attack(a):
    x = abs(a[:, 0])
    return float(np.argmax(x >= x.max() * 0.5) * 1000 / RATE)
