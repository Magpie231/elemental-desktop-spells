"""Shared headless Cycles setup. Camera looks along +Y with Z up."""

import argparse
from pathlib import Path
import sys
import warnings
import bpy
from mathutils import Vector

DIRECTIONS = dict(
    Right=(1, 0, 0),
    Left=(-1, 0, 0),
    Top=(0, 0, 1),
    Bottom=(0, 0, -1),
    # SUN emits along local -Z. These are source positions relative to the subject.
    Back=(0, 1, 0),
    Front=(0, -1, 0),
)


def setup(preview, hero, span, volume=False):
    parser = argparse.ArgumentParser()
    parser.add_argument("--tier", choices=["preview", "hero"], required=True)
    parser.add_argument("--out-dir", type=Path, required=True)
    parser.add_argument("--seed", type=int, default=4201)
    if volume:
        parser.add_argument("--vdb-dir", type=Path)
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    args.out_dir = args.out_dir.resolve()
    args.out_dir.mkdir(exist_ok=True, parents=True)
    args.hero = args.tier == "hero"
    if volume and args.vdb_dir:
        args.vdb_dir = args.vdb_dir.resolve()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    sc.render.resolution_x = sc.render.resolution_y = hero if args.hero else preview
    sc.render.resolution_percentage = 100
    sc.render.fps = 30
    sc.render.film_transparent = True
    sc.render.use_persistent_data = True
    sc.cycles.samples = 128 if args.hero else 32
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.seed = args.seed
    sc.cycles.use_denoising = True
    sc.cycles.denoiser = "OPENIMAGEDENOISE"
    sc.cycles.denoising_input_passes = "RGB_ALBEDO_NORMAL"
    sc.cycles.max_bounces = 3
    sc.cycles.volume_bounces = 1
    prefs = bpy.context.preferences.addons["cycles"].preferences
    try:
        prefs.compute_device_type = "HIP"
        prefs.refresh_devices()
        for d in prefs.devices:
            d.use = d.type == "HIP" and "7900 XT" in d.name
        if not any(d.use for d in prefs.devices):
            raise RuntimeError("RX 7900 XT unavailable")
        sc.cycles.device = "GPU"
    except (TypeError, RuntimeError) as e:
        warnings.warn(f"HIP enumeration failed ({e}), using Cycles CPU")
        sc.cycles.device = "CPU"
    sc.display_settings.display_device = "sRGB"
    sc.view_settings.view_transform = "Raw"
    sc.view_settings.look = "None"
    sc.view_settings.exposure = 0
    sc.sequencer_colorspace_settings.name = "Linear Rec.709"
    fmt = sc.render.image_settings
    fmt.media_type = "MULTI_LAYER_IMAGE"
    fmt.color_depth = "16"
    fmt.exr_codec = "PIZ"
    bpy.ops.object.camera_add(location=(0, -8, 0), rotation=(1.57079632679, 0, 0))
    sc.camera = bpy.context.object
    sc.camera.data.type = "ORTHO"
    sc.camera.data.ortho_scale = span
    layer = bpy.context.view_layer
    layer.use_pass_emit = True
    layer.name = "Bake"
    if volume:
        sc.cycles.volume_step_rate = 0.7
    return sc, args


def lights():
    layer = bpy.context.view_layer
    for name, axis in DIRECTIONS.items():
        layer.lightgroups.add(name=name)
        bpy.ops.object.light_add(type="SUN", location=axis)
        sun = bpy.context.object
        sun.rotation_euler = Vector(axis).to_track_quat("Z", "Y").to_euler()
        sun.data.energy = 3.0
        sun.data.angle = 0.08
        sun.lightgroup = name


def material(obj, volume=False):
    mat = bpy.data.materials.new(obj.name)
    obj.data.materials.append(mat)
    tree = mat.node_tree
    tree.nodes.clear()
    out = tree.nodes.new("ShaderNodeOutputMaterial")
    shader = tree.nodes.new("ShaderNodeVolumePrincipled" if volume else "ShaderNodeBsdfPrincipled")
    tree.links.new(shader.outputs[0], out.inputs["Volume" if volume else "Surface"])
    return tree, shader


def render(sc, args, name, frame=1):
    sc.frame_set(frame)
    sc.render.filepath = str(args.out_dir / f"{name}_{frame:03}.exr")
    bpy.ops.render.render(write_still=True)
