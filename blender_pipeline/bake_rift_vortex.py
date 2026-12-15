"""A twisting line of jets rolls up around the tear, then dissipates."""

import math
import os
from pathlib import Path
import random
import sys
import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, lights, material, render


def simulate(sc, args):
    rng = random.Random(args.seed)
    bpy.ops.mesh.primitive_cube_add(size=4)
    domain = bpy.context.object
    domain.name = "Rift"
    mod = domain.modifiers.new("Vortex", "FLUID")
    mod.fluid_type = "DOMAIN"
    bpy.context.view_layer.update()
    gas = mod.domain_settings
    gas.domain_type = "GAS"
    gas.cache_directory = str(args.out_dir / "mantaflow")
    gas.cache_type = "ALL"
    gas.cache_data_format = "OPENVDB"
    gas.cache_frame_start = 1
    gas.cache_frame_end = sc.frame_end = 64
    gas.resolution_max = 160 if args.hero else 64
    gas.use_adaptive_domain = True
    gas.adapt_margin = 5
    gas.additional_res = 0
    gas.use_noise = True
    gas.noise_scale = 3 if args.hero else 2
    gas.noise_strength = 1.7
    gas.vorticity = 1.6
    gas.flame_vorticity = 1.1
    gas.burning_rate = 0.62
    gas.alpha = -0.02
    gas.beta = 0.16
    gas.use_dissolve_smoke = True
    gas.dissolve_speed = 10
    gas.use_dissolve_smoke_log = True
    for i in range(-9, 10):
        z = i * 0.126
        phase = 1.7 * i + rng.uniform(-0.35, 0.35)
        bpy.ops.mesh.primitive_ico_sphere_add(
            subdivisions=2,
            radius=0.072,
            location=(0.12 * math.sin(5 * z) + 0.043 * math.sin(phase), 0.085 * math.cos(phase), z),
        )
        jet = bpy.context.object
        jet.hide_render = True
        mod = jet.modifiers.new("Jet", "FLUID")
        mod.fluid_type = "FLOW"
        bpy.context.view_layer.update()
        f = mod.flow_settings
        f.flow_type = "BOTH"
        f.flow_behavior = "INFLOW"
        f.surface_distance = 0.8
        f.fuel_amount = rng.uniform(0.75, 1.65)
        f.density = 0.95
        f.use_initial_velocity = True
        f.velocity_normal = 0.85
        f.velocity_coord = (2.6 * math.sin(phase) - 1.6 * z, 0.65 * math.cos(phase), 0.26 * z)
        start = 1 + abs(i)
        stop = 18 + rng.randrange(7) - abs(i)
        for frame, on in [(0, False), (start, True), (stop, False)]:
            f.use_inflow = on
            f.keyframe_insert(data_path="use_inflow", frame=frame)
    bpy.ops.object.effector_add(type="VORTEX", rotation=(math.pi / 2, 0, 0))
    field = bpy.context.object.field
    field.strength = 8.5
    field.flow = 1.35
    bpy.context.view_layer.objects.active = domain
    domain.select_set(True)
    sc.frame_set(1)
    if "FINISHED" not in bpy.ops.fluid.bake_all():
        raise RuntimeError("Mantaflow bake failed")
    return domain


def plasma(domain):
    tree, shader = material(domain, True)
    shader.inputs["Density"].default_value = 6.5
    shader.inputs["Color"].default_value = (0.68, 0.68, 0.68, 1)
    info = tree.nodes.new("ShaderNodeVolumeInfo")
    ramp = tree.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].color = (0, 0, 0, 1)
    ramp.color_ramp.elements[1].color = (0.22, 0.77, 1, 1)
    for x, c in [
        (0.05, (0.009, 0.001, 0.04, 1)),
        (0.35, (0.07, 0.018, 0.38, 1)),
        (0.7, (0.045, 0.34, 1, 1)),
    ]:
        ramp.color_ramp.elements.new(x).color = c
    tree.links.new(info.outputs["Flame"], ramp.inputs[0])
    tree.links.new(ramp.outputs[0], shader.inputs["Emission Color"])
    shader.inputs["Emission Strength"].default_value = 52


sc, args = setup(248, 504, 4.15, True)
lights()
if args.vdb_dir:
    frames = sorted(args.vdb_dir.resolve().glob("*.vdb"))
    if len(frames) != 64:
        raise ValueError("Provide 64 zero-padded VDB frames, Z up, centered in a 4 m cube")
    bpy.ops.object.volume_add()
    obj = bpy.context.object
else:
    # Mantaflow writes its wavelet tile into the process working directory.
    os.chdir(args.out_dir)
    obj = simulate(sc, args)
plasma(obj)
for n in range(1, 65):
    if args.vdb_dir:
        obj.data.filepath = str(frames[n - 1])
    render(sc, args, "rift_vortex", n)
