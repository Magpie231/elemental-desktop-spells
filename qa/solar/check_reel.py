#!/usr/bin/env python3
"""Verify the review files, including PQ highlights after 10-bit encoding."""

import argparse
import json
import os
import subprocess as sp
import tempfile
from fractions import Fraction
from pathlib import Path

import numpy as np


def ffmpeg(*args, data=None):
    return sp.check_output(["ffmpeg", "-v", "error", "-nostdin", *args], input=data)


def probe(path, frames, rate, audio=True, hdr=False):
    cmd = ["ffprobe", "-v", "error", "-of", "json", "-count_packets", "-show_format", "-show_streams", path]
    info = json.loads(sp.check_output(cmd))
    video, *rest = info["streams"]
    assert int(video["nb_read_packets"]) == frames and Fraction(video["avg_frame_rate"]) == rate
    duration = frames / rate
    if path.suffix == ".webm":
        assert video["codec_name"] == "vp9"
        assert {k.lower(): v for k, v in video["tags"].items()}["alpha_mode"] == "1"
        assert abs(float(info["format"]["duration"]) - duration) <= 1 / rate
    else:
        assert abs(float(video["duration"]) - duration) < 0.001
    assert video["color_range"] == "tv"
    assert video["color_space"] == ("bt2020nc" if hdr else "bt709")
    assert video["color_primaries"] == ("bt2020" if hdr else "bt709")
    assert video["color_transfer"] == ("smpte2084" if hdr else "bt709")
    assert video["pix_fmt"] == ("yuv420p10le" if hdr else "yuv420p")
    if audio:
        assert len(rest) == 1 and int(rest[0]["sample_rate"]) == 48000 and int(rest[0]["channels"]) == 2
        pcm = np.frombuffer(ffmpeg("-i", path, "-vn", "-f", "f32le", "-"), dtype="<f4")
        assert abs(len(pcm) / 96000 - duration) <= 1024 / 48000
        assert np.isfinite(pcm).all() and 0.25 < np.max(np.abs(pcm)) < 1
    else:
        assert not rest
    w, h = video["width"], video["height"]
    print(f"{path.name}   {w}×{h}   {frames} frames   {rate} Hz   {duration:.2f} s")
    return w, h


def overlay(player, path):
    w, h = probe(path, 1545, 60)
    print("VP9 alpha versus straight RGBA8      MAE     p99     area > 128")
    for spell, frame, offset in [
        ("fire", 201, 0),
        ("fire", 229, 0),
        ("water", 115, 390),
        ("wind", 133, 660),
        ("konsole", 135, 930),
        ("confluence", 184, 1200),
    ]:
        cmd = [
            player,
            "--renderer",
            "solar",
            "--solver",
            "gpu",
            "--volume",
            "auto",
            "--grid",
            "1280",
            "--width",
            str(w),
            "--seed",
            "4301",
            "--spirits",
            "on",
            "--spell",
            spell,
            "--transparent",
            "--frame",
            str(frame),
        ]
        if spell == "fire":
            cmd.append("--ceremony")
        reference = np.frombuffer(sp.check_output(cmd), np.uint8).reshape(h, w, 4)[:, :, 3]
        # FFmpeg's native VP9 decoder can ignore the auxiliary alpha plane.
        raw = ffmpeg(
            "-ss",
            str((offset + frame - 0.2) / 60),
            "-c:v",
            "libvpx-vp9",
            "-i",
            path,
            "-frames:v",
            "1",
            "-vf",
            "alphaextract",
            "-f",
            "rawvideo",
            "-",
        )
        actual = np.frombuffer(raw, np.uint8).reshape(h, w)
        delta = np.abs(reference.astype(np.int16) - actual)
        ref_area, area = np.mean(reference > 128), np.mean(actual > 128)
        print(
            f"{spell:12} {frame:3}                  {delta.mean():6.3f}   "
            f"{np.quantile(delta, 0.99):5.1f}    {ref_area:.2%} → {area:.2%}",
            flush=True,
        )
        assert delta.mean() < 2.0 and abs(ref_area - area) < 0.01


def spirits(path):
    assert probe(path, 720, 60, audio=False) == (1920, 800)
    # Exclude the labels and divider. Outside the two Pyre apparitions and
    # the Gale wake, matching pixels should differ only by codec noise.
    data = ffmpeg("-i", path, "-vf", "crop=1920:720:0:80,scale=384:144,format=gray", "-f", "rawvideo", "-")
    pair = np.frombuffer(data, np.uint8).reshape(720, 144, 384)
    delta = np.abs(pair[:, :, 2:190].astype(np.int16) - pair[:, :, 194:-2])
    q = np.quantile(delta, 0.99, axis=(1, 2))
    quiet = q[[0, 205, 380, 384, 719]]
    visible = q[[105, 294, 482, 512]]
    print("Paired luma differences at p99, quiet", quiet, "visible", visible)
    assert quiet.max() < 10 and visible.min() > 30
    # Gale leaves transported smoke after the last hood has dissolved.
    # Track its decline from the peak through the wake to clear air.
    print("Gale luma differences at p99, figure → wake → clear", q[[512, 599, 719]])
    assert q[512] > q[599] > 10 > q[719]


def calibration():
    # BT.2100 PQ. Test 10-bit legal-range luma codes, even for signals above
    # SDR white. This catches clamped intermediates and wrong scRGB scaling.
    nits = np.array([0, 1, 10, 80, 203, 400, 800, 1000], dtype="f8")
    m = (nits / 10000) ** (2610 / 16384)
    signal = ((3424 / 4096 + (2413 / 128) * m) / (1 + (2392 / 128) * m)) ** (2523 / 32)
    expected = np.rint(64 + 876 * signal)
    colors = np.repeat(nits / 80, 64).astype("<f4")
    frame = np.tile(colors, (3, 128, 1))
    vf = (
        "zscale=matrixin=gbr:rangein=full:primariesin=709:transferin=linear:npl=80:"
        "primaries=2020:matrix=2020_ncl:transfer=smpte2084:range=limited:dither=error_diffusion,format=yuv420p10le"
    )
    with tempfile.TemporaryDirectory() as tmp:
        file = Path(tmp) / "ramp.mp4"
        ffmpeg(
            "-f",
            "rawvideo",
            "-pixel_format",
            "gbrpf32le",
            "-s",
            "512x128",
            "-i",
            "-",
            "-vf",
            vf,
            "-c:v",
            "libx265",
            "-preset",
            "fast",
            "-crf",
            "12",
            "-x265-params",
            "pools=2:log-level=error:hdr10-opt=1",
            file,
            data=frame.tobytes(),
        )
        result = ffmpeg("-i", file, "-frames:v", "1", "-pix_fmt", "yuv420p10le", "-f", "rawvideo", "-")
    y = np.frombuffer(result, dtype="<u2", count=128 * 512).reshape(128, 8, 64)
    actual = np.median(y[8:-8, :, 8:-8], axis=(0, 2))
    print("PQ nits    ", nits.astype(int))
    print("expected Y ", expected.astype(int))
    print("decoded Y  ", actual.astype(int))
    assert np.max(np.abs(expected - actual)) <= 2


def luma(raw, w, h):
    g, b, r = np.frombuffer(raw, dtype="<f4").reshape(3, h, w)
    return (g * 0.7152 + b * 0.0722 + r * 0.2126) * 80


def grade(player, file, w, h):
    to_linear = (
        "zscale=matrixin=2020_ncl:rangein=limited:transferin=smpte2084:primariesin=2020:"
        "transfer=linear:primaries=709:range=full:matrix=gbr:npl=80,format=gbrpf32le"
    )
    print("PQ round-trip in nits   mean src   out    p99.9 src   out    MAE")
    for spell, frame, offset in [
        ("fire", 201, 0),
        ("fire", 216, 0),
        ("water", 116, 390),
        ("wind", 131, 660),
        ("konsole", 133, 930),
        ("confluence", 184, 1200),
    ]:
        cmd = [
            player,
            "--renderer",
            "solar",
            "--solver",
            "gpu",
            "--volume",
            "ultra",
            "--spirits",
            "on",
            "--spell",
            spell,
            "--grid",
            "1280",
            "--width",
            str(w),
            "--scrgb",
            "--planar",
            "--stage",
            "--frame",
            str(frame),
        ]
        if spell == "fire":
            cmd.append("--ceremony")
        source = luma(sp.check_output(cmd), w, h)
        # Decode a half-second of pre-roll. A direct demuxer seek just
        # before an HEVC random access point can skip the leading B frames
        # (including Rift 133) and return a later intra frame instead.
        decoded = luma(
            ffmpeg(
                "-ss",
                str((offset + frame - 0.25) / 60 - 0.5),
                "-i",
                file,
                "-frames:v",
                "1",
                "-vf",
                "trim=start=0.5," + to_linear,
                "-f",
                "rawvideo",
                "-",
            ),
            w,
            h,
        )
        ref = np.quantile(source, 0.999)
        got = np.quantile(decoded, 0.999)
        err = np.abs(source - decoded).mean()
        print(
            f"{spell:11} {frame:4}     {source.mean():8.2f} {decoded.mean():7.2f}   {ref:8.2f} {got:8.2f} {err:7.2f}",
            flush=True,
        )
        assert abs(got / ref - 1) < 0.1 and err < 0.1 * source.mean()
        if spell == "fire":
            assert got > 500


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("player", type=Path)
    parser.add_argument("directory", type=Path)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--hdr-only", action="store_true")
    modes.add_argument("--alpha-only", action="store_true")
    opts = parser.parse_args()
    os.environ.setdefault("OMP_NUM_THREADS", "8")
    if not opts.hdr_only:
        overlay(opts.player.resolve(), opts.directory / "Solar-Overlay.webm")
    if opts.alpha_only:
        raise SystemExit
    calibration()
    hdr = opts.directory / "Solar-HDR.mp4"
    size = probe(hdr, 1545, 60, hdr=True)
    if not opts.hdr_only:
        assert probe(opts.directory / "Solar-Showcase.mp4", 1545, 60) == size
        assert probe(opts.directory / "Solar-Pyre-120.mp4", 780, 120) == size
        assert probe(opts.directory / "Solar-Comparison.mp4", 1425, 60, audio=False) == (3840, 1200)
        spirits(opts.directory / "Solar-Spirits.mp4")
    grade(opts.player.resolve(), hdr, *size)
