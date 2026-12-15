"""Composite the cold, trailing smoke behind the Cycles plasma in linear light."""

from collections import deque
import numpy as np

DIRECTIONS = ("Right", "Left", "Top", "Bottom", "Back", "Front")
# Camera-axis rotations permute only the four in-plane lights.
ROTATED = {1: (3, 2, 0, 1, 4, 5), -1: (2, 3, 1, 0, 4, 5), 2: (1, 0, 3, 2, 4, 5)}


def plate(passes):
    alpha = passes["Combined"][..., 3].clip(0, 1)
    light = np.stack(
        [passes["Combined_" + d][..., :3].mean(axis=2) for d in DIRECTIONS], axis=2
    )
    return alpha, light, passes["Emission"].clip(min=0)


def smooth(x):
    t = np.clip(x, 0, 1)
    return t * t * (3 - 2 * t)


class RiftLayers:
    def __init__(self, size):
        self.hero = size == 512 - 2 * 4  # Inner size after the four-pixel gutters.
        self.history = deque(maxlen=7)
        self.offset = round(size * 0.165), round(size * 0.159)
        # The guard fades only the outermost pixels. Never repeat across a tile.
        edge = np.minimum(np.arange(size), np.arange(size)[::-1])
        distance = np.minimum.outer(edge, edge).astype("f")
        self.guard = smooth((distance - 4) / (size * 0.08))
        r = abs((np.arange(size, dtype="f") + 0.5) * 2 / size - 1)
        self.feather = smooth((1 - np.add.outer(r**3.3, r**3.3) ** (1 / 3.3)) / 0.31)

    def compose(self, passes, frame):
        alpha, light, hdr = plate(passes)
        if self.hero:
            # Keep the hot slit single. Delayed light and opacity from four cooler
            # eddies extend the shoulders without duplicating the emissive core.
            self.history.appendleft(np.dstack((light, alpha)))
            if len(self.history) == 7:
                weight = (
                    0.50 * self.feather * smooth((frame - 7) / 12) * smooth((53 - frame) / 17)
                )
                dx, dy = self.offset
                for sx, sy, delay in [(-1, -1, 0), (-1, 1, 4), (1, -1, 2), (1, 1, 6)]:
                    turn = sx if sx == sy else 2
                    smoke = np.rot90(self.history[delay], turn)
                    x, y = dx * sx, dy * sy
                    shifted = np.roll(smoke, (y, x), axis=(0, 1))
                    if y > 0:
                        shifted[:y] = 0
                    else:
                        shifted[y:] = 0
                    if x > 0:
                        shifted[:, :x] = 0
                    else:
                        shifted[:, x:] = 0
                    transmission = (1 - alpha) * weight
                    light += shifted[..., ROTATED[turn]] * transmission[..., None]
                    alpha += shifted[..., 6] * transmission
        fade = self.guard * smooth((64 - frame) / 19)
        return alpha * fade, light * fade[..., None], hdr * fade[..., None]
