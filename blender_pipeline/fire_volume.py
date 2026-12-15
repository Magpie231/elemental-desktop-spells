"""Mantaflow fire and soot, orthographic XZ camera, 64-frame OpenVDB cache."""

import math
import os
import random
import bpy
from common_rig import setup, lights, material, render


def jet(radius, keys, velocity, fuel, smoke, start, stop):
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2, radius=radius)
    obj = bpy.context.object
    obj.hide_render = True
    mod = obj.modifiers.new("Combustion", "FLUID")
    mod.fluid_type = "FLOW"
    bpy.context.view_layer.update()
    flow = mod.flow_settings
    flow.flow_type = "BOTH"
    flow.flow_behavior = "INFLOW"
    flow.surface_distance = 0.65
    flow.fuel_amount = fuel
    flow.density = smoke
    flow.use_initial_velocity = True
    flow.velocity_factor = 0.075
    flow.velocity_coord = velocity
    flow.velocity_normal = 0.08
    flow.subframes = 1
    for frame, pos in keys:
        obj.location = pos
        obj.keyframe_insert(data_path="location", frame=frame)
    for frame, active in [(0, False), (start, True), (stop, False)]:
        flow.use_inflow = active
        flow.keyframe_insert(data_path="use_inflow", frame=frame)


def burst_sources(rng):
    jet(0.315, [(1, (0, 0, -0.08))], (0, 0, 0.8), 2.6, 0.7, 1, 10)
    # Each advancing lobe peels off the hot centre at a different speed.
    for i in range(19):
        p = math.tau * (i + rng.uniform(-0.27, 0.27)) / 19
        u, v = math.cos(p), math.sin(p)
        depth = rng.uniform(-0.24, 0.24)
        reach = rng.uniform(0.70, 1.05)
        end = rng.randrange(14, 24)
        keys = []
        for frame, r in [(1, 0.17), (7, reach * 0.67), (end, reach)]:
            keys.append((frame, (u * r, depth * r, v * r - 0.11)))
        jet(
            rng.uniform(0.093, 0.18),
            keys,
            (u * 0.53, depth, v * 0.53),
            rng.uniform(0.65, 1.65),
            rng.uniform(0.33, 0.86),
            1,
            end + 1,
        )
    # Secondary, fuel-rich pockets persist inside the cooling shell.
    for i in range(7):
        p = math.tau * i / 7
        jet(
            0.13,
            [(1, (0.48 * math.cos(p), -0.15, 0.43 * math.sin(p)))],
            (0.21 * math.cos(p), -0.12, 0.51),
            0.64,
            0.21,
            8,
            rng.randrange(27, 44),
        )


def plume_sources(rng):
    for i in range(-6, 7):
        x = i * 0.115
        phase = rng.uniform(0, math.tau)
        keys = []
        for frame in range(1, 71, 5):
            p = frame * 0.24 + phase
            keys.append(
                (
                    frame,
                    (
                        x + 0.065 * math.cos(p),
                        0.13 * math.sin(p),
                        -0.95 + 0.16 * abs(x) + 0.05 * math.sin(1.6 * p),
                    ),
                )
            )
        jet(
            rng.uniform(0.086, 0.147),
            keys,
            (rng.uniform(-0.63, 0.63), 0.24 * math.cos(phase), rng.uniform(1.25, 2.75)),
            rng.uniform(0.6, 1.45),
            rng.uniform(0.12, 0.36),
            1,
            65,
        )
    # Staggered tongues of fuel rise away from the source, leaving soot wakes.
    for i in range(20):
        start = 1 + 3 * i
        x = rng.uniform(-0.74, 0.74)
        drift = rng.uniform(-0.3, 0.3)
        top = rng.uniform(-0.26, 0.32)
        jet(
            rng.uniform(0.08, 0.13),
            [(start, (x, -0.2, -0.87)), (start + 7, (x + drift, -0.12, top))],
            (drift, 0.3, 2.3),
            0.91,
            0.24,
            start,
            start + 8,
        )


def simulate(scene, args, burst):
    rng = random.Random(args.seed)
    bpy.ops.mesh.primitive_cube_add(size=3.65)
    domain = bpy.context.object
    domain.scale.y = 0.47
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    mod = domain.modifiers.new("Thermal domain", "FLUID")
    mod.fluid_type = "DOMAIN"
    bpy.context.view_layer.update()
    gas = mod.domain_settings
    gas.domain_type = "GAS"
    gas.cache_directory = str(args.out_dir / ("burst_vdb" if burst else "plume_vdb"))
    gas.cache_type = "ALL"
    gas.cache_data_format = "OPENVDB"
    gas.cache_frame_start = 1
    gas.cache_frame_end = scene.frame_end = 64
    gas.resolution_max = 160 if args.hero else 68
    gas.use_adaptive_domain = True
    gas.adapt_margin = 5
    gas.additional_res = 0
    gas.use_noise = True
    gas.noise_scale = 3 if args.hero else 2
    gas.noise_strength = 1.15
    gas.time_scale = 0.45 if burst else 0.70
    gas.vorticity = 2
    gas.flame_vorticity = 1.5
    gas.burning_rate = 1.93 if burst else 1.20
    gas.alpha = -0.006
    gas.beta = 0.014 if burst else 0.08
    gas.use_dissolve_smoke = True
    gas.dissolve_speed = 12 if burst else 8
    gas.use_dissolve_smoke_log = True
    (burst_sources if burst else plume_sources)(rng)
    bpy.ops.object.effector_add(type="TURBULENCE")
    wind = bpy.context.object.field
    wind.strength = 1.08 if burst else 1.74
    wind.size = 0.31
    wind.seed = args.seed % 128
    bpy.context.view_layer.objects.active = domain
    domain.select_set(True)
    scene.frame_set(1)
    if "FINISHED" not in bpy.ops.fluid.bake_all():
        raise RuntimeError("Mantaflow bake failed")
    return domain


def bake(burst):
    name = "fire_burst" if burst else "fire_plume"
    scene, args = setup(248, 504, 3.18 if burst else 3.16, True)
    scene.cycles.volume_step_rate = 1.12
    lights()
    if args.vdb_dir:
        files = sorted(args.vdb_dir.glob("*.vdb"))
        if len(files) != 64:
            raise ValueError("Expected 64 ordered OpenVDB frames")
        bpy.ops.object.volume_add()
        volume = bpy.context.object
    else:
        os.chdir(args.out_dir)
        volume = simulate(scene, args, burst)
    tree, shader = material(volume, True)
    shader.inputs["Density"].default_value = 3.25
    shader.inputs["Color"].default_value = (0.73, 0.73, 0.73, 1)
    # Keep integrated flame energy linear for the thermal transfer in the packer.
    info = tree.nodes.new("ShaderNodeVolumeInfo")
    tree.links.new(info.outputs["Flame"], shader.inputs["Emission Color"])
    shader.inputs["Emission Strength"].default_value = 12
    for frame in range(1, 65):
        if args.vdb_dir:
            volume.data.filepath = str(files[frame - 1])
        render(scene, args, name, frame)
