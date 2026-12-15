"""A folded, tapered silver-green leaf with a bright midrib and translucent edges."""

from math import sin, tau, pi
from pathlib import Path
import random
import sys
import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, lights, material, render

sc, args = setup(120, 248, 2.52)
lights()
rng = random.Random(args.seed)
verts, faces = [], []
# One connected lanceolate blade with a bent tip and a raised central vein.
columns = (-1, -0.91, -0.48, -0.045, 0, 0.045, 0.53, 0.94, 1)
n = len(columns)
for i in range(33):
    f = i / 32
    z = 2.18 * (f - 0.5)
    width = 0.012 + 0.228 * sin(pi * f) ** 1.13 * (1.17 - 0.43 * f)
    bend = 0.125 * sin(z * 3.3) + 0.066 * z
    for j, u in enumerate(columns):
        x = bend + width * u * (1 + 0.12 * sin(6 * z + u) + rng.uniform(-0.045, 0.045))
        y = 0.11 * sin(3 * z) + width * (
            0.52 * u * sin(z * 2.8) + 0.38 * abs(u) - 0.085 * (u == 0)
        )
        verts.append((x, y, z))
        if i and j:
            a = i * n + j
            faces.append((a - n - 1, a - n, a, a - 1))
mesh = bpy.data.meshes.new("Wind willow")
mesh.from_pydata(verts, [], faces)
mesh.update()
leaf = bpy.data.objects.new(mesh.name, mesh)
bpy.context.collection.objects.link(leaf)
for color, power in [((0.11, 0.45, 0.32, 1), 0.58), ((0.56, 1, 0.83, 1), 3.1)]:
    tree, bs = material(leaf)
    bs.inputs["Base Color"].default_value = color
    bs.inputs["Emission Color"].default_value = color
    bs.inputs["Emission Strength"].default_value = power
    bs.inputs["Roughness"].default_value = 0.34
    bs.inputs["Metallic"].default_value = 0.29
    bs.inputs["Transmission Weight"].default_value = 0.12
for face in mesh.polygons:
    face.material_index = int(face.index % (n - 1) in (0, 3, 4, 7))
    face.use_smooth = True
solid = leaf.modifiers.new("Cuticle", "SOLIDIFY")
solid.thickness = 0.018
solid.material_offset_rim = 1
for frame in range(1, 17):
    t = tau * (frame - 1) / 16
    leaf.rotation_euler = (
        0.22 * sin(2 * t + 0.3),
        t + 0.25 + 0.16 * sin(t),
        0.22 + 0.84 * sin(t - 0.31),
    )
    render(sc, args, "wind_debris", frame)
