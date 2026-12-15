"""Aeromancy. A whip, a steady gale and the release of the pressure front."""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile

import numpy as np
from scipy import signal

from build_konsole_summon_audio import build, shape, RATE, ONSET
from build_fire_audio import level_draft

SPELL = "02_wind_smoke"


def pressure():
    t = np.arange(round(0.75 * RATE)) / RATE
    sweep = np.expm1(-t / 0.153) / np.expm1(-0.75 / 0.153)
    phase = np.cumsum(64 - 34 * sweep) * (2 * np.pi / RATE)
    env = np.minimum(t / 0.008, 1) * np.minimum((0.75 - t) / 0.43, 1) ** 2
    wave = np.sin(phase) * env * (0.94 + 0.06 * np.cos(2 * np.pi * t / 0.29))
    return signal.sosfilt(signal.butter(8, 84, fs=RATE, output="sos"), wave)[:, None]


def arrange(role, source, foley, body):
    if role in ONSET or role == "accent_whoosh":
        hp = signal.butter(4, 470, fs=RATE, btype="highpass", output="sos")
        source = signal.sosfilt(hp, source)
        source += 2.65 * signal.sosfilt(
            signal.butter(2, 4300, fs=RATE, btype="highpass", output="sos"), source
        )
        if role == "accent_whoosh":
            foley = signal.sosfilt(hp, foley)
    if role == "tail_decay":
        hp = signal.butter(4, 165, fs=RATE, btype="highpass", output="sos")
        source, foley = signal.sosfilt(hp, source), signal.sosfilt(hp, foley)
    return shape(
        role,
        source,
        foley,
        body,
        tail_seconds=1.30,
        onset_seconds=0.40,
        cues={"accent_whoosh": 0, "tail_decay": round(0.10 * RATE)},
    )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--tier", choices=["preview", "hero"], required=True)
    parser.add_argument("--seed", type=int, default=4401)
    parser.add_argument(
        "--video-ref", type=Path, default=Path("qa/02_wind_smoke/wind_slash_preview.mp4")
    )
    parser.add_argument(
        "--source-dir", type=Path, help="Remaster nine cached takes including matching Foley"
    )
    parser.add_argument("--out-dir", type=Path, default=Path("assets/02_wind_smoke/audio"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        folder = args.source_dir or Path(tmp)
        if not args.source_dir:
            if not args.video_ref.is_file():
                parser.error("Missing wind slash reference")
            subprocess.run(
                [
                    os.environ["MMAUDIO_PYTHON"],
                    Path(__file__).resolve().with_name("mma_sources.py"),
                    "--spell",
                    SPELL,
                    "--out",
                    folder,
                    "--video",
                    args.video_ref.resolve(),
                    "--seed",
                    str(args.seed),
                ],
                cwd=os.environ["MMAUDIO_DIR"],
                check=True,
            )
        if not (folder / "body.wav").is_file():
            parser.error("Missing isolated mountain gale")
        build(
            folder,
            args.out_dir,
            args.tier,
            args.seed,
            spell=SPELL,
            synth=pressure,
            arrange=arrange,
            level_loop=level_draft,
        )


if __name__ == "__main__":
    main()
