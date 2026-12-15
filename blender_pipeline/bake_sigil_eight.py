"""Interlaced metalwork, inset prismatic filaments and engraved gold runes."""

from math import sin, cos, tau, pi
from pathlib import Path
import sys
import bpy
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, material, render


def path(t, offset=0, lift=0):
    tangent = Vector((1.09 * cos(2 * t), 0, 0.94 * cos(t))).normalized()
    right = Vector((tangent.z, 0, -tangent.x))
    return Vector((0.545 * sin(2 * t), -0.1 * cos(t) - lift, 0.94 * sin(t))) + right * offset


def metal(name, color, rough, radiance):
    m = bpy.data.materials.new(name)
    tree = m.node_tree
    bs = tree.nodes.get("Principled BSDF")
    bs.inputs["Base Color"].default_value = (*color, 1)
    bs.inputs["Roughness"].default_value = rough
    bs.inputs["Metallic"].default_value = 0.72
    bs.inputs["Emission Color"].default_value = (*radiance, 1)
    bs.inputs["Emission Strength"].default_value = 1
    aov = tree.nodes.new("ShaderNodeOutputAOV")
    aov.aov_name = "Metal"
    aov.inputs["Color"].default_value = (*color, 1)
    aov = tree.nodes.new("ShaderNodeOutputAOV")
    aov.aov_name = "Polish"
    aov.inputs["Value"].default_value = rough
    return m


def band(name, paths, radius, mat, cyclic=True, facets=8):
    data = bpy.data.curves.new(name, "CURVE")
    data.dimensions = "3D"
    data.twist_mode = "MINIMUM"
    for points in paths:
        spline = data.splines.new("POLY")
        spline.points.add(len(points) - 1)
        for p, xyz in zip(spline.points, points):
            p.co = (*xyz, 1)
        spline.use_cyclic_u = cyclic
    obj = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(obj)
    gn = bpy.data.node_groups.new(name, "GeometryNodeTree")
    gn.interface.new_socket(name="Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
    gn.interface.new_socket(name="Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
    profile = gn.nodes.new("GeometryNodeCurvePrimitiveCircle")
    profile.inputs["Radius"].default_value = radius
    profile.inputs["Resolution"].default_value = facets
    sweep = gn.nodes.new("GeometryNodeCurveToMesh")
    sweep.inputs["Fill Caps"].default_value = True
    gn.links.new(gn.nodes.new("NodeGroupInput").outputs[0], sweep.inputs["Curve"])
    gn.links.new(profile.outputs[0], sweep.inputs["Profile Curve"])
    assign = gn.nodes.new("GeometryNodeSetMaterial")
    assign.inputs["Material"].default_value = mat
    gn.links.new(sweep.outputs[0], assign.inputs[0])
    gn.links.new(assign.outputs[0], gn.nodes.new("NodeGroupOutput").inputs[0])
    obj.modifiers.new(name, "NODES").node_group = gn
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.convert(target="MESH")
    bevel = obj.modifiers.new("Cut highlights", "BEVEL")
    bevel.width = radius * 0.12
    bevel.segments = 2
    sub = obj.modifiers.new("Silversmith", "SUBSURF")
    sub.render_levels = 2 if args.hero else 1
    if radius > 0.02:
        disp = obj.modifiers.new("Hammer marks", "DISPLACE")
        disp.texture = bpy.data.textures.new("Chased metal", "VORONOI")
        disp.texture.noise_scale = 0.026
        disp.strength = 0.0045


def burn():
    # Map two periodic UV angles to a torus so the fracture field wraps in X and Y.
    bpy.ops.mesh.primitive_plane_add(size=2.2, rotation=(pi / 2, 0, 0))
    tree, bs = material(bpy.context.object)

    def node(kind, *values):
        n = tree.nodes.new("ShaderNode" + kind)
        for socket, v in zip(n.inputs, values):
            if isinstance(v, bpy.types.NodeSocket):
                tree.links.new(v, socket)
            else:
                socket.default_value = v
        return n

    def math(op, *xs):
        n = node("Math", *xs)
        n.operation = op
        return n.outputs[0]

    uv = node("SeparateXYZ", node("TexCoord").outputs["UV"])
    u, v = [math("MULTIPLY", uv.outputs[i], tau) for i in (0, 1)]
    radius = math("ADD", 1.1, math("MULTIPLY", math("COSINE", v), 0.52))
    p = node(
        "CombineXYZ",
        math("MULTIPLY", radius, math("COSINE", u)),
        math("MULTIPLY", radius, math("SINE", u)),
        math("MULTIPLY", 0.52, math("SINE", v)),
    )
    noise = node("TexNoise", p.outputs[0])
    noise.inputs["Scale"].default_value = 3.2
    noise.inputs["Detail"].default_value = 7
    noise.inputs["Roughness"].default_value = 0.68
    warp = node("VectorMath", noise.outputs["Color"], (0.22,) * 3)
    warp.operation = "MULTIPLY"
    fracture = node("TexVoronoi", node("VectorMath", p.outputs[0], warp.outputs[0]).outputs[0])
    fracture.feature = "DISTANCE_TO_EDGE"
    fracture.inputs["Scale"].default_value = 5
    packed = node("CombineXYZ", fracture.outputs["Distance"], noise.outputs[0], uv.outputs[0])
    tree.links.new(packed.outputs[0], bs.inputs["Emission Color"])
    bs.inputs["Emission Strength"].default_value = 1
    render(sc, args, "rift_burn_mask")


sc, args = setup(1024, 2048, 2.2)
layer = bpy.context.view_layer
for name, kind in [("Metal", "COLOR"), ("Polish", "VALUE")]:
    aov = layer.aovs.add()
    aov.name, aov.type = name, kind
layer.use_pass_ambient_occlusion = layer.use_pass_normal = layer.use_pass_position = True
steel = metal("Blue steel", (0.085, 0.152, 0.245), 0.28, (0, 0, 0))
gold = metal("Electrum", (0.72, 0.43, 0.155), 0.22, (0.22, 0.075, 0.012))
ice = metal("Prism", (0.29, 0.8, 0.95), 0.13, (1.2, 6.4, 11))
rune = metal("Inlay", (0.97, 0.76, 0.32), 0.2, (6.5, 4.8, 1.8))
ts = [i * tau / 512 for i in range(512)]
band("Spine", [[path(t) for t in ts]], 0.071, steel, facets=10)
for side in (-1, 1):
    band("Gilded rail", [[path(t, 0.066 * side, 0.018) for t in ts]], 0.014, gold)
    band(
        "Filigree",
        [[path(t, side * (0.092 + 0.018 * cos(14 * t)), 0.02 * sin(14 * t)) for t in ts]],
        0.006,
        ice,
    )
    band("Core", [[path(t, side * 0.045, 0.053) for t in ts]], 0.009, ice)
glyphs = []
for i in range(64):
    t = tau * i / 64
    # A repeating angular alphabet in the channel between the two light veins.
    for stroke in (
        [[(-1, -1), (0, 1), (1, -1)], [(0, -1), (0, 0.4)]]
        if i % 2
        else [[(-1, 0), (0, 1), (1, 0), (0, -1), (-1, 0)]]
    ):
        glyphs.append([path(t + 0.022 * x, 0.023 * y, 0.068) for x, y in stroke])
band("Chisel", glyphs, 0.0048, rune, False, 5)
render(sc, args, "sigil_eight")
sc.camera.location.y = 8
sc.camera.rotation_euler = (pi / 2, 0, pi)
render(sc, args, "reverse")
sc.camera.location.y = -8
sc.camera.rotation_euler = (pi / 2, 0, 0)
for ob in sc.objects:
    if ob.type == "MESH":
        ob.hide_render = True
burn()
