"""Radial FLIP launch. The liquid cache stays with the intermediate EXRs."""

from math import cos, sin, tau
from pathlib import Path
import random
import sys
import bpy
from mathutils import Matrix

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, render
from water_mesh import water, surface, beads


def simulate(sc, args):
    cache = (args.vdb_dir or args.out_dir) / "crown"
    sc.frame_end = 64
    rng = random.Random(args.seed)
    # A segmented annular slug. Each sector has its own initial momentum
    # so the rim stretches into fingers and breaks at different heights.
    for j in range(18):
        a = tau * j / 18
        x, y = cos(a), sin(a)
        bpy.ops.mesh.primitive_uv_sphere_add(
            segments=16,
            ring_count=10,
            radius=0.139,
            location=(0.39 * x, 0.39 * y, -0.86),
        )
        obj = bpy.context.object
        obj.hide_render = True
        obj.scale.z = rng.uniform(1.0, 1.8)
        mod = obj.modifiers.new("Launch", "FLUID")
        mod.fluid_type = "FLOW"
        bpy.context.view_layer.update()
        flow = mod.flow_settings
        flow.flow_type = "LIQUID"
        flow.flow_behavior = "GEOMETRY"
        flow.use_initial_velocity = True
        speed = rng.uniform(1.0, 1.85)
        flow.velocity_coord = (
            speed * x - 0.5 * y,
            speed * y + 0.5 * x,
            rng.uniform(3.5, 6.1),
        )
    bpy.ops.mesh.primitive_cube_add(size=4.2)
    domain = bpy.context.object
    domain.hide_render = True
    mod = domain.modifiers.new("FLIP", "FLUID")
    mod.fluid_type = "DOMAIN"
    bpy.context.view_layer.update()
    d = mod.domain_settings
    d.domain_type = "LIQUID"
    d.cache_directory = str(cache)
    d.cache_type = "ALL"
    d.cache_frame_end = sc.frame_end
    d.resolution_max = 112 if args.hero else 72
    d.simulation_method = "FLIP"
    d.flip_ratio = 0.96
    d.use_mesh = True
    d.mesh_scale = 2
    d.time_scale = 0.73
    for side in ("front", "back", "left", "right", "top", "bottom"):
        setattr(d, "use_collision_border_" + side, False)
    if "FINISHED" not in bpy.ops.fluid.bake_all():
        raise RuntimeError("Liquid bake failed")
    return domain


def ejecta(frame, mat, seed):
    """Resolve thin sheets and the spray below FLIP grid resolution."""
    rng = random.Random(seed)
    t = (frame - 1) * 0.023 + 0.017
    verts, faces = [], []
    n = 384
    for i in range(n):
        a = tau * i / n
        fingers = (0.5 + 0.5 * cos(13 * a + 1.3 * sin(5 * a) + 0.5 * sin(21 * a))) ** 1.35
        lift = (
            4.64
            + 1.18 * fingers
            + 0.44 * sin(7 * a)
            + 0.33 * sin(3 * a + 1)
            + 0.12 * sin(37 * a)
        )
        h = max(0.005, t * (lift - 4.905 * t))
        for j in range(33):
            f = j / 32
            b = (
                a
                + 0.53 * t * f
                + 0.057 * sin(6 * a + 5 * f + t * 7)
                + 0.024 * sin(11 * a - 7 * f + t * 8)
            )
            rim = 0.025 * sin(17 * a + f * 9 - t * 9) + 0.015 * sin(31 * a + 6 * f)
            r = (
                0.37
                + min(t, 0.63)
                * (
                    0.75
                    + 0.94 * f**2
                    + 0.22 * cos(6 * a + 2 * f)
                    + 0.5 * fingers * f**3
                    + 0.11 * sin(9 * a + 7 * f - t * 11)
                )
                + rim
            )
            z = -0.93 + h * (1 - (1 - f) ** 1.42) + rim + 0.046 * sin(15 * a + 9 * f - 8 * t)
            verts.append((r * cos(b), r * sin(b), z))
            k, l = i * 33 + j, (i + 1) % n * 33 + j
            if j and t < 1.31:
                faces.append((k - 1, l - 1, l, k))
    obj = surface("Lamella", verts, faces, mat)
    obj.rotation_euler.x = 0.46
    obj.modifiers.new("Water film", "SOLIDIFY").thickness = 0.019
    verts, faces, spray = [], [], []
    for i in range(460):
        a = tau * rng.random()
        dt = t - rng.uniform(-0.025, 0.28)
        v = rng.uniform(1, 3.6)
        vz = rng.uniform(3.65, 7.35)
        r = 0.37 + v * dt
        z = -0.84 + dt * (vz - 4.905 * dt)
        size = 0.006 + 0.036 * rng.random() ** 3
        if dt > 0 and z > -1.2:
            spray.append(
                (
                    (r * cos(a), r * sin(a), z),
                    (v * cos(a), v * sin(a), vz - 9.81 * dt),
                    size,
                )
            )
    beads(verts, faces, spray)
    drops = surface("Spray", verts, faces, mat)
    drops.rotation_euler.x = 0.46
    return obj, drops


sc, args = setup(248, 504, 3.6, volume=True)
domain = simulate(sc, args)
mat = water()
for frame in range(1, 65):
    sc.frame_set(frame)
    fluid = domain.evaluated_get(bpy.context.evaluated_depsgraph_get())
    mesh = bpy.data.meshes.new_from_object(fluid)
    mesh.transform(Matrix.Rotation(0.46, 4, "X") @ domain.matrix_world)
    mesh.materials.append(mat)
    mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
    obj = bpy.data.objects.new("Crown", mesh)
    # An empty Mantaflow domain evaluates to its original box.
    obj.hide_render = len(mesh.vertices) == 8 and len(mesh.polygons) == 6
    bpy.context.collection.objects.link(obj)
    print("Liquid", frame, len(mesh.vertices), tuple(obj.dimensions), flush=True)
    extras = ejecta(frame, mat, args.seed)
    render(sc, args, "water_splash", frame)
    for extra in extras:
        skin = extra.data
        bpy.data.objects.remove(extra, do_unlink=True)
        bpy.data.meshes.remove(skin)
    bpy.data.objects.remove(obj, do_unlink=True)
    bpy.data.meshes.remove(mesh)
