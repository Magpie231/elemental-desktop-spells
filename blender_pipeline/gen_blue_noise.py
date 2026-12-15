"""Periodic void-and-cluster ranking on the 256² torus."""

import argparse
from pathlib import Path
import numpy as np
from textures import write


def generate(seed):
    n = 256
    count = n * n // 10
    pixels = np.zeros((n, n), bool)
    pixels.flat[np.random.default_rng(seed).choice(n * n, count, replace=False)] = True
    r = np.arange(-9, 10)
    kernel = np.exp(-(r[:, None] ** 2 + r[None, :] ** 2) / (2 * 1.5**2))
    energy = np.zeros_like(pixels, float)

    def change(index, sign):
        y, x = divmod(index, n)
        energy[np.ix_((y + r) % n, (x + r) % n)] += sign * kernel
        pixels.flat[index] = sign > 0

    def cluster():
        return np.where(pixels, energy, -np.inf).argmax()

    def void():
        return np.where(pixels, np.inf, energy).argmin()

    for idx in np.flatnonzero(pixels):
        change(idx, 1)
    while True:
        a = cluster()
        change(a, -1)
        b = void()
        change(b, 1)
        if a == b:
            break
    ranks = np.empty_like(pixels, np.int32)
    saved = pixels.copy(), energy.copy()
    for rank in reversed(range(count)):
        a = cluster()
        ranks.flat[a] = rank
        change(a, -1)
    pixels, energy = saved
    for rank in range(count, n * n // 2):
        a = void()
        ranks.flat[a] = rank
        change(a, 1)
    pixels = ~pixels
    energy = kernel.sum() - energy
    for rank in range(n * n // 2, n * n):
        a = cluster()
        ranks.flat[a] = rank
        change(a, -1)
    return (ranks // 256).astype("u1")


def verify(img):
    f = np.fft.fftfreq(256)
    radius = np.hypot(f[:, None], f)
    if not np.all(np.bincount(img.ravel(), minlength=256) == 256):
        raise ValueError("Unequal blue noise ranks")
    for level in [32, 128, 224]:
        power = abs(np.fft.fft2(img < level)) ** 2
        ratio = power[(radius > 0) & (radius < 0.08)].mean() / power[radius > 0.4].mean()
        if ratio > 0.12:
            raise ValueError(f"Excess low-frequency noise at {level}: {ratio}")
        print("Blue noise low/high spectral energy", level, ratio)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--seed", type=int, default=4201)
    args = parser.parse_args()
    noise = generate(args.seed)
    verify(noise)
    write(Path("assets/common/blue_noise_256.ktx2"), noise)
