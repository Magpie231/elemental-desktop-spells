"""Assemble ignition, continuous draft and dying embers from isolated sources."""

import argparse
import os
from pathlib import Path
import subprocess
import tempfile

import numpy as np
from scipy import signal
from scipy.ndimage import uniform_filter1d

from build_konsole_summon_audio import build, shape, RATE, ONSET

SPELL = "01_fire"


def furnace():
    # Integrate a curved pitch envelope. Phase is identical for every variant.
    t = np.arange(round(0.90 * RATE)) / RATE
    sweep = np.expm1(-t / 0.155) / np.expm1(-0.90 / 0.155)
    phase = np.cumsum(72 - 38 * sweep) * (2 * np.pi / RATE)
    env = np.minimum(1, t / 0.006) * np.minimum(1, (0.9 - t) / 0.54) ** 2
    wave = np.tanh(1.36 * np.sin(phase)) * env
    return signal.sosfilt(signal.butter(8, 84, fs=RATE, output="sos"), wave)[:, None]


def arrange(role, source, foley, body):
    if role in ("accent_whoosh", "tail_decay"):
        # Leave the furnace thump in its own bus. Remove the pressure wave
        # before compression so it cannot pump the whip or smoldering embers.
        hp = signal.butter(
            4, 280 if role == "accent_whoosh" else 185, fs=RATE, btype="highpass", output="sos"
        )
        source = signal.sosfilt(hp, source)
        foley = signal.sosfilt(hp, foley)
    if role in ONSET:
        # Keep the snap audible above the roar while leaving bass to the sub.
        source = signal.sosfilt(
            signal.butter(3, 350, fs=RATE, btype="highpass", output="sos"), source
        )
        source += 1.8 * signal.sosfilt(
            signal.butter(2, 3800, fs=RATE, btype="highpass", output="sos"), source
        )
    return shape(
        role,
        source,
        foley,
        body,
        tail_seconds=1.40,
        cues={"accent_whoosh": 0, "tail_decay": round(0.60 * RATE)},
    )


def level_draft(x):
    """Gentle stereo-linked gain over the periodic sustain, including the splice."""
    hz = np.fft.rfftfreq(len(x), 1 / RATE)
    band = np.fft.rfft(x.mean(axis=1)) * ((hz >= 100) & (hz < 700))
    power = np.fft.irfft(band, n=len(x)) ** 2
    for _ in range(2):
        power = uniform_filter1d(power, round(RATE * 0.055), mode="wrap")
    gain = np.sqrt(power.mean() / np.maximum(power, 1e-12)).clip(0.76, 1.32)
    return x * gain[:, None]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--tier", choices=["preview", "hero"], required=True)
    parser.add_argument("--seed", type=int, default=4301)
    parser.add_argument("--video-ref", type=Path)
    parser.add_argument(
        "--source-dir",
        type=Path,
        help="Remaster cached dry recordings including body and Foley",
    )
    parser.add_argument("--out-dir", type=Path, default=Path("assets/01_fire/audio"))
    args = parser.parse_args()
    video = args.video_ref or Path("qa/01_fire/fire_burst_preview.mp4")
    with tempfile.TemporaryDirectory() as tmp:
        folder = args.source_dir or Path(tmp)
        if not args.source_dir:
            if not video.is_file():
                parser.error(f"Missing reference {video}")
            subprocess.run(
                [
                    os.environ["MMAUDIO_PYTHON"],
                    Path(__file__).resolve().with_name("mma_sources.py"),
                    "--spell",
                    SPELL,
                    "--out",
                    folder,
                    "--video",
                    video.resolve(),
                    "--seed",
                    str(args.seed),
                ],
                cwd=os.environ["MMAUDIO_DIR"],
                check=True,
            )
        if not (folder / "body.wav").is_file():
            parser.error("Missing isolated furnace draft")
        build(
            folder,
            args.out_dir,
            args.tier,
            args.seed,
            spell=SPELL,
            synth=furnace,
            arrange=arrange,
            level_loop=level_draft,
        )


if __name__ == "__main__":
    main()
