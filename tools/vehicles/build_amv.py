"""
Builds the AMV XA-361 (an eight-wheeled armoured carrier with a twin mortar turret) and exports it to
client/public/models/amv.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_amv.py -- \
        [--out client/public/models/amv.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (panel joints, bolts, hatches, the glacis's non-slip pads, tread, rounded edges, ambient occlusion and
roughness) is baked beside it into amv.normal.ktx2 and amv.surface.ktx2 (`surface.py`), which takes about a minute;
`--plain` leaves that out, for a quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural, under 4,000 triangles with its eight wheels. Its corners were measured off five pictures of
one model: matching corners picked in each gave where every camera stood, and from those where each corner is.

Conventions (as build_pbv.py)
  * Blender: Z up, the vehicle faces +Y, its right hand side is +X. The glTF exporter turns that into Y up,
    facing -Z, which is the game's vehicle frame, so a game point (x, y, z) is Blender (x, -z, y).
  * Origin is the centre of the hull's box (AMV_HALF_EXTENTS), AMV_RIDE_HEIGHT above the ground.
  * The shape is the real one's: flat sides leaning in from a waist just over the wheels to a flat roof, the nose one
    long shallow glacis, three armour plates hanging between the wheels, a door set back between two boxes at the rear,
    and a wide faceted turret whose two tubes lie side by side in one tapered sleeve.
  * Nodes the game looks up by name, as any car's (`render/car.ts`):
      `body`            everything fixed to the hull
      `pivot_FL` and so on, each with its `wheel_FL`  the wheels, turning about X on what steers them, front to
                        back `FL`, `FL2`, `RL2`, `RL` and the same on the right; the first two axles steer
      `seat_0` to `seat_2`  where each of the crew's head is (they are sealed in and never drawn)
      `turret`          origin on the ring it turns on (AMV_GUN_PIVOT)
      `gun`             child of `turret`, origin on the tubes' trunnions, AMV_TRUNNION_AHEAD of the ring: the drum
                        that closes the turret's face round them, the sleeve and both tubes, which pitch as one
  * Only what is seen from its edge or casts a shadow is a solid. A change of colour on a flat wall (a pane, a grille, a
    lamp) is a `sheet` just off it; and the joints, bolts, lids, pads and mesh are in the baked surface alone (`detail`).
  * Materials: `paint` is given its colour per vehicle at runtime; `wheel` (the rims and the jerrycan) is a darker green; `lamp` (the
    headlamps) is unlit, and the browser's beam starts from it; the others keep their colours.
"""

import math
import os
import sys

import bpy
import numpy as np
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import surface
from common import MATERIALS, Part, Shell, arg, argv, convex, disc, export, finish, material, sheet, tidy, tracked_preview
from surface import Wall, box_of

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/amv.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with AMV_* in crates/shared/src/vehicles/amv.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.35  # the ground below the origin
AXLES = (("F", 2.18), ("F2", 0.72), ("R2", -1.0), ("R", -2.48))  # AMV_AXLES_Z, forward
TRACK_HALF = 1.12
WHEEL_RADIUS, WHEEL_WIDTH = 0.6, 0.46
RIM = 0.335
GUN_PIVOT = Vector((0.0, -1.3, 1.23))  # the turret's ring, at the height of the trunnions: AMV_GUN_PIVOT
TRUNNION_AHEAD = 1.1  # AMV_TRUNNION_AHEAD
TUBE_X, BARREL_LENGTH = 0.145, 2.13
TRUNNION = GUN_PIVOT + Vector((0.0, TRUNNION_AHEAD, 0.0))

ROOF, WAIST = 0.88, 0.12
FOOT = -0.52  # how low the skirts ahead of and behind the wheels hang
BEND = 1.42  # where the roof turns down into the glacis
NOSE = (1.27, 3.7227, 0.293)  # the glacis's front corner, in the plane of the lamps
FALL = (ROOF - NOSE[2]) / (NOSE[1] - BEND)  # how far the glacis falls for each metre forward
SIDE, ROOF_HALF = 1.4, 1.205  # the hull's half width at the waist and at the roof
LEAN = (SIDE - ROOF_HALF) / (ROOF - WAIST)
PLATE = (0.61, 3.85)  # the flat front plate's end, across and forward, from where the lamps are swept back
LAMP_END = (1.31, 3.715)
TOWER, RECESS_Y = 0.62, -3.49  # the boxes either side of the door start this far out, and the door's wall is there
BELLY = -0.86
DECK, DECK_HALF = 0.98, 1.1  # the raised roof under the turret


def side_x(y, z):
    """How far out the hull's side is there: it narrows ahead of the bend."""
    return SIDE - LEAN * (z - WAIST) - 0.04 * max(y - BEND, 0.0)


def glacis_z(y):
    return ROOF - FALL * max(y - BEND, 0.0)


def rear_y(z):
    """The rear's flat face, leaning in under itself."""
    return -3.85 + 0.13 * (ROOF - z)


# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)

# The Pbv 302's, whose paint it wears, but for darker rims, with its periscopes' blue glass, amber markers and headlamps.
MATERIALS[:] = [
    material("paint", (0.1, 0.115, 0.094)),
    material("dark", (0.05, 0.05, 0.048)),
    material("metal", (0.12, 0.128, 0.113)),
    material("steel", (0.6, 0.6, 0.56)),
    material("wheel", (0.06, 0.07, 0.054)),
    material("red", (0.55, 0.05, 0.02)),
    material("glass", (0.05, 0.065, 0.13)),
    material("amber", (0.6, 0.2, 0.02)),
    material("lamp", (0.95, 0.93, 0.85)),
]
PAINT, DARK, METAL, STEEL, WHEEL, RED, GLASS, AMBER, LAMP = range(9)
MIDDLE, UNDER = (0.0, 0.0, 0.0), (0.0, 0.0, -9.0)


def both(points):
    """`points` given for the right side, and their mirror images."""
    return [(s * x, y, z) for s in (-1, 1) for x, y, z in points]


def pipe(part, points, radius, mat, sides=4):
    """A bent tube through `points`, open at its ends, its bends shaded round."""
    points = [Vector(p) for p in points]
    rings, up = [], None
    for i, p in enumerate(points):
        before = (p - points[i - 1]).normalized() if i else None
        after = (points[i + 1] - p).normalized() if i + 1 < len(points) else None
        along = ((before or after) + (after or before)).normalized()
        wide = radius / max((before or after).dot(along), 0.5)
        up = along.orthogonal().normalized() if up is None else (up - along * up.dot(along)).normalized()
        out = along.cross(up)
        rings.append([part.bm.verts.new(p + (up * math.cos(a) + out * math.sin(a)) * wide) for a in (2 * math.pi * k / sides for k in range(sides))])
    for a, b in zip(rings, rings[1:]):
        for k in range(sides):
            face = part.bm.faces.new((a[k], a[(k + 1) % sides], b[(k + 1) % sides], b[k]))
            face.smooth, face.material_index = True, mat


def plane(a, b, c, axis):
    """The flat side through three points, as a function of a point's two coordinates other than `axis`."""
    a, b, c = Vector(a), Vector(b), Vector(c)
    n = (b - a).cross(c - a)
    others = [k for k in range(3) if k != axis]

    def face(u, v):
        p = [0.0, 0.0, 0.0]
        p[others[0]], p[others[1]] = u, v
        p[axis] = (n.dot(a) - n[others[0]] * u - n[others[1]] * v) / n[axis]
        return tuple(p)

    return face


def mirrored(s, face):
    """`face`, a function giving a point of the right side, on side `s`."""
    return lambda u, v: (s * face(u, v)[0], *face(u, v)[1:])


# --------------------------------------------------------------------------------------------------
# The hull's flat sides, for the sheets on them and the detail: by (forward, up) on the sides, (across, up) on what looks
# ahead or back, and (across, forward) on top.
# --------------------------------------------------------------------------------------------------
def side_wall(s):
    return lambda y, z: (s * side_x(y, z), y, z)


def top_wall(x, y):
    """The roof and the glacis."""
    return (x, y, glacis_z(y))


def lamp_wall(s):
    """The swept part of the nose the lamps are in, by how far out."""
    return lambda x, z: (s * x, PLATE[1] + (LAMP_END[1] - PLATE[1]) * (x - PLATE[0]) / (LAMP_END[0] - PLATE[0]), z)


def rear_wall(x, z):
    return (x, rear_y(z), z)


DOOR_Y = RECESS_Y - 0.09


def door_wall(x, z):
    return (x, DOOR_Y, z)


def skirt_x(z, low=1.335):
    """How far out the plates below the waist are, which lean in under it."""
    return SIDE - 0.012 + (z - WAIST) * (SIDE - low) / (WAIST + 0.39)


def skirt_wall(s):
    return lambda y, z: (s * skirt_x(z), y, z)


def tail_wall(s):
    """The side of the boxes behind the last wheels, below the waist."""
    return lambda y, z: (s * (SIDE - 0.06 * (WAIST - z) / (WAIST + 0.39)), y, z)


# --------------------------------------------------------------------------------------------------
# Hull: one solid, joined of those that share a plane, so that nothing of it is hidden inside
# --------------------------------------------------------------------------------------------------
hull, on_hull = Part("body"), []
top = [(side_x(rear_y(ROOF), ROOF), rear_y(ROOF), ROOF), (ROOF_HALF, BEND, ROOF), NOSE, (PLATE[0], PLATE[1], glacis_z(PLATE[1]))]
front = [(*PLATE, WAIST), (*LAMP_END, WAIST)]
shell = Shell(both(top + front + [(SIDE, rear_y(WAIST), WAIST), (SIDE, BEND, WAIST)]), PAINT)
# The nose below the waist, back to the front wheels.
NOSE_FOOT = [(1.274, 3.257, FOOT), (1.268, 3.06, FOOT)]
ARCH = (side_x(2.56, WAIST), 2.56, WAIST)
NOSE_SIDE = plane(ARCH, (*LAMP_END, WAIST), NOSE_FOOT[0], 0)
nose = both(front + NOSE_FOOT + [ARCH])
# The tub between the wheels, whose belly rises to the nose and to the foot of the door.
tub = both([(0.6, 3.1, 0.2), (0.6, 3.257, FOOT), (0.56, 2.77, BELLY), (0.58, -3.28, BELLY), (0.6, RECESS_Y, FOOT), (0.6, RECESS_Y, 0.2)])
# The raised roof under the turret, falling away all round.
deck = both([(side_x(0, ROOF) - 0.01, 0.4, ROOF), (DECK_HALF, 0.34, DECK), (side_x(0, ROOF) - 0.01, -2.9, ROOF), (DECK_HALF, -2.82, DECK), (DECK_HALF, 0.0, 0.7), (DECK_HALF, -2.5, 0.7)])
shell.join_all([nose, tub, deck], PAINT)
# Behind the wheels, a box either side of the door.
TAIL = [(-2.88, WAIST), (-3.09, -0.39), (rear_y(-0.39), -0.39), (rear_y(WAIST), WAIST)]
for s in (-1, 1):
    shell.join([(s * x, y, z) for y, z in TAIL for x in (TOWER, SIDE if z > 0 else 1.34)] + [(s * x, y, 0.3) for x in (TOWER, 1.0) for y in (-3.0, -3.6)], PAINT)
shell.cut([(x, y, z) for x in (-TOWER, TOWER) for y in (RECESS_Y, -4.5) for z in (-2.0, 2.0)], PAINT)
DOOR = (0.5, -0.5, 0.75)  # half its width, its foot and its top
shell.join([(s * x, y, z) for s in (-1, 1) for y, by in ((RECESS_Y + 0.02, 0.0), (DOOR_Y, 0.015)) for x in (DOOR[0] - by,) for z in (DOOR[1] + by, DOOR[2] - by)], PAINT)
tidy(shell).even().into(hull, Vector())

# The armour plates that hang between the wheels, each a triangle with its point cut off: from the waist's two ends to
# the foot's.
PLATES = ((1.7, 1.18, 1.485, 1.385, -0.24), (0.25, -0.525, -0.065, -0.25, -0.39), (-1.46, -1.99, -1.69, -1.785, -0.24))
LIP = 0.045  # how far they hang straight down first


def plate_outline(fore, aft, low_fore, low_aft, low):
    return [(fore, WAIST), (fore, LIP), (low_fore, low), (low_aft, low), (aft, LIP), (aft, WAIST)]


for s in (-1, 1):
    for plate in PLATES:
        convex(hull, [(s * (skirt_x(z) - by), y, z) for y, z in plate_outline(*plate) for by in (0.0, 0.09)], PAINT)

# The driver's hatch on the left of the glacis: a wedge under a wide flat lid, with one long pane.
HATCH = ((-0.98, -0.38), (1.74, 2.44))
convex(hull, [(x, y, z) for x in HATCH[0] for y, z in ((HATCH[1][0], ROOF - 0.12), (HATCH[1][0], 0.835), (HATCH[1][1], 0.835), (HATCH[1][1], glacis_z(HATCH[1][1]) - 0.02))], PAINT)
LID = ((-1.03, -0.345), (1.72, 2.5), 0.872)
convex(hull, [(x, y, z) for x in LID[0] for y in LID[1] for z in (0.832, LID[2])], PAINT)
hatch_front = Wall(None, lambda x, z: (x, HATCH[1][1], z), MIDDLE)
sheet(on_hull, hatch_front, box_of(-0.94, -0.42, 0.725, 0.812), 0.004, GLASS)

# The engine's grilles on the right, each a low frame with its mesh sunk in it: (outline, across and forward).
GRILLES = (
    box_of(0.565, 1.02, 1.6, 2.2),
    [(0.58, 0.57), (0.91, 0.57), (0.91, 0.8), (1.01, 0.8), (1.01, 1.27), (0.58, 1.27)],
    box_of(-0.19, 0.26, 1.68, 2.0),
    box_of(-0.24, 0.22, 0.6, 1.25),
)
FRAME, FRAME_HIGH = 0.022, 0.03


def grown(outline, by):
    """An outline of upright and level edges, anticlockwise, `by` metres larger all round."""
    made = []
    for i, p in enumerate(outline):
        a, b = outline[i - 1], outline[(i + 1) % len(outline)]
        into, on = Vector((p[0] - a[0], p[1] - a[1])).normalized(), Vector((b[0] - p[0], b[1] - p[1])).normalized()
        made.append((p[0] + by * (into.y + on.y), p[1] - by * (into.x + on.x)))
    return made


for outline in GRILLES:
    wide = grown(outline, FRAME)
    foot = [hull.bm.verts.new((x, y, glacis_z(y))) for x, y in grown(outline, FRAME + 0.012)]
    rim = [hull.bm.verts.new((x, y, glacis_z(y) + FRAME_HIGH)) for x, y in wide]
    hull.bm.faces.new(rim).material_index = PAINT
    hull.bm.faces.new(foot[::-1]).material_index = PAINT
    for i in range(len(wide)):
        j = (i + 1) % len(wide)
        hull.bm.faces.new((foot[i], foot[j], rim[j], rim[i])).material_index = PAINT
    sheet(on_hull, Wall(None, lambda x, y: (x, y, glacis_z(y) + FRAME_HIGH), UNDER), outline, 0.003, METAL)

# The low cover in the corner of the raised roof.
convex(hull, [(x, y, z) for x in (1.03, 1.185) for y, z in ((0.4, ROOF - 0.02), (0.4, 0.95), (0.7, 0.95), (0.72, ROOF - 0.02))], PAINT)

for s in (-1, 1):
    # The lamps, three behind one dark pane, and the rail bent round them.
    lamps = lamp_wall(s)
    sheet(on_hull, Wall(None, lamps, MIDDLE), [(0.66, 0.127), (1.295, 0.127), (1.262, 0.278), (0.66, 0.252)], 0.004, DARK)
    for x in (0.8, 0.95, 1.1):
        sheet(on_hull, Wall(None, lamps, MIDDLE), disc(x, 0.195, 0.045, 8), 0.009, LAMP)
    pipe(hull, [(s * 0.6, 3.84, 0.27), (s * 0.68, 3.895, 0.272), (s * 1.335, 3.79, 0.305), (s * 1.335, 3.42, 0.25), (s * 1.3, 3.4, 0.25)], 0.017, PAINT)
    # The mirrors, on an arm each.
    hull.bar((s * 1.24, 3.36, 0.33), (s * 1.36, 3.34, 0.48), 0.025, 0.025, DARK)
    convex(hull, [(s * x, y, z) for x in (1.335, 1.53) for y, z in ((3.325, 0.38), (3.355, 0.38), (3.355, 0.8), (3.325, 0.8))], PAINT)
    # A grab handle over each front wheel, standing on the glacis's edge.
    pipe(hull, [(s * 1.15, 2.36, 0.62), (s * 1.19, 2.44, 0.76), (s * 1.19, 2.72, 0.7), (s * 1.15, 2.79, 0.51)], 0.017, PAINT)
    # The towing shackles, on the plate under the nose.
    convex(hull, [(s * 0.42 + u, y, z) for u in (-0.06, 0.06) for y, z in ((3.7, 0.03), (3.83, 0.02), (3.82, -0.03), (3.7, -0.1), (3.6, -0.1))], METAL)
    # Behind: a white lamp, a red one and an amber one round the corner.
    back = Wall(None, rear_wall, MIDDLE)
    sheet(on_hull, back, box_of(*sorted((s * 0.76, s * 0.91)), 0.71, 0.79), 0.006, STEEL)
    sheet(on_hull, back, box_of(*sorted((s * 1.09, s * 1.29)), 0.165, 0.245), 0.006, RED)
    sheet(on_hull, Wall(None, tail_wall(s), MIDDLE), box_of(-3.57, -3.44, 0.035, 0.1), 0.006, AMBER)
# The jerrycan strapped on the left, and the bar across the door.
CAN = ((-1.07, -0.77), 0.14, 0.56)
convex(hull, [(x, rear_y(0.4) - by, z) for x in CAN[0] for by in (-0.02, 0.15) for z in CAN[1:]], WHEEL)
convex(hull, [(x, rear_y(0.4) - by, z) for x in (-0.98, -0.86) for by in (0.04, 0.1) for z in (0.5, 0.605)], WHEEL)
pipe(hull, [(-0.3, DOOR_Y + 0.01, 0.58), (-0.28, DOOR_Y - 0.06, 0.54), (0.28, DOOR_Y - 0.06, 0.54), (0.3, DOOR_Y + 0.01, 0.58)], 0.018, PAINT)


def aerial(part, x, y, z, tall):
    part.cylinder((x, y, z + 0.03), 0.032, 0.08, METAL, segments=5, radius2=0.02)
    part.cylinder((x, y, z + 0.05 + tall / 2), 0.008, tall, DARK, segments=3, radius2=0.004)


aerial(hull, -1.05, -3.52, ROOF, 1.75)
hull_obj = finish(hull, on_hull)

# --------------------------------------------------------------------------------------------------
# Turret: drawn in the hull's frame. A slab whose face and cheeks fall away to a blunt front, cut down on the right for
# the sight, with a wider box behind it that the smoke dischargers are in the front corners of.
# --------------------------------------------------------------------------------------------------
turret, on_turret = Part("turret", location=GUN_PIVOT, parent=None), []
TOP, SOLE = 1.76, 1.0
FACE_FOOT, FACE_TOP = (0.462, 0.304, SOLE), (0.71, -0.6, TOP)  # the front's lower corner and its upper one
CHEEK_FOOT, CHEEK_TOP = (1.152, -0.656, SOLE), (1.06, -1.103, TOP)  # where the cheek meets the side
SIDE_FOOT, SIDE_TOP = (1.152, -1.778, SOLE), (1.06, -2.085, TOP)  # and the side the box behind
CORNER_FOOT, CORNER_TOP = (1.215, -1.998, SOLE), (1.149, -2.307, 1.672)  # the box's front corner
UNDER_BEND = (1.215, -2.43, SOLE + 0.01)  # where its underside starts to rise
TAIL_FOOT, TAIL_EDGE, TAIL_TOP = (1.195, -3.054, 1.185), (1.149, -3.005, 1.672), (1.05, -2.985, TOP - 0.01)
box = Shell(both([FACE_FOOT, FACE_TOP, CHEEK_FOOT, CHEEK_TOP, SIDE_FOOT, SIDE_TOP, (0.9, -2.4, SOLE), (0.9, -2.4, TOP)]), PAINT)
box.join(both([(0.95, SIDE_TOP[1], TOP), SIDE_TOP, SIDE_FOOT, CORNER_FOOT, CORNER_TOP, UNDER_BEND, TAIL_FOOT, TAIL_EDGE, TAIL_TOP]), PAINT)
# The step the sight stands on, on the right.
STEP_Z, STEP_Y = 1.502, -1.12
box.cut([(x, y, z) for y in (STEP_Y, 1.0) for x, z in ((0.55, STEP_Z), (0.4, TOP + 0.04), (2.0, STEP_Z), (2.0, TOP + 0.04))], PAINT)
SIGHT = ((0.5, 0.87), (-0.82, STEP_Y - 0.02), 1.7)
box.join([(x, y, z) for x in SIGHT[0] for y, z in ((SIGHT[1][0], STEP_Z - 0.02), (SIGHT[1][0], SIGHT[2]), (SIGHT[1][1], SIGHT[2]), (SIGHT[1][1], STEP_Z - 0.02))], PAINT)
box.join([(x, y, z) for x, y in ((0.85, -0.86), (0.93, -0.86), (1.02, -0.95), (1.02, STEP_Y - 0.02), (0.85, STEP_Y - 0.02)) for z in (STEP_Z - 0.02, 1.665)], PAINT)
# The slot the drum turns in.
SLOT, DRUM = 0.352, 0.3
box.cut([(x, y, z) for x in (-SLOT, SLOT) for y, z in ((-0.56, 0.9), (-0.56, 1.545), (1.0, 1.545), (1.0, 0.9))], DARK)
# The commander's cupola on the left: many-sided, with a pane in each side that looks ahead.
CUPOLA = [(-0.03, -1.99), (-0.05, -1.58), (-0.28, -1.27), (-0.62, -1.3), (-0.83, -1.6), (-0.85, -1.99)]
CUPOLA_TOP = 1.878
MID = (-0.44, -1.65)
box.join([(MID[0] + (x - MID[0]) * k, MID[1] + (y - MID[1]) * k, z) for x, y in CUPOLA for k, z in ((1.0, TOP - 0.03), (0.93, CUPOLA_TOP))], PAINT)
tidy(box, 0.006).into(turret, GUN_PIVOT)
# A visor over the sight and a hood over the cupola's front pane.
convex(turret, [Vector((x, y, z)) - GUN_PIVOT for x in (0.485, 0.885) for y, z in ((-0.785, SIGHT[2] - 0.005), (-0.8, SIGHT[2] + 0.025), (-1.1, SIGHT[2] + 0.025), (-1.1, SIGHT[2] - 0.005))], PAINT)
convex(turret, [Vector((x, y, z)) - GUN_PIVOT for x in (-0.62, -0.28) for y, z in ((-1.29, CUPOLA_TOP - 0.012), (-1.3, CUPOLA_TOP + 0.03), (-1.44, CUPOLA_TOP + 0.03), (-1.46, CUPOLA_TOP - 0.012))], PAINT)


def cupola_wall(i):
    """The cupola's side `i`, by (how far along it from 0 to 1, up)."""
    a, b = Vector(CUPOLA[i]), Vector(CUPOLA[i + 1])

    def face(t, z):
        k = 1.0 - 0.07 * (z - TOP + 0.03) / (CUPOLA_TOP - TOP + 0.03)
        p = Vector(MID) + (a.lerp(b, t) - Vector(MID)) * k
        return (p.x, p.y, z)

    return Wall(None, face, (*MID, TOP))


PANES = ((0, 0.42, 0.88), (1, 0.18, 0.82), (2, 0.14, 0.86), (3, 0.18, 0.82), (4, 0.12, 0.58))
for i, a, b in PANES:
    sheet(on_turret, cupola_wall(i), box_of(a, b, TOP + 0.022, CUPOLA_TOP - 0.024), 0.004, GLASS)
IN = (0.0, -1.6, 1.2)  # the middle of the turret, which its sides look away from
sight_front = Wall(None, lambda x, z: (x, SIGHT[1][0], z), IN)
sheet(on_turret, sight_front, box_of(0.53, 0.84, 1.54, 1.64), 0.004, GLASS)
small_sight = Wall(None, plane((0.93, -0.86, 1.5), (1.02, -0.95, 1.5), (0.93, -0.86, 1.6), 1), IN)
sheet(on_turret, small_sight, box_of(0.938, 1.01, 1.535, 1.635), 0.004, GLASS)

FACE = plane(FACE_FOOT, FACE_TOP, (-0.71, -0.6, TOP), 1)  # by (across, up)
CHEEK = plane(FACE_FOOT, CHEEK_FOOT, CHEEK_TOP, 0)  # by (forward, up), as the next three
FLANK = plane(CHEEK_FOOT, SIDE_FOOT, SIDE_TOP, 0)
SHOULDER = plane(SIDE_FOOT, CORNER_FOOT, CORNER_TOP, 0)
BOX_SIDE = plane(CORNER_FOOT, CORNER_TOP, TAIL_EDGE, 0)
TAIL_FACE = plane(TAIL_FOOT, TAIL_EDGE, (-1.149, -3.005, 1.672), 1)  # by (across, up)
# The three smoke dischargers' mouths in each front corner of the box, (forward, up).
MOUTHS = ((-2.155, 1.55), (-2.075, 1.39), (-1.995, 1.23))
for s in (-1, 1):
    shoulder = Wall(None, mirrored(s, SHOULDER), IN)
    for y, z in MOUTHS:
        # Round on the plate, which lies slantwise to the way they are drawn on.
        across = (shoulder.spot(y + 0.01, z) - shoulder.spot(y, z)).length / 0.01
        sheet(on_turret, shoulder, [(y + (u - y) / across, h) for u, h in disc(y, z, 0.068)], 0.004, DARK)
    # The guide strips up the face either side of the slot.
    ends = [Vector(FACE(s * 0.375, z)) - GUN_PIVOT for z in (1.04, 1.63)]
    turret.bar(ends[0] + Vector((0, 0.012, 0.008)), ends[1] + Vector((0, 0.012, 0.008)), 0.03, 0.05, PAINT)
aerial(turret, *(Vector((0.96, -2.86, TOP - 0.01)) - GUN_PIVOT), 1.95)
turret_obj = finish(turret, on_turret, GUN_PIVOT)

# --------------------------------------------------------------------------------------------------
# Gun: about the trunnions. The drum, whose round front fills the slot however high the tubes stand, the sleeve and the
# two tubes with their open mouths.
# --------------------------------------------------------------------------------------------------
gun = Part("gun", location=TRUNNION - GUN_PIVOT, parent=turret_obj)
DRUM_HALF = 0.338
arc = [math.radians(-125 + 22.5 * k) for k in range(11)]
rim = [[gun.bm.verts.new((x, DRUM * math.cos(a), DRUM * math.sin(a))) for a in arc] for x in (-DRUM_HALF, DRUM_HALF)]
for ends in (rim[0], rim[1]):
    gun.bm.faces.new(ends).material_index = PAINT
for k in range(len(arc) - 1):
    face = gun.bm.faces.new((rim[0][k], rim[0][k + 1], rim[1][k + 1], rim[1][k]))
    face.smooth, face.material_index = True, PAINT
SLEEVE = [(0.0, 0.3, 0.21), (0.71, 0.295, 0.21), (1.46, 0.285, 0.055)]  # ahead of the trunnions, half its width and its top
SLEEVE_FOOT = [(0.0, 0.3, -0.09), (0.71, 0.295, -0.095), (1.4, 0.275, -0.085)]
convex(gun, both([(x, y, z) for y, x, z in SLEEVE + SLEEVE_FOOT] + [(0.285, 1.46, -0.01)]), PAINT)
CALIBRE = 0.107
for x in (-TUBE_X, TUBE_X):
    rings = [(1.38, CALIBRE, PAINT), (BARREL_LENGTH, CALIBRE, STEEL), (BARREL_LENGTH, 0.082, DARK), (BARREL_LENGTH - 0.16, 0.082, DARK)]
    count = 12
    drawn = [[gun.bm.verts.new((x + radius * math.sin(2 * math.pi * k / count), y, radius * math.cos(2 * math.pi * k / count))) for k in range(count)] for y, radius, _ in rings]
    for a, b, (_, _, mat) in zip(drawn, drawn[1:], rings):
        for k in range(count):
            face = gun.bm.faces.new((a[k], a[(k + 1) % count], b[(k + 1) % count], b[k]))
            face.smooth, face.material_index = mat != STEEL, METAL if mat == STEEL else mat
    gun.bm.faces.new(drawn[-1]).material_index = DARK
    for a, b in ((drawn[1], drawn[1]), (drawn[2], drawn[2])):
        for k in range(count):
            gun.bm.edges.get((a[k], b[(k + 1) % count])).smooth = False
gun_obj = gun.build()


# --------------------------------------------------------------------------------------------------
# Wheels: a tall tyre round a dished rim, with the hub's cap standing out of it. The four on a side are one mesh.
# --------------------------------------------------------------------------------------------------
def empty(name, at):
    made = bpy.data.objects.new(name, None)
    made.location = at
    bpy.context.scene.collection.objects.link(made)
    return made


DISH, FLANGE, CAP = 0.085, 0.145, 0.25  # how far out the dish's floor, the hub's flange and its cap are


def wheel_mesh(name, out):
    part = Part(name)
    half = WHEEL_WIDTH / 2
    line = [(CAP, 0.0, WHEEL), (CAP, 0.088, WHEEL), (FLANGE, 0.115, WHEEL), (FLANGE - 0.01, 0.2, WHEEL), (DISH, 0.235, WHEEL), (0.19, RIM, DARK), (half, 0.5, DARK), (0.175, WHEEL_RADIUS, DARK), (-0.175, WHEEL_RADIUS, DARK), (-0.175, 0.0, DARK)]
    part.lathe([(out * x, r, mat) for x, r, mat in line], segments=18, crease=math.radians(30))
    return part.build()


wheels, meshes = [], {}
for axle, y in AXLES:
    for label, s in (("L", -1), ("R", 1)):
        tag = axle[0] + label + axle[1:]
        pivot = empty(f"pivot_{tag}", (s * TRACK_HALF, y, WHEEL_RADIUS - RIDE))
        if label in meshes:
            made = bpy.data.objects.new(f"wheel_{tag}", meshes[label])
            bpy.context.scene.collection.objects.link(made)
        else:
            made = wheel_mesh(f"wheel_{tag}", s)
            meshes[label] = made.data
        made.parent = pivot
        wheels.append(made)
for index, head in enumerate([(-0.68, 2.0, 0.45), (0.0, -1.3, 0.8), (0.0, -3.0, 0.45)]):
    empty(f"seat_{index}", head)

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
turret_obj.parent = hull_obj
bpy.context.view_layer.update()
# Each is looked at by itself: the turret turns, and the gun lifts in its slot.
for o in (hull_obj, turret_obj, gun_obj):
    surface.drop_unseen(o, [o], {GLASS})

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: matt paint, as the turret's big cheeks lean just so
# that any shine turns the whole plate white in the sun, rubber, bare fittings, polished lamps, the rims' paint, tail
# lamps, panes (not baked), markers and headlamps.
ROUGHNESS = [0.7, 0.8, 0.5, 0.2, 0.6, 0.3, 0.1, 0.35, 0.2]
# The non-slip pads on the glacis and the roof, (across, forward): each its (left, right, back, front).
PADS = (
    (0.5, 1.13, 2.42, 3.38), (-0.22, 0.33, 2.42, 3.38), (-0.88, -0.36, 2.78, 3.38), (-0.88, -0.36, 2.54, 2.63), (-1.17, -1.02, 2.0, 3.36),
    (0.55, 1.16, 3.54, 3.79), (-0.55, 0.4, 3.54, 3.79), (-1.16, -0.72, 3.54, 3.79), (-0.2, 0.33, 2.06, 2.26), (-1.08, -0.38, 1.47, 1.68), (-1.08, -0.38, 0.98, 1.36),
)
# Where the side's plates meet, how far forward.
JOINTS = (2.62, 1.42, 0.39, -0.48, -1.26, -1.75, -2.78)


def grain(r, wall, outline, high=0.007):
    """Coarse non-slip paint in `outline` on `wall`: grains of a couple of centimetres strewn over it, each a round bump
    of its own height up to `high`."""
    normal = wall.facing(*outline[0])
    k, inside = r.within([wall.spot(*p) for p in outline], normal)
    size = 0.03
    x, y = r.place[k, 0] / size, r.place[k, 1] / size
    bump = np.zeros(len(k))
    for layer in range(2):
        # A grain in each square of a grid, off its middle, the second grid turned across the first.
        u, v = (x, y) if layer == 0 else (0.8 * x - 0.6 * y + 0.5, 0.6 * x + 0.8 * y + 0.5)
        column, row = np.floor(u).astype(np.int64), np.floor(v).astype(np.int64)
        # The same grains every time, by their place alone.
        chance = lambda salt: (((column * 73856093) ^ (row * 19349663) ^ (salt * 83492791 + layer)) * 2654435761 % 4294967296) / 4294967296
        off = np.hypot(u - column - 0.3 - 0.4 * chance(1), v - row - 0.3 - 0.4 * chance(2))
        bump = np.maximum(bump, (0.4 + 0.6 * chance(3)) * (1.0 - surface.step(0.12, 0.42, off)))
    r.height[k] += high * bump * surface.step(0.0, 0.02, inside)
    r.rough[k] += 0.16


def wheel_detail(r, at, out):
    """A wheel's detail, its middle at `at` and its outer face along `out`: the hub's bolts, the rim's edge, the
    tyre's bead and its deep blocks."""
    around = lambda radius, count, turn=0.0: (Vector((0, radius * math.cos(a), radius * math.sin(a))) for a in (2 * math.pi * (k + turn) / count for k in range(count)))
    r.ringed(at + out * CAP, out, 0.062, width=0.024, high=-0.009)
    for spot in around(0.158, 10):
        r.bolt(at + out * (FLANGE - 0.005) + spot, out, radius=0.021, high=0.034)
    for spot in around(0.285, 8, 0.5):
        r.bolt(at + out * (DISH + 0.052) + spot, out, radius=0.017, high=0.02)
    # The tyre by how far round it and across it each texel is.
    from_axle = r.place - np.array(tuple(at), dtype=np.float32)
    across, radius = from_axle[:, 0], np.hypot(from_axle[:, 1], from_axle[:, 2])
    on = np.nonzero((np.abs(across) < WHEEL_WIDTH / 2 + 0.01) & (radius > RIM - 0.01) & (radius < WHEEL_RADIUS + 0.01))[0]
    round_it = np.arctan2(from_axle[on, 2], from_axle[on, 1]) / (2 * math.pi)
    across, radius = across[on], radius[on]
    lugs = 24
    # Three rows of blocks: one down the middle, and one either side half a block on, whose ends reach over the shoulder.
    middle = np.abs(across) < 0.065
    turn = round_it * lugs + np.where(middle, 0.0, 0.5) + np.where(middle, across * 3.0, np.abs(across) * 1.2)
    off = np.abs(turn % 1.0 - 0.5) * 2.0
    between_rows = np.abs(np.abs(across) - 0.065 - 0.012 * np.where(np.floor(round_it * lugs * 2) % 2 == 0, 1.0, -1.0))
    groove = np.maximum(surface.step(0.66, 0.84, off), 1.0 - surface.step(0.008, 0.02, between_rows))
    r.height[on] -= 0.022 * groove * surface.step(0.52, 0.54, radius)
    for ring in (0.365, 0.43, 0.5):
        r.height[on] += 0.006 * (1.0 - surface.step(0.006, 0.014, np.abs(radius - ring)))


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the hull's left side is on its right too, which shows the
    same place (`surface.mirror_faces`)."""

    def on(face, away=MIDDLE):
        return Wall(r, face, away)

    def lid(wall, outline, gap=0.024, high=0.006):
        """A cover lying on `wall`: a gap round it, and it standing a little proud."""
        wall.round("seam", outline, width=gap, deep=0.009)
        wall.plate(outline, high=high, edge=0.014)

    def big_bolt(wall, u, h, radius=0.036):
        """One of the turret's large round bolts, in its own ring."""
        r.ringed(wall.spot(u, h), wall.facing(u, h), radius, width=0.02, high=0.01)
        wall.bolt(u, h, radius=0.018, high=0.02)

    def shrunk(outline, by):
        """A convex outline with its corners drawn `by` of the way in to its middle."""
        middle = [sum(p[k] for p in outline) / len(outline) for k in (0, 1)]
        return [(u + (middle[0] - u) * by, h + (middle[1] - h) * by) for u, h in outline]

    up = Vector((0, 0, 1))
    for s in (-1, 1):
        side = on(side_wall(s))
        # The plates the side is made of, bolted on at both edges of each joint.
        for y in JOINTS:
            high = glacis_z(y) - 0.012
            deep = 0.012 if y == -0.48 else 0.007
            side.seam((y, WAIST), (y, high), width=0.026, deep=deep)
            for by in (-0.075, 0.075):
                for z in (0.2, 0.2 + 0.72 * (high - 0.2)):
                    side.bolt(y + by, z, radius=0.016, high=0.016)
        for a, b in zip((3.55, *JOINTS), (*JOINTS, -3.72)):
            if a - b > 0.7:
                middle = (a + b) / 2
                side.bolt(middle, 0.2, radius=0.016, high=0.016)
                side.bolt(middle, 0.2 + 0.72 * (glacis_z(middle) - 0.21), radius=0.016, high=0.016)
        side.seam((BEND, ROOF - 0.018), (-3.7, ROOF - 0.018), width=0.022, deep=0.007)
        side.seam((3.6, glacis_z(3.6) - 0.02), (BEND, ROOF - 0.02), width=0.022, deep=0.007)
        side.seam((3.6, WAIST + 0.012), (-3.7, WAIST + 0.012), width=0.022, deep=0.006)
        # The clips along the glacis's edge, the slot and the drain, and the locker's lid with its latch.
        for y in (3.0, 2.36):
            side.rib((y, glacis_z(y) - 0.03), (y, glacis_z(y) - 0.11), width=0.036, high=0.026)
        side.plate(box_of(-2.74, -2.56, 0.755, 0.8), high=-0.018, edge=0.01)
        side.plate(box_of(1.02, 1.1, 0.79, 0.85), high=-0.014, edge=0.01)
        side.plate(disc(-1.16, 0.5, 0.032, 10), high=-0.018, edge=0.01)
        lid(side, box_of(-2.2, -1.86, 0.775, 0.85), gap=0.02)
        side.bolt(-2.26, 0.83, radius=0.024, high=0.03)
        side.rib((-2.27, 0.8), (-2.29, 0.72), width=0.046, high=0.026)
        # The door in the side of the nose, and the step's slot under it.
        cheek = on(mirrored(s, NOSE_SIDE))
        cheek.seam((3.26, WAIST), (3.26, -0.36), width=0.024, deep=0.009)
        cheek.seam((3.26, -0.36), (2.94, -0.36), width=0.024, deep=0.009)
        lid(cheek, [(3.2, -0.04), (3.2, -0.27), (2.98, -0.27), (2.84, -0.12), (2.84, -0.04)], gap=0.02)
        for y, z in ((3.15, -0.08), (2.9, -0.08), (3.15, -0.23), (3.0, -0.23)):
            cheek.bolt(y, z, radius=0.016, high=0.018)
        cheek.plate([(3.24, -0.41), (3.21, -0.49), (3.1, -0.49), (3.06, -0.41)], high=-0.02, edge=0.01)
        # The hanging plates: a line inside their edge, and two bolts in each corner.
        hang = on(skirt_wall(s))
        for plate in PLATES:
            outline = plate_outline(*plate)
            inner = shrunk(outline, 0.2)
            hang.round("seam", inner, width=0.02, deep=0.007)
            (fore, top_z), (low_fore, low_z), (low_aft, _), (aft, _) = (shrunk(outline, 0.36)[k] for k in (0, 2, 3, 5))
            for y, z in ((fore, top_z), (aft, top_z), ((low_fore + low_aft) / 2, low_z)):
                for by in (-0.028, 0.028):
                    hang.bolt(y + by, z, radius=0.017, high=0.022)
        # Behind the last wheel, and the boxes' rear: two covers low down, and the lamps' rims.
        rear = on(rear_wall)
        rear.seam((s * 0.64, 0.02), (s * 1.38, 0.02), width=0.024, deep=0.008)
        for x0, x1, z0, z1 in ((0.94, 1.3, -0.34, -0.05), (0.67, 0.87, -0.32, -0.06)):
            lid(rear, box_of(*sorted((s * x0, s * x1)), z0, z1))
            for x in (x0 + 0.04, x1 - 0.04):
                for z in (z0 + 0.04, z1 - 0.04):
                    rear.bolt(s * x, z, radius=0.015, high=0.016)
        rear.round("rib", box_of(*sorted((s * 0.75, s * 0.92)), 0.7, 0.8), width=0.022, high=0.012)
        rear.round("rib", box_of(*sorted((s * 1.075, s * 1.305)), 0.15, 0.26), width=0.022, high=0.012)
        rear.bolt(s * 1.02, 0.74, radius=0.022, high=0.018)
        # The nose: the lamps' lenses in their pane, and the seams of the plate under it.
        lamps = on(lamp_wall(s))
        for x in (0.8, 0.95, 1.1):
            r.ringed(lamps.spot(x, 0.195), lamps.facing(x, 0.195), 0.054, width=0.018, high=0.01)
        lamps.round("rib", [(0.65, 0.124), (1.3, 0.124), (1.266, 0.286), (0.65, 0.259)], width=0.02, high=0.008)
        # The raised roof's edge.
        r.seam(Vector((s * 1.192, 0.3, ROOF + 0.004)), Vector((s * 1.192, -2.86, ROOF + 0.004)), up, width=0.02, deep=0.006)

    # The front plate, bolted on in pairs, and the plate under it.
    plate = on(lambda x, z: (x, PLATE[1], z))
    for x in (-0.46, 0.0, 0.46):
        for z in (0.155, 0.215):
            plate.bolt(x, z, radius=0.018, high=0.02)
    under = on(plane((0.6, 3.85, WAIST), (-0.6, 3.85, WAIST), (0.0, 3.257, FOOT), 1))
    under.seam((-0.6, 0.075), (0.6, 0.075), width=0.022, deep=0.008)
    for x in (-0.42, 0.42):
        r.ringed(under.spot(x, -0.06), under.facing(x, -0.06), 0.11, width=0.03, high=0.01)
    under.plate(box_of(-0.72, -0.54, -0.1, -0.05), high=-0.02, edge=0.01)

    # The glacis: the joints between its plates, and the non-slip pads on them. It is one face, so nothing of it is shared.
    slope = on(lambda x, y: (x, y, ROOF - FALL * (y - BEND)), UNDER)
    slope.seam((-1.18, 3.47), (1.22, 3.47), width=0.024, deep=0.008)
    slope.seam((-1.2, 2.33), (1.21, 2.33), width=0.024, deep=0.008)
    slope.seam((0.42, 3.47), (0.42, BEND), width=0.024, deep=0.008)
    slope.seam((-0.31, 3.47), (-0.31, 1.7), width=0.024, deep=0.008)
    slope.seam((-0.95, 3.47), (-0.95, 2.5), width=0.024, deep=0.008)
    slope.seam((-0.31, 2.7), (-0.95, 2.7), width=0.024, deep=0.008)
    for x in (0.47, -0.64):
        slope.seam((x, 3.84), (x, 3.47), width=0.024, deep=0.008)
    roof = on(lambda x, y: (x, y, ROOF), UNDER)
    roof.seam((-1.18, BEND - 0.01), (1.18, BEND - 0.01), width=0.022, deep=0.006)
    roof.seam((-0.31, BEND), (-0.31, 0.42), width=0.022, deep=0.006)
    roof.seam((-1.18, -3.2), (1.18, -3.2), width=0.022, deep=0.006)
    for x0, x1, y0, y1 in PADS:
        grain(r, roof if y1 < BEND else slope, box_of(x0, x1, y0, y1))
    for x in (-0.7, -0.05):
        grain(r, roof, box_of(x, x + 0.58, -3.44, -3.26), high=0.005)
    lid_top = on(lambda x, y: (x, y, LID[2]), UNDER)
    grain(r, lid_top, box_of(*LID[0], *LID[1], 0.05))
    hatch_front_wall = on(hatch_front.face)
    hatch_front_wall.round("rib", box_of(-0.955, -0.405, 0.71, 0.825), width=0.022, high=0.01)

    # The grilles: wire laid crosswise in each frame.
    for outline in GRILLES:
        us, ys = [p[0] for p in outline], [p[1] for p in outline]
        # A hair off level, so that the box round it has some thickness.
        mesh = on(lambda x, y: (x, y, glacis_z(y) + FRAME_HIGH + 0.003 + 0.004 * (x - us[0])), UNDER)
        k, inside = r.within([mesh.spot(*p) for p in box_of(min(us), max(us), min(ys), max(ys))], mesh.facing(us[0] + 0.1, sum(ys) / len(ys)))
        x, y = r.place[k, 0], r.place[k, 1]
        wire = 0.034
        crossed = np.maximum(np.abs(((x + y) / wire) % 1.0 - 0.5), np.abs(((x - y) / wire) % 1.0 - 0.5)) * 2.0
        # The frame itself stands higher than its mesh.
        sunk = r.place[k, 2] > np.array([glacis_z(v) for v in y]) + FRAME_HIGH + 0.0015
        r.height[k] += np.where(sunk, 0.012 * surface.step(0.45, 0.85, crossed) - 0.012, 0.0)
        mesh.round("seam", outline, width=0.02, deep=0.01)

    # The rear door: a pressed panel, a bolt in each corner of it, the hinges on its left and the latch on its right.
    door = on(door_wall)
    panel = [(-0.4, -0.36), (0.4, -0.36), (0.4, 0.38), (0.33, 0.45), (-0.4, 0.45)]
    lid(door, panel, gap=0.026, high=0.008)
    for x, z in ((-0.35, -0.31), (0.35, -0.31), (0.32, 0.36), (-0.35, 0.4)):
        door.bolt(x, z, radius=0.02, high=0.018)
    for z in (-0.28, 0.32):
        door.plate(box_of(-0.485, -0.42, z - 0.07, z + 0.07), high=0.022, edge=0.01)
        door.rib((-0.47, z - 0.08), (-0.47, z + 0.08), width=0.036, high=0.028)
    foot = on(lambda x, z: (x, RECESS_Y, z))
    foot.round("rib", box_of(-0.53, 0.53, -0.51, 0.78), width=0.03, high=0.012)
    # The jerrycan's pressed cross.
    can = on(lambda x, z: (x, rear_y(0.4) - 0.15, z))
    outline = box_of(*CAN[0], *CAN[1:], 0.035)
    can.plate(outline, high=0.01, edge=0.02)
    can.rib(outline[0], outline[2], width=0.036, high=-0.014)
    can.rib(outline[1], outline[3], width=0.036, high=-0.014)
    can.plate(box_of(-0.97, -0.87, 0.3, 0.4), high=0.018, edge=0.012)
    can.rib((CAN[0][0], 0.24), (CAN[0][1], 0.24), width=0.034, high=0.014)

    # The turret. Its sides are alike but for the step on the right, which has its own faces.
    for s in (-1, 1):
        cheek, flank, corner, back = (on(mirrored(s, face), IN) for face in (CHEEK, FLANK, SHOULDER, BOX_SIDE))
        # The slanted joints between its plates, and the big bolts in their corners.
        for wall, a, b in ((flank, CHEEK_FOOT, CHEEK_TOP), (corner, SIDE_FOOT, SIDE_TOP)):
            wall.seam(a[1:], b[1:], width=0.03, deep=0.012)
        for y, z in ((-0.6, 1.08), (0.06, 1.08), (-0.94, 1.42 if s > 0 else 1.66), *(() if s > 0 else ((-0.63, 1.65),))):
            big_bolt(cheek, y, z)
        for y, z in ((-0.78, 1.08), (-1.68, 1.08), (-1.14, 1.68), (-1.98, 1.68)):
            big_bolt(flank, y, z)
        for y, z in ((-2.42, 1.6), (-2.93, 1.6), (-2.32, 1.1), (-2.93, 1.27)):
            big_bolt(back, y, z)
        for y, z in MOUTHS:
            spot, way = corner.spot(y, z), corner.facing(y, z)
            r.ringed(spot, way, 0.072, width=0.022, high=0.012)
            r.ringed(spot, way, 0.09, width=0.018, high=-0.008)
            r.bolt(spot, way, radius=0.05, high=0.02)
    face = on(FACE, IN)
    face.seam((-0.7, TOP - 0.012), (0.42, TOP - 0.012), width=0.022, deep=0.008)
    tail = on(TAIL_FACE, IN)
    crown = on(lambda x, y: (x, y, TOP), IN)
    for x in (-0.67, 0.2):
        tail.seam((x, 1.17), (x, 1.68), width=0.03, deep=0.012)
        for by in (-0.08, 0.08):
            for z in (1.27, 1.59):
                big_bolt(tail, x + by, z)
        crown.seam((x, -2.98), (x, -2.085 if x < 0 else -1.12), width=0.026, deep=0.009)
    for x in (-1.04, 1.04):
        for z in (1.27, 1.59):
            big_bolt(tail, x, z)
    tail.seam((-1.12, 1.68), (1.12, 1.68), width=0.022, deep=0.008)
    crown.seam((-1.05, -1.1), (0.4, -1.1), width=0.026, deep=0.009)
    crown.seam((-1.05, -2.085), (1.05, -2.085), width=0.026, deep=0.009)
    for x, y in ((-0.6, -2.16), (-0.74, -2.16), (0.13, -2.16), (0.27, -2.16), (0.13, -2.01), (0.27, -2.01), (0.98, -2.02), (0.98, -1.2), (-0.98, -2.01), (-0.98, -1.18), (0.2, -0.68), (-0.62, -0.68), (-0.62, -1.03), (0.3, -1.03)):
        crown.bolt(x, y, radius=0.02, high=0.014)
    cap = on(lambda x, y: (x, y, CUPOLA_TOP), (*MID, 0.0))
    hood = [(MID[0] + (x - MID[0]) * 0.8, MID[1] + (y - MID[1]) * 0.8) for x, y in CUPOLA]
    grain(r, cap, hood)
    for i, a, b in PANES:
        wall = on(cupola_wall(i).face, (*MID, TOP))
        length = (Vector(CUPOLA[i + 1]) - Vector(CUPOLA[i])).length
        wall.round("rib", box_of(a - 0.012 / length, b + 0.012 / length, TOP + 0.012, CUPOLA_TOP - 0.014), width=0.02, high=0.01)
    on(sight_front.face, IN).round("rib", box_of(0.518, 0.852, 1.528, 1.652), width=0.022, high=0.012)
    step_top = on(lambda x, y: (x, y, STEP_Z), (0.0, -1.0, 0.0))
    step_top.bolt(0.66, -0.5, radius=0.024, high=0.016)

    # The gun: the joint and the bolts of its sleeve, and a band round each tube.
    G = lambda x, y, z: (x, TRUNNION.y + y, TRUNNION.z + z)
    middle = G(0, 0.7, 0.0)
    above = on(lambda x, y: G(x, y, 0.21), middle)
    above.seam((-0.3, 0.53), (0.3, 0.53), width=0.028, deep=0.011)
    for s in (-1, 1):
        cheek = on(lambda y, z: G(s * (0.3 - 0.007 * y), y, z), middle)
        cheek.seam((0.53, -0.09), (0.53, 0.2), width=0.028, deep=0.011)
        for z in (-0.04, 0.15):
            cheek.bolt(0.46, z, radius=0.016, high=0.014)
        # The tubes by how far out from their own middle each texel is.
        out = r.place - np.array(G(s * TUBE_X, 0.0, 0.0), dtype=np.float32)
        near = np.nonzero((np.hypot(out[:, 0], out[:, 2]) < CALIBRE + 0.004) & (out[:, 1] > 1.46))[0]
        for y, deep in ((1.88, 0.01), (1.5, 0.008)):
            r.height[near] -= deep * (1.0 - surface.step(0.006, 0.016, np.abs(out[near, 1] - y)))

    for wheel in KINDS:
        at = wheel.matrix_world.translation
        wheel_detail(r, at, Vector((math.copysign(1.0, at.x), 0, 0)))


if "--plain" not in argv:
    KINDS, copies = surface.wheel_kinds(wheels[:2])
    near_hull = [hull_obj, *wheels]
    surface.unwrap(
        [hull_obj, turret_obj, gun_obj, *KINDS],
        {hull_obj.name: near_hull, turret_obj.name: [turret_obj], gun_obj.name: [gun_obj]} | {o.name: [o] for o in KINDS},
        {GLASS},
        # The jerrycan and the hull's aerial, on the left, shade only what they stand on.
        apart=lambda p: p.y < -3.7 or (p.y < -2.9 and p.z > ROOF - 0.01),
        # The tub's sides are behind the wheels, the raised roof is under the turret, and nobody on foot sees the turret's.
        coarse=lambda p, normal: 0.3 if abs(normal.x) > 0.9 and abs(p.x) < 0.65 and p.z < WAIST else 0.35 if normal.z > 0.95 and abs(p.z - DECK) < 0.01 else 0.8 if normal.z > 0.99 and p.z > 1.6 else 1.0,
    )
    surface.lay_as(copies, KINDS)
    # What shades the hull in the turret's place, whichever way it points.
    disc_over = Part("over")
    disc_over.cylinder((GUN_PIVOT.x, GUN_PIVOT.y, 1.4), 1.35, 0.8, PAINT, segments=32)
    over = disc_over.build()
    bpy.context.view_layer.update()
    baked = surface.Bake([([hull_obj], [*near_hull, over]), ([turret_obj], []), ([gun_obj], [])] + [([o], []) for o in KINDS], ROUGHNESS, {GLASS}, 1024)
    bpy.data.objects.remove(over)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
count = lambda objects: sum(len(p.vertices) - 2 for o in objects for p in o.data.polygons)
print("tris:", count([hull_obj, turret_obj, gun_obj, *wheels]), "body", count([hull_obj]), "turret", count([turret_obj]), "gun", count([gun_obj]), "a wheel", count(wheels[:1]))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 7.7, RIDE)
