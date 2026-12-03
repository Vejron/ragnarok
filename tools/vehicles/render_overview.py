"""Renders one three-quarter picture of each vehicle model for the vehicle overview
(docs/VEHICLE-OVERVIEW.md): every model named in docs/vehicles/vehicles.json, from
client/public/models/<model>.glb to client/public/vehicles/img/<slug>.webp, on a transparent background.

    Blender -b -P tools/vehicles/render_overview.py [-- --only <slug>]
"""

import json
import math
import os
import re
import sys

import bpy
from mathutils import Vector

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
SHEET = os.path.join(ROOT, "docs", "vehicles", "vehicles.json")
MODELS = os.path.join(ROOT, "client", "public", "models")
OUT = os.path.join(ROOT, "client", "public", "vehicles", "img")
CARS = os.path.join(ROOT, "client", "src", "render", "car.ts")


def paints():
    """Each car model's paint as the client gives it (client/src/render/car.ts): its own `paint`, the first
    of its `palette`, or the first of `BODY_COLORS`, as 0..1 linear RGB."""
    text = open(CARS).read()
    body = re.search(r"BODY_COLORS = \[0x([0-9a-f]{6})", text).group(1)
    found = {}
    for line in text.splitlines():
        model = re.search(r"models/(\w+)\.glb", line)
        if not model:
            continue
        colour = re.search(r"paint: 0x([0-9a-f]{6})", line) or re.search(r"palette: \[0x([0-9a-f]{6})", line)
        found[model.group(1)] = colour.group(1) if colour else body
    return {name: [(int(hex[i:i + 2], 16) / 255) ** 2.2 for i in (0, 2, 4)] for name, hex in found.items()}


PAINTS = paints()

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
ONLY = argv[argv.index("--only") + 1] if "--only" in argv else None


def reset():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def points(objects):
    """Every vertex of every mesh as it is drawn (posed and skinned), in world space, flattened."""
    found = []
    depsgraph = bpy.context.evaluated_depsgraph_get()
    for obj in objects:
        if obj.type != "MESH":
            continue
        evaluated = obj.evaluated_get(depsgraph)
        mesh = evaluated.to_mesh()
        for vertex in mesh.vertices:
            found.extend(evaluated.matrix_world @ vertex.co)
        evaluated.to_mesh_clear()
    return found


def render(slug, model):
    reset()
    scene = bpy.context.scene
    bpy.ops.import_scene.gltf(filepath=os.path.join(MODELS, f"{model}.glb"))
    bpy.context.view_layer.update()
    # The client paints a car's `paint` material per car; its model's own colour is a stand-in.
    if model in PAINTS:
        for material in bpy.data.materials:
            if material.name.startswith("paint"):
                material.diffuse_color = (*PAINTS[model], 1.0)
                if material.node_tree:
                    for node in material.node_tree.nodes:
                        if node.type == "BSDF_PRINCIPLED":
                            node.inputs["Base Color"].default_value = (*PAINTS[model], 1.0)
    coords = points(list(scene.objects))

    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.display.shading.show_cavity = True
    scene.display.shading.show_shadows = True
    scene.render.film_transparent = True
    scene.render.resolution_x, scene.render.resolution_y = 720, 405
    scene.render.image_settings.file_format = "WEBP"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.image_settings.quality = 82

    cam_data = bpy.data.cameras.new("cam")
    cam_data.lens = 50
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    # glTF's +Y up and -Z forward come in as Blender's +Z up and +Y forward: look from ahead, to the
    # right and above, then back off from where the whole model just fills the frame to leave a margin.
    cam.rotation_euler = Vector((-1.0, -1.15, -0.6)).to_track_quat("-Z", "Y").to_euler()
    bpy.context.view_layer.update()
    fit, _ = cam.camera_fit_coords(bpy.context.evaluated_depsgraph_get(), coords)
    centre = Vector([sum(coords[i::3]) / (len(coords) // 3) for i in range(3)])
    back = cam.rotation_euler.to_matrix() @ Vector((0.0, 0.0, 1.0))
    cam.location = fit + back * (fit - centre).length * 0.15
    cam_data.clip_end = 100000

    scene.render.filepath = os.path.join(OUT, f"{slug}.webp")
    bpy.ops.render.render(write_still=True)


os.makedirs(OUT, exist_ok=True)
with open(SHEET) as f:
    sheet = json.load(f)
for vehicle in sheet["vehicles"]:
    if vehicle["model"] and (ONLY is None or vehicle["slug"] == ONLY):
        render(vehicle["slug"], vehicle["model"])
        print("rendered", vehicle["slug"])
