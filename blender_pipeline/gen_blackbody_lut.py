"""Planck spectra integrated against the CIE 1931 observer, linear Rec.709."""

import argparse
from pathlib import Path
import numpy as np
from scipy.interpolate import PchipInterpolator
from textures import write


def thermal_ramp():
    import colour

    cmf = colour.MSDS_CMFS["CIE 1931 2 Degree Standard Observer"]
    kelvin = np.linspace(800, 6500, 256)
    spectra = colour.colorimetry.planck_law(cmf.wavelengths * 1e-9, kelvin).T
    xyz = spectra @ cmf.values
    rgb = xyz @ colour.RGB_COLOURSPACES["ITU-R BT.709"].matrix_XYZ_to_RGB.T
    # Preserve Planckian chromaticities within gamut. Scale their intensity to
    # the spell's linear HDR exposure anchors so glowing coals remain visible.
    rgb = np.maximum(rgb, 0)
    exposure = PchipInterpolator(
        [800, 1100, 1800, 2400, 4200, 5500, 6500], [0, 1.8, 5.5, 10.5, 14, 15.4, 16]
    )(kelvin)
    return (rgb / rgb.max(axis=1, keepdims=True) * exposure[:, None]).astype("f")


def generate(folder):
    ramp = thermal_ramp()
    name = "blackbody_lut.ktx2"
    digest = write(folder / name, np.tile(ramp[None], (4, 1, 1)), 6)
    return dict(
        resolution_px=[256, 4],
        kelvin_range=[800, 6500],
        hdr_peak_radiance=16.0,
        files={"blackbody_lut": name},
        sha256={name: digest},
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--out-dir", type=Path, default=Path("assets/01_fire"))
    print(generate(parser.parse_args().out_dir))
