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
    return obj


def burst_sources(rng):
    # The sustained flame comes from intersecting, shearing sheets crossing
    # the centre. Give each an independent trajectory and a different lifetime.
    def tongue(radius, keys, velocity, fuel, soot, start, end, angle, stretch):
        obj = jet(radius, keys, velocity, fuel, soot, start, end)
        # Deform the closed source mesh itself. The tapered, folded tips roll
        # into the gas without leaving spherical contact patches at the inlet.
        phase = rng.uniform(-math.pi, math.pi)
        for vertex in obj.data.vertices:
            v = vertex.co
            x, y, z = v / radius
            edge = 1 + 0.18 * math.sin(4 * x + 3 * z + phase) + rng.uniform(-0.13, 0.13)
            v.x = radius * (stretch * x + 0.19 * z) * edge
            v.y = radius * (0.78 * y + 0.22 * math.sin(3 * x + phase))
            v.z = radius * ((0.77 - 0.27 * x) * z * edge + 0.41 * x * x - 0.14)
        obj.data.update()
        turn = rng.uniform(-0.86, 0.86)
        for t, amount in [(start, 0), (end, 1)]:
            obj.rotation_euler = (
                0.35 * math.sin(phase + amount),
                -angle - turn * amount,
                0.19 * turn,
            )
            obj.keyframe_insert(data_path="rotation_euler", frame=t)

    tongue(
        0.305,
        [(1, (0, 0, -0.06)), (6, (-0.07, -0.06, 0.04)), (12, (0.13, 0, 0.09))],
        (0.20, -0.20, 0.90),
        2.6,
        0.63,
        1,
        12,
        0.32,
        1.21,
    )

    # Off-axis radial fans with a sideways component. Neighbouring lobes
    # overlap, split and shed fuel at unequal distances from the ignition.
    for angle, count in [(-2.51, 4), (-1.21, 3), (-0.19, 4), (1.04, 3), (2.27, 5)]:
        for _ in range(count):
            theta = angle + rng.uniform(-0.69, 0.65)
            u, v = math.cos(theta), math.sin(theta)
            depth = rng.uniform(-0.25, 0.19)
            reach = rng.uniform(0.55, 1.05)
            bend = rng.uniform(-0.33, 0.24)
            offset = rng.uniform(-0.18, 0.18)
            start = rng.randint(1, 5)
            end = rng.randint(15, 27)
            keys = []
            for frame, fraction in [(start, 0.07), (start + 6, 0.65), (end, 1.0)]:
                r = reach * fraction
                shear = offset + bend * fraction**2
                keys.append(
                    (
                        frame,
                        (u * r - v * shear, depth * (0.5 + fraction), v * r + u * shear - 0.07),
                    )
                )
            speed = rng.uniform(0.42, 1.15)
            curl = rng.uniform(0.28, 1.04)
            tongue(
                rng.uniform(0.086, 0.169),
                keys,
                (speed * u - curl * v, depth, speed * v + curl * u),
                rng.uniform(0.67, 1.61),
                rng.uniform(0.26, 0.77),
                start,
                end,
                theta,
                rng.uniform(1.15, 1.94),
            )

    # Keep fresh fuel inside the blast as the leading edge cools. The last
    # two ribbons pass through the origin until the release to drifting soot.
    for i in range(8):
        angle = rng.uniform(-math.pi, math.pi)
        start = 3 + 2 * i
        end = rng.randint(27, 39) if i < 6 else 43 + (i - 6)
        x = rng.uniform(-0.24, 0.18) if i < 6 else 0.0
        z = rng.uniform(-0.23, 0.16) if i < 6 else -0.06
        depth = rng.uniform(-0.35, -0.15)
        drift = rng.uniform(0.08, 0.33) if i < 6 else 0.075
        keys = []
        for f in range(start, end + 5, 4):
            phase = angle + 0.18 * f
            keys.append(
                (
                    f,
                    (
                        x + drift * math.cos(phase),
                        depth + 0.06 * math.cos(phase * 1.3),
                        z + drift * math.sin(phase) + 0.004 * (f - start),
                    ),
                )
            )
        tongue(
            rng.uniform(0.124, 0.218),
            keys,
            (-1.6 * z, -0.18, 0.61 + 1.6 * x),
            rng.uniform(0.68, 1.43),
            rng.uniform(0.14, 0.33),
            start,
            end,
            angle,
            rng.uniform(1.47, 2.42),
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
    gas.vorticity = 2.42 if burst else 2
    gas.flame_vorticity = 1.9 if burst else 1.5
    gas.burning_rate = 1.93 if burst else 1.20
    gas.alpha = -0.006
    gas.beta = 0.014 if burst else 0.08
    gas.use_dissolve_smoke = True
    gas.dissolve_speed = 12 if burst else 8
    gas.use_dissolve_smoke_log = True
    (burst_sources if burst else plume_sources)(rng)
    bpy.ops.object.effector_add(type="TURBULENCE")
    wind = bpy.context.object.field
    wind.strength = 1.86 if burst else 1.74
    wind.size = 0.24 if burst else 0.31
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
