"""Renders one three-quarter picture of each vehicle model for the vehicle overview
(docs/VEHICLES.md#the-vehicle-overview): every model named in docs/vehicles/vehicles.json, from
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
LOOKS = os.path.join(ROOT, "client", "src", "render", "looks.generated.json")


def paints():
    """Each kind's paint as the clients give it first (`crates/looks`, through looks.generated.json): its
    first coat, or a Titan's first armour colour, as 0..1 linear RGB. Camouflage is left as modelled."""
    with open(LOOKS) as f:
        kinds = json.load(f)["kinds"]
    found = {}
    for look in kinds:
        paint = look["paint"] or {}
        colour = (paint.get("coats") or [None])[0] or (paint.get("pairs") or [[None]])[0][0]
        if colour is not None:
            found[look["kind"]] = colour
    return {kind: [((colour >> shift & 255) / 255) ** 2.2 for shift in (16, 8, 0)] for kind, colour in found.items()}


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


def skua_numbers():
    """The Skua's hip (the right one), how far out its feet stand, and the lengths of its thigh and shin,
    metres in the game's frame, read from its definition."""
    with open(os.path.join(ROOT, "crates", "shared", "src", "vehicles", "skua.rs")) as f:
        source = f.read()
    value = lambda name: re.search(rf"pub const {name}: [^=]+= ([^;]+);", source).group(1)
    return json.loads(value("SKUA_HIP")), float(value("SKUA_FOOT_HALF")), float(value("SKUA_THIGH")), float(value("SKUA_SHIN"))


def stood(objects):
    """Puts a folding model (`build_skua.py`) in its other form: each node where its extras have it, and
    its legs straight from its hips out to where its feet stand. The extras are in the game's frame (+Y up, the
    nose -Z), which Blender has as (x, -z, y)."""
    hip, foot, thigh, shin = skua_numbers()
    splay = math.atan2(foot - hip[0], thigh + shin)
    for obj in objects:
        if "fold_from" not in obj.keys():
            continue
        side = -1.0 if obj.name.endswith("_L") else 1.0
        bone = next((index for index, prefix in enumerate(("thigh_", "shin_", "foot_")) if obj.name.startswith(prefix)), None)
        if bone is not None:
            # A bone runs back along +Z as built: a quarter turn about X hangs it straight down, and a
            # turn about Z leans it out to its foot.
            down = (0.0, thigh, thigh + shin)[bone]
            lean = side * splay
            at = (side * hip[0] + down * math.sin(lean), hip[1] - down * math.cos(lean), hip[2])
            c, s = math.cos(lean / 2), math.sin(lean / 2)
            turn = (c * 0.5 ** 0.5, s * 0.5 ** 0.5, s * 0.5 ** 0.5, c * 0.5 ** 0.5)
        elif "fold_keys" in obj.keys():
            # The last of its poses along the fold is the other form's.
            keys = list(obj["fold_keys"])
            at, turn = tuple(keys[-7:-4]), tuple(keys[-4:])
        else:
            continue
        obj.rotation_mode = "QUATERNION"
        obj.location = (at[0], -at[2], at[1])
        obj.rotation_quaternion = (turn[3], turn[0], -turn[2], turn[1])


def render(slug, model, kind):
    reset()
    scene = bpy.context.scene
    bpy.ops.import_scene.gltf(filepath=os.path.join(MODELS, f"{model}.glb"))
    # A tracked vehicle's coarse wheels stand where its wheels are, for the clients to draw from far off.
    for obj in list(scene.objects):
        if obj.name.startswith("wheel_far"):
            bpy.data.objects.remove(obj)
    # A machine with two forms has one model: its second kind is shown in its second form.
    if slug == "skua_robot":
        stood(list(scene.objects))
    bpy.context.view_layer.update()
    # The clients paint a vehicle's `paint` material per vehicle; its model's own colour is a stand-in.
    if kind in PAINTS:
        for material in bpy.data.materials:
            if material.name.startswith("paint"):
                material.diffuse_color = (*PAINTS[kind], 1.0)
                if material.node_tree:
                    for node in material.node_tree.nodes:
                        if node.type == "BSDF_PRINCIPLED":
                            node.inputs["Base Color"].default_value = (*PAINTS[kind], 1.0)
    coords = points(list(scene.objects))

    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    # As the clients draw them: a cabin's lining lies on its skin, facing in.
    scene.display.shading.show_backface_culling = True
    # A model painted by a picture (the gunship's) is shown in it, as the clients draw it.
    scene.display.shading.color_type = "TEXTURE" if any(image.size[0] > 0 for image in bpy.data.images) else "MATERIAL"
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
        render(vehicle["slug"], vehicle["model"], vehicle["kind"])
        print("rendered", vehicle["slug"])
