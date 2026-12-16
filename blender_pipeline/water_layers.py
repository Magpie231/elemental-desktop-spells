"""Hydromancy. Filter Cycles radiance and reconstruct the camera tangent frame."""

import cv2
import numpy as np
from scipy.ndimage import gaussian_filter
from rift_layers import plate, smooth

PEAK = {"water_splash": 8.5, "water_stream": 7.25, "water_droplets": 7.75}


def tangent(p):
    # In our fixed orthographic rig the tangent axes are world X and Z.
    # A zero normal in empty pixels maps to neutral displacement.
    n = np.stack((p["Normal.X"], p["Normal.Z"], -p["Normal.Y"]), axis=-1)
    return n / np.maximum(np.linalg.norm(n, axis=-1, keepdims=True), 1e-6)


class WaterLayers:
    def __init__(self, name, size):
        self.drop = name == "water_droplets"
        self.splash = name == "water_splash"
        axis = (np.arange(size, dtype="f") + 0.5) * 2 / size - 1
        self.x, self.y = np.meshgrid(axis, axis)
        self.r = np.hypot(self.x, self.y)
        self.angle = np.arctan2(self.y, self.x)
        self.guard = smooth((1 - 8 / size - np.maximum(abs(self.x), abs(self.y))) / 0.09)

    def spray(self, a, frame):
        # Approximate subpixel mist density from projected liquid coverage.
        # Scatter on a smaller grid to keep the filter width independent of tier.
        cloud = cv2.resize(a, (64, 64), interpolation=cv2.INTER_AREA)
        cloud = cv2.GaussianBlur(cloud, (0, 0), 10, borderType=cv2.BORDER_CONSTANT)
        t = frame / 30
        curl = np.sin(7 * self.angle - 2 * t + 5 * self.r) + 0.5 * np.sin(
            13 * self.angle + 4 * t
        )
        # The first splash originates below center. Keep the aperture with
        # the source until the spray fans out. Suppress polar pinching.
        radius = self.r
        if self.splash:
            radius = np.hypot(self.x, self.y - 0.44 * (1 - smooth(frame / 16)))
            curl *= smooth(self.r / 0.62)
        density = cv2.remap(
            cloud,
            31.5 + 30 * self.x + 2 * curl,
            31.5 + 30 * self.y - 2 * curl,
            cv2.INTER_LINEAR,
            borderMode=cv2.BORDER_REFLECT,
        )
        reach = 1.102 + 0.049 * curl
        if self.splash:
            reach *= 0.53 + 0.47 * smooth(frame / 20)
        mist = 0.128 * (1 - np.exp(-density * 23)) * (1 + 0.26 * curl)
        fade = self.guard * smooth((reach - radius) / 0.30) * (1 - smooth((frame - 34) / 30))
        if self.splash:
            mist *= smooth(frame / 10) * (1 - smooth((frame - 48) / 9))
            # The collapsing sheet reaches the pool before the last ballistic
            # drops land. Dissolve the lamella progressively from the base.
            drain = smooth((frame - 45 + 2 * self.y + curl) / 9)
            fade *= 1 - drain * smooth((self.y + 0.32) / 0.22)
        return mist, fade

    def compose(self, p, frame):
        a, light, e = plate(p)
        n = tangent(p)
        # Restrict the transmitted pass to first-surface Fresnel highlights.
        # Roll off isolated path-tracing fireflies before BC6H quantization.
        grazing = (1 - abs(n[..., 2])).clip(0, 1)
        spec = np.minimum(e[..., 2], a * (0.21 + 7.5 * grazing**2))
        sparkle = (spec - 0.18 * a).clip(0, 3.5)
        key = 0.53 + 0.47 * (0.6 * n[..., 1] - 0.8 * n[..., 0]) ** 2
        hdr = (sparkle * key + 0.045 * a)[..., None] * np.array([0.39, 0.76, 1], "f")
        light = np.minimum(light, a[..., None])
        if self.drop:
            opacity = a * (0.64 + 0.33 * grazing)
            fade = self.guard
        else:
            mist, fade = self.spray(a, frame)
            opacity = a * (0.38 + 0.55 * grazing)
            scatter = mist * (1 - a)
            light += scatter[..., None] * np.array([0.12, 0.12, 0.24, 0.08, 0.18, 0.22], "f")
            opacity += scatter
        xy = 0.5 + 0.455 * n[..., :2] * (smooth(a / 0.7) * fade)[..., None]
        return opacity * fade, light * fade[..., None], hdr * fade[..., None], xy


def surface_maps(fields, seed):
    # Launch localized pressure impulses on a torus. Integrate the damped
    # 2D wave equation with a wrapped five-point stencil for interference.
    height, foam, warp = fields.transpose(2, 0, 1)
    size = len(height)
    y, x = np.indices(height.shape, dtype="f") / size
    wave = np.zeros_like(height)
    velocity = wave.copy()
    rng = np.random.default_rng(seed)
    steps = size // 4
    events = {}
    for j in range(18):
        age = int(rng.uniform(0, 0.82) * steps)
        events.setdefault(age, []).append((rng.random(2), rng.uniform(0.007, 0.018)))
    for i in range(steps):
        for (u, v), radius in events.get(i, ()):
            d2 = ((x - u + 0.5) % 1 - 0.5) ** 2 + ((y - v + 0.5) % 1 - 0.5) ** 2
            wave += (1 - d2 / radius**2) * np.exp(-0.5 * d2 / radius**2)
        padded = np.pad(wave, 1, mode="wrap")
        velocity += 0.34 * cv2.Laplacian(padded, cv2.CV_32F)[1:-1, 1:-1]
        velocity *= 1 - 1.8 / size
        wave += velocity
    h = 0.58 * gaussian_filter(height, size / 440, mode="wrap") + wave
    h = (h - h.min()) / np.ptp(h)
    # Positive row derivative points up in the tangent basis.
    dx, dy = [(np.roll(h, 1, i) - np.roll(h, -1, i)) * size * 0.013 for i in (1, 0)]
    nz = 1 / np.sqrt(1 + dx * dx + dy * dy)
    nx, ny = dx * nz, -dy * nz
    # Trace collimated rays through the crest with Snell's law. Splat
    # refracted power bilinearly onto a periodic receiver below the surface.
    eta = 1 / 1.333
    k = eta * nz - np.sqrt(1 - eta * eta * (1 - nz * nz))
    thickness = 0.58 * h + 0.42 * warp
    travel = k * (0.075 + 0.13 * thickness) / (eta - k * nz)
    u, v = (x + travel * nx) * size, (y - travel * ny) * size
    i, j = np.floor(u).astype(int), np.floor(v).astype(int)
    energy = np.zeros_like(h)
    for a, b in ((0, 0), (0, 1), (1, 0), (1, 1)):
        weight = (1 - abs(u - i - a)) * (1 - abs(v - j - b))
        np.add.at(energy, ((j + b) % size, (i + a) % size), weight)
    caustics = gaussian_filter(energy, size / 600, mode="wrap")
    caustics = np.clip(caustics / np.percentile(caustics, 99.85), 0, 1)
    bubbles = smooth((foam - 0.49) * 5) * smooth((h - 0.42) * 4)
    normal = np.stack((nx, ny), axis=-1) * 0.5 + 0.5
    rgba = np.dstack((caustics, h, bubbles, thickness)).astype("f")
    # Choose a quiet cut on the torus away from steep wave fronts. Both
    # maps must rotate together so caustic energy stays under its crest.
    for axis in (0, 1):
        data = np.dstack((normal, rgba))
        delta = abs(data - np.roll(data, 1, axis)).mean(axis=1 - axis)
        cut = np.argmin((delta / delta.mean(axis=0)).max(axis=1))
        normal = np.roll(normal, -cut, axis)
        rgba = np.roll(rgba, -cut, axis)
    return normal, rgba
