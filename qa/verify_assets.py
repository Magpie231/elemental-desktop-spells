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
    width, height = (size, size) if isinstance(size, int) else size
    levels = max(width, height).bit_length() if bc else 1
    check(
        struct.unpack_from("<9I", data, 12) == (VK[bc], 1, width, height, 0, 0, 1, levels, 0),
        "KTX2 format/dimensions/mips",
    )
    end = len(data)
    for level in range(levels):
        offset, length, raw = struct.unpack_from("<3Q", data, 80 + 24 * level)
        w, h = max(1, width >> level), max(1, height >> level)
        expected = ((w + 3) // 4) * ((h + 3) // 4) * (8 if bc == 4 else 16) if bc else w * h
        check(
            raw == length == expected and 80 + 24 * levels <= offset <= end - length,
            "Level bounds",
        )
        end = offset
        payload = data[offset : offset + length]
        if not bc:
            return np.frombuffer(payload, np.uint8).reshape(h, w)
        shape = (max(h, 4), max(w, 4)) + ((bc - 3,) if bc != 4 else ())
        values = imagecodecs.bcn_decode(payload, bc, shape=shape)[:h, :w].astype("f")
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
        set(info["files"]) == set(formats)
        and set(info["files"].values()) == set(info["sha256"]),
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
                (x + 8, y + side + 4),
                labels[i],
                font=ImageFont.load_default(size=14),
                fill="white",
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
    backgrounds = ["000000", "555555", "00FF88"]
    if name in ("smoke_ribbon", "wind_slash") or name.startswith("water_"):
        check_matte(alpha, fg, "water" if name.startswith("water_") else "wind")
        backgrounds.append("D8D8D8")
    for bg in backgrounds:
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
        np.all(means[:, 1] > means[:, 0] + 0.01),
        name + " front/back lighting reversed or hollow",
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
    check(
        g == 4 and 0 < info["mv_max_displacement_px"] < tile / 2,
        "Gutter or motion scale",
    )
    water = name.startswith("water_")
    maps = group(folder, name, info, FLIP | {"normal": 5} if water else FLIP, n * tile)
    for key, m in maps.items():
        frames = (
            m.reshape(n, tile, n, tile, -1)
            .transpose(0, 2, 1, 3, 4)
            .reshape(n * n, tile, tile, -1)
        )
        for t in (frames, frames.swapaxes(1, 2)):
            for edge in (t, t[:, ::-1]):
                error = abs(edge[:, :g] - edge[:, g : g + 1])
                check(
                    error.mean() < 0.005 and error.max() < 0.12,
                    f"{name} {key} gutter mismatch",
                )
        maps[key] = frames[:, g:-g, g:-g]
    a, b, hdr, mv = [maps[k] for k in FLIP]
    alpha = a[..., 3]
    light = np.concatenate((a[..., :3], b[..., :3]), axis=3)
    check(alpha.max() > 0.5 and (light.max(axis=(0, 1, 2)) > 0.01).all(), "Empty lights")
    fire = name.startswith("fire_")
    thermal = name in ("fire_plume", "fire_burst")
    wind = name in ("smoke_ribbon", "wind_slash", "wind_debris")
    if water:
        verify_water_book(out, name, alpha, light, hdr, maps["normal"], n)
    elif wind:
        verify_wind_book(name, alpha, light, hdr)
    elif fire:
        verify_fire_book(name, info, alpha, light, b[..., 3], hdr)
    elif factor == 2:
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
    if not thermal:
        check(
            np.percentile(abs(b[..., 3] - hdr.max(axis=3) / info["hdr_peak_radiance"]), 99.9)
            < 0.15,
            "HDR/alpha misalignment",
        )
    flow = (mv * 2 - 1) * info["mv_max_displacement_px"]
    check(
        flow[alpha > 0.1].std() > 0.2 and abs(flow[-1]).max() < 0.2,
        "Degenerate flow or moving last frame",
    )
    print(name, "decoded peak", hdr.max(), "active flow std", flow[alpha > 0.1].std())
    tint = np.array([0.05, 0.04, 0.09] if n == 8 else [0.35, 0.58, 0.84], dtype="f")
    reflected = light.sum(axis=3, keepdims=True) * tint
    if water:
        reflected = light.sum(axis=3, keepdims=True) * np.array([0.10, 0.40, 0.54], "f")
    elif wind:
        reflected = light.sum(axis=3, keepdims=True) * np.array([0.19, 0.22, 0.24], "f")
    elif fire:
        # Warm front/bottom bounce under cool skylight, retaining the soot silhouette.
        reflected = light[..., [3, 5]].sum(axis=-1, keepdims=True) * np.array(
            [0.24, 0.085, 0.028], "f"
        )
        reflected += light[..., 2:3] * np.array([0.08, 0.105, 0.18], "f")
        reflected += light[..., [0, 1, 4]].sum(axis=-1, keepdims=True) * np.array(
            [0.05, 0.033, 0.02], "f"
        )
    composite(out, name, proc, hdr + reflected, alpha, n)
    angle = np.arctan2(flow[..., 1], flow[..., 0])
    speed = np.linalg.norm(flow, axis=3)
    colors = [
        cv2.cvtColor(
            np.dstack(((a + np.pi) * 180 / np.pi, np.ones_like(a), s / 6)),
            cv2.COLOR_HSV2RGB,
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


def check_water_normals(xy, alpha, light):
    active = alpha > 0.32
    check(active.any() and xy[active].std() > 0.14, "Empty surface normal")
    check(np.mean(np.sum(xy[active] ** 2, axis=1) > 1) < 0.01, "Invalid unit disk")
    check(np.mean(np.abs(np.diff(xy, axis=0))) > 0.004, "Frozen normal flipbook")
    # An upward-facing surface receives more Top than Bottom. This also
    # catches a second vertical flip at the top-left texture boundary.
    for axis in (0, 1):
        shading = light[..., 2 * axis][active] - light[..., 2 * axis + 1][active]
        alignment = np.corrcoef(xy[..., axis][active], shading)[0, 1]
        print("Normal/light alignment", axis, round(alignment, 3))
        check(alignment > 0.10, "Reversed tangent normal")


def check_droplets(alpha):
    for a in alpha:
        check(cv2.connectedComponents((a > 0.5).astype("u1"))[0] == 2, "Detached droplet")


def refraction_study(out, name, xy, alpha, hdr, light):
    """Refract a calibrated grid using decoded texels, independent of the runtime."""
    size = 768

    def sample(data):
        return cv2.resize(data.astype("f"), (size, size), interpolation=cv2.INTER_LINEAR)

    y, x = np.indices((size, size), dtype="f")
    u, v = (x + 0.5) / size, (y + 0.5) / size
    field = np.zeros((size, size, 3), "f")
    field[:] = (0.018, 0.041, 0.082)
    field += (1 - v[..., None]) * np.array([0.04, 0.065, 0.11], "f")
    grid = np.minimum(abs((u * 12) % 1 - 0.5), abs((v * 12) % 1 - 0.5))
    field += np.clip((0.05 - grid) * 22, 0, 1)[..., None] * np.array([0.10, 0.19, 0.26], "f")
    field[abs(np.hypot(u - 0.5, v - 0.5) - 0.26) < 0.008] = (0.92, 0.45, 0.15)
    field[abs(u - 0.5) < 0.004] = (0.83, 0.82, 0.69)
    field[abs(v - 0.5) < 0.004] = (0.83, 0.82, 0.69)
    samples = [3, 10] if name == "water_droplets" else [16, 32]
    panels = [field]
    for i in samples:
        nx, ny = sample(xy[i]).transpose(2, 0, 1)
        z = np.sqrt(np.maximum(0, 1 - nx**2 - ny**2))
        eta = 1 / 1.333
        k = eta * z - np.sqrt(1 - eta**2 * (1 - z * z))
        offset = 0.16 * size * k / (eta - k * z)
        bent = cv2.remap(
            field,
            x + offset * nx,
            y - offset * ny,
            cv2.INTER_LINEAR,
            borderMode=cv2.BORDER_REFLECT,
        )
        a = sample(alpha[i])[..., None]
        transmitted = field * (1 - a) + bent * a * np.array([0.72, 0.94, 0.98], "f")
        reflected = (
            0.12 * sample(light[i].sum(axis=-1))[..., None] * np.array([0.33, 0.74, 0.91], "f")
        )
        panels.append(transmitted + reflected + 0.38 * sample(hdr[i]))
    sheet(
        out,
        name + "_refraction",
        [p.clip(0, 1) ** (1 / 2.2) for p in panels],
        3,
        384,
        ["Reference grid", *[f"Decoded refraction   /   Frame {i + 1:02}" for i in samples]],
    )


def check_splash_decay(levels):
    peak = max(levels)
    check(peak > 1 and levels[-1] < 0.01 * peak, "Empty or incomplete splash")
    # Only a few airborne beads should remain in the last eight frames.
    # Dropping the pooled sheet in one frame causes a visible jump here.
    step = np.max(np.abs(np.diff(levels[-9:]))) / peak
    check(step < 0.04, "Abrupt splash cutoff")
    print(f"Last eight splash transitions, largest step {step:.2%} of peak")


def verify_picture(path):
    movie = cv2.VideoCapture(str(path))
    levels = []
    try:
        check(movie.isOpened() and movie.get(cv2.CAP_PROP_FPS) == 30, "Splash movie timing")
        while True:
            ok, frame = movie.read()
            if not ok:
                break
            check(frame.shape == (384, 384, 3), "Splash movie dimensions")
            levels.append(frame.mean())
    finally:
        movie.release()
    check(len(levels) == 64, "Splash movie frame count")
    check_splash_decay(levels)


def verify_water_book(out, name, alpha, light, hdr, normal, n):
    lo, hi = {
        "water_splash": (6.5, 9.5),
        "water_stream": (5, 8),
        "water_droplets": (6, 9),
    }[name]
    check(lo <= hdr.max() <= hi, "Water radiance")
    check(
        max(alpha[:, [0, -1]].max(), alpha[:, :, [0, -1]].max()) < 0.01,
        "Clipped water tile",
    )
    xy = normal * 2 - 1
    check_water_normals(xy, alpha, light)
    refraction_study(out, name, xy, alpha, hdr, light)
    back, front = light[alpha > 0.32, 4:6].mean(axis=0, dtype=np.float64)
    print(name, "back/front", round(back, 4), round(front, 4))
    check(front > back, "Reversed water lights")
    if n == 4:
        check_droplets(alpha)
    else:
        coverage = (alpha > 0.05).mean(axis=(1, 2))
        print(name, f"peak coverage {coverage.max():.2%} at tile {coverage.argmax()}")
        check(0.65 <= coverage.max() <= 0.82, "Water framing")
        check(
            alpha[-1].max() < 0.01 and hdr[-1].max() < 0.01 and abs(xy[-1]).max() < 0.01,
            "Water fade",
        )
    z = np.sqrt(np.maximum(0, 1 - (xy**2).sum(axis=-1)))
    sheet(
        out,
        name + "_normal",
        [np.dstack((uv, 0.5 + 0.5 * w)) for uv, w in zip(normal, z)],
        n,
        144,
    )


def check_periodic(data):
    for axis in (0, 1):
        average = np.mean(abs(np.diff(data, axis=axis)))
        seam = np.mean(abs(data.take(0, axis=axis) - data.take(-1, axis=axis)))
        check(average > 0 and seam < 1.85 * average, "Water surface seam")
        print(f"axis {axis} seam/interior {seam / average:.3f}")


def verify_surface(folder, out, doc, side):
    info = doc["pbr_sets"]["water_surface"]
    check(info["resolution_px"] == [side, side], "Ripple dimensions")
    maps = group(folder, "water", info, {"ripple_normal": 5, "caustics": 7}, side)
    xy = maps["ripple_normal"] * 2 - 1
    channels = maps["caustics"].transpose(2, 0, 1)
    check(xy.std() > 0.035 and np.max((xy**2).sum(axis=-1)) < 1, "Flat ripple")
    for data in [xy, *channels]:
        check(data.std() > 0.025, "Flat water channel")
        check_periodic(data)
    height = channels[1]
    for i, delta in enumerate((-np.gradient(height, axis=1), np.gradient(height, axis=0))):
        score = np.corrcoef(xy[..., i].ravel(), delta.ravel())[0, 1]
        print("Ripple orientation", i, round(score, 3))
        check(score > 0.4, "Inverted ripple tangent")
    z = np.sqrt(1 - (xy**2).sum(axis=-1))
    normal = np.dstack((xy, z)) * 0.5 + 0.5
    preview = (
        channels[0][..., None] * np.array([0.50, 0.88, 1.0]) + channels[2][..., None] * 0.25
    )
    images = [normal, preview, *channels]
    sheet(
        out,
        "water_surface",
        [np.tile(m, (2, 2, 1) if m.ndim == 3 else (2, 2)) for m in images],
        3,
        512,
        [
            "OpenGL tangent",
            "Caustic light + foam",
            "R   Caustics",
            "G   Height",
            "B   Foam",
            "A   Thickness",
        ],
    )


def check_leaf(alpha):
    ratios = []
    for tile in alpha:
        mask = (tile > 0.5).astype("u1")
        check(cv2.connectedComponents(mask)[0] == 2, "Detached leaf fragments")
        dims = cv2.minAreaRect(cv2.findNonZero(mask))[1]
        check(min(dims) > 0, "Flat debris")
        ratios.append(max(dims) / min(dims))
    print(
        "Leaf aspect min/median",
        round(min(ratios), 2),
        round(float(np.median(ratios)), 2),
    )
    check(min(ratios) > 2.5 and np.median(ratios) > 3.5, "Short leaf")


def verify_wind_book(name, alpha, light, hdr):
    lo, hi = {
        "smoke_ribbon": (2.5, 4.5),
        "wind_slash": (5.5, 8.5),
        "wind_debris": (2, 4),
    }[name]
    check(lo <= hdr.max() <= hi, "Aeromancy radiance")
    check(
        max(alpha[:, [0, -1]].max(), alpha[:, :, [0, -1]].max()) < 0.01,
        "Clipped wind tile",
    )
    if name == "wind_debris":
        check_leaf(alpha)
        illumination(name, light, alpha)
        return
    coverage = (alpha > 0.05).mean(axis=(1, 2))
    print(name, f"peak coverage {coverage.max():.2%} at tile {coverage.argmax()}")
    check(
        (0.68 if name == "smoke_ribbon" else 0.65) <= coverage.max() <= 0.82,
        "Wind framing",
    )
    check(alpha[-1].max() < 0.01 and hdr[-1].max() < 0.01, "Wind fade")
    dense = alpha > 0.60
    check(dense.any(), "Thin mist")
    back, front = light[dense, 4:6].mean(axis=0, dtype=np.float64)
    print(name, "dense back/front", round(back, 4), round(front, 4))
    check(front > back, "Reversed wind lights")


def check_matte(alpha, foreground, medium="wind"):
    # Display-linear contribution before compositing over the light desktop.
    # Black-fringed or twice-premultiplied wisps lose their straight luminance.
    edge = (alpha > 0.025) & (alpha < 0.15)
    check(edge.any(), f"Missing translucent {medium} edges")
    luma = (foreground[edge] @ np.array([0.2126, 0.7152, 0.0722], "f")) / alpha[edge]
    print(medium, "edge straight luminance p05", round(float(np.percentile(luma, 5)), 3))
    check(np.percentile(luma, 5) > 0.09, f"Dark {medium} matte")


def verify_fire_book(name, info, alpha, light, temp, hdr):
    lo, hi = {"fire_plume": (12, 15), "fire_burst": (14, 16), "fire_embers": (10, 12)}[name]
    check(lo <= hdr.max() <= hi, "Fire radiance")
    check(
        max(alpha[:, [0, -1]].max(), alpha[:, :, [0, -1]].max()) < 0.01,
        "Clipped fire tile",
    )
    if name == "fire_embers":
        illumination(name, light, alpha)
        return
    coverage = (alpha > 0.05).mean(axis=(1, 2))
    burst = name == "fire_burst"
    low, high = (0.70, 0.85) if burst else (0.65, 0.80)
    print(name, f"peak coverage {coverage.max():.2%} at tile {coverage.argmax()}")
    check(low <= coverage.max() <= high, "Volume framing")
    check(info["temperature_kelvin_range"] == [800, 6500], "Temperature scale")
    check(
        temp.max() > 0.5 and np.mean(temp[hdr.max(axis=3) > 3]) > 0.15,
        "Cold or missing flame",
    )
    check((hdr.max(axis=3)[temp < 0.01] > 1).mean() < 0.001, "Heat/emission mismatch")
    dense = alpha > 0.75
    back, front = light[dense, 4:6].mean(axis=0, dtype=np.float64)
    print(name, "dense back/front", round(back, 4), round(front, 4))
    check(front > back, "Reversed volume lights")
    if burst:
        check(
            temp[:17].max() > 0.8 and temp[49:].max() < 0.05 and alpha[-1].max() < 0.01,
            "Burst timeline",
        )
    else:
        check(np.all(hdr.max(axis=(1, 2, 3)) > 1), "Interrupted plume")


def verify_fire_maps(folder, out, doc, proc, side):
    lut = doc["lut"]["blackbody_lut"]
    check(
        lut["resolution_px"] == [256, 4] and lut["kelvin_range"] == [800, 6500],
        "Thermal LUT",
    )
    ramp = group(folder, "blackbody_lut", lut, {"blackbody_lut": 6}, (256, 4))["blackbody_lut"]
    check(
        np.max(np.ptp(ramp, axis=0)) < 0.1 and ramp[0, 0].max() < 0.05,
        "LUT replication",
    )
    check(
        ramp[0, 32, 0] > 3 * ramp[0, 32, 1] and ramp[0, -1].min() > 14,
        "Thermal endpoints",
    )
    check(np.all(np.diff(ramp[0, :, 0]) > -0.15), "Inverted LUT")
    color = ramp[0].copy()
    proc.applyRGB(color)
    chart = Image.new("RGB", (1088, 202), "#10131c")
    draw = ImageDraw.Draw(chart)
    font = ImageFont.load_default(size=16)
    draw.text(
        (32, 12),
        "PYROMANCY    /    Blackbody emission    •    Linear Rec.709 through AgX",
        font=font,
    )
    bar = Image.fromarray(np.rint(color.clip(0, 1)[None] * 255).astype("u1"))
    chart.paste(bar.resize((1024, 96)), (32, 46))
    for k in [800, 1800, 2400, 3200, 4200, 5500, 6500]:
        x = 32 + 1023 * (k - 800) / 5700
        draw.line((x, 142, x, 151), fill="white")
        draw.text((x, 159), f"{k} K", font=font, anchor="mt")
    chart.save(out / "blackbody_lut.png")
    verify_normal(folder, out, doc, side, "heat_haze")


def verify_normal(folder, out, doc, side, name):
    info = doc["pbr_sets"][name]
    check(info["resolution_px"] == [side, side], "Heat haze resolution")
    xy = group(folder, name, info, {"normal": 5}, side)["normal"] * 2 - 1
    check(xy.std() > 0.035 and np.max((xy**2).sum(axis=-1)) < 1, "Degenerate haze normal")
    if name == "wind_shear":
        check(xy[..., 1].std() > 1.6 * xy[..., 0].std(), "Isotropic slipstream")
    for axis in (0, 1):
        normal = np.mean(abs(np.diff(xy, axis=axis)))
        seam = np.mean(abs(xy.take(0, axis=axis) - xy.take(-1, axis=axis)))
        print(name, "seam/interior", axis, round(float(seam / normal), 3))
        check(seam < 1.7 * normal, "Heat haze seam")
    z = np.sqrt(1 - (xy**2).sum(axis=-1))
    normal = np.dstack((xy, z)) * 0.5 + 0.5
    sheet(out, name + "_normal", [np.tile(normal, (2, 2, 1))], 1, 1024)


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
    if doc["spell_id"] == "03_water_refraction":
        verify_picture(out / "water_splash_preview.mp4")
        for name, n in [
            ("water_droplets", 4),
            ("water_stream", 8),
            ("water_splash", 8),
        ]:
            flipbook(folder, out, proc, name, doc["flipbooks"][name], n, factor)
        verify_surface(folder, out, doc, 512 * factor)
        files = {
            k for s in ("flipbooks", "pbr_sets") for v in doc[s].values() for k in v["sha256"]
        }
        check(files == {p.name for p in folder.glob("*.ktx2")}, "Unindexed water texture")
        print("PASS assets")
        return
    if doc["spell_id"] == "02_wind_smoke":
        for name, n in [("wind_debris", 4), ("wind_slash", 8), ("smoke_ribbon", 8)]:
            flipbook(folder, out, proc, name, doc["flipbooks"][name], n, factor)
        verify_normal(folder, out, doc, 512 * factor, "wind_shear")
        print("PASS assets")
        return
    if doc["spell_id"] == "01_fire":
        for name, n in [("fire_plume", 8), ("fire_burst", 8), ("fire_embers", 4)]:
            flipbook(folder, out, proc, name, doc["flipbooks"][name], n, factor)
        verify_fire_maps(folder, out, doc, proc, 512 * factor)
        print("PASS assets")
        return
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
        abs(mask[..., 3] - abs(np.linspace(-1, 1, size))).mean() < 0.025,
        "Burn mask distance field",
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
            "Spine roughness p5/p95",
            rough.round(3),
            "tear X/Y contrast",
            round(float(dx / dy), 3),
        )
    rgb = (
        albedo[..., :3]
        * (0.65 + 0.5 * z - 0.32 * normal[..., 0] + 0.4 * normal[..., 1])[..., None]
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
