"""Interlaced metalwork, inset prismatic filaments and engraved gold runes."""

from math import sin, cos, tau, pi
from pathlib import Path
import sys
import numpy as np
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
    # Fine directional scratches follow an elongated noise field. Broader
    # tarnish accumulates in cavities, and grazing bevels are rubbed smooth.
    nodes, link = tree.nodes, tree.links.new
    geo = nodes.new("ShaderNodeNewGeometry")
    scale = nodes.new("ShaderNodeVectorMath")
    scale.operation = "MULTIPLY"
    scale.inputs[1].default_value = (8, 4, 1)
    link(geo.outputs["Position"], scale.inputs[0])
    grain = nodes.new("ShaderNodeTexNoise")
    grain.inputs["Scale"].default_value = 28
    grain.inputs["Detail"].default_value = 3
    link(scale.outputs[0], grain.inputs[0])
    tarnish = nodes.new("ShaderNodeTexNoise")
    tarnish.inputs["Scale"].default_value = 12
    tarnish.inputs["Detail"].default_value = 5
    link(geo.outputs["Position"], tarnish.inputs[0])

    def math(op, a, b):
        n = nodes.new("ShaderNodeMath")
        n.operation = op
        for socket, value in zip(n.inputs, (a, b)):
            if isinstance(value, bpy.types.NodeSocket):
                link(value, socket)
            else:
                socket.default_value = value
        return n.outputs[0]

    # Cycles pointiness is 0.5 on a flat surface and larger on convex ridges.
    edge = math("MULTIPLY", math("SUBTRACT", 0.5, geo.outputs["Pointiness"]), 2.2)
    scratch = math("MULTIPLY", math("SUBTRACT", grain.outputs["Fac"], 0.5), 0.48)
    mottling = math("MULTIPLY", math("SUBTRACT", tarnish.outputs["Fac"], 0.5), 0.62)
    polish = math("ADD", rough, math("ADD", edge, math("ADD", scratch, mottling)))
    polish = math("MINIMUM", 0.55, math("MAXIMUM", 0.12, polish))
    link(polish, bs.inputs["Roughness"])
    link(polish, aov.inputs["Value"])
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
        disp.strength = 0.0026
    return obj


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

    # The two circles form a periodic 4D noise domain. Stretch the noise
    # along Z without a discontinuity at either side of the texture.
    def fbm(a, b, sx, sy, detail, roughness):
        n = node("TexNoise")
        n.noise_dimensions = "4D"
        n.inputs["Scale"].default_value = 1
        n.inputs["Detail"].default_value = detail
        n.inputs["Roughness"].default_value = roughness
        vec = node(
            "CombineXYZ",
            math("MULTIPLY", sx, math("COSINE", a)),
            math("MULTIPLY", sx, math("SINE", a)),
            math("MULTIPLY", sy, math("COSINE", b)),
        )
        tree.links.new(vec.outputs[0], n.inputs["Vector"])
        tree.links.new(math("MULTIPLY", sy, math("SINE", b)), n.inputs["W"])
        return n.outputs["Fac"]

    curl = fbm(u, v, 1.55, 0.84, 6, 0.64)
    warped = math("ADD", u, math("MULTIPLY", 0.58, curl))
    blade = fbm(warped, v, 4.8, 0.79, 7, 0.56)
    jag = fbm(warped, v, 17, 4.2, 5, 0.63)
    ember = fbm(u, v, 64, 30, 3, 0.68)

    def ridge(field):
        return math("ABSOLUTE", math("SUBTRACT", field, 0.5))

    large = ridge(math("ADD", blade, math("MULTIPLY", 0.32, math("SUBTRACT", jag, 0.5))))
    fine = math("ADD", ridge(jag), math("MULTIPLY", 0.68, ridge(curl)))
    cracks = math("MINIMUM", large, fine)
    noise = math(
        "ADD",
        math("MULTIPLY", 0.55, blade),
        math("ADD", math("MULTIPLY", 0.28, curl), math("MULTIPLY", 0.17, ember)),
    )
    packed = node("CombineXYZ", cracks, noise, uv.outputs[0])
    tree.links.new(packed.outputs[0], bs.inputs["Emission Color"])
    bs.inputs["Emission Strength"].default_value = 1
    render(sc, args, "rift_burn_mask")


sc, args = setup(1024, 2048, 2.2)
layer = bpy.context.view_layer
for name, kind in [("Metal", "COLOR"), ("Polish", "VALUE")]:
    aov = layer.aovs.add()
    aov.name, aov.type = name, kind
layer.use_pass_ambient_occlusion = layer.use_pass_normal = layer.use_pass_position = True
steel = metal("Obsidian", (0.026, 0.034, 0.049), 0.405, (0, 0, 0))
gold = metal("Antique electrum", (0.58, 0.425, 0.214), 0.31, (0.035, 0.016, 0.003))
platinum = metal("Platinum", (0.62, 0.64, 0.66), 0.19, (0.012, 0.017, 0.024))
ice = metal("Prism", (0.12, 0.54, 0.86), 0.18, (1.35, 7.2, 11.5))
rune = metal("Inlay", (0.78, 0.55, 0.21), 0.24, (5.9, 4.1, 1.35))
ts = [i * tau / 512 for i in range(512)]
# Raised shoulders border the inset inscription bed. The two slim light
# veins run below the bright lips of the secondary rails.
band("Spine", [[path(t) for t in ts]], 0.055, steel, facets=12)
for side in (-1, 1):

    def trace(offset, lift, side=side):
        return [[path(t, side * offset, lift) for t in ts]]

    band("Carved shoulder", trace(0.048, 0.026), 0.027, steel, facets=8)
    band("Gilded rail", trace(0.067, 0.044), 0.009, gold)
    band("Silver lip", trace(0.058, 0.052), 0.004, platinum)
    band("Prism seat", trace(0.042, 0.051), 0.007, steel)
    band("Core", trace(0.042, 0.055), 0.005, ice)
    band("Inner lip", trace(0.027, 0.054), 0.006, gold, facets=6)
    band(
        "Filigree",
        [[path(t, side * (0.091 + 0.016 * cos(14 * t)), 0.016 * sin(14 * t)) for t in ts]],
        0.0045,
        platinum,
    )
    band(
        "Tracer",
        [[path(t, side * (0.083 - 0.013 * cos(14 * t)), 0.022 * cos(14 * t)) for t in ts]],
        0.003,
        ice,
    )

# Eight geometric inscriptions. Parameterize by arc length to keep strokes
# evenly spaced even where the curve slows at the loop tips.
alphabet = [
    [[(-1, -1), (0, 1), (1, -1)], [(0, -1), (0, 0.25)]],
    [[(-1, 0), (0, 1), (1, 0), (0, -1), (-1, 0)]],
    [[(-1, 0.85), (-0.4, -0.8), (0.4, 0.8), (1, -0.85)]],
    [[(-1, 1), (-1, -1), (1, 1), (1, -1)]],
    [[(-1, 0), (1, 0)], [(0, -1), (0, 1)], [(0.55, 0.6), (1, 0), (0.55, -0.6)]],
    [[(-0.85, -0.95), (0.85, 0.95), (-0.85, 0.95), (0.85, -0.95)]],
    [[(-1, 0.9), (0, 0), (1, 0.9)], [(0, 0), (0, -1)], [(-0.55, -1), (0.55, -1)]],
    [
        [(-1, 0), (-0.35, 0.9), (0.35, 0.9), (1, 0), (0.35, -0.9), (-0.35, -0.9), (-1, 0)],
        [(0, -0.4), (0, 0.4)],
    ],
]

lengths = np.r_[0, np.cumsum([(path(t + tau / 512) - path(t)).length for t in ts])]
glyphs = []
for i in range(64):
    if i in (0, 1, 31, 32, 33, 63):
        continue
    for stroke in alphabet[i % len(alphabet)]:
        points = []
        for x, y in stroke:
            arc = lengths[-1] * i / 64 + 0.025 * x
            points.append(path(np.interp(arc, lengths, ts + [tau]), 0.016 * y, 0.051))
        glyphs.append(points)
band("Incisions", glyphs, 0.0044, rune, False, 6)


# A fractured crystal keystone with a double-cut crown over the crossing.
def keystone():
    verts = [(0, -0.227, 0)]
    faces = []
    for radius, depth in [(0.54, -0.199), (1, -0.173)]:
        for j in range(8):
            angle = tau * j / 8
            r = radius * (0.73 if j % 2 else 1)
            verts.append((0.076 * r * cos(angle), depth + 0.004 * (j % 2), 0.126 * r * sin(angle)))
    for j in range(8):
        a, b = j + 1, (j + 1) % 8 + 1
        faces += [(0, a, b), (a, a + 8, b + 8), (a, b + 8, b)]
    mesh = bpy.data.meshes.new("Keystone")
    mesh.from_pydata(verts, [], faces)
    crystal = bpy.data.objects.new(mesh.name, mesh)
    bpy.context.collection.objects.link(crystal)
    glass = metal("Sapphire", (0.021, 0.095, 0.21), 0.15, (0.028, 0.21, 0.45))
    glint = metal("Frost", (0.12, 0.42, 0.6), 0.17, (0.18, 1.37, 3.62))
    for m in [glass, glint, steel]:
        mesh.materials.append(m)
    for j, face in enumerate(mesh.polygons):
        face.material_index = [1, 0, 2, 0, 1, 0][j % 6]
    band("Bezel", [verts[9:]], 0.006, gold)
    band("Cleavage", [verts[1:9]], 0.0024, ice)


keystone()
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
