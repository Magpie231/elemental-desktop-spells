"""Faceted crystal in a cage of split, hot gold splinters."""

import math
from pathlib import Path
import random
import sys
import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, lights, material, render

sc, args = setup(120, 248, 2.6)
lights()
rng = random.Random(args.seed)
bpy.ops.object.empty_add()
pivot = bpy.context.object
for i in range(5):
    radius = 0.24 if not i else rng.uniform(0.05, 0.105)
    height = 0.98 if not i else rng.uniform(0.38, 0.68)
    verts = [(0, 0, -height), (0.04, 0, height)]
    for j in range(5):
        angle = math.tau * j / 5
        verts.append((radius * math.cos(angle), radius * math.sin(angle), rng.uniform(-0.17, 0.17)))
    faces = [(tip, 2 + j, 2 + (j + step) % 5) for tip, step in [(1, 1), (0, -1)] for j in range(5)]
    mesh = bpy.data.meshes.new("Splinter")
    mesh.from_pydata(verts, [], faces)
    obj = bpy.data.objects.new(mesh.name, mesh)
    bpy.context.collection.objects.link(obj)
    obj.parent = pivot
    if i:
        obj.location = (0.32 * math.cos(1.57 * i), 0.32 * math.sin(1.57 * i), -0.2)
        obj.rotation_euler.y = 0.3 * math.cos(1.57 * i)
    bevel = obj.modifiers.new("Cut", "BEVEL")
    bevel.width = radius * 0.1
    bevel.segments = 3
    tree, bs = material(obj)
    bs.inputs["Base Color"].default_value = (0.45, 0.45, 0.45, 1)
    bs.inputs["Roughness"].default_value = 0.34
    coords = tree.nodes.new("ShaderNodeTexCoord")
    xyz = tree.nodes.new("ShaderNodeSeparateXYZ")
    ramp = tree.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].color = (0.025, 0.012, 0.16, 1)
    ramp.color_ramp.elements[1].color = (1, 0.78, 0.32, 1)
    ramp.color_ramp.elements.new(0.54).color = (0.003, 0.025, 0.07, 1)
    ramp.color_ramp.elements.new(0.80).color = (0.08, 0.46, 0.95, 1)
    tree.links.new(coords.outputs["Generated"], xyz.inputs[0])
    tree.links.new(xyz.outputs["Z"], ramp.inputs[0])
    tree.links.new(ramp.outputs[0], bs.inputs["Emission Color"])
    bs.inputs["Emission Strength"].default_value = 8 if not i else 4
for frame in range(1, 17):
    t = (frame - 1) / sc.render.fps
    pivot.rotation_euler = (0.3 + 4 * t, 0.52 + 6 * t, 2.8 * t)
    render(sc, args, "spark_embers", frame)
