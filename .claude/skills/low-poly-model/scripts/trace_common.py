"""Shared by the tracing scripts: argument parsing, loading a .glb/.gltf into the builders' frame, and
the scene set-ups the renders use. Not run on its own.

The builders' frame (tools/vehicles/build_*.py): Blender, metres, x to the vehicle's right, y forward
(the way the gun points), z up, origin the centre of the hull's bounding box.

A source in another frame is moved into it with `--map` and `--offset`: `--map -x,-y,z` means our x is
the source's -x, our y its -y and our z its z (after Blender's own glTF import, which already turns
glTF's Y up into Z up); `--offset` is then added, in our frame.
"""

import argparse
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree


def parse(add):
    """The arguments after Blender's `--`, as `add(parser)` declares them."""
    argv = []
    for token in sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []:
        # A value that starts with a minus (-1.5:1.5:0.1, -x,-y,z) is joined to its option, which
        # argparse would otherwise take it for.
        if argv and argv[-1].startswith("--") and "=" not in argv[-1] and token[:1] == "-" and token[1:2] not in ("-", ""):
            argv[-1] += "=" + token
        else:
            argv.append(token)
    parser = argparse.ArgumentParser()
    add(parser)
    return parser.parse_args(argv)


def floats(text):
    return tuple(float(v) for v in text.split(","))


def add_model(parser, name, required=True):
    """`--<name>` (a .glb or .gltf), `--<name>-map`, `--<name>-offset` and `--<name>-hide`."""
    parser.add_argument(f"--{name}", required=required)
    parser.add_argument(f"--{name}-map", default="x,y,z")
    parser.add_argument(f"--{name}-offset", type=floats, default=(0.0, 0.0, 0.0))
    parser.add_argument(f"--{name}-hide", default="", help="comma separated: hide objects whose name, an ancestor's name or a material's name contains one")


def frame(mapping, offset):
    rows = []
    for term in mapping.split(","):
        term = term.strip()
        row = [0.0, 0.0, 0.0]
        row["xyz".index(term.lstrip("+-"))] = -1.0 if term.startswith("-") else 1.0
        rows.append(row)
    m = Matrix(rows).to_4x4()
    m.translation = Vector(offset)
    return m


def load(path, mapping="x,y,z", offset=(0.0, 0.0, 0.0), hide=""):
    """Imports `path` into our frame and returns its visible mesh objects."""
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=os.path.abspath(path))
    new = [o for o in bpy.data.objects if o not in before]
    m = frame(mapping, offset)
    bpy.context.view_layer.update()
    for o in new:
        if o.parent is None:
            o.matrix_world = m @ o.matrix_world
    bpy.context.view_layer.update()
    hidden = [h for h in hide.split(",") if h]
    shown = []
    for o in new:
        if o.type != "MESH":
            continue
        names = [o.name] + [m.name for m in o.data.materials if m]
        p = o.parent
        while p:
            names.append(p.name)
            p = p.parent
        if any(h in n for h in hidden for n in names):
            o.hide_render = True
        else:
            shown.append(o)
    return shown


def load_model(args, name):
    return load(getattr(args, name), getattr(args, f"{name}_map"), getattr(args, f"{name}_offset"), getattr(args, f"{name}_hide"))


def remove(objects):
    for o in objects:
        bpy.data.objects.remove(o)


def bvh(objects):
    """One ray-castable tree of `objects`' faces, in world space."""
    bm = bmesh.new()
    for o in objects:
        mesh = o.data.copy()
        mesh.transform(o.matrix_world)
        bm.from_mesh(mesh)
        bpy.data.meshes.remove(mesh)
    tree = BVHTree.FromBMesh(bm)
    bm.free()
    return tree


def camera():
    scene = bpy.context.scene
    cam = bpy.data.objects.new("trace_cam", bpy.data.cameras.new("trace_cam"))
    scene.collection.objects.link(cam)
    scene.camera = cam
    return cam


def look_at(cam, location, target):
    cam.location = Vector(location)
    cam.rotation_euler = (Vector(target) - Vector(location)).to_track_quat("-Z", "Y").to_euler()


def shaded():
    """Grey solids with studio light and cavity, to see shapes."""
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "SINGLE"
    scene.display.shading.single_color = (0.75, 0.75, 0.7)
    scene.display.shading.show_cavity = True
    scene.world = bpy.data.worlds.new("trace_world")
    scene.world.color = (0.6, 0.65, 0.7)


def flat_white():
    """White solids on black, unlit: for masks."""
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "FLAT"
    scene.display.shading.color_type = "SINGLE"
    scene.display.shading.single_color = (1, 1, 1)
    scene.world = bpy.data.worlds.new("trace_world")
    scene.world.color = (0, 0, 0)
    scene.view_settings.view_transform = "Standard"


def render(path):
    bpy.context.scene.render.filepath = os.path.abspath(path)
    bpy.ops.render.render(write_still=True)


def read_mask(path):
    """A rendered mask as booleans, row 0 at the bottom."""
    img = bpy.data.images.load(os.path.abspath(path))
    w, h = img.size
    a = np.empty(w * h * 4, dtype=np.float32)
    img.pixels.foreach_get(a)
    bpy.data.images.remove(img)
    return a.reshape(h, w, 4)[:, :, 0] > 0.5


def save_rgb(rgb, path):
    """Saves an (h, w, 3) array, row 0 at the bottom, as a PNG."""
    h, w, _ = rgb.shape
    img = bpy.data.images.new("trace_out", w, h)
    img.pixels.foreach_set(np.concatenate([rgb, np.ones((h, w, 1))], axis=2).astype(np.float32).ravel())
    img.filepath_raw = os.path.abspath(path)
    img.file_format = "PNG"
    img.save()
    bpy.data.images.remove(img)
