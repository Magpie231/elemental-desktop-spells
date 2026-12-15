"""Render elongated, torus-mapped air striations for the lensing wake."""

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
curl = fbm(u, v, 0.75, 1.15, 4, 0.53)
warped = math("ADD", v, math("MULTIPLY", curl, 0.47))
tongues = fbm(u, warped, 0.92, 5.8, 4, 0.49)
detail = fbm(u, warped, 2.2, 12.0, 3, 0.44)
height = math("ADD", tongues, math("MULTIPLY", detail, 0.24))
tree.links.new(height, bs.inputs["Emission Color"])
bs.inputs["Emission Strength"].default_value = 1
render(sc, args, "wind_shear_normal")
