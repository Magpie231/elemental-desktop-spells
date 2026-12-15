"""Pack Cycles multilayer EXRs into linear, top-left KTX2 runtime textures."""

import argparse
import hashlib
import json
from pathlib import Path
import cv2
import numpy as np
import OpenEXR
from scipy.ndimage import distance_transform_edt
from textures import write
from preview import movie

SPELL = "00_konsole_summon"
GUTTER = 4
DIRECTIONS = ("Right", "Left", "Top", "Bottom", "Back", "Front")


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
        atlas[key][y : y + tile, x : x + tile] = np.pad(img, ((4, 4), (4, 4), (0, 0)), mode="edge")

    prev = None
    for i in range(n):
        p = read(folder, name, i + 1)
        alpha = p["Combined"][..., 3].clip(0, 1)
        if alpha.shape != (size, size):
            raise ValueError(f"{name} frame {i} wrong dimensions")
        fade = 1.0
        if name == "rift_vortex":
            # Soft extinction before the gas domain boundary, then decay to idle.
            edge = np.minimum(np.arange(size), np.arange(size)[::-1])
            fade = (
                np.sin(np.minimum.outer(edge, edge).clip(0, size * 0.12) * np.pi / (0.24 * size))
                ** 2
            )
            fade *= min(1, (63 - i) / 24) ** 2
        a = (alpha * fade).astype("f")
        light = np.stack([p["Combined_" + d][..., :3].mean(axis=2) for d in DIRECTIONS], axis=2)
        light = dilate(light, alpha)
        light = np.minimum(light, alpha[..., None])
        for c in range(6):
            light[..., c] = cv2.GaussianBlur(light[..., c], (3, 3), 0.65)
        light = np.minimum(light * np.asarray(fade)[..., None], a[..., None])
        hdr = dilate(p["Emission"], alpha) * np.asarray(fade)[..., None]
        put("rlt_a", i, np.dstack((light[..., :3], a)))
        put("bbf_e", i, np.dstack((light[..., 3:], hdr.max(axis=2))))
        put("emissive_hdr", i, hdr)
        luma = 0.52 * a + 0.48 * np.log1p(hdr.max(axis=2)) / np.log(16.0)
        gray = (luma.clip(0, 1) * 255).astype("u1")
        if prev is not None:
            mv = flow.calc(prev, gray, None)
            mv[cv2.dilate(prev, np.ones((9, 9), "u1")) < 2] = 0
            put("mv", i - 1, mv)
        prev = gray
    peak = 11.5 if name == "rift_vortex" else 8.5
    info["hdr_peak_radiance"] = peak
    scale = float(atlas["emissive_hdr"].max())
    displacement = float(abs(atlas["mv"]).max())
    if not (0 < scale < 100 and 0 < displacement < size):
        raise ValueError(f"Invalid emission or flow: {scale}, {displacement}")
    info["mv_max_displacement_px"] = displacement
    atlas["mv"] *= 0.5 / displacement
    atlas["mv"] += 0.5
    atlas["emissive_hdr"] *= peak / scale
    atlas["bbf_e"][..., 3] /= scale
    for key, bc in [("rlt_a", 7), ("bbf_e", 7), ("emissive_hdr", 6), ("mv", 5)]:
        save(out, name, info, key, bc, atlas.pop(key))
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
    edges = abs(cv2.Laplacian(cracks, cv2.CV_32F))
    mask = np.dstack((cracks, (noise - 0.25) * 2, edges, abs(2 * u - 1)))
    burn = dict(resolution_px=[size, size], albedo_color_space="linear_rec709", files={}, sha256={})
    save(out, "", burn, "rift_burn_mask", 7, mask)
    return dict(sigil_eight=info, rift_burn_mask=burn)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--tier", choices=["preview", "hero"], required=True)
    parser.add_argument("--seed", type=int, default=4201)
    parser.add_argument("--in-dir", type=Path, required=True)
    args = parser.parse_args()
    cv2.setNumThreads(6)
    folder = args.in_dir
    out = Path("assets") / SPELL
    factor = 2 if args.tier == "hero" else 1
    noise = Path("assets/common/blue_noise_256.ktx2")
    manifest = dict(
        schema_version=1,
        spell_id=SPELL,
        tier=args.tier,
        seed=args.seed,
        color_space="linear_rec709",
        normal_y_convention="opengl_y_up",
        premultiplied_alpha=True,
        flipbooks={},
        audio_manifest="audio/audio_manifest.json",
        common_sha256={noise.name: hashlib.sha256(noise.read_bytes()).hexdigest()},
    )
    for name, grid in [("spark_embers", 4), ("rift_vortex", 8)]:
        manifest["flipbooks"][name] = flipbook(folder, out, name, grid, grid * 32 * factor)
    manifest["pbr_sets"] = pbr(folder, out, 1024 * factor)
    movie(folder)
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")


if __name__ == "__main__":
    main()
