"""Geometry Nodes sweeps tapered condensation filaments in front of the gas."""

from math import sin, pi
import bpy
from common_rig import material
from wind_volume import arc


def filament(index):
    curve = bpy.data.curves.new("Condensation", "CURVE")
    curve.dimensions = "3D"
    spline = curve.splines.new("POLY")
    spline.points.add(127)
    obj = bpy.data.objects.new("Slipstream", curve)
    bpy.context.collection.objects.link(obj)
    tree, bs = material(obj)
    bs.inputs["Base Color"].default_value = (0.38, 0.73, 0.79, 1)
    bs.inputs["Roughness"].default_value = 0.24
    bs.inputs["Emission Color"].default_value = (
        (0.25, 0.86, 1, 1) if index == 0 else (0.48, 1, 0.82, 1)
    )
    mod = obj.modifiers.new("Swept pressure front", "NODES")
    geo = mod.node_group = bpy.data.node_groups.new("Vapor filament", "GeometryNodeTree")
    for direction in ("INPUT", "OUTPUT"):
        geo.interface.new_socket(
            name="Geometry", in_out=direction, socket_type="NodeSocketGeometry"
        )
    new, link = geo.nodes.new, geo.links.new
    group_in = new("NodeGroupInput")
    profile = new("GeometryNodeCurvePrimitiveCircle")
    profile.inputs["Resolution"].default_value = 8
    profile.inputs["Radius"].default_value = 1
    tube = new("GeometryNodeCurveToMesh")
    # Blender 5.2 exposes the profile scale separately from the curve radius.
    link(new("GeometryNodeInputRadius").outputs[0], tube.inputs["Scale"])
    link(group_in.outputs[0], tube.inputs["Curve"])
    link(profile.outputs[0], tube.inputs["Profile Curve"])
    assign = new("GeometryNodeSetMaterial")
    assign.inputs["Material"].default_value = obj.data.materials[0]
    link(tube.outputs[0], assign.inputs["Geometry"])
    link(assign.outputs[0], new("NodeGroupOutput").inputs[0])
    return spline, bs


def front():
    strands = [filament(i) for i in range(5)]

    def update(frame):
        for j, (spline, bs) in enumerate(strands):
            t = frame - 1
            rise = min(1, (t + 3) / 12)
            fall = max(0, min(1, (36 - t) / 20))
            bs.inputs["Emission Strength"].default_value = (6.5 if not j else 2.1) * fall**2
            for k, p in enumerate(spline.points):
                f = k / (len(spline.points) - 1)
                u = -1 + 0.045 * j + f * rise * (1.97 - 0.085 * j)
                x, z = arc(u)
                wave = sin(8 * u + 0.3 * t + 1.73 * j)
                x += 0.48 * (rise - 1) + 0.006 * t - 0.056 * j * (1 + 0.65 * wave)
                z += 0.033 * j * wave - 0.06 * (1 - rise)
                p.co = (x, -0.62 + 0.08 * sin(pi * u + j), z, 1)
                p.radius = max(
                    0.00001,
                    (0.026 if not j else 0.009)
                    * fall
                    * sin(pi * f) ** 0.74
                    * (1 + 0.23 * wave),
                )

    return update
