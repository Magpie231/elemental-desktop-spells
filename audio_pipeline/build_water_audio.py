"""Hydromancy. Hydrostatic plunge, stream body and the spray release."""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile

import numpy as np
from scipy import signal

from build_konsole_summon_audio import build, shape, RATE, ONSET
from build_fire_audio import level_draft

SPELL = "03_water_refraction"


def plunge():
    t = np.arange(round(0.80 * RATE)) / RATE
    sweep = np.expm1(-t / 0.158) / np.expm1(-0.80 / 0.158)
    phase = np.cumsum(68 - 36 * sweep) * (2 * np.pi / RATE)
    env = np.minimum(t / 0.008, 1) * np.minimum((0.80 - t) / 0.43, 1) ** 2
    wave = np.sin(phase) * env * (0.94 + 0.06 * np.cos(2 * np.pi * t / 0.21))
    return signal.sosfilt(signal.butter(8, 84, fs=RATE, output="sos"), wave)[:, None]


def arrange(role, source, foley, body):
    if role in ONSET or role == "accent_whoosh":
        hp = signal.butter(4, 360, fs=RATE, btype="highpass", output="sos")
        source = signal.sosfilt(hp, source)
        if role in ONSET:
            source += 3.2 * signal.sosfilt(
                signal.butter(2, 4100, fs=RATE, btype="highpass", output="sos"), source
            )
            # Support a short slap with a longer spray of fine droplets.
            # Pad late takes to preserve the 2.5 ms pre-roll at the peak.
            peak = np.argmax(abs(source))
            source = np.pad(source, (120, round(0.42 * RATE)))
            source = source[peak : peak + round(0.42 * RATE)]
            spray = signal.sosfilt(
                signal.butter(3, 2400, fs=RATE, btype="highpass", output="sos"), body
            )
            start = ONSET.index(role) * RATE // 2
            spray = spray[start : start + len(source)]
            source += 0.62 * source.std() * spray / spray.std()
        else:
            # The sheet swells and recedes around the impact. Preserve a
            # midrange rush beneath the brighter spray from the isolated jet.
            foley = signal.sosfilt(hp, foley)
            rush = signal.sosfilt(
                signal.butter(3, [310, 2300], fs=RATE, btype="bandpass", output="sos"), body
            )
            source += 0.84 * source.std() * rush[: len(source)] / rush.std()
    if role == "tail_decay":
        hp = signal.butter(4, 165, fs=RATE, btype="highpass", output="sos")
        source, foley = signal.sosfilt(hp, source), signal.sosfilt(hp, foley)
    take = shape(
        role,
        source,
        foley,
        body,
        tail_seconds=1.35,
        onset_seconds=0.42,
        cues={"accent_whoosh": 0, "tail_decay": round(0.55 * RATE)},
    )
    if role == "accent_whoosh":
        t = np.arange(len(take)) / RATE
        width = np.where(t < 0.105, 0.066, 0.119)
        take *= (0.18 + 0.82 * np.exp(-(((t - 0.105) / width) ** 2)))[:, None]
    return take


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--tier", choices=["preview", "hero"], required=True)
    parser.add_argument("--seed", type=int, default=4501)
    parser.add_argument(
        "--video-ref",
        type=Path,
        default=Path("qa/03_water_refraction/water_splash_preview.mp4"),
    )
    parser.add_argument(
        "--source-dir",
        type=Path,
        help="Remaster nine cached takes including matching Foley",
    )
    parser.add_argument(
        "--out-dir", type=Path, default=Path("assets/03_water_refraction/audio")
    )
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        folder = args.source_dir or Path(tmp)
        if not args.source_dir:
            if not args.video_ref.is_file():
                parser.error("Missing water splash reference")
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
            parser.error("Missing isolated waterfall")
        build(
            folder,
            args.out_dir,
            args.tier,
            args.seed,
            spell=SPELL,
            synth=plunge,
            arrange=arrange,
            level_loop=level_draft,
        )


if __name__ == "__main__":
    main()
