"""Liquid plates. Leave screen-space transmission to the compositor."""

import bpy
from common_rig import lights, material


def water():
    lights()
    bpy.context.view_layer.use_pass_normal = True
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=1)
    proxy = bpy.context.object
    tree, bs = material(proxy)
    mat = proxy.data.materials[0]
    bs.inputs["Base Color"].default_value = (0.19, 0.45, 0.56, 1)
    bs.inputs["Roughness"].default_value = 0.19
    bs.inputs["IOR"].default_value = 1.333
    bs.inputs["Transmission Weight"].default_value = 0.23
    # Sample dielectric reflectance in Cycles, before pixel filtering.
    fresnel = tree.nodes.new("ShaderNodeFresnel")
    fresnel.inputs["IOR"].default_value = 1.333
    tree.links.new(fresnel.outputs[0], bs.inputs["Emission Strength"])
    bs.inputs["Emission Color"].default_value = (3.5, 6.8, 9.0, 1)
    bpy.data.objects.remove(proxy, do_unlink=True)
    return mat


def surface(name, verts, faces, mat):
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], faces)
    mesh.update()
    mesh.materials.append(mat)
    mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def beads(verts, faces, drops):
    """Add small closed, elongated beads along the spray velocities."""
    from mathutils import Vector
    from math import tau, sin, cos

    for center, velocity, radius in drops:
        axis = Vector(velocity).normalized()
        u = axis.orthogonal().normalized()
        v = axis.cross(u)
        start = len(verts)
        for i in range(6):
            a = tau * i / 6
            verts.append(Vector(center) + radius * (cos(a) * u + sin(a) * v))
            j, k = start + i, start + (i + 1) % 6
            faces.extend([(j, k, start + 6), (k, j, start + 7)])
        for sign in (1, -1):
            verts.append(Vector(center) + (sign * radius * 1.65) * axis)
