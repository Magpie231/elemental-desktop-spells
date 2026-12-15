"""Regression checks for thermal packing, haze orientation and sustain dynamics."""

from pathlib import Path
import struct
import unittest

import numpy as np
import soundfile as sf

from verify_assets import decode
from verify_audio import check_body
from fire_layers import haze
from build_fire_audio import furnace, RATE

ROOT = Path("assets/01_fire")


class Pyromancy(unittest.TestCase):
    def test_lut_mip_tail(self):
        lut = bytearray((ROOT / "blackbody_lut.ktx2").read_bytes())
        # Each of the last two levels still consumes one whole 4 x 4 BC6H block.
        struct.pack_into("<Q", lut, 80 + 8 * 24 + 8, 8)
        with self.assertRaisesRegex(ValueError, "Level bounds"):
            decode(bytes(lut), 6, (256, 4), 16)

    def test_normal_sign(self):
        u = np.sin(np.arange(512) * np.pi / 256)
        field = haze(np.add.outer(u, u).astype("f"))
        self.assertLess(field[0, 0, 0], 0.5)
        self.assertGreater(field[0, 0, 1], 0.5)

    def test_sustain_drift(self):
        x, _ = sf.read(ROOT / "audio/loop_bed.wav")
        x[: RATE // 3] *= 0.5
        with self.assertRaisesRegex(ValueError, "Loop dropout"):
            check_body(x, fire=True)

    def test_pressure_drop(self):
        x, sr = sf.read(ROOT / "audio/sub_weight.wav")
        reference = furnace().ravel()
        self.assertEqual(sr, RATE)
        self.assertGreater(np.corrcoef(reference, x)[0, 1], 0.9999)

        def pitch(segment):
            return np.argmax(abs(np.fft.rfft(segment * np.hanning(len(segment)), n=RATE)))

        self.assertGreater(pitch(x[:4800]), 55)
        self.assertAlmostEqual(pitch(x[-9600:]), 34, delta=2)


if __name__ == "__main__":
    unittest.main()
