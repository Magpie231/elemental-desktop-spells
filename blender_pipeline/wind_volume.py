"""Aeromancy in the XZ camera plane. Smoke carries momentum beyond each moving inlet."""

from math import sin, cos, atan2
import os
import random

import bpy
from common_rig import setup, lights, material, render


def arc(u):
    # Open to the left, with the upper tip lifted by the passing gust.
    return 0.71 - 1.57 * u * u + 0.19 * u, 1.21 * u + 0.12 * u * u


def inlet(keys, thickness, density, velocity):
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2, radius=1)
    obj = bpy.context.object
    obj.hide_render = True
    for v in obj.data.vertices:
        v.co.z += 0.32 * v.co.x**2
        v.co.x *= thickness * 2.2
        v.co.y *= thickness
        v.co.z *= thickness * 0.72
    obj.data.update()
    mod = obj.modifiers.new("Shear", "FLUID")
    mod.fluid_type = "FLOW"
    bpy.context.view_layer.update()
    flow = mod.flow_settings
    flow.flow_type = "SMOKE"
    flow.flow_behavior = "INFLOW"
    flow.surface_distance = 0.7
    flow.density = density
    flow.use_initial_velocity = True
    flow.velocity_factor = 0.018
    flow.velocity_coord = velocity
    flow.subframes = 2
    for t, x, y, z, tilt in keys:
        obj.location = (x, y, z)
        obj.rotation_euler.y = -tilt
        for prop in ("location", "rotation_euler"):
            obj.keyframe_insert(data_path=prop, frame=t)
    for frame, active in [(0, False), (keys[0][0], True), (keys[-1][0] + 1, False)]:
        flow.use_inflow = active
        flow.keyframe_insert(data_path="use_inflow", frame=frame)


def ribbon(rng):
    # Counterflow across the thin interfaces rolls the two sheets into billows.
    for j in range(7):
        start = 1 + j % 4
        depth = rng.uniform(-0.28, 0.26)
        phase = rng.uniform(-0.6, 0.6)
        height = (j - 3) * 0.106
        keys = []
        for i in range(7):
            t = start + 3 * i
            x = -1.13 + i * 0.34
            z = height + 0.52 * sin(3.7 * x + phase) + 0.1 * x
            keys.append((t, x, depth, z, 0.81 * cos(3.7 * x + phase)))
        speed = 1.34 if j % 3 else -1.08
        inlet(
            keys,
            rng.uniform(0.063, 0.12),
            rng.uniform(0.38, 0.92),
            (speed, -depth * 0.6, 0.53 * sin(j * 2.26)),
        )


def wake(rng):
    # Overlap the tangents of the crescent. Each short sheet peels off
    # behind the moving tip on a slightly different path through the air.
    for j in range(19):
        u = (j - 9) / 10 + rng.uniform(-0.016, 0.016)
        depth = rng.uniform(-0.08, 0.12)
        start = 1 + int(4.75 * (1 + u))
        keys = []
        for i in range(5):
            drift = i / 4
            v = u + 0.055 * sin(6 * u + drift * 3)
            x, z = arc(v)
            keys.append(
                (
                    start + i * 3,
                    x - 0.31 + 0.37 * drift + 0.065 * sin(8 * u + drift * 2),
                    depth,
                    z,
                    atan2(1.21 + 0.24 * v, 0.19 - 3.14 * v),
                )
            )
        inlet(
            keys,
            rng.uniform(0.068, 0.107),
            rng.uniform(0.32, 0.86),
            (-0.74 - 1.32 * rng.random(), -0.7 * depth, -0.56 * u + 0.68 * cos(12 * u)),
        )


def simulate(sc, args, slash):
    bpy.ops.mesh.primitive_cube_add(size=3.55)
    domain = bpy.context.object
    domain.scale.y = 0.43
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    mod = domain.modifiers.new("Vapor", "FLUID")
    mod.fluid_type = "DOMAIN"
    bpy.context.view_layer.update()
    gas = mod.domain_settings
    gas.domain_type = "GAS"
    gas.cache_directory = str(args.out_dir / ("slash_vdb" if slash else "mist_vdb"))
    gas.cache_type = "ALL"
    gas.cache_data_format = "OPENVDB"
    gas.cache_frame_start = 1
    gas.cache_frame_end = sc.frame_end = 64
    gas.resolution_max = 128 if args.hero else 64
    gas.use_adaptive_domain = True
    gas.adapt_margin = 5
    gas.additional_res = 0
    gas.use_noise = True
    gas.noise_scale = 2
    gas.noise_strength = 1.26
    gas.time_scale = 0.39 if slash else 0.34
    gas.vorticity = 2.45
    gas.alpha, gas.beta = -0.012, 0.045
    gas.use_dissolve_smoke = True
    gas.dissolve_speed = 19
    gas.use_dissolve_smoke_log = True
    (wake if slash else ribbon)(random.Random(args.seed))
    bpy.ops.object.effector_add(type="TURBULENCE")
    wind = bpy.context.object.field
    wind.seed = args.seed % 128
    wind.strength = 1.33
    wind.size = 0.275
    bpy.context.view_layer.objects.active = domain
    domain.select_set(True)
    sc.frame_set(1)
    if "FINISHED" not in bpy.ops.fluid.bake_all():
        raise RuntimeError("Mantaflow bake failed")
    return domain


def bake(slash):
    name = "wind_slash" if slash else "smoke_ribbon"
    sc, args = setup(248, 504, 3.06, True)
    sc.cycles.volume_step_rate = 1.04
    lights()
    if args.vdb_dir:
        files = sorted(args.vdb_dir.glob("*.vdb"))
        if len(files) != 64:
            raise ValueError("Expected 64 ordered VDBs")
        bpy.ops.object.volume_add()
        volume = bpy.context.object
    else:
        os.chdir(args.out_dir)
        volume = simulate(sc, args, slash)
    tree, shader = material(volume, True)
    shader.inputs["Color"].default_value = (0.76, 0.81, 0.86, 1)
    shader.inputs["Density"].default_value = 4.65
    if slash:
        from wind_front import front

        edges = front()
    for frame in range(1, 65):
        if args.vdb_dir:
            volume.data.filepath = str(files[frame - 1])
        if slash:
            edges(frame)
        render(sc, args, name, frame)
