"""Pack Cycles multilayer EXRs into linear, top-left KTX2 runtime textures."""

import argparse
import hashlib
import json
import struct
import imagecodecs
from pathlib import Path
import cv2
import numpy as np
import OpenEXR
from scipy.ndimage import distance_transform_edt
from textures import write
from preview import movie
from rift_layers import RiftLayers, plate
from water_layers import WaterLayers, surface_maps, PEAK as WATER_PEAK
from wind_layers import WindLayers, PEAK as WIND_PEAK
from fire_layers import FireLayers, PEAK, haze

SPELL = "00_konsole_summon"
GUTTER = 4
DEFAULT_SEED = {
    SPELL: 4201,
    "01_fire": 4301,
    "02_wind_smoke": 4401,
    "03_water_refraction": 4501,
}
BOOKS = {
    "03_water_refraction": [
        ("water_droplets", 4),
        ("water_stream", 8),
        ("water_splash", 8),
    ],
    SPELL: [("spark_embers", 4), ("rift_vortex", 8)],
    "01_fire": [("fire_embers", 4), ("fire_burst", 8), ("fire_plume", 8)],
    "02_wind_smoke": [("wind_debris", 4), ("smoke_ribbon", 8), ("wind_slash", 8)],
}


def read(folder, name, i=1):
    f = OpenEXR.File(str(folder / f"{name}_{i:03}.exr"))
    return {
        k.removeprefix("Bake."): v.pixels.astype("f")
        for p in f.parts
        for k, v in p.channels.items()
    }


def dilate(rgb, alpha):
    # Cycles already integrates coverage. Extend the straight edge hue, then
    # re-associate with coverage exactly once, including partially covered pixels.
    solid = alpha > 0.01
    if not solid.any():
        return rgb
    border = cv2.dilate(solid.astype("u1"), np.ones((9, 9), "u1")).astype(bool) & ~solid
    near = distance_transform_edt(~solid, return_distances=False, return_indices=True)
    straight = rgb / np.maximum(alpha[..., None], 1e-7)
    straight[border] = straight[tuple(near[:, border])]
    return straight * alpha[..., None]


def save(folder, name, info, key, bc, data):
    file = f"{name}_{key}.ktx2" if name else f"{key}.ktx2"
    info["files"][key] = file
    info["sha256"][file] = write(folder / file, data, bc)
    print("Packed", file, flush=True)


def flipbook(folder, out, name, grid, tile):
    n = grid**2
    size = tile - 2 * GUTTER
    flow = cv2.optflow.DualTVL1OpticalFlow_create()
    flow.setScalesNumber(5)
    flow.setWarpingsNumber(4)
    info = dict(
        atlas_grid=dict(rows=grid, cols=grid),
        tile_px=tile,
        gutter_px=GUTTER,
        frame_count=n,
        native_fps=30.0,
        looping=False,
        files={},
        sha256={},
    )
    atlas = {
        k: np.zeros((tile * grid, tile * grid, c), "f")
        for k, c in [("rlt_a", 4), ("bbf_e", 4), ("emissive_hdr", 3), ("mv", 2)]
    }

    def put(key, i, img):
        y, x = np.multiply(divmod(i, grid), tile)
        atlas[key][y : y + tile, x : x + tile] = np.pad(
            img, ((4, 4), (4, 4), (0, 0)), mode="edge"
        )

    layers = RiftLayers(size) if name == "rift_vortex" else None
    thermal = name in ("fire_plume", "fire_burst")
    water = name in WATER_PEAK
    if water:
        layers = WaterLayers(name, size)
        atlas["normal"] = np.empty((tile * grid, tile * grid, 2), "f")
    if name in ("smoke_ribbon", "wind_slash"):
        layers = WindLayers(name, size)
    if thermal:
        layers = FireLayers(name, size)
        info["temperature_kelvin_range"] = [800, 6500]
    prev = None
    for i in range(n):
        p = read(folder, name, i + 1)
        if water:
            a, light, hdr, normal = layers.compose(p, i + 1)
            put("normal", i, normal)
        elif thermal:
            a, light, hdr, temperature = layers.compose(p, i + 1)
        else:
            a, light, hdr = layers.compose(p, i + 1) if layers else plate(p)
        if a.shape != (size, size):
            raise ValueError(f"{name} frame {i} wrong dimensions")
        light = np.minimum(dilate(light, a), a[..., None])
        for c in range(6):
            light[..., c] = cv2.GaussianBlur(light[..., c], (3, 3), 0.65)
        light = np.minimum(light, a[..., None])
        if water or name in ("fire_embers", "wind_debris"):
            # Band-limit the hairline fissures at tile resolution. Normalize
            # by filtered coverage to keep silhouettes premultiplied.
            soft = cv2.GaussianBlur(a, (5, 5), 0.70)
            hdr = cv2.GaussianBlur(hdr, (5, 5), 0.70) * (a / np.maximum(soft, 1e-6))[..., None]
        hdr = dilate(hdr, a)
        put("rlt_a", i, np.dstack((light[..., :3], a)))
        scalar = temperature if thermal else hdr.max(axis=2)
        put("bbf_e", i, np.dstack((light[..., 3:], scalar)))
        put("emissive_hdr", i, hdr)
        luma = 0.52 * a + 0.48 * np.log1p(hdr.max(axis=2)) / np.log(16.0)
        gray = (luma.clip(0, 1) * 255).astype("u1")
        if prev is not None:
            mv = flow.calc(prev, gray, None)
            mv[cv2.dilate(prev, np.ones((9, 9), "u1")) < 2] = 0
            put("mv", i - 1, mv)
        prev = gray
    peak = (PEAK | WIND_PEAK | WATER_PEAK).get(name, 11.5 if name == "rift_vortex" else 8.5)
    info["hdr_peak_radiance"] = peak
    scale = float(atlas["emissive_hdr"].max())
    displacement = float(abs(atlas["mv"]).max())
    if not (0 < scale < 100 and 0 < displacement < size):
        raise ValueError(f"Invalid emission or flow: {scale}, {displacement}")
    info["mv_max_displacement_px"] = displacement
    atlas["mv"] *= 0.5 / displacement
    atlas["mv"] += 0.5
    atlas["emissive_hdr"] *= peak / scale
    if not thermal:
        atlas["bbf_e"][..., 3] /= scale
    for key, bc in [("rlt_a", 7), ("bbf_e", 7), ("emissive_hdr", 6), ("mv", 5)]:
        save(out, name, info, key, bc, atlas.pop(key))
    if water:
        save(out, name, info, "normal", 5, atlas.pop("normal"))
        # Isolated glints can move to a different endpoint in BC6H. Report
        # the actual full-resolution peak available to the renderer.
        data = (out / info["files"]["emissive_hdr"]).read_bytes()
        start, length = struct.unpack_from("<QQ", data, 80)
        info["hdr_peak_radiance"] = float(
            imagecodecs.bcn_decode(
                data[start : start + length], 6, shape=(tile * grid, tile * grid, 3)
            ).max()
        )
    return info


def pbr(folder, out, size):
    p = read(folder, "sigil_eight")
    alpha = p["Combined"][..., 3].clip(0, 1)
    if alpha.shape != (size, size):
        raise ValueError("Sigil resolution disagrees with tier")
    info = dict(
        resolution_px=[size, size],
        hdr_peak_radiance=float(p["Emission"].max()),
        albedo_color_space="linear_rec709",
        files={},
        sha256={},
    )

    def emit(key, bc, data):
        save(out, "sigil_eight", info, key, bc, data)

    emit("albedo", 7, np.dstack((dilate(p["Metal"][..., :3], alpha), alpha)))
    # Orthographic tangent basis is world X, Z, -Y. No V inversion here.
    normal = np.stack([p["Normal.X"], p["Normal.Z"], -p["Normal.Y"]], axis=2)
    normal /= np.maximum(np.linalg.norm(normal, axis=2, keepdims=True), 1e-6)
    emit("normal", 5, 0.5 + 0.5 * normal[..., :2])
    curvature = np.linalg.norm(normal - cv2.GaussianBlur(normal, (0, 0), size / 350), axis=2)
    radius = np.hypot(p["Position.X"], p["Position.Z"])
    erosion = (1 - radius / max(radius.max(), 1e-6)) * alpha
    ao = p["Ambient Occlusion"].mean(axis=2)
    emit("orm", 7, np.dstack((ao, p["Polish.X"], curvature.clip(0, 1), erosion)))
    emit("emissive_hdr", 6, dilate(p["Emission"], alpha))
    reverse = read(folder, "reverse")["Position.Y"][:, ::-1]
    depth = (reverse - p["Position.Y"]).clip(0, 0.22) / 0.22
    emit("thickness", 4, (depth * alpha)[..., None])
    distance, noise, u = read(folder, "rift_burn_mask")["Emission"].transpose(2, 0, 1)
    cracks = np.exp(-distance * 32)
    # Use a wrapped stencil so the crack highlights tile with the 4D field.
    edges = abs(cv2.Laplacian(np.pad(cracks, 1, mode="wrap"), cv2.CV_32F))[1:-1, 1:-1]
    mask = np.dstack((cracks, 0.5 + (noise - 0.5) * 3.2, edges, abs(2 * u - 1)))
    burn = dict(
        resolution_px=[size, size],
        albedo_color_space="linear_rec709",
        files={},
        sha256={},
    )
    save(out, "", burn, "rift_burn_mask", 7, mask)
    return dict(sigil_eight=info, rift_burn_mask=burn)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--tier", choices=["preview", "hero"], required=True)
    parser.add_argument("--spell", choices=BOOKS, default=SPELL)
    parser.add_argument("--seed", type=int)
    parser.add_argument("--in-dir", type=Path, required=True)
    parser.add_argument(
        "--only",
        nargs="+",
        choices=["fire_burst", "fire_embers"],
        help="Update selected fire flipbooks in an existing same-tier, same-seed package",
    )
    args = parser.parse_args()
    cv2.setNumThreads(6)
    folder = args.in_dir
    fire = args.spell == "01_fire"
    wind = args.spell == "02_wind_smoke"
    out = Path("assets") / args.spell
    factor = 2 if args.tier == "hero" else 1
    noise = Path("assets/common/blue_noise_256.ktx2")
    manifest = dict(
        schema_version=1,
        spell_id=args.spell,
        tier=args.tier,
        seed=args.seed if args.seed is not None else DEFAULT_SEED[args.spell],
        color_space="linear_rec709",
        normal_y_convention="opengl_y_up",
        premultiplied_alpha=True,
        flipbooks={},
        audio_manifest="audio/audio_manifest.json",
        common_sha256={noise.name: hashlib.sha256(noise.read_bytes()).hexdigest()},
    )
    sequences = BOOKS[args.spell]
    if args.only:
        if not fire:
            parser.error("--only requires --spell 01_fire")
        existing = json.loads((out / "manifest.json").read_text())
        for key, value in manifest.items():
            if key != "flipbooks" and existing.get(key) != value:
                parser.error(f"Partial pack cannot change {key}")
        if set(existing["flipbooks"]) != {name for name, _ in sequences}:
            parser.error("Missing fire sequence in existing manifest")
        manifest = existing
        sequences = [item for item in sequences if item[0] in args.only]
    for name, grid in sequences:
        manifest["flipbooks"][name] = flipbook(folder, out, name, grid, grid * 32 * factor)
    if args.only:
        if "fire_burst" in args.only:
            movie(folder, "fire_burst")
    elif args.spell == "03_water_refraction":
        size = 512 * factor
        fields = read(folder, "water_surface")["Emission"]
        if fields.shape != (size, size, 3):
            raise ValueError("Wrong ripple resolution")
        normal, caustics = surface_maps(fields, manifest["seed"])
        info = dict(resolution_px=[size, size], files={}, sha256={})
        save(out, "water", info, "ripple_normal", 5, normal)
        save(out, "water", info, "caustics", 7, caustics)
        manifest["pbr_sets"] = {"water_surface": info}
        movie(folder, "water_splash")
    elif wind or fire:
        if fire:
            from gen_blackbody_lut import generate

            manifest["lut"] = {"blackbody_lut": generate(out)}
        name = "wind_shear" if wind else "heat_haze"
        height = read(folder, name + "_normal")["Emission"][..., 0]
        size = 512 * factor
        if height.shape != (size, size):
            raise ValueError(f"{name} dimensions disagree with tier")
        info = dict(resolution_px=[size, size], files={}, sha256={})
        save(out, name, info, "normal", 5, haze(height))
        manifest["pbr_sets"] = {name: info}
        movie(folder, "wind_slash" if wind else "fire_burst")
    else:
        manifest["pbr_sets"] = pbr(folder, out, 1024 * factor)
        movie(folder)
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")


if __name__ == "__main__":
    main()
