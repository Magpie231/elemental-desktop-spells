"""Tumbling clinker and loose flakes, with recessed glowing fracture lines."""

from math import cos, sin, tau
from pathlib import Path
import random
import sys
import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, lights, material, render

sc, args = setup(120, 248, 2.55)
lights()
rng = random.Random(args.seed)
bpy.ops.object.empty_add()
pivot = bpy.context.object
for i in range(5):
    scale = 1 if not i else rng.uniform(0.16, 0.31)
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2 if not i else 1, radius=1)
    obj = bpy.context.object
    obj.parent = pivot
    for vertex in obj.data.vertices:
        v = vertex.co
        v *= rng.uniform(0.75, 1.05) * scale
        v.x = v.x * 0.58 + 0.17 * v.z
        v.y *= 0.32
        v.z *= 0.91
    if i:
        a = i * tau / 4 + 0.35
        obj.location = (0.87 * cos(a), rng.uniform(-0.36, 0.36), 0.89 * sin(a))
        obj.rotation_euler = (a, 2 * a, 0.1 * i)
    bevel = obj.modifiers.new("Chipped edges", "BEVEL")
    bevel.width = 0.021 * scale
    bevel.segments = 2
    tree, bs = material(obj)
    bs.inputs["Base Color"].default_value = (0.19, 0.16, 0.13, 1)
    bs.inputs["Roughness"].default_value = 0.85
    node = tree.nodes.new
    link = tree.links.new
    coord = node("ShaderNodeTexCoord")
    noise = node("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 6.5
    noise.inputs["Detail"].default_value = 4
    link(coord.outputs["Generated"], noise.inputs["Vector"])
    warp = node("ShaderNodeVectorMath")
    warp.operation = "SCALE"
    warp.inputs["Scale"].default_value = 0.23
    link(noise.outputs["Color"], warp.inputs[0])
    add = node("ShaderNodeVectorMath")
    add.operation = "ADD"
    link(coord.outputs["Generated"], add.inputs[0])
    link(warp.outputs[0], add.inputs[1])
    veins = node("ShaderNodeTexVoronoi")
    veins.feature = "DISTANCE_TO_EDGE"
    veins.inputs["Scale"].default_value = 2.65
    link(add.outputs[0], veins.inputs["Vector"])
    ramp = node("ShaderNodeValToRGB")
    stops = ramp.color_ramp.elements
    stops[0].color = (1, 0.56, 0.12, 1)
    stops[1].color = (0.001, 0, 0, 1)
    stops.new(0.028).color = (0.94, 0.23, 0.013, 1)
    stops.new(0.075).color = (0.23, 0.012, 0.001, 1)
    stops.new(0.15).color = (0.004, 0, 0, 1)
    link(veins.outputs["Distance"], ramp.inputs[0])
    link(ramp.outputs[0], bs.inputs["Emission Color"])
    bs.inputs["Emission Strength"].default_value = 11 if not i else 7
    bump = node("ShaderNodeBump")
    bump.inputs["Distance"].default_value = 0.04 * scale
    link(veins.outputs["Distance"], bump.inputs["Height"])
    link(bump.outputs["Normal"], bs.inputs["Normal"])
for frame in range(1, 17):
    t = (frame - 1) * tau / 16
    pivot.rotation_euler = (0.38 + 0.42 * sin(t), t, 0.92 * sin(t + 0.3))
    render(sc, args, "fire_embers", frame)
