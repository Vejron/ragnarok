"""
Builds the parachute a vehicle dropped from the transport plane hangs from (`cargo_chute.glb`,
GAME-MODES.md#the-air-drop): a round canopy of sixteen gores on its lines. A vehicle hangs under three, which lean
apart, each drawn from this one model.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_cargo_chute.py [-- --preview DIR]

Shapes are given in the game's frame (`gameframe.py`), about where the lines meet over the load. As the soldier's
(`build_parachute.py`), it cannot be bent in the game, so it is built in the stages it fills through, under the
same names, and shown one at a time (`client_core::figure::canopy`):

  * `stage_0`: just pulled out, a bundle of cloth streaming over its lines;
  * `stage_1`: held in round its skirt, a narrow bulb;
  * `stage_2`: half full;
  * `stage_3`: the whole dome, 9 m across, its skirt 9.5 m over where its lines meet;
  * `heap`: the cloth lying on the ground, about its middle there.

Each stage's lines are a node of their own (`lines_0` ... `lines_3`), left out far off. `sling` is the four straps
from where the lines meet down to the top corners of a load, drawn once for the three of them. The cloth is
drawn in the colours it has here.
"""

import math
import os
import random
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy
from common import MATERIALS, arg
from gameframe import MODELS, Node, colour, export, fresh
from mathutils import Matrix, Vector

fresh()
# `inside` is the cloth from below, in its own shade.
MATERIALS[:] = [colour("paint", 0x8A9468), colour("inside", 0x5E6648), colour("line", 0xCFCBBE), colour("strap", 0x3A4030)]
PAINT, INSIDE, LINE, STRAP = range(4)

GORES = 16
# The top corners of a load the sling is hooked to, from where the lines meet.
CORNER = Vector((1.35, -2.3, 2.2))
# Where the lines run together into one strap, over where that ends.
JOIN = 1.1
# Each stage's shape from its skirt up to its vent, `(radius, height)` in metres along a seam, and how far its gores
# stand out between their seams at its widest.
STAGES = [
    None,
    ([(0.5, 10.4), (0.85, 11.2), (1.3, 12.5), (1.42, 13.6), (1.05, 14.8), (0.3, 15.4)], 0.16),
    ([(2.1, 10.2), (2.65, 11.0), (2.9, 12.1), (2.5, 13.2), (1.5, 14.0), (0.32, 14.35)], 0.2),
    ([(4.2, 9.5), (4.5, 10.2), (4.35, 11.1), (3.55, 12.1), (2.1, 12.85), (0.35, 13.15)], 0.26),
]


def cord(node, p, q, mat, wide=0.03, thick=None):
    """A line from `p` to `q`, three-sided, or with `thick` a flat strap `wide` across."""
    p, q = Vector(p), Vector(q)
    along = (q - p).normalized()
    across = along.cross(Vector((0.1, 0, 1))).normalized()
    up = along.cross(across)
    if thick is None:
        ring = [across * (wide * 0.58), (across * -0.5 + up * 0.87) * (wide * 0.58), (across * -0.5 - up * 0.87) * (wide * 0.58)]
    else:
        up, across = up * (wide / 2), across * (thick / 2)
        ring = [across + up, up - across, -across - up, across - up]
    node.loft([[p + c for c in ring], [q + c for c in ring]], lambda _: mat, smooth=thick is None)


def around(radius, height, turn):
    return Vector((math.sin(turn) * radius, height, math.cos(turn) * radius))


def canopy(node, profile, full, rows, mat, sink=0.0):
    """The cloth through the rows `rows` of `profile`, each gore in two strips that stand out between its seams, which
    stay creases. `sink` metres inside it when it is the inside that is laid, which looks in and meets it at the skirt
    and the vent."""
    widest = max(radius for radius, _ in profile)
    rings = []
    for k in rows:
        radius, height = profile[k]
        if 0 < k < len(profile) - 1:
            radius -= sink
            height -= sink
        ring = []
        for gore in range(GORES):
            turn = 2 * math.pi * gore / GORES
            ring.append(node.bm.verts.new(around(radius, height, turn)))
            # Between two seams the skirt is drawn up and the cloth stands out.
            lift = 0.3 * radius / widest * full / 0.26 if k == 0 else 0.0
            swell = full * radius / widest * (0.5 if k == 0 else 1.0)
            middle = radius * math.cos(math.pi / GORES) + swell
            ring.append(node.bm.verts.new(around(middle, height + lift, turn + math.pi / GORES)))
        rings.append(ring)
    for a, b in zip(rings, rings[1:]):
        centre = Vector((0, (a[0].co.y + b[0].co.y) / 2 - 0.6, 0))
        for i in range(2 * GORES):
            j = (i + 1) % (2 * GORES)
            face = node.bm.faces.new([a[i], a[j], b[j], b[i]])
            face.normal_update()
            if (face.normal.dot(face.calc_center_median() - centre) < 0) != (mat == INSIDE):
                face.normal_flip()
            face.material_index = mat
            face.smooth = True
        for i in range(0, 2 * GORES, 2):
            node.bm.edges.get((a[i], b[i])).smooth = False


def rigging(node, profile):
    """The lines from each seam of the skirt down to where they run into one strap."""
    radius, height = profile[0]
    for gore in range(GORES):
        turn = 2 * math.pi * gore / GORES
        cord(node, around(radius, height, turn), around(0.05, JOIN, turn), LINE)
    cord(node, (0, JOIN + 0.08, 0), (0, 0, 0), STRAP, wide=0.13, thick=0.03)


def bundle(node, lines):
    """Just pulled out: the cloth a long bundle streaming up over its lines, which run up side by side."""
    draw = random.Random(4)
    sides = 8
    rings = []
    for height, radius in ((9.9, 0.06), (10.3, 0.26), (11.0, 0.34), (11.8, 0.28), (12.6, 0.4), (13.5, 0.36), (14.3, 0.46), (15.0, 0.3), (15.4, 0.08)):
        lean, aside = 0.16 * math.sin(height * 1.7), 0.13 * math.cos(height * 2.3)
        rings.append([Vector((lean + math.sin(a) * r, height + draw.uniform(-0.09, 0.09), aside + math.cos(a) * r)) for a, r in ((2 * math.pi * k / sides, radius * draw.uniform(0.7, 1.2)) for k in range(sides))])
    node.loft(rings, lambda k: PAINT if k % 4 else INSIDE, smooth=False)
    for k in range(6):
        turn = 2 * math.pi * k / 6
        cord(lines, around(0.16, 10.2, turn), around(0.05, JOIN, turn), LINE)
    cord(lines, (0, JOIN + 0.08, 0), (0, 0, 0), STRAP, wide=0.13, thick=0.03)


def heap(node):
    """The cloth on the ground, in folds that run in to its middle, a few of its lines lying off it towards -Z."""
    draw = random.Random(7)
    sides = 16
    rings = []
    for radius, height in ((3.5, 0.0), (2.9, 0.42), (1.9, 0.62), (0.9, 0.78)):
        ring = []
        for k in range(sides):
            fold = 0.45 if k % 2 else 1.1
            turn = 2 * math.pi * (k + draw.uniform(-0.18, 0.18)) / sides
            out = radius * (draw.uniform(0.82, 1.1) if radius > 1 else 1.0)
            high = height * fold * draw.uniform(0.75, 1.2)
            ring.append(node.bm.verts.new((math.sin(turn) * out * 1.15, high - 0.04, math.cos(turn) * out * 0.85)))
        rings.append(ring)
    top = node.bm.verts.new((0.1, 0.62, -0.1))
    faces = []
    for a, b in zip(rings, rings[1:]):
        for i in range(sides):
            j = (i + 1) % sides
            for corners in ([a[i], a[j], b[j]], [a[i], b[j], b[i]]):
                faces.append((node.bm.faces.new(corners), i))
    faces += [(node.bm.faces.new([rings[-1][i], rings[-1][(i + 1) % sides], top]), i) for i in range(sides)]
    for face, i in faces:
        face.normal_update()
        if face.normal.y < 0:
            face.normal_flip()
        face.material_index = INSIDE if i in (3, 4, 10) else PAINT
        face.smooth = False
    for n, x in enumerate((-1.7, -0.7, 0.5, 1.6)):
        bend = Vector((x * 0.6, 0.03, -3.9 - 0.35 * (n % 2)))
        cord(node, (x, 0.1, -2.2), bend, LINE)
        cord(node, bend, (0.2, 0.03, -6.2), LINE)


roots = []
for stage, shape in enumerate(STAGES):
    cloth, lines = Node(f"stage_{stage}"), Node(f"lines_{stage}")
    if shape is None:
        bundle(cloth, lines)
    else:
        profile, full = shape
        canopy(cloth, profile, full, range(6), PAINT)
        canopy(cloth, profile, full, (0, 2, 4, 5), INSIDE, sink=0.07)
        rigging(lines, profile)
    roots += [cloth, lines]
lying = Node("heap")
heap(lying)
sling = Node("sling")
for x in (-1, 1):
    for z in (-1, 1):
        cord(sling, (0, 0.02, 0), (x * CORNER.x, CORNER.y, z * CORNER.z), STRAP, wide=0.1, thick=0.025)
sling.box((0.2, 0.1, 0.2), STRAP)
roots += [lying, sling]
export(roots, arg("--out", os.path.join(MODELS, "cargo_chute.glb")))
for root in roots:
    print(f"{root.name}: {root.triangles()} triangles")


def preview(directory):
    """Each stage from its side and from under it, the heap, and three of them over a Strf 90: `<name>_<view>.png`."""
    os.makedirs(directory, exist_ok=True)
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.display.shading.show_backface_culling = True
    scene.display.shading.background_type, scene.display.shading.background_color = "VIEWPORT", (0.55, 0.6, 0.65)
    scene.render.resolution_x, scene.render.resolution_y = 700, 800
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    scene.collection.objects.link(camera)
    scene.camera = camera
    parts = {root.name: root.obj for root in roots}

    def shot(name, eye, target, lens):
        eye, target = Vector(eye), Vector(target)
        camera.location, camera.data.lens = eye, lens
        camera.rotation_euler = (target - eye).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)

    def show(*names):
        for name, obj in parts.items():
            obj.hide_render = name not in names

    # From Blender's frame: x right, y ahead, z up.
    for stage in range(len(STAGES)):
        show(f"stage_{stage}", f"lines_{stage}", "sling")
        shot(f"stage_{stage}_side", (14, -20, 6), (0, 0, 6.6), 38)
        shot(f"stage_{stage}_under", (1.5, -2.5, -1.0), (0, 0.6, 9), 24)
        shot(f"stage_{stage}_over", (9, -11, 21), (0, 0, 11.5), 40)
    show("heap")
    shot("heap", (6, -9, 5), (0, 0.6, 0), 40)
    # As the game hangs them: three that lean apart, over a load in its sling.
    show("sling")
    for k in range(3):
        lean = Matrix.Rotation(2 * math.pi * (k + 0.25) / 3, 4, "Z") @ Matrix.Rotation(math.radians(27), 4, "X")
        for name in ("stage_3", "lines_3"):
            copy = bpy.data.objects.new(f"{name}_{k}", parts[name].data)
            copy.matrix_world = lean
            scene.collection.objects.link(copy)
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=os.path.join(MODELS, "strf.glb"))
    for obj in set(bpy.data.objects) - before:
        if obj.parent is None:
            obj.location.z -= 2.95
    shot("cluster_side", (22, -30, 2), (0, 0, 5.2), 38)
    shot("cluster_under", (10, -12, -7), (0, 0, 5), 24)


if arg("--preview"):
    preview(arg("--preview"))
