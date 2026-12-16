"""Advect a twisting fan of liquid filaments and spray through a curved wake."""

from math import sin, cos, tau, pi
from pathlib import Path
import random
import sys
import bpy
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from common_rig import setup, render
from water_mesh import water, surface, beads


def subdivision():
    group = bpy.data.node_groups.new("Capillary smoothing", "GeometryNodeTree")
    for port in ("INPUT", "OUTPUT"):
        group.interface.new_socket(
            name="Geometry", in_out=port, socket_type="NodeSocketGeometry"
        )
    src = group.nodes.new("NodeGroupInput")
    dst = group.nodes.new("NodeGroupOutput")
    sub = group.nodes.new("GeometryNodeSubdivisionSurface")
    sub.inputs["Level"].default_value = 1
    group.links.new(src.outputs[0], sub.inputs["Mesh"])
    group.links.new(sub.outputs[0], dst.inputs[0])
    return group


def ribbon(frame, seed):
    rng = random.Random(seed)
    t = (frame - 1) / 63
    verts, faces = [], []

    # Inlet at bottom left. The main ribbon rolls around its own tangent,
    # with smaller displaced strands pinching off into spray downstream.
    def center(s):
        return Vector(
            (
                3.74 * (s - 0.5),
                0.18 * sin(6 * s - 4 * t),
                1.52 * (s - 0.5)
                + 0.43 * sin(6.5 * s - 3.7 * t + 0.3)
                + 0.14 * sin(11 * s + 5 * t),
            )
        )

    for strand in range(10):
        offset = rng.uniform(0, tau)
        radius = [0.32, 0.17, 0.12, 0.067, 0.052, 0.032, 0.023, 0.016, 0.015, 0.012][strand]
        distance = 0 if strand == 0 else 0.23 + 0.059 * strand
        start = len(verts)
        for i in range(129):
            s = i / 128
            f = s - 1.8 * t
            phase = 9 * s - 8 * t + offset + 0.55 * sin(10 * f + offset)
            side = (center(s + 0.001) - center(s - 0.001)).normalized()
            up = side.cross(Vector((0, 1, 0))).normalized()
            inward = up.cross(side)
            u = cos(phase) * up + sin(phase) * inward
            v = -sin(phase) * up + cos(phase) * inward
            taper = max(0, sin(pi * s)) ** 0.57
            width = (
                radius
                * taper
                * (1 + 0.26 * sin(23 * f + offset) + 0.14 * sin(48 * f + 0.7 * offset))
            )
            p = center(s) + distance * taper * (1 + 0.23 * sin(13 * f)) * u
            for j in range(12):
                a = tau * j / 12
                rad = width * (1 + 0.115 * sin(5 * a + 34 * f) + 0.13 * cos(3 * a - 16 * f))
                verts.append(p + rad * (1.52 * cos(a) * u + 0.53 * sin(a) * v))
                if i:
                    k = start + i * 12 + j
                    l = start + i * 12 + (j + 1) % 12
                    faces.append((k - 12, k, l, l - 12))
    spray = []
    for i in range(380):
        age = (rng.random() + t * 1.48) % 1
        s = 1.2 * age - 0.1
        dy, dz = rng.uniform(-1, 1), rng.uniform(-1.56, 1.56)
        p = center(s) + Vector((0, age * dy, age * dz - 0.6 * age**2))
        spray.append((p, (3.74, dy, dz - 1.2 * age), 0.006 + 0.039 * rng.random() ** 3))
    beads(verts, faces, spray)
    return verts, faces


sc, args = setup(248, 504, 3.6, volume=True)
mat = water()
group = subdivision()
for frame in range(1, 65):
    obj = surface("Jet", *ribbon(frame, args.seed), mat)
    obj.modifiers.new("Fluid skin", "NODES").node_group = group
    render(sc, args, "water_stream", frame)
    mesh = obj.data
    bpy.data.objects.remove(obj, do_unlink=True)
    bpy.data.meshes.remove(mesh)
