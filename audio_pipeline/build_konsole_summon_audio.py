"""Offline stem assembly. Model inference runs in isolated Python environments."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import numpy as np
from pedalboard import Compressor, Pedalboard
from scipy import signal
from scipy.ndimage import uniform_filter1d
import soundfile as sf
from meter import RATE, measure, attack

SPELL = "00_konsole_summon"
HERE = Path(__file__).resolve().parent
RTPC = dict(
    velocity_px_s_min=150.0,
    velocity_px_s_max=3200.0,
    pitch_shift_semitones_range=[-2.0, 3.0],
    lpf_cutoff_hz_range=[400.0, 18000.0],
    pan_range=[-0.75, 0.75],
    haas_delay_max_ms=12.0,
    round_robin_micro_pitch_pct=5.0,
    round_robin_env_jitter_ms=8.0,
    inhibitor_fade_out_ms=50.0,
)
HP = signal.butter(4, 100, "highpass", fs=RATE, output="sos")
ONSET = [f"onset_{i:02}" for i in range(1, 5)]


def dry(path):
    raw = subprocess.check_output(
        ["sox", "-v", "0.5", str(path), "-c", "1", "-t", "f32", "-", "rate", "-v", str(RATE)]
    )
    x = np.frombuffer(raw, "<f4").astype(float)
    if not np.isfinite(x).all() or np.std(x) < 1e-7:
        raise ValueError(f"Invalid dry source {path}")
    return signal.sosfilt(HP, x)


def sub():
    t = np.arange(round(0.85 * RATE)) / RATE
    phase = 2 * np.pi * (39 * t + 35 * 0.21 * (1 - np.exp(-t / 0.21)))
    env = np.minimum(1, t / 0.008) * np.clip((0.85 - t) / 0.42, 0, 1) ** 2
    wave = np.tanh(1.12 * np.sin(phase)) * env
    return signal.sosfilt(signal.butter(6, 86, fs=RATE, output="sos"), wave)[:, None]


def loop(a):
    k = RATE // 4
    w = np.linspace(0, np.pi / 2, k)[:, None]
    mix = np.cos(w) * a[-k:] + np.sin(w) * a[:k]
    x = np.vstack((mix, a[k:-k]))
    # Place both channel boundaries near simultaneous zero crossings.
    cut = np.argmin(np.maximum(abs(x), abs(np.roll(x, 1, axis=0))).max(axis=1))
    x = np.roll(x, -cut, axis=0)
    # Feather the last few samples onto an exact joint zero in both channels.
    w = np.linspace(1, 0, 12)[:, None] ** 2
    x[:12] -= w * x[0]
    x[-12:] -= w[::-1] * x[-1]
    return x


def pressure_layer(source, n):
    """Level two bands of the dry wind before the stereo reflections and loop splice."""
    if len(source) < n + RATE // 4:
        raise ValueError("Need at least 2.90 seconds of stationary wind")
    start = (len(source) - n) // 2
    body = np.zeros(n)
    for low, high, weight in [(155, 350, 0.66), (350, 680, 0.41)]:
        sos = signal.butter(5, [low, high], "bandpass", fs=RATE, output="sos")
        band = signal.sosfiltfilt(sos, source)
        # Smooth the power twice for a triangular 120 ms detector. Limit make-up
        # gain in very quiet regions so a bad source fails the continuity gate.
        power = uniform_filter1d(band**2, RATE * 60 // 1000)
        power = uniform_filter1d(power, RATE * 60 // 1000)
        rms = np.sqrt(np.maximum(power, 1e-14))
        leveled = band / np.maximum(rms, 0.18 * np.median(rms))
        body += weight * leveled[start : start + n]
    return body


def shape(role, source, foley, body=None, *, tail_seconds=1.15, onset_seconds=0.45, cues=None):
    onset = role in ONSET
    bed = role == "loop_bed"
    wide = bed or role == "tail_decay"
    seconds = {"loop_bed": 2.65, "tail_decay": tail_seconds, "accent_whoosh": 0.35}.get(
        role, onset_seconds
    )
    n = round(RATE * seconds)
    if len(source) < n:
        raise ValueError("Short source for " + role)
    peak = np.argmax(abs(source))
    start = (
        min(max(peak - (120 if onset else n // 2), 0), len(source) - n)
        if not wide
        else RATE // 8
    )
    x = source[start : start + n].copy()
    if len(x) != n:
        raise ValueError("Insufficient pre-roll for " + role)
    x /= np.std(x) + 1e-9
    # Align the tear with the accent cue at 180 ms and the late release with decay.
    if bed:
        # The picture-locked tear only lasts two seconds. Keep it off the
        # sustain bus so its attack and decay cannot pulse on every wrap.
        air = signal.sosfilt(signal.butter(4, 700, "highpass", fs=RATE, output="sos"), x)
        x = air + pressure_layer(body if body is not None else source, n)
    elif not onset:
        offset = (cues or {"accent_whoosh": 8640, "tail_decay": 40800})[role]
        section = foley[offset : offset + n]
        x[: len(section)] += 0.28 * section / (np.std(section) + 1e-9)
    if onset:
        x *= np.linspace(1, 0.22, n) ** 1.25
    elif role == "tail_decay":
        x *= np.linspace(1, 0, n) ** 1.6
    board = Pedalboard([Compressor(threshold_db=-22, ratio=3.2, attack_ms=1.5, release_ms=66)])
    x = board((x * 0.12).astype("f"), RATE).astype(float)
    # Sparse early reflections on opposing sides, keeping a mono center.
    ir = np.zeros((2400, 2))
    ir[0] = 1
    ir[[287, 693, 1416, 2182], :] = [[0.23, -0.12], [-0.16, 0.18], [0.09, 0.11], [0.055, -0.07]]
    if not wide:
        ir[1:] *= 0.15
    x = signal.fftconvolve(x[:, None], ir, axes=0)[:n]
    if not wide:
        x = x.mean(axis=1, keepdims=True)
    if not bed:
        fade = 40 if onset else 360
        x[:fade] *= np.linspace(0, 1, fade)[:, None]
        x[-2400:] *= np.linspace(1, 0, 2400)[:, None] ** 2
    return x


def master(role, a, *, level_loop=None):
    for drive in [0.08, 0.22, 0.45, 0.8, 1.4, 2.5, 4.0]:
        if role == "sub_weight":
            x = a
        else:
            x = np.tanh(drive * a / np.std(a))
            x = signal.sosfilt(HP, x, axis=0)
            if role == "accent_whoosh":
                x = signal.sosfilt(
                    signal.butter(4, 150, "highpass", fs=RATE, output="sos"), x, axis=0
                )
            if role in ONSET:
                x[:240] *= np.linspace(1.22, 1, 240)[:, None]
                x[240:] *= min(1, 0.95 * abs(x[:240]).max() / max(abs(x[240:]).max(), 1e-8))
            if role == "loop_bed":
                x = loop(x)
                if level_loop:
                    x = level_loop(x)
            else:
                x[-480:] *= np.linspace(1, 0, 480)[:, None]
        loud, peak = measure(x)
        gain = min(-14 - loud, -1.3 - peak)
        if loud + gain >= -14.8:
            return x * 10 ** (gain / 20)
    raise ValueError(f"{role} exceeds true peak budget at target loudness")


def build(folder, dest, tier, seed, *, spell=SPELL, synth=sub, arrange=shape, level_loop=None):
    foley = dry(folder / "foley.wav")
    body = dry(folder / "body.wav") if (folder / "body.wav").is_file() else None
    stems = {"onset": []}
    dest.mkdir(parents=True, exist_ok=True)
    for role in ONSET + ["sub_weight", "loop_bed", "accent_whoosh", "tail_decay"]:
        a = (
            synth()
            if role == "sub_weight"
            else arrange(role, dry(folder / (role + ".wav")), foley, body)
        )
        x = master(role, a, level_loop=level_loop)
        path = dest / (role + ".wav")
        sf.write(path, x, RATE, subtype="PCM_24")
        samples, _ = sf.read(path, always_2d=True)
        loud, peak = measure(samples)
        print(role, loud, "LUFS", peak, "dBTP", flush=True)
        entry = dict(
            file=path.name,
            channels=x.shape[1],
            duration_sec=len(x) / RATE,
            integrated_lufs=loud,
            true_peak_dbtp=peak,
            sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
        )
        if role in ONSET:
            entry["attack_ms"] = round(attack(samples), 4)
            stems["onset"].append(entry)
        else:
            stems[role] = entry
        if role == "sub_weight":
            entry["phase_correlation"] = 1.0
        if role == "loop_bed":
            entry.update(
                seamless_loop=True, loop_start_sample=0, loop_end_sample=len(x), xfade_ms=250.0
            )
    doc = dict(
        schema_version=1,
        spell_id=spell,
        tier=tier,
        seed=seed,
        sample_rate_hz=RATE,
        bit_depth=24,
        loudness_standard="EBU_R128",
        target_lufs=-14.0,
        true_peak_dbtp=-1.0,
        rtpc_defaults=RTPC,
        stems=stems,
    )
    (dest / "audio_manifest.json").write_text(json.dumps(doc, indent=2) + "\n")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--tier", required=True, choices=["preview", "hero"])
    p.add_argument("--seed", type=int, default=4201)
    p.add_argument("--video-ref", type=Path)
    p.add_argument(
        "--source-dir", type=Path, help="Reuse isolated dry WAVs, including foley.wav"
    )
    p.add_argument("--out-dir", type=Path, default=Path("assets") / SPELL / "audio")
    p.add_argument(
        "--stable-preview",
        action="store_true",
        help="Use licensed Stable Audio small-sfx for non-foley sources",
    )
    p.add_argument(
        "--local-mmaudio",
        action="store_true",
        help="Use the approved local MMAudio hero fallback without invoking paid services",
    )
    args = p.parse_args()
    if args.stable_preview and (args.local_mmaudio or args.tier != "preview"):
        p.error("--stable-preview requires preview without --local-mmaudio")
    video = (
        args.video_ref or Path("blender_pipeline/cache") / args.tier / "rift_preview.mp4"
    ).resolve()
    with tempfile.TemporaryDirectory() as tmp:
        folder = args.source_dir or Path(tmp)
        if not args.source_dir:
            if not video.is_file():
                p.error("Missing picture reference " + str(video))
            if args.tier == "preview" or args.local_mmaudio:
                subprocess.run(
                    [
                        os.environ["MMAUDIO_PYTHON"],
                        HERE / "mma_sources.py",
                        "--out",
                        folder,
                        "--video",
                        video,
                        "--seed",
                        str(args.seed),
                        *(["--foley-only"] if args.stable_preview else []),
                    ],
                    cwd=os.environ["MMAUDIO_DIR"],
                    check=True,
                )
            if (args.tier == "hero" and not args.local_mmaudio) or args.stable_preview:
                from studio_sources import generate

                generate(folder, video, args.tier, args.seed)
        build(folder, args.out_dir, args.tier, args.seed)


if __name__ == "__main__":
    main()
