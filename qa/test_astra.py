"""Negative checks for the shipped assets. Never edit the live asset tree."""

import hashlib
import json
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
import unittest
import numpy as np
import soundfile as sf
from verify_assets import decode, illumination, check_leaf, check_matte
from verify_assets import check_periodic, check_water_normals, check_droplets
from verify_audio import verify, check_body
from gate import verified

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "audio_pipeline"))
from build_konsole_summon_audio import HP, RATE
from build_wind_audio import pressure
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

    def test_light_order(self):
        alpha = np.ones((24, 64, 64), dtype="f")
        lights = np.zeros((*alpha.shape, 6), dtype="f")
        lights[..., 4] = 0.12
        lights[..., 5] = 0.015
        for name in ("spark_embers", "rift_vortex"):
            with (
                self.subTest(name=name),
                self.assertRaisesRegex(ValueError, "front/back"),
            ):
                illumination(name, lights, alpha)

    def test_filter_response(self):
        _, response = sosfreqz(HP, worN=[25, 50, 100], fs=RATE)
        db = 20 * np.log10(abs(response))
        self.assertAlmostEqual(db[2], -3.01, places=2)
        self.assertAlmostEqual(db[1] - db[0], 24, delta=0.15)

    def test_wrap_dropout(self):
        x, _ = sf.read(ROOT / "audio/loop_bed.wav")
        # A silent intro and outro join perfectly, but pulse at slow cursor speeds.
        x[: RATE // 4] = 0
        x[-RATE // 4 :] = 0
        with self.assertRaisesRegex(ValueError, "Loop dropout"):
            check_body(x)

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


class Aeromancy(unittest.TestCase):
    def test_detached_mote(self):
        a = np.zeros((1, 64, 64), "f")
        a[:, 8:56, 26:34] = 1
        check_leaf(a)
        a[:, 5, 6] = 1
        with self.assertRaisesRegex(ValueError, "Detached"):
            check_leaf(a)

    def test_dark_wisp(self):
        a = np.full((8, 8), 0.07, "f")
        silver = np.array([0.43, 0.54, 0.67], "f") * a[..., None]
        check_matte(a, silver)
        with self.assertRaisesRegex(ValueError, "Dark wind matte"):
            check_matte(a, silver * a[..., None])

    def test_pressure_wave(self):
        wave = pressure().ravel()
        self.assertEqual(len(wave), round(0.75 * RATE))

        def hz(x):
            return np.argmax(abs(np.fft.rfft(x * np.hanning(len(x)), n=RATE)))

        self.assertGreater(hz(wave[:3840]), 52)
        self.assertAlmostEqual(hz(wave[-9600:]), 30, delta=2)
        self.assertTrue(np.array_equal(wave, pressure().ravel()))
        master, rate = sf.read("assets/02_wind_smoke/audio/sub_weight.wav")
        self.assertEqual(rate, RATE)
        self.assertEqual(master.shape, wave.shape)
        self.assertGreater(np.corrcoef(wave, master)[0, 1], 0.9999)

    def test_slipstream_direction(self):
        from fire_layers import haze

        angle = np.arange(512) * 2 * np.pi / 512
        height = np.sin(angle)[None, :] + 4 * np.sin(angle[:, None] * 3)
        xy = haze(height.astype("f")) * 2 - 1
        self.assertLess(xy[0, 0, 0], 0)
        self.assertGreater(xy[0, 0, 1], 0)
        self.assertGreater(xy[..., 1].std(), xy[..., 0].std() * 2)


class Hydromancy(unittest.TestCase):
    def test_abrupt_pool_cutoff(self):
        from verify_assets import check_splash_decay

        with self.assertRaisesRegex(ValueError, "Abrupt splash"):
            check_splash_decay([80.0] * 45 + [10.0] * 12 + [0.0] * 7)

    def test_frozen_and_inverted_normals(self):
        rng = np.random.default_rng(4501)
        xy = rng.uniform(-0.6, 0.6, (4, 32, 32, 2))
        a = np.ones(xy.shape[:-1])
        x, y = xy.transpose(3, 0, 1, 2)
        light = np.stack((x, -x, y, -y), axis=-1) * 0.5 + 0.5
        check_water_normals(xy, a, light)
        with self.assertRaisesRegex(ValueError, "Reversed tangent"):
            check_water_normals(xy * [1, -1], a, light)
        with self.assertRaisesRegex(ValueError, "Frozen"):
            check_water_normals(np.repeat(xy[:1], 4, axis=0), a, light)

    def test_foam_seam(self):
        field = np.random.default_rng(4501).normal(0.4, 0.03, (128, 128))
        check_periodic(field)
        field[-1] = 1
        with self.assertRaisesRegex(ValueError, "seam"):
            check_periodic(field)

    def test_droplet_satellite(self):
        a = np.zeros((16, 32, 32))
        a[:, 8:24, 8:24] = 0.9
        check_droplets(a)
        a[10, 2, 4] = 0.51
        with self.assertRaisesRegex(ValueError, "Detached"):
            check_droplets(a)

    def test_hydrostatic_plunge(self):
        from build_water_audio import plunge

        x = plunge().ravel()
        master, rate = sf.read("assets/03_water_refraction/audio/sub_weight.wav")
        self.assertEqual(rate, RATE)
        self.assertEqual(len(x), round(0.8 * RATE))
        self.assertGreater(np.corrcoef(x, master)[0, 1], 0.9999)
        for section, target in [(x[:3360], 61), (x[-9600:], 32)]:
            spectrum = np.fft.rfft(section * np.hanning(len(section)), n=RATE)
            self.assertAlmostEqual(np.argmax(abs(spectrum)), target, delta=2)

    def test_brook_dropout(self):
        x, _ = sf.read("assets/03_water_refraction/audio/loop_bed.wav")
        x[: RATE // 8] *= 0.61
        with self.assertRaisesRegex(ValueError, "Loop dropout"):
            check_body(x, True)


if __name__ == "__main__":
    unittest.main()
