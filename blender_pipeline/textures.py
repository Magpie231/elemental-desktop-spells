"""GPU blocks via ISPC, KTX2 container and DFD via Khronos KTX-Software."""

import hashlib
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import subprocess
import tempfile
import cv2
import imagecodecs
import ispc_texcomp as ispc
import numpy as np

FORMATS = {
    4: "BC4_UNORM_BLOCK",
    5: "BC5_UNORM_BLOCK",
    6: "BC6H_UFLOAT_BLOCK",
    7: "BC7_UNORM_BLOCK",
}


def hdr_blocks(pixels, limit):
    # BC6H_UFLOAT interprets even a signed half-zero as a large positive
    # endpoint. Clear sign bits and retry blocks with endpoint overshoot.
    height, width = pixels.shape[:2]
    rows = (
        pixels.reshape(height // 4, 4, width // 4, 4, 4)
        .transpose(0, 2, 1, 3, 4)
        .reshape(-1, 4, 4, 4)
    )
    result = np.empty((len(rows), 16), "u1")
    todo = np.arange(len(rows))
    for profile, gain in [
        ("basic", 1),
        ("veryfast", 1),
        ("slow", 0.97),
        ("basic", 0.86),
        ("fast", 0.72),
        ("veryfast", 0.5),
    ]:
        block = np.ascontiguousarray(rows[todo] * np.float16(gain))
        surface = ispc.RGBASurface(block.tobytes(), 4, len(block) * 4, 32)
        raw = ispc.compress_blocks_bc6h(surface, ispc.BC6HEncSettings.from_profile(profile))
        decoded = imagecodecs.bcn_decode(raw, 6, shape=(len(block) * 4, 4, 3)).reshape(
            -1, 4, 4, 3
        )
        result[todo] = np.frombuffer(raw, "u1").reshape(-1, 16)
        todo = todo[decoded.max(axis=(1, 2, 3)) > limit * 1.005]
        if not len(todo):
            return result.tobytes()
    raise ValueError("BC6H endpoint overshoot")


def encode_strip(image, bc, limit):
    h, w = image.shape[:2]
    image = np.pad(image, ((0, -h % 4), (0, -w % 4), (0, 0)), mode="edge")
    if bc == 6:
        pixels = np.ones((*image.shape[:2], 4), dtype="<f2")
        pixels[..., :3] = np.maximum(image, 0.0)
        return hdr_blocks(np.abs(pixels), limit)
    else:
        pixels = np.rint(image.clip(0, 1) * 255).astype("u1")
    surface = ispc.RGBASurface(
        pixels.tobytes(), pixels.shape[1], pixels.shape[0], pixels.strides[0]
    )
    if bc == 7:
        return ispc.compress_blocks_bc7(
            surface, ispc.BC7EncSettings.from_profile("alpha_basic")
        )
    return (ispc.compress_blocks_bc5 if bc == 5 else ispc.compress_blocks_bc4)(surface)


def encode(image, bc, limit):
    # ISPC releases the GIL. Split only at whole block rows and concatenate
    # in raster order. Bounded strips keep BC6H scratch buffers small at 4K.
    if len(image) < 512:
        return encode_strip(image, bc, limit)
    with ThreadPoolExecutor(max_workers=6) as workers:
        strips = (image[y : y + 128] for y in range(0, len(image), 128))
        return b"".join(workers.map(lambda strip: encode_strip(strip, bc, limit), strips))


def write(path, data, bc=None):
    height, width = data.shape[:2]
    limit = float(data.max())
    with tempfile.TemporaryDirectory() as tmp:
        levels = []
        while True:
            raw = Path(tmp) / str(len(levels))
            raw.write_bytes(encode(data, bc, limit) if bc else data.tobytes())
            levels.append(raw)
            if bc is None or data.shape[:2] == (1, 1):
                break
            # Tile dimensions are powers of two. Box filtering stays within each
            # tile until one texel per tile. Shaders must clamp LOD before that.
            h, w = data.shape[:2]
            data = cv2.resize(
                data, (max(w // 2, 1), max(h // 2, 1)), interpolation=cv2.INTER_AREA
            )
            if data.ndim == 2:
                data = data[..., None]
        path.parent.mkdir(exist_ok=True, parents=True)
        subprocess.run(
            [
                "ktx",
                "create",
                "--raw",
                "--format",
                FORMATS.get(bc, "R8_UNORM"),
                "--width",
                str(width),
                "--height",
                str(height),
                "--levels",
                str(len(levels)),
                *levels,
                path,
            ],
            check=True,
        )
        subprocess.run(["ktx", "validate", path], check=True)
    return hashlib.sha256(path.read_bytes()).hexdigest()
