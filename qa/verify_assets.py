"""Independently decode the committed BC blocks, including the mip tails."""

import os
from pathlib import Path
import struct
import sys
import cv2
import imagecodecs
import numpy as np
from PIL import Image, ImageDraw, ImageFont
import PyOpenColorIO as ocio
from gate import check, load, verified

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "blender_pipeline"))
from gen_blue_noise import verify as noise_spectrum

VK = {0: 9, 4: 139, 5: 141, 6: 143, 7: 145}
FLIP = dict(rlt_a=7, bbf_e=7, emissive_hdr=6, mv=5)
PBR = dict(albedo=7, normal=5, orm=7, emissive_hdr=6, thickness=4)


def decode(data, bc, size, peak=None):
    check(data[:12] == b"\xabKTX 20\xbb\r\n\x1a\n", "KTX2 magic")
    levels = size.bit_length() if bc else 1
    check(
        struct.unpack_from("<9I", data, 12) == (VK[bc], 1, size, size, 0, 0, 1, levels, 0),
        "KTX2 format/dimensions/mips",
    )
    end = len(data)
    for level in range(levels):
        offset, length, raw = struct.unpack_from("<3Q", data, 80 + 24 * level)
        n = size >> level
        expected = ((n + 3) // 4) ** 2 * (8 if bc == 4 else 16) if bc else n * n
        check(
            raw == length == expected and 80 + 24 * levels <= offset <= end - length, "Level bounds"
        )
        end = offset
        payload = data[offset : offset + length]
        if not bc:
            return np.frombuffer(payload, np.uint8).reshape(n, n)
        shape = (max(n, 4),) * 2 + ((bc - 3,) if bc != 4 else ())
        values = imagecodecs.bcn_decode(payload, bc, shape=shape)[:n, :n].astype("f")
        if bc == 6:
            check(
                np.isfinite(values).all() and values.min() >= 0 and values.max() <= peak * 1.01,
                "HDR overshoot",
            )
        else:
            values /= 255
        if level == 0:
            base = values
    if bc == 6:
        check(2 <= peak <= 16 and abs(base.max() - peak) < 0.1, "Degenerate HDR")
    return base


def group(folder, key, info, formats, size):
    check(
        set(info["files"]) == set(formats) and set(info["files"].values()) == set(info["sha256"]),
        "File inventory",
    )
    result = {}
    for kind, bc in formats.items():
        filename = info["files"][kind]
        expected = f"{key}_{kind}.ktx2" if kind != key else f"{key}.ktx2"
        check(filename == expected, "Unexpected map name")
        data = verified(folder / filename, info["sha256"][filename])
        result[kind] = decode(data, bc, size, info.get("hdr_peak_radiance"))
    return result


def agx_processor():
    cfg = ocio.Config.CreateFromFile(
        os.environ.get("OCIO", "/usr/share/blender/datafiles/colormanagement/config.ocio")
    )
    return cfg.getProcessor(
        "Linear Rec.709", "sRGB", "AgX", ocio.TRANSFORM_DIR_FORWARD
    ).getDefaultCPUProcessor()


def sheet(out, filename, tiles, cols, side, labels=None):
    rows = (len(tiles) + cols - 1) // cols
    margin = 24 if labels else 0
    img = Image.new("RGB", (cols * side, rows * (side + margin)), "#10131c")
    draw = ImageDraw.Draw(img)
    for i, data in enumerate(tiles):
        x, y = i % cols * side, i // cols * (side + margin)
        tile = Image.fromarray(np.rint(data.clip(0, 1) * 255).astype("u1"))
        img.paste(tile.resize((side, side), Image.Resampling.LANCZOS), (x, y))
        if labels:
            draw.text(
                (x + 8, y + side + 4), labels[i], font=ImageFont.load_default(size=14), fill="white"
            )
    img.save(out / (filename + ".png"))


def composite(out, name, proc, rgb, alpha, cols):
    # Apply the display transform to straight HDR, then composite in
    # display-linear space to keep the specified diagnostic swatches exact.
    a = alpha[..., None].clip(0, 1)
    color = np.ascontiguousarray(rgb / np.maximum(a, 0.001), dtype="f")
    for frame in color:
        proc.applyRGB(frame)

    def linear(v):
        return np.where(v <= 0.04045, v / 12.92, ((v + 0.055) / 1.055) ** 2.4)

    fg = linear(color.clip(0, 1)) * a
    for bg in ["000000", "555555", "00FF88"]:
        v = linear(np.array(list(bytes.fromhex(bg)), dtype="f") / 255)
        x = fg + v * (1 - a)
        srgb = np.where(x < 0.0031308, x * 12.92, 1.055 * x ** (1 / 2.4) - 0.055)
        sheet(out, name + "_" + bg, srgb, cols, 768 if cols == 1 else 160)


def illumination(name, light, alpha):
    # The camera sees the direct source in B, while G shines through the medium.
    if name == "rift_vortex":
        mid = alpha.shape[1] // 2
        region = light[[16, 23], mid - 25 : mid + 25, mid - 25 : mid + 25, 4:6]
        means = region.mean(axis=(1, 2), dtype=np.float64)
    else:
        means = light[alpha > 0.85, 4:6].mean(axis=0, keepdims=True, dtype=np.float64)
    check(
        np.all(means[:, 1] > means[:, 0] + 0.01), name + " front/back lighting reversed or hollow"
    )
    print(name, "back/front", means.round(4).tolist())


def flipbook(folder, out, proc, name, info, n, factor):
    tile = n * 32 * factor
    check(
        info["atlas_grid"] == {"rows": n, "cols": n}
        and info["tile_px"] == tile
        and info["frame_count"] == n * n
        and info["native_fps"] == 30
        and info["looping"] is False,
        "Atlas geometry",
    )
    g = info["gutter_px"]
    check(g == 4 and 0 < info["mv_max_displacement_px"] < tile / 2, "Gutter or motion scale")
    maps = group(folder, name, info, FLIP, n * tile)
    for key, m in maps.items():
        frames = (
            m.reshape(n, tile, n, tile, -1).transpose(0, 2, 1, 3, 4).reshape(n * n, tile, tile, -1)
        )
        for t in (frames, frames.swapaxes(1, 2)):
            for edge in (t, t[:, ::-1]):
                error = abs(edge[:, :g] - edge[:, g : g + 1])
                check(error.mean() < 0.005 and error.max() < 0.12, f"{name} {key} gutter mismatch")
        maps[key] = frames[:, g:-g, g:-g]
    a, b, hdr, mv = [maps[k] for k in FLIP]
    alpha = a[..., 3]
    light = np.concatenate((a[..., :3], b[..., :3]), axis=3)
    check(alpha.max() > 0.5 and (light.max(axis=(0, 1, 2)) > 0.01).all(), "Empty lights")
    if factor == 2:
        illumination(name, light, alpha)
        if name == "rift_vortex":
            coverage = (alpha > 0.05).mean(axis=(1, 2))
            print(f"Peak inner coverage {coverage.max():.2%} at tile {coverage.argmax()}")
            check(0.70 <= coverage.max() <= 0.85, "Rift framing")
            check(10 <= hdr.max() <= 14, "Rift peak radiance")
            check(
                max(alpha[:, [0, -1]].max(), alpha[:, :, [0, -1]].max()) < 0.01,
                "Clipped rift",
            )
            check(coverage[45] > 0.1 and alpha[-1].max() < 0.01, "Rift sustain or fade")
    check(np.mean(light > alpha[..., None] + 0.05) < 0.001, "Unassociated lighting")
    check(
        np.percentile(abs(b[..., 3] - hdr.max(axis=3) / info["hdr_peak_radiance"]), 99.9) < 0.15,
        "HDR/alpha misalignment",
    )
    flow = (mv * 2 - 1) * info["mv_max_displacement_px"]
    check(
        flow[alpha > 0.1].std() > 0.2 and abs(flow[-1]).max() < 0.2,
        "Degenerate flow or moving last frame",
    )
    print(name, "decoded peak", hdr.max(), "active flow std", flow[alpha > 0.1].std())
    tint = np.array([0.05, 0.04, 0.09] if n == 8 else [0.35, 0.58, 0.84], dtype="f")
    composite(out, name, proc, hdr + light.sum(axis=3, keepdims=True) * tint, alpha, n)
    angle = np.arctan2(flow[..., 1], flow[..., 0])
    speed = np.linalg.norm(flow, axis=3)
    colors = [
        cv2.cvtColor(
            np.dstack(((a + np.pi) * 180 / np.pi, np.ones_like(a), s / 6)), cv2.COLOR_HSV2RGB
        )
        for a, s in zip(angle, speed)
    ]
    sheet(out, name + "_motion", colors, n, 144)
    selected = [n // 2, n * 2, n * 3 - 1]
    names = ["Right", "Left", "Top", "Bottom", "Back", "Front"]
    sheet(
        out,
        name + "_lights",
        [(light[i, ..., j] * 3).clip(0, 1) ** 0.45 for i in selected for j in range(6)],
        6,
        180,
        [f"{i:02}   {d}" for i in selected for d in names],
    )


def main():
    folder, out, doc = load()
    proc = agx_processor()
    check(
        doc["color_space"] == "linear_rec709"
        and doc["normal_y_convention"] == "opengl_y_up"
        and doc["premultiplied_alpha"] is True
        and doc["audio_manifest"] == "audio/audio_manifest.json",
        "Color contract",
    )
    noise = folder.parent / "common/blue_noise_256.ktx2"
    noise_spectrum(decode(verified(noise, doc["common_sha256"][noise.name]), 0, 256))
    factor = 2 if doc["tier"] == "hero" else 1
    for name, n in [("rift_vortex", 8), ("spark_embers", 4)]:
        flipbook(folder, out, proc, name, doc["flipbooks"][name], n, factor)
    size = 1024 * factor
    sets = doc["pbr_sets"]
    for name in ["sigil_eight", "rift_burn_mask"]:
        check(
            sets[name]["resolution_px"] == [size, size]
            and sets[name]["albedo_color_space"] == "linear_rec709",
            "PBR dimensions",
        )
    maps = group(folder, "sigil_eight", sets["sigil_eight"], PBR, size)
    mask = group(folder, "rift_burn_mask", sets["rift_burn_mask"], {"rift_burn_mask": 7}, size)[
        "rift_burn_mask"
    ]
    check(
        abs(mask[..., 3] - abs(np.linspace(-1, 1, size))).mean() < 0.025, "Burn mask distance field"
    )
    normal = maps["normal"] * 2 - 1
    z = np.sqrt(np.maximum(0, 1 - (normal**2).sum(axis=2)))
    albedo, orm = maps["albedo"], maps["orm"]
    check(
        normal.std() > 0.1 and maps["thickness"].max() > 0.5 and orm[..., 3].max() > 0.9,
        "Empty PBR maps",
    )
    if factor == 2:
        steel = (albedo[..., 3] > 0.98) & (albedo[..., 0] < 0.07)
        check(steel.mean() > 0.02, "Missing obsidian spine")
        rough = np.percentile(orm[..., 1][steel], [5, 95])
        check(rough[1] - rough[0] > 0.12, "Uniform spine roughness")
        g = mask[..., 1]
        dx = np.mean(abs(g[:, 32:] - g[:, :-32]))
        dy = np.mean(abs(g[32:] - g[:-32]))
        check(dx > 1.35 * dy and dy > 0.01, "Burn field lost vertical grain")
        print(
            "Spine roughness p5/p95", rough.round(3), "tear X/Y contrast", round(float(dx / dy), 3)
        )
    rgb = (
        albedo[..., :3] * (0.65 + 0.5 * z - 0.32 * normal[..., 0] + 0.4 * normal[..., 1])[..., None]
        + maps["emissive_hdr"]
    )
    composite(out, "sigil_eight", proc, rgb[None], albedo[None, ..., 3], 1)
    sheet(
        out,
        "surface_maps",
        [
            albedo[..., :3] ** 0.45,
            np.dstack((maps["normal"], z)),
            orm[..., :3],
            orm[..., 3],
            maps["thickness"],
            mask[..., :3],
        ],
        3,
        384,
        [
            "Albedo",
            "Tangent normal",
            "AO / roughness / curvature",
            "Erosion",
            "Thickness",
            "Fracture / noise / edge",
        ],
    )
    # Reference the same channel weights used in the KWin burn shader.
    field = 0.78 * mask[..., 3] + 0.18 * mask[..., 1] - 0.10 * mask[..., 0]
    sheet(
        out,
        "rift_burn",
        [
            mask[..., 0],
            mask[..., 1],
            mask[..., 2],
            mask[..., 3],
            np.clip((0.28 - field) / 0.012, 0, 1),
            np.clip((0.6 - field) / 0.012, 0, 1),
        ],
        3,
        384,
        [
            "Crack veins",
            "Vertical turbulence",
            "Edge curvature",
            "Seam distance",
            "Reveal at 0.28",
            "Reveal at 0.60",
        ],
    )
    files = {
        k for section in [doc["flipbooks"], sets] for v in section.values() for k in v["sha256"]
    }
    check(files == {p.name for p in folder.glob("*.ktx2")}, "Unindexed texture")
    print("PASS assets")


if __name__ == "__main__":
    main()
