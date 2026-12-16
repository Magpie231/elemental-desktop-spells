"""Stage 1 audio, run from repository root."""

import sys
from pathlib import Path
import numpy as np
from scipy import signal
import soundfile as sf
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from gate import check, load, verified

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "audio_pipeline"))
from meter import measure, RATE, attack
from build_konsole_summon_audio import RTPC


def loop_levels(x):
    """100 ms RMS windows every 25 ms, including windows straddling the splice.

    Filter the entire periodic signal so the first window has no startup transient.
    The mono sum also catches destructive interference between stereo channels.
    """
    check(len(x) == round(2.4 * RATE), "Expected 2.4 s sustain")
    mono = x.mean(axis=1)
    spectrum = np.fft.rfft(mono)
    hz = np.fft.rfftfreq(len(mono), 1 / RATE)
    # Include the slow-cursor case with a fourth-order 400 Hz low pass.
    _, lpf = signal.sosfreqz(signal.butter(4, 400, fs=RATE, output="sos"), worN=hz, fs=RATE)
    levels = {}
    for name, response in [
        ("100–700 Hz", (hz >= 100) & (hz < 700)),
        ("100–350 Hz", (hz >= 100) & (hz < 350)),
        ("350–700 Hz", (hz >= 350) & (hz < 700)),
        ("400 Hz LPF", lpf),
    ]:
        y = np.fft.irfft(spectrum * response, n=len(mono))
        windows = np.lib.stride_tricks.sliding_window_view(
            np.pad(y, (0, RATE // 10 - 1), mode="wrap"), RATE // 10
        )[:: RATE // 40]
        levels[name] = 10 * np.log10(np.mean(windows**2, axis=1) + 1e-15)
    return levels


def check_body(x, fire=False):
    for band, db in loop_levels(x).items():
        limit = 2.5 if fire and band == "100–700 Hz" else 7.0
        check(db.min() > -38 and np.ptp(db) <= limit, f"Loop dropout in {band}")
        print(
            f"{band} window RMS {db.min():.2f} to {db.max():.2f} dBFS, spread {np.ptp(db):.2f} dB"
        )


def verify(path, entry, fire=False):
    verified(path, entry["sha256"])
    role = path.stem
    channels = 2 if role in ("loop_bed", "tail_decay") else 1
    info = sf.info(path)
    check(
        info.format == "WAV"
        and info.subtype == "PCM_24"
        and info.samplerate == RATE
        and info.channels == entry["channels"] == channels,
        f"Bad format: {role}",
    )
    x, _ = sf.read(path, always_2d=True)
    check(
        abs(len(x) - entry["duration_sec"] * RATE) < 1 and np.max(abs(x)) < 1 - 2**-23,
        role + " duration/clipping",
    )
    loud, peak = measure(x)
    check(
        abs(loud + 14) <= 1
        and peak <= -1
        and abs(loud - entry["integrated_lufs"]) < 0.15
        and abs(peak - entry["true_peak_dbtp"]) < 0.15,
        role + " R128",
    )
    freq = np.fft.rfftfreq(len(x), 1 / RATE)
    power = (abs(np.fft.rfft(x, axis=0)) ** 2).sum(axis=1)
    power /= power.sum()
    low = power[freq < 100].sum()
    if role == "sub_weight":
        check(
            entry["phase_correlation"] == 1 and power[(freq >= 20) & (freq < 80)].sum() > 0.95,
            "Sub band/phase",
        )
    else:
        check(
            low < 0.01 and power[freq < 80].sum() < 0.002,
            role + " excessive sub content",
        )
    if role.startswith("onset"):
        check(
            attack(x) <= 5
            and abs(attack(x) - entry["attack_ms"]) < 0.01
            and np.argmax(abs(x[:, 0])) <= RATE * 0.005,
            role + " slow transient",
        )
    if role == "loop_bed":
        check(
            entry["seamless_loop"] is True
            and entry["loop_start_sample"] == 0
            and entry["loop_end_sample"] == len(x)
            and entry["xfade_ms"] >= 250
            and abs(x[0] - x[-1]).max() <= 2**-22
            and abs(x[0]).max() < 1e-4,
            "Loop seam",
        )
        check_body(x, fire)
    print(f"{role:15} {loud:5.1f} LUFS  {peak:5.1f} dBTP  below 100 Hz {low:.4%}")
    return x


def main():
    folder, out, doc = load(True)
    check(
        not any(p.suffix.lower() in [".mp3", ".ogg"] for p in Path("assets").rglob("*")),
        "Lossy audio",
    )
    check(
        doc["sample_rate_hz"] == RATE
        and doc["bit_depth"] == 24
        and doc["loudness_standard"] == "EBU_R128"
        and doc["target_lufs"] == -14
        and doc["true_peak_dbtp"] == -1
        and doc["rtpc_defaults"] == RTPC,
        "Audio contract",
    )
    stems = doc["stems"]
    hits = stems["onset"]
    fire = doc["spell_id"] == "01_fire"
    title = "Pyromancy" if fire else "Arcane Rift"
    wind = doc["spell_id"] == "02_wind_smoke"
    water = doc["spell_id"] == "03_water_refraction"
    if water:
        title = "Hydromancy"
        check(len(hits) == 4, "Four splash variants required")
        for role, duration in [
            ("sub_weight", 0.80),
            ("loop_bed", 2.40),
            ("tail_decay", 1.35),
            ("accent_whoosh", 0.35),
        ]:
            check(abs(stems[role]["duration_sec"] - duration) < 0.001, role + " duration")
        check(
            all(abs(hit["duration_sec"] - 0.42) < 0.001 for hit in hits),
            "Splash duration",
        )
    if wind:
        title = "Aeromancy"
        check(len(hits) == 4, "Four cleave variants required")
        for role, duration in [
            ("sub_weight", 0.75),
            ("loop_bed", 2.40),
            ("tail_decay", 1.30),
            ("accent_whoosh", 0.35),
        ]:
            check(abs(stems[role]["duration_sec"] - duration) < 0.001, role + " duration")
        check(
            all(abs(hit["duration_sec"] - 0.40) < 0.001 for hit in hits),
            "Cleave duration",
        )
    if fire:
        check(len(hits) == 4, "Four ignition variants required")
        check(abs(stems["sub_weight"]["duration_sec"] - 0.90) < 0.001, "Furnace duration")
    check(
        len(hits) in (3, 4) and len({h["sha256"] for h in hits}) == len(hits),
        "Round robin variants",
    )
    entries = {f"onset_{i:02}": v for i, v in enumerate(hits, 1)}
    entries.update(
        {k: stems[k] for k in ("sub_weight", "loop_bed", "accent_whoosh", "tail_decay")}
    )
    check(
        {p.name for p in folder.glob("*.wav")} == {k + ".wav" for k in entries},
        "Unindexed/missing WAVs",
    )
    plt.style.use("dark_background")
    fig, axes = plt.subplots(
        len(entries), 2, figsize=(12, 1.85 * len(entries)), layout="constrained"
    )
    fig.suptitle(
        f"{title.upper()}     /     48 kHz    •    24-bit PCM     /     Waveform and spectrum"
    )
    for (role, entry), (wave, spec) in zip(entries.items(), axes):
        check(entry["file"] == role + ".wav", role + " filename")
        x = verify(folder / entry["file"], entry, fire or wind or water)
        if role == "loop_bed":
            sustain, ax = plt.subplots(figsize=(10, 3.6), layout="constrained")
            for band, levels in loop_levels(x).items():
                t = np.arange(len(levels) + 1) * 0.025
                # Plot the window centered on zero and repeat it at the wrap.
                wrapped = np.roll(levels, 2)
                ax.plot(t, np.r_[wrapped, wrapped[0]], label=band, lw=1.6)
            ax.set(
                xlim=(0, 2.4),
                ylim=(-40, -16),
                ylabel="RMS level (dBFS)",
                xlabel="Loop time (s)",
                title=f"{title}    /    Sustain through the splice    •    100 ms windows",
            )
            ax.grid(alpha=0.15)
            ax.legend(ncol=4, loc="lower center", fontsize=9)
            sustain.savefig(out / "loop_continuity.png", dpi=130)
            plt.close(sustain)
        t = np.arange(len(x)) / RATE
        wave.plot(t, x, linewidth=0.45, alpha=0.78)
        wave.set_title(
            f"{role}     {entry['integrated_lufs']} LUFS    {entry['true_peak_dbtp']} dBTP",
            fontsize=10,
        )
        wave.set(xlim=(0, t[-1]), ylim=(-1, 1))
        f, t, z = signal.stft(x.mean(axis=1), RATE, nperseg=3072, noverlap=2880)
        spec.pcolormesh(
            t,
            f,
            20 * np.log10(abs(z) + 1e-8),
            vmin=-85,
            vmax=-10,
            cmap="magma",
            shading="auto",
        )
        spec.set(yscale="log", ylim=(20, 20000), ylabel="Hz")
        spec.axhline(100, lw=0.8, ls="--", color="cyan")
    fig.savefig(out / "audio.png", dpi=110)
    print("PASS audio")


if __name__ == "__main__":
    main()
