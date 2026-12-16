"""One closed teardrop, with surface tension oscillation during free rotation."""

from math import sin, cos, tau
from pathlib import Path
import sys
import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, render
from water_mesh import water

sc, args = setup(120, 248, 2.64)
mat = water()
bpy.ops.mesh.primitive_uv_sphere_add(segments=64, ring_count=48)
drop = bpy.context.object
drop.data.materials.append(mat)
drop.data.polygons.foreach_set("use_smooth", [True] * len(drop.data.polygons))
drop.modifiers.new("Meniscus", "SUBSURF").render_levels = 1
rest = [v.co.copy() for v in drop.data.vertices]
for frame in range(1, 17):
    t = tau * (frame - 1) / 16
    stretch = 1 + 0.074 * cos(3 * t + args.seed % 13)
    for vertex, (x, y, z) in zip(drop.data.vertices, rest):
        r = 0.68 * (1 - 0.46 * z - 0.19 * z * z) / stretch**0.5
        vertex.co = (x * r + 0.22 * z**3, y * r, 1.08 * z * stretch)
    drop.rotation_euler = (0.38 * sin(t), t - 0.31, 0.54 * sin(t + 0.5))
    render(sc, args, "water_droplets", frame)
