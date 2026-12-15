"""One folded, chipped flake of hot charcoal per particle, lit from six directions."""

from math import sin, tau
from pathlib import Path
import random
import sys

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, lights, material, render


# Cross-sections along the grain. Closely spaced reversals cut chips out
# of the edge while the two ends taper to separate, off-axis points.
SECTIONS = [
    (-1.06, -0.162, -0.146),
    (-0.74, -0.140, -0.016),
    (-0.64, -0.205, 0.018),
    (-0.50, -0.168, 0.027),
    (-0.44, -0.133, 0.102),
    (-0.38, -0.214, 0.083),
    (-0.20, -0.244, 0.168),
    (-0.07, -0.169, 0.185),
    (0.04, -0.145, 0.122),
    (0.11, -0.121, 0.223),
    (0.27, -0.135, 0.179),
    (0.38, -0.024, 0.165),
    (0.43, -0.054, 0.116),
    (0.51, -0.044, 0.193),
    (0.74, 0.110, 0.246),
    (0.82, 0.151, 0.206),
    (1.06, 0.262, 0.274),
]


def flake(rng):
    vertices, faces, materials = [], [], []
    # Ten points around a thin lenticular section. The first and last
    # facets on each face expose the narrow incandescent fracture lip.
    for z, left, right in SECTIONS:
        width = right - left
        lip = min(width * 0.14, rng.uniform(0.009, 0.021))
        fold = left + width * rng.uniform(0.32, 0.60)
        bend = 0.10 * sin(3.6 * z + 0.7) + rng.uniform(-0.013, 0.013)
        for side in [-1, 1]:
            profile = [
                (left, 0.005),
                (left + lip, 0.018),
                (fold, 0.031),
                (right - lip, 0.016),
                (right, 0.005),
            ]
            for x, depth in profile if side == -1 else reversed(profile):
                y = bend + (x - fold) * 0.47 * sin(4 * z) + side * depth * min(1, width / 0.17)
                vertices.append((x, y, z))
    for index in range(len(SECTIONS) - 1):
        for k in range(10):
            a = index * 10 + k
            b = index * 10 + (k + 1) % 10
            faces.extend([(a, b, b + 10), (a, b + 10, a + 10)])
            materials.extend([0 if k in (1, 2, 6, 7) else 1] * 2)
    end = len(vertices)
    faces.extend([tuple(reversed(range(10))), tuple(range(end - 10, end))])
    materials.extend([1, 1])
    mesh = bpy.data.meshes.new("Fractured charcoal")
    mesh.from_pydata(vertices, [], faces)
    mesh.update()
    obj = bpy.data.objects.new(mesh.name, mesh)
    bpy.context.collection.objects.link(obj)
    bevel = obj.modifiers.new("Cut facets", "BEVEL")
    bevel.width = 0.002
    bevel.segments = 2
    bevel.angle_limit = 0.56
    return obj, materials


def surface(obj, hot):
    tree, bs = material(obj)
    bs.inputs["Base Color"].default_value = (0.105, 0.091, 0.074, 1)
    bs.inputs["Roughness"].default_value = 0.91
    node, link = tree.nodes.new, tree.links.new
    coord = node("ShaderNodeTexCoord")
    grain = node("ShaderNodeVectorMath")
    grain.operation = "MULTIPLY"
    grain.inputs[1].default_value = (7.4, 4.2, 1.6)
    link(coord.outputs["Object"], grain.inputs[0])
    noise = node("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 3.8
    noise.inputs["Detail"].default_value = 4
    link(grain.outputs[0], noise.inputs["Vector"])
    ramp = node("ShaderNodeValToRGB")
    stops = ramp.color_ramp.elements
    stops[0].position = 0.30
    stops[1].position = 0.71
    if hot:
        stops[0].color = (0.071, 0.003, 0, 1)
        stops.new(0.47).color = (0.59, 0.083, 0.002, 1)
        stops[2].color = (1.0, 0.54, 0.068, 1)
        bs.inputs["Emission Strength"].default_value = 11.0
    else:
        stops[0].color = (0.002, 0.0002, 0, 1)
        stops[1].color = (0.41, 0.032, 0.001, 1)
        stops.new(0.58).color = (0.018, 0.0008, 0, 1)
        bs.inputs["Emission Strength"].default_value = 1.0
        bump = node("ShaderNodeBump")
        bump.inputs["Distance"].default_value = 0.009
        link(noise.outputs["Fac"], bump.inputs["Height"])
        link(bump.outputs["Normal"], bs.inputs["Normal"])
    link(noise.outputs["Fac"], ramp.inputs[0])
    link(ramp.outputs[0], bs.inputs["Emission Color"])


sc, args = setup(120, 248, 2.45)
lights()
ember, slots = flake(random.Random(args.seed))
surface(ember, False)
surface(ember, True)
for polygon, slot in zip(ember.data.polygons, slots, strict=True):
    polygon.material_index = slot
for frame in range(1, 17):
    t = (frame - 1) * tau / 16
    ember.rotation_euler = (0.29 + 0.63 * sin(t + 0.12), t + 0.31, 0.23 + 1.38 * sin(t - 0.71))
    render(sc, args, "fire_embers", frame)
