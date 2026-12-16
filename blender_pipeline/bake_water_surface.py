"""Bake torus-mapped capillary noise for the ripple and optical caustic solve."""

from math import pi
from pathlib import Path
import sys
import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, material, render
from periodic import periodic_field

sc, args = setup(512, 1024, 2)
# A slight overscan prevents partial coverage on antialiased boundary samples.
bpy.ops.mesh.primitive_plane_add(size=2.02, rotation=(pi / 2, 0, 0))
plane = bpy.context.object
for loop in plane.data.uv_layers.active.data:
    loop.uv = ((loop.uv.x - 0.5) * 1.01 + 0.5, (loop.uv.y - 0.5) * 1.01 + 0.5)
tree, bs = material(plane)
_, math, _, u, v, fbm = periodic_field(tree)
u = math("ADD", u, (args.seed % 313) * 0.019)
warp = fbm(u, v, 1.2, 1.2, 3, 0.37)
v = math("ADD", v, math("MULTIPLY", warp, 0.38))
height = fbm(u, v, 2.2, 2.2, 3, 0.39)
foam = fbm(u, v, 21, 21, 3, 0.55)
fields = tree.nodes.new("ShaderNodeCombineXYZ")
for i, output in enumerate((height, foam, warp)):
    tree.links.new(output, fields.inputs[i])
tree.links.new(fields.outputs[0], bs.inputs["Emission Color"])
bs.inputs["Emission Strength"].default_value = 1
render(sc, args, "water_surface")
