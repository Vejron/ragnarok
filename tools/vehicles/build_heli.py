"""
Builds the helicopter (an MD 500 Defender) from a ready-made low-poly model and exports it to
client/public/models/heli.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_heli.py -- \
        [--out client/public/models/heli.glb] [--preview DIR]

The source, in tools/vehicles/md500/, is "MD-500 Defender Helicopter"
(https://sketchfab.com/3d-models/md-500-defender-helicopter-da5daae0fe354269895b58c2ed72e2b8) by Duane's Mind
(https://sketchfab.com/duanesmind), licensed under CC-BY-4.0 (http://creativecommons.org/licenses/by/4.0/): about
1,900 triangles in five meshes (the airframe with its skids and rocket pods, the main rotor, the tail rotor, the
cabin's inside and the glass), painted by two pictures. Its meshes, their own normals and its pictures are used as
they are; what this script changes is:
  * Frame: ours = (-x, -y, z) + OFFSET, from the source as Blender imports it (nose along -y, skids on z = 0), at
    its own size, which is the real one's. OFFSET puts the middle of the hull's box at the origin.
  * Colours: the airframe and the rotors are `camo` and the cabin's inside `cabin`, each painted by its picture
    (exported as WebP); both clients draw them as they are, with no coat of the game's own and no weathering. The
    source's glass is ours, drawn translucent; the picture of its lit instruments is left out.
  * The main rotor's blades are stretched to ROTOR_RADIUS, the real one's.
  * The pilot's stick in the source is taken out: the game's own (`common.cockpit`) stands in its place and moves.

Conventions
  * Blender: Z up, the nose points along +Y, the helicopter's right hand side is +X. The glTF exporter turns
    that into Y up, nose along -Z, which is the game's vehicle frame (body axes +X right, +Y up, -Z forward).
  * Origin is the centre of the hull collider (a 1.9 x 2.4 x 3.7 m box round the cabin), close under the rotor's
    mast. The skids stand on the ground 1.2 m below it. The tail boom, the pods and the rotor stick out of that box.
  * Nodes the game looks up by name:
      `hull`        everything fixed to the airframe, pods and skids included; the `canopy` (the glass) is its child
      `cockpit`     the pilot's stick, collective (`lift_lever`) and dials (`common.cockpit`), drawn only from the
                    pilot's seat in first person
      `rotor`       origin on the rotor head: the game spins it about Y
      `tail_rotor`  origin on the tail rotor's hub: the game spins it about X
  * Materials: `camo` and `cabin` are the source's pictures; `glass` is drawn translucent; `dark`, `metal`, `dial`
    and `needle` (the pilot's controls) keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
from common import MATERIALS, arg, export, islands, keep_normals, rebase, restore_normals

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/heli.glb")))
PREVIEW = arg("--preview")
SOURCE = os.path.join(HERE, "md500", "scene.gltf")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with HELI_* in crates/shared/src/vehicles/heli.rs.
# --------------------------------------------------------------------------------------------------
OFFSET = Vector((0.0, 0.05, -1.2))
GROUND = -1.2
ROTOR_RADIUS = 4.0
# The rotor head (HELI_ROTOR_HUB over the origin) and the tail rotor's hub, game (x, y, z), as measured off the
# source's own nodes.
ROTOR_HEAD = (0.0, 1.61, 0.02)
TAIL_ROTOR_HUB = (-0.31, 0.59, 4.45)
# The pilot's eye (HELI_SEAT_HEADS[0]), front right, game (x, y, z).
EYE = (0.31, 0.75, -0.7)
# The rocket pods' mouths (HELI_POD_PIVOTS), game (x, y, z).
PODS = [(-1.4, -0.55, 0.09), (1.4, -0.55, 0.09)]

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


def material(name, rgb, alpha=1.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*rgb, alpha)
    bsdf.inputs["Roughness"].default_value = 1.0
    bsdf.inputs["Alpha"].default_value = alpha
    m.diffuse_color = (*rgb, alpha)
    return m


MATERIALS[:] = [
    material("camo", (1.0, 1.0, 1.0)),
    material("cabin", (1.0, 1.0, 1.0)),
    material("dark", (0.1, 0.1, 0.1)),
    material("metal", (0.24, 0.26, 0.23)),
    material("glass", (0.62, 0.84, 0.92), 0.5),
    material("dial", (0.86, 0.85, 0.8)),
    material("needle", (0.95, 0.42, 0.08)),
]
CAMO, CABIN, DARK, METAL, GLASS, DIAL, NEEDLE = range(7)


def game_to_blender(p):
    return Vector((p[0], -p[2], p[1]))


def blender_to_game(p):
    return Vector((p.x, p.z, -p.y))


# --------------------------------------------------------------------------------------------------
# The source, in our frame
# --------------------------------------------------------------------------------------------------
bpy.ops.import_scene.gltf(filepath=SOURCE)
source = {o.name.split("_")[0]: o for o in scene.objects if o.type == "MESH"}
assert set(source) == {"Helicopter", "Top", "Tail", "Cockpit", "Glass"}, f"the source's meshes: {sorted(source)}"


def paint_with(index, stem):
    """Paints our material `index` with the source's picture whose file's name starts with `stem`."""
    picture = next(image for image in bpy.data.images if os.path.basename(image.filepath).startswith(stem) or image.name.startswith(stem))
    tree = MATERIALS[index].node_tree
    texture = tree.nodes.new("ShaderNodeTexImage")
    texture.image = picture
    tree.links.new(texture.outputs["Color"], tree.nodes["Principled BSDF"].inputs["Base Color"])


paint_with(CAMO, "Helicopter_Material_baseColor")
paint_with(CABIN, "Cockpit_Material_baseColor")

FRAME = Matrix.Translation(OFFSET) @ Matrix.Diagonal((-1.0, -1.0, 1.0, 1.0))
for name, wanted in (("Top", ROTOR_HEAD), ("Tail", TAIL_ROTOR_HUB)):
    measured = blender_to_game(FRAME @ source[name].matrix_world.translation)
    assert (measured - Vector(wanted)).length < 0.02, f"{name}'s hub is at {measured}, not {wanted}"
for obj in source.values():
    # The source's mast stands straight up, as the game spins the rotor about the hull's up.
    assert (obj.matrix_world.to_3x3().normalized() @ Vector((0.0, 0.0, 1.0))).z > 0.9999, f"{obj.name} is tilted"
    world = obj.matrix_world.copy()
    obj.parent = None
    obj.matrix_world = FRAME @ world
for obj in [o for o in scene.objects if o.type != "MESH"]:
    bpy.data.objects.remove(obj, do_unlink=True)
bpy.ops.object.select_all(action="DESELECT")
for obj in source.values():
    obj.select_set(True)
bpy.context.view_layer.objects.active = source["Helicopter"]
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)


for part in source.values():
    keep_normals(part)
    # Ours in place of the source's materials: clearing them gives every face the first, `camo`.
    part.data.materials.clear()
    for m in MATERIALS:
        part.data.materials.append(m)
for name, index in (("Cockpit", CABIN), ("Glass", GLASS)):
    for face in source[name].data.polygons:
        face.material_index = index


# The pilot's stick in the source, its column and its grip, before the right hand seat (Blender's frame).
STICK = (Vector((0.25, 0.85, -0.42)), Vector((0.4, 1.2, 0.3)))
cabin = source["Cockpit"].data
stick = [f for faces, low, high in islands(cabin) if all(STICK[0][i] <= low[i] and high[i] <= STICK[1][i] for i in range(3)) for f in faces]
assert len(stick) == 68, f"the pilot's stick is {len(stick)} faces, not its column's 40 and its grip's 28"
bm = bmesh.new()
bm.from_mesh(cabin)
bm.faces.ensure_lookup_table()
bmesh.ops.delete(bm, geom=[bm.faces[f] for f in stick], context="FACES")
bm.to_mesh(cabin)
bm.free()

rotor = source["Top"]
tail = source["Tail"]


def stretch(obj, centre, axes, reach, root):
    """Moves the blades' points of `obj` outwards from `centre` in the plane of `axes`, so that what is past
    `root` reaches `reach` at its farthest."""
    far = max(math.hypot(*((v.co - centre)[a] for a in axes)) for v in obj.data.vertices)
    k = (reach - root) / (far - root)
    for v in obj.data.vertices:
        d = v.co - centre
        r = math.hypot(*(d[a] for a in axes))
        if r > root:
            for a in axes:
                v.co[a] = centre[a] + d[a] * (root + (r - root) * k) / r


stretch(rotor, game_to_blender(ROTOR_HEAD), (0, 1), ROTOR_RADIUS, 0.5)

# --------------------------------------------------------------------------------------------------
# The parts the game names
# --------------------------------------------------------------------------------------------------
rotor.name = rotor.data.name = "rotor"
rebase(rotor, game_to_blender(ROTOR_HEAD))
tail.name = tail.data.name = "tail_rotor"
rebase(tail, game_to_blender(TAIL_ROTOR_HUB))
for part in source.values():
    restore_normals(part)

hull_obj = source["Helicopter"]
bpy.ops.object.select_all(action="DESELECT")
for part in (hull_obj, source["Cockpit"]):
    part.select_set(True)
bpy.context.view_layer.objects.active = hull_obj
bpy.ops.object.join()
hull_obj.name = hull_obj.data.name = "hull"
canopy_obj = source["Glass"]
canopy_obj.name = canopy_obj.data.name = "canopy"
canopy_obj.parent = hull_obj

# The game launches its rockets from the pods' mouths and stands the skids on the ground.
for pod in PODS:
    mouth = game_to_blender(pod)
    assert any((v.co.xz - mouth.xz).length < 0.3 and abs(v.co.y - mouth.y) < 0.02 for v in hull_obj.data.vertices), f"no pod's mouth at {pod}"
assert abs(min(v.co.z for v in hull_obj.data.vertices) - GROUND) < 0.01, "the skids stand on GROUND"

cockpit_objs = common.cockpit(common.Part, hull_obj, EYE, {"dark": DARK, "metal": METAL, "dial": DIAL, "needle": NEEDLE}, throttle=False, lift=True)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
everything = [hull_obj, canopy_obj, rotor, tail, *cockpit_objs]
export(OUT)
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("wrote", OUT)


# --------------------------------------------------------------------------------------------------
# Preview renders (optional)
# --------------------------------------------------------------------------------------------------
def preview(directory):
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "TEXTURE"
    scene.display.shading.show_backface_culling = True
    scene.render.resolution_x, scene.render.resolution_y = 900, 520
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    mid = Vector((0, -1.5, 0.3))
    views = {
        "side": ("ORTHO", Vector((30, -1.5, 0.3)), mid, 11.0),
        "top": ("ORTHO", Vector((0, -1.5, 30)), mid, 11.0),
        "front": ("ORTHO", Vector((0, 30, 0.3)), mid, 9.0),
        "three": ("PERSP", Vector((9, 9, 4.5)), mid, 0),
        "rear": ("PERSP", Vector((-8, -11, 4)), mid, 0),
        "nose": ("PERSP", Vector((3.0, 5.5, 0.5)), Vector((0, 1.0, 0.0)), 0),
    }
    for name, (kind, pos, target, scale) in views.items():
        cam_data.type = kind
        if kind == "ORTHO":
            cam_data.ortho_scale = scale
        cam.location = pos
        cam.rotation_euler = (target - pos).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


if PREVIEW:
    preview(PREVIEW)
    common.cockpit_preview(PREVIEW, EYE)
