"""Convert the line integral of Cycles flame into the thermal atlas channels."""

import cv2
import numpy as np
from gen_blackbody_lut import thermal_ramp
from rift_layers import plate, smooth

PEAK = {"fire_plume": 13.8, "fire_burst": 15.7, "fire_embers": 11.0}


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
            # One static crop on all camera passes, before flow estimation.
            # The smaller Hero voxels resolve a more compact shock front.
            def frame_pass(data):
                return cv2.resize(
                    data[36:-36, 36:-36], alpha.shape[::-1], interpolation=cv2.INTER_LINEAR
                )

            alpha, light, emission = map(frame_pass, (alpha, light, emission))
        t = frame - 1
        energy = emission[..., 0]
        # Cycles already integrates extinction. Add a short hot flash to the
        # burst at ignition, then let the same fuel cool into orange-red coals.
        if self.burst:
            flash = 1 - smooth((t - 4) / 15)
            heat = (0.56 + 0.44 * flash) * (energy / self.burst_white) ** (2.85 - 1.10 * flash)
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
