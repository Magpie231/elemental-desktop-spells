"""Blender nodes for seamless fields on a product of two circles."""

from math import tau
import bpy


def periodic_field(tree):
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

    return node, math, uv, u, v, fbm
