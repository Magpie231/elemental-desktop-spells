"""Condensation and silver scattering from the six Cycles light passes."""

import cv2
import numpy as np
from rift_layers import plate, smooth

PEAK = {"wind_slash": 7.25, "smoke_ribbon": 3.4, "wind_debris": 2.9}


class WindLayers:
    def __init__(self, name, size):
        self.slash = name == "wind_slash"
        axis = abs((np.arange(size, dtype="f") + 0.5) * 2 / size - 1)
        r = np.add.outer(axis**3, axis**3) ** (1 / 3)
        self.edge = smooth((1 - 8 / size - r) / 0.19)
        if self.slash:
            y, x = np.indices((size, size), dtype="f")
            x, y = (x + 0.5) * 2 / size - 1, (y + 0.5) * 2 / size - 1
            self.radius = np.hypot(x, y)
            self.angle = np.arctan2(y, x)
            self.guard = smooth((1 - 8 / size - np.maximum(abs(x), abs(y))) / 0.11)
        self.sigma = size / 215

    def falloff(self, frame):
        if not self.slash or frame <= 30:
            return self.edge
        # Fade across the radius of the wake. Unequal lobes rotate as
        # the gas rolls off the trailing edge and disperses.
        phase = (frame - 28) / 30
        theta = self.angle + 0.35 * self.radius**2
        reach = (
            1.045
            + 0.071 * np.sin(3 * theta + phase * 1.5)
            + 0.038 * np.cos(5 * theta - phase * 1.8)
            + 0.022 * np.sin(9 * theta + phase * 3.1)
        )
        wake = self.guard * smooth((reach - self.radius) / 0.265)
        mix = float(smooth((frame - 30) / 11))
        return self.edge * (1 - mix) + wake * mix

    def roll(self, frame, alpha, light, emission):
        """Advect the projected passes through alternating wake vortices."""
        size = len(alpha)
        y, x = np.indices(alpha.shape, dtype="f")
        x = (x + 0.5) / size - 0.5
        y = (y + 0.5) / size - 0.5
        vortices = (
            [
                (-0.19, 0.27, 0.14, 12, 5.8),
                (0.03, 0.16, 0.16, 10, -6.2),
                (0.076, -0.08, 0.14, 16, 5.8),
                (-0.09, -0.29, 0.16, 15, -5.4),
                (-0.24, 0.05, 0.15, 24, 5.1),
            ]
            if self.slash
            else [
                (-0.31, -0.04, 0.17, 1, -4.7),
                (-0.13, 0.19, 0.19, 6, 5.5),
                (0.07, -0.06, 0.17, 11, -5.9),
                (0.22, -0.24, 0.15, 14, 5.6),
                (0.30, 0.06, 0.14, 17, -5.1),
                (0.04, 0.26, 0.11, 21, -4.9),
            ]
        )
        for cx, cy, radius, start, spin in vortices:
            age = smooth((frame - start) / 31)
            dx = x - cx + (0.115 if self.slash else -0.075) * age
            dy = y - cy + 0.09 * age
            angle = 0.66 * spin * age * np.exp(-(dx * dx + dy * dy) / (0.68 * radius * radius))
            c, s = np.cos(angle) - 1, np.sin(angle)
            x += dx * c - dy * s
            y += dx * s + dy * c
        scale = 0.97 if self.slash else 0.895
        if size == 504:
            # The finer gas grid diffuses less. Expand into the margin
            # after the stroke so the leading tips keep their silhouette.
            expansion = 0.22 if self.slash else 0.20
            scale *= 1 - expansion * float(smooth((frame - 20) / 26))
        x = (x * scale + 0.5) * size - 0.5
        y = (y * scale + 0.5) * size - 0.5

        def sample(a):
            return cv2.remap(a, x, y, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REFLECT_101)

        return sample(alpha), sample(light), sample(emission) if self.slash else emission

    def compose(self, passes, frame):
        a, light, emission = plate(passes)

        # Match the denoising footprint of the six independent passes.
        def blur(x, r=1):
            return cv2.GaussianBlur(x, (0, 0), self.sigma * r)

        a = blur(a)
        light = blur(light, 1.25)
        a, light, emission = self.roll(frame, a, light, emission)
        # The signed difference between the filament and the surrounding
        # column picks out windward folds without tracing the bounding matte.
        ridge = np.maximum(0, a - blur(a, 8))
        grazing = light[..., 2] + light[..., 4] + 0.6 * light[..., 0]
        scatter = (0.24 * a + 0.82 * grazing + 2.8 * ridge)[..., None] * np.array(
            [0.62, 0.87, 1], "f"
        )
        if self.slash:
            scatter = 0.62 * scatter + blur(emission, 0.46)
        envelope = self.falloff(frame) * (1 - smooth((frame - 32) / 32))
        return a * envelope, light * envelope[..., None], scatter * envelope[..., None]
