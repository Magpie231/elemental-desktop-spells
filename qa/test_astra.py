"""Negative checks for the shipped preview. Never edit the live asset tree."""

import hashlib
import json
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
import unittest
import numpy as np
import soundfile as sf
from verify_assets import decode
from verify_audio import verify
from gate import verified

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "audio_pipeline"))
from build_konsole_summon_audio import HP, RATE
from scipy.signal import sosfreqz

ROOT = Path("assets/00_konsole_summon")


class StageOne(unittest.TestCase):
    def test_texture_corruption(self):
        path = ROOT / "spark_embers_mv.ktx2"
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            verified(path, "0" * 64)
        data = path.read_bytes()
        size = struct.unpack_from("<I", data, 20)[0]
        for index in [0, 12, 20, 40, 80]:
            broken = bytearray(data)
            broken[index] ^= 1
            with self.subTest(offset=index), self.assertRaises(ValueError):
                decode(bytes(broken), 5, size)

    def test_filter_response(self):
        _, response = sosfreqz(HP, worN=[25, 50, 100], fs=RATE)
        db = 20 * np.log10(abs(response))
        self.assertAlmostEqual(db[2], -3.01, places=2)
        self.assertAlmostEqual(db[1] - db[0], 24, delta=0.15)

    def test_rehashed_loop_click(self):
        folder = ROOT / "audio"
        entry = json.loads((folder / "audio_manifest.json").read_text())["stems"]["loop_bed"]
        x, sr = sf.read(folder / entry["file"])
        x[-1] = 0.15
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / entry["file"]
            sf.write(path, x, sr, subtype="PCM_24")
            entry["sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
            with self.assertRaisesRegex(ValueError, "Loop seam"):
                verify(path, entry)


if __name__ == "__main__":
    unittest.main()
