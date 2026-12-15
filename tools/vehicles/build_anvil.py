"""
Builds the Anvil (a two-seat space bomber, long and narrow: an armoured, faceted head with a glazed canopy, two
torpedo tubes under its nose and a low gun dome behind the canopy; an enclosed, ribbed spine running aft to a
reactor block; and a crossbar swept back over the spine's middle carrying two long, faceted engine nacelles with rounded
noses alongside it. The pilot's two blasters stick out of the nose side by side) and exports it to
client/public/models/anvil.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_anvil.py -- \
        [--out client/public/models/anvil.glb] [--preview DIR]

Everything is procedural and flat-shaded, well under the triangle budget, like the other vehicles.

Conventions
  * Blender: Z up, the nose points along +Y, the bomber's right hand side is +X. The glTF exporter turns that
    into Y up, nose along -Z, which is the game's vehicle frame. A game position [x, y, z] is Blender (x, -z, y).
  * Origin is the middle of the hull box (ANVIL_HALF_EXTENTS). The nacelles' undersides are ANVIL_POD_HALF[1]
    below it, so landed the hull's middle stands that high over the ground.
  * Nodes the game looks up by name (`client/src/render/anvil.ts`, through `plane.ts`):
      `hull`              everything fixed: the head, its canopy and tubes, the spine, the reactor and the
                          crossbar's middle
      `wing_L`, `wing_R`  each half of the crossbar with its nacelle, origin where it meets the hull's side
      `gun_L`, `gun_R`    the nose blasters, origin on each muzzle (ANVIL_GUN_PIVOTS), children of the hull
      `turret`            the dome, origin on the turret's pivot (ANVIL_TURRET_PIVOT): the game turns it
      `gun`               the twin barrels, origin on the pivot, a child of `turret`: the game lifts it
      `cockpit`     the pilot's stick, throttle lever and dials (`common.cockpit`), drawn only from the pilot's
                    seat in first person, a child of `hull`, with `stick`, `throttle`, `lift_lever`, `needle_speed` and
                    `needle_height` under it, which the game moves
    It has no propeller, control surfaces or bombs: `PlaneModel` leaves them out.
  * Every face is seen from outside only (the materials are one-sided): from the pilot's seat inside the canopy,
    its glass vanishes and only its frame and what is outside show.
  * Materials: `paint` is tinted per bomber at runtime; `dark` (the canopy's glass, the exhausts and the tube
    mouths, the pilot's well) and `metal` (the guns, the canopy's frame, the spine's ribs, the nacelles' bands),
    `dial` (the dials' faces) and `needle` (the needles) keep their colours.
"""

import math
import os
import sys

import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
from common import MATERIALS, export

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = common.arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/anvil.glb")))
PREVIEW = common.arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with ANVIL_* in crates/shared/src/vehicles/anvil.rs.
# --------------------------------------------------------------------------------------------------
HALF = (0.8, 0.55, 6.0)  # ANVIL_HALF_EXTENTS
POD_X, POD_Z, POD_R, POD_HALF_LEN = 3.0, 3.0, 0.65, 3.5  # ANVIL_POD_AT, ANVIL_POD_HALF
# Where the crossbar leaves the spine, game z, how far each half sweeps back from it, and its chord and
# thickness. ANVIL_STUB_AT and ANVIL_STUB_HALF are a box round each swept half.
STUB_Z, SWEEP, STUB_CHORD, STUB_THICK = 1.5, math.radians(15.0), 1.2, 0.3
GUN_PIVOTS = [(-0.5, 0.05, -7.4), (0.5, 0.05, -7.4)]  # ANVIL_GUN_PIVOTS
TURRET_PIVOT = (0.0, 1.0, -2.4)  # ANVIL_TURRET_PIVOT
TURRET_LENGTH = 1.3  # ANVIL_TURRET_LENGTH
TUBES = [(-0.4, -0.35, -6.3), (0.4, -0.35, -6.3)]  # ANVIL_TORPEDO_PIVOTS
# The head's outline from above, game (x, z), for its right half from the nose round to where the spine leaves
# it, and how high its top is over the middle at each (it slopes down to the nose). Its underside is flat at
# -HALF[1].
# It is wider than the hull box (ANVIL_HEAD_HALF).
OUTLINE = [(0.0, -6.55, -0.1), (0.55, -6.3, 0.0), (1.0, -5.0, 0.35), (1.0, -1.7, 0.45), (0.6, -1.2, 0.4), (0.0, -1.2, 0.4)]
# How far its edges are drawn in at the top, metres: the armour's chamfer.
CHAMFER = 0.2
# The spine from the head to the reactor: where it runs, game z, and its half width and half height.
SPINE_Z, SPINE_HALF = (-1.3, 4.0), (0.38, 0.3)
# The reactor block at the spine's back: where it runs and its half width and height.
REACTOR_Z, REACTOR_HALF = (4.0, 5.9), (0.5, 0.42)
# The pilot's well under the canopy: its half width, its floor and top, and where it runs, game y and z.
WELL = (0.55, (-0.2, 0.7), (-4.85, -3.25))
# How many sides the nacelles have: faceted, with an edge on the bottom so they stand on it.
SIDES = 12
# How long each nacelle's rounded nose is, metres, and in how many steps it closes to its tip.
NOSE_LEN, NOSE_STEPS = 0.9, 4


def game(x, y, z):
    """A game point in Blender's frame."""
    return Vector((x, -z, y))


# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


def material(name, rgb):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*rgb, 1.0)
    bsdf.inputs["Roughness"].default_value = 1.0
    m.diffuse_color = (*rgb, 1.0)
    # One-sided, so the pilot sees out of the canopy from inside it in first person.
    m.use_backface_culling = True
    return m


MATERIALS[:] = [
    material("paint", (0.5, 0.52, 0.55)),
    material("dark", (0.06, 0.07, 0.08)),
    material("metal", (0.3, 0.31, 0.32)),
    material("dial", (0.86, 0.85, 0.8)),
    material("needle", (0.95, 0.42, 0.08)),
]
PAINT, DARK, METAL, DIAL, NEEDLE = range(5)


class Part(common.Part):
    def bar(self, a, b, width, depth, mat):
        """A bar from `a` to `b` (Blender vectors), `width` by `depth` across."""
        from mathutils import Matrix
        import bmesh

        a, b = Vector(a), Vector(b)
        along = b - a
        turn = along.to_track_quat("Z", "Y").to_matrix().to_4x4()
        m = Matrix.Translation((a + b) / 2) @ turn @ Matrix.Diagonal((width, depth, along.length, 1.0))
        self._tag(bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"], mat)

    def prism(self, bottom, top, mat, fan=False):
        """A closed solid between two outlines of as many points, `bottom` and `top` (Blender vectors) in the
        same order round: a slab with sloped sides. With `fan` its top, which need not be flat, is cut into
        triangles from its middle, so an outline that is the same on both sides is the same height on both:
        left to the exporter, an uneven top is cut one way and is lower on one side than the other."""
        a = [self.bm.verts.new(p) for p in bottom]
        b = [self.bm.verts.new(p) for p in top]
        faces = [self.bm.faces.new(a)]
        if fan:
            middle = self.bm.verts.new(sum((v.co for v in b), Vector()) / len(b))
            faces += [self.bm.faces.new((middle, b[(i + 1) % len(b)], b[i])) for i in range(len(b))]
        else:
            faces.append(self.bm.faces.new(b[::-1]))
        for i in range(len(a)):
            j = (i + 1) % len(a)
            faces.append(self.bm.faces.new((a[i], a[j], b[j], b[i])))
        for face in faces:
            face.material_index = mat


def full_outline(points):
    """The right half of an outline, mirrored to a closed loop round both sides: (x, z, top) each."""
    right = points
    left = [(-x, z, top) for x, z, top in reversed(points) if x > 0.0]
    return right + left


# --------------------------------------------------------------------------------------------------
# Hull: the armoured head with its canopy and tubes, the spine, the reactor and the crossbar's middle.
# --------------------------------------------------------------------------------------------------
hull = Part("hull")
loop = full_outline(OUTLINE)
bottom = [game(x, -HALF[1], z) for x, z, _ in loop]
# The top is drawn in from the edges by the chamfer, towards the centre line, and back from the nose.
top = [game(x - CHAMFER * (1 if x > 0 else -1 if x < 0 else 0), height, z + (CHAMFER if z < -6.0 else 0.0)) for x, z, height in loop]
# The head is a solid of its own until the pilot's well is cut out of it (below), then joins the hull.
head = Part("head")
head.prism(bottom, top, PAINT, fan=True)
# A plinth on the head's back for the dome to turn on.
hull.box(game(0.0, 0.5, TURRET_PIVOT[2]), (1.1, 1.1, 0.12), PAINT)

# The canopy: a glazed block over the pilot, sloped at the front, its glass dark from outside and its thin frame
# standing proud of it. From inside, the glass vanishes.
# Its foot is sunk into the head, below its top everywhere and above the well's floor, so no gap shows round it.
CANOPY = [(-0.6, -4.9, 0.15), (0.6, -4.9, 0.15), (0.6, -3.2, 0.25), (-0.6, -3.2, 0.25)]
glass_bottom = [game(x, y, z) for x, z, y in CANOPY]
glass_top = [game(x * 0.8, 1.05, -4.3 if z < -4.0 else -3.35) for x, z, _ in CANOPY]
hull.prism(glass_bottom, glass_top, DARK)
for a, b in zip(glass_top, glass_top[1:] + glass_top[:1]):
    hull.bar(a, b, 0.04, 0.04, METAL)
for a, b in zip(glass_bottom, glass_top):
    hull.bar(a, b, 0.04, 0.04, METAL)
hull.bar(game(0.0, 1.06, -4.3), game(0.0, 1.06, -3.35), 0.05, 0.04, METAL)

# The torpedo tubes under the nose, each a housing with a dark mouth.
for x, y, z in TUBES:
    hull.cylinder(game(x, y, z + 0.7), 0.18, 1.4, METAL, axis="Y", segments=8)
    hull.cylinder(game(x, y, z + 0.01), 0.12, 0.04, DARK, axis="Y", segments=8)

# The spine: an enclosed armoured beam, a ridge along its top and metal ribs round it.
spine_mid, spine_len = (SPINE_Z[0] + SPINE_Z[1]) / 2, SPINE_Z[1] - SPINE_Z[0]
hull.box(game(0.0, 0.05, spine_mid), (SPINE_HALF[0] * 2, spine_len, SPINE_HALF[1] * 2), PAINT)
hull.box(game(0.0, 0.05 + SPINE_HALF[1] + 0.05, spine_mid), (0.3, spine_len, 0.1), PAINT)
for z in (-0.4, 0.4, 2.6, 3.4):
    hull.box(game(0.0, 0.05, z), (SPINE_HALF[0] * 2 + 0.1, 0.18, SPINE_HALF[1] * 2 + 0.1), METAL)

# The reactor block, tapering a little to a dark vent at its back.
reactor_mid, reactor_len = (REACTOR_Z[0] + REACTOR_Z[1]) / 2, REACTOR_Z[1] - REACTOR_Z[0]
hull.box(game(0.0, 0.0, reactor_mid - 0.2), (REACTOR_HALF[0] * 2, reactor_len - 0.4, REACTOR_HALF[1] * 2), PAINT)
hull.cylinder(game(0.0, 0.0, REACTOR_Z[1] - 0.2), 0.48, 0.4, PAINT, axis="Y", segments=8, radius2=0.36)
hull.cylinder(game(0.0, 0.0, REACTOR_Z[1] + 0.01), 0.3, 0.04, DARK, axis="Y", segments=8)

# The crossbar's middle, through the spine: a little deeper than the halves that run into it, so that
# their top and bottom do not lie on its own.
hull.box(game(0.0, 0.0, STUB_Z), (SPINE_HALF[0] * 2 + 0.02, STUB_CHORD, STUB_THICK + 0.02), PAINT)


def swept(x):
    """How far aft of STUB_Z the crossbar's middle line is at `x` metres out from the centre line."""
    return (abs(x) - SPINE_HALF[0]) * math.tan(SWEEP)
hull_obj = hull.build()

# The pilot's well, cut down into the head under the canopy so the stick and lever stand in it: its walls and
# floor are dark. From outside the canopy's dark glass covers it.
head_obj = head.build()
cutter = Part("well")
cutter.box(game(0.0, (WELL[1][0] + WELL[1][1]) / 2, (WELL[2][0] + WELL[2][1]) / 2), (WELL[0] * 2, WELL[2][1] - WELL[2][0], WELL[1][1] - WELL[1][0]), DARK)
cutter_obj = cutter.build()
cut = head_obj.modifiers.new("well", "BOOLEAN")
cut.operation = "DIFFERENCE"
cut.solver = "EXACT"
cut.object = cutter_obj
if hasattr(cut, "material_mode"):
    cut.material_mode = "TRANSFER"
bpy.context.view_layer.objects.active = head_obj
bpy.ops.object.modifier_apply(modifier="well")
bpy.data.objects.remove(cutter_obj, do_unlink=True)
bpy.ops.object.select_all(action="DESELECT")
head_obj.select_set(True)
hull_obj.select_set(True)
bpy.context.view_layer.objects.active = hull_obj
bpy.ops.object.join()
common.bury_object(hull_obj)

# The pilot's cockpit (`common.cockpit`), seen only from the seat: the pilot's eye is ANVIL_SEAT_HEADS[0].
cockpit_objs = common.cockpit(Part, hull_obj, (0.0, 0.75, -4.1), {"dark": DARK, "metal": METAL, "dial": DIAL, "needle": NEEDLE}, lift=True)

# --------------------------------------------------------------------------------------------------
# Each half of the crossbar with its nacelle, a child of the hull with its blaster: they come off together
# when shot off.
# --------------------------------------------------------------------------------------------------
wing_objs = {}
for name, side in (("wing_L", -1), ("wing_R", 1)):
    origin = game(side * HALF[0], 0.0, STUB_Z)
    wing = Part(name, location=origin)
    at = lambda x, y, z: game(x, y, z) - origin
    # The crossbar swept back from inside the spine, so its square end is hidden there, out into the middle of
    # the nacelle.
    inner, outer = SPINE_HALF[0] - 0.2, POD_X
    wing.bar(at(side * inner, 0.0, STUB_Z + swept(inner)), at(side * outer, 0.0, STUB_Z + swept(outer)), STUB_CHORD, STUB_THICK, PAINT)
    # The nacelle: a long faceted drum with a rounded nose, metal bands, a fin along its top at the back and a
    # narrowing nozzle with a dark exhaust.
    front, back = POD_Z - POD_HALF_LEN, POD_Z + POD_HALF_LEN
    body_front, body_back = front + NOSE_LEN, back - 0.5
    wing.cylinder(at(side * POD_X, 0.0, (body_front + body_back) / 2), POD_R, body_back - body_front, PAINT, axis="Y", segments=SIDES)
    # The nose as a quarter of an ellipse, from a blunt tip back to the drum's full width in steps.
    rings = [(front + NOSE_LEN * (1 - math.cos(a)), max(POD_R * math.sin(a), 0.08)) for a in (math.pi / 2 * k / NOSE_STEPS for k in range(NOSE_STEPS + 1))]
    for (z0, r0), (z1, r1) in zip(rings, rings[1:]):
        wing.cylinder(at(side * POD_X, 0.0, (z0 + z1) / 2), r1, z1 - z0, PAINT, axis="Y", segments=SIDES, radius2=r0)
    for z in (body_front + 0.15, STUB_Z + swept(POD_X), back - 1.4):
        wing.cylinder(at(side * POD_X, 0.0, z), POD_R + 0.04, 0.2, METAL, axis="Y", segments=SIDES)
    wing.cylinder(at(side * POD_X, 0.0, back - 0.25), POD_R, 0.5, PAINT, axis="Y", segments=SIDES, radius2=POD_R * 0.78)
    wing.cylinder(at(side * POD_X, 0.0, back - 0.01), POD_R * 0.72, 0.04, DARK, axis="Y", segments=SIDES)
    wing.box(at(side * POD_X, POD_R + 0.15, back - 1.4), (0.08, 1.6, 0.35), PAINT)
    wing_objs[side] = wing.build()
    wing_objs[side].parent = hull_obj

# The pilot's blasters side by side in the nose, each a housing along the nose's flank and a barrel out past
# its tip to the muzzle.
fixed_guns = []
for name, pivot in zip(("gun_L", "gun_R"), GUN_PIVOTS):
    gun = Part(name, location=game(*pivot))
    gun.cylinder((0, -0.5, 0), 0.06, 1.0, METAL, axis="Y", segments=8)
    gun.box((0, -1.7, 0), (0.22, 1.4, 0.22), METAL)
    gun.cylinder((0, -0.02, 0), 0.04, 0.06, DARK, axis="Y", segments=8)
    fixed_guns.append(gun.build())
    fixed_guns[-1].parent = hull_obj

# --------------------------------------------------------------------------------------------------
# The turret: a low dome that turns on the head behind the canopy, and the twin barrels that lift in it.
# --------------------------------------------------------------------------------------------------
pivot = game(*TURRET_PIVOT)
turret = Part("turret", location=pivot)
turret.cylinder(Vector((0, 0, -0.42)), 0.62, 0.12, METAL, segments=14)
turret.cylinder(Vector((0, 0, -0.18)), 0.58, 0.36, PAINT, segments=14, radius2=0.3)
turret.cylinder(Vector((0, 0.15, 0.02)), 0.3, 0.12, DARK, segments=10)
turret_obj = turret.build()
turret_obj.parent = hull_obj

barrels = Part("gun", location=Vector((0, 0, 0)))
# The mantlet is painted, so the barrels are a part of more than one material, which the client keeps as a
# node of its own rather than merging it into the dome.
barrels.box(Vector((0, 0.1, 0)), (0.5, 0.5, 0.24), PAINT)
for x in (-0.15, 0.15):
    barrels.cylinder(Vector((x, TURRET_LENGTH / 2 + 0.2, 0)), 0.05, TURRET_LENGTH - 0.4, METAL, axis="Y", segments=8)
gun_obj = barrels.build()
gun_obj.parent = turret_obj

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *cockpit_objs, *wing_objs.values(), *fixed_guns, turret_obj, gun_obj]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("wrote", OUT)


# --------------------------------------------------------------------------------------------------
# Preview renders (optional)
# --------------------------------------------------------------------------------------------------
def preview(directory):
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.render.resolution_x, scene.render.resolution_y = 900, 520
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    mid = Vector((0, 0.0, 0.0))
    views = {
        "side": ("ORTHO", Vector((20, 0.0, 0.0)), mid, 14.5),
        "top": ("ORTHO", Vector((0, 0.0, 20)), mid, 14.5),
        "front": ("ORTHO", Vector((0, 20, 0.0)), mid, 9.0),
        "three": ("PERSP", Vector((11.0, 14.0, 5.5)), mid, 0),
        "rear": ("PERSP", Vector((-10.0, -14.0, 5.0)), mid, 0),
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
    common.cockpit_preview(PREVIEW, (0.0, 0.75, -4.1))
