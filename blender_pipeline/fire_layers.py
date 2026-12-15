"""Convert the line integral of Cycles flame into the thermal atlas channels."""

import cv2
import numpy as np
from gen_blackbody_lut import thermal_ramp
from rift_layers import plate, smooth

# A 10.9 target keeps the narrow rim close to 11 after BC6H quantization.
PEAK = {"fire_plume": 13.8, "fire_burst": 15.7, "fire_embers": 10.9}


def burst_coordinates(frame):
    # Apply the same curling flow to all camera passes before optical
    # flow estimation. Shearing perpendicular to each wave preserves projected area.
    y, x = np.indices((504, 504), dtype="f")
    seconds = (frame - 1) / 30
    k = 0.34 + 0.38 * smooth(seconds / 0.3)
    for dx, dy, scale, speed, amount in [
        (0.6, 0.8, 47, -1.9, 21),
        (-0.8, 0.6, 27, 2.9, 15),
        (0.28, -0.96, 18, 3.4, 11),
        (0.96, 0.28, 12, 3.1, 6),
        (0, 1, 8, -4.3, 4),
        (0.8, -0.6, 5, -5.2, 2.3),
    ]:
        phase = (x * dx + y * dy) / scale + speed * seconds
        distance = k * amount * np.sin(phase)
        x -= distance * dy
        y += distance * dx
    # Sample the 432 px crop directly, leaving room for the outer eddies.
    x = 36 + (x + 0.5) * 432 / 504 - 0.5
    y = 36 + (y + 0.5) * 432 / 504 - 0.5
    return x, y


class FireLayers:
    def __init__(self, name, size):
        self.burst = name == "fire_burst"
        # The finer grid resolves a thinner emitting shell. Keep a common
        # ignition white point without adapting exposure from frame to frame.
        self.hero = size == 504
        self.burst_white = 2.88 if self.hero else 4.05
        self.lut = thermal_ramp()
        # The last four inner pixels remain clear even at bilinear boundaries.
        x = abs((np.arange(size, dtype="f") + 0.5) * 2 / size - 1)
        radius = np.add.outer(x**3, x**3) ** (1 / 3)
        self.margin = smooth((1 - 8 / size - radius) / 0.19)

    def compose(self, passes, frame):
        alpha, light, emission = plate(passes)
        if self.burst and self.hero:
            x, y = burst_coordinates(frame)

            def frame_pass(data):
                return cv2.remap(data, x, y, cv2.INTER_LINEAR)

            alpha, light, emission = map(frame_pass, (alpha, light, emission))
        t = frame - 1
        energy = emission[..., 0]
        # Cycles already integrates extinction. Add a short hot flash to the
        # burst at ignition, then let the same fuel cool into orange-red coals.
        if self.burst:
            flash = 1 - smooth((t - 4) / 15)
            heat = (0.56 + 0.44 * flash) * (energy / self.burst_white) ** (2.85 - 1.10 * flash)
            if self.hero:
                # The crossing jets keep feeding the centre. Cool through
                # the release cue, then leave only soot after frame 50.
                heat *= (1 - 0.86 * smooth((t - 9) / 18)) * (1 - smooth((t - 38) / 12))
            fade = 1 - smooth((t - 30) / 33)
        else:
            heat = 0.60 * (energy / 4.47) ** 3.0
            fade = 1.0
        # The heat coordinate is linear in kelvin. Keep the radiance lookup
        # separate so shading can recolour the material without undoing AgX.
        heat = heat.clip(0, 1)
        u = heat * 255
        k = np.minimum(u.astype(np.int32), 254)
        blend = (u - k)[..., None].astype("f")
        fire = self.lut[k] * (1 - blend) + self.lut[k + 1] * blend
        opacity = self.margin * fade
        a = alpha * opacity
        return a, light * opacity[..., None], fire * a[..., None], heat * opacity


def haze(height):
    # Differentiate in normalized coordinates. Rows increase downward, hence
    # positive dH/drow for the tangent normal's OpenGL +Y component.
    h = cv2.GaussianBlur(np.pad(height, 8, mode="wrap"), (15, 15), len(height) / 420)[
        8:-8, 8:-8
    ]
    dx = np.roll(h, 1, axis=1) - np.roll(h, -1, axis=1)
    dy = np.roll(h, -1, axis=0) - np.roll(h, 1, axis=0)
    xy = np.dstack((dx, dy)) * len(h) * 0.014
    return 0.5 + 0.5 * xy / np.sqrt(1 + (xy**2).sum(axis=2, keepdims=True))
