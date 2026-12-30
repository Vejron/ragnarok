"""
Builds the Bv 206 (Bandvagn 206, an articulated tracked carrier of two cars) as a military ambulance and
exports it to client/public/models/bv206.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_bv206.py -- \
        [--out client/public/models/bv206.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (bolts, seams, rounded edges, ambient occlusion and roughness) is baked beside it into
bv206.normal.ktx2 and bv206.surface.ktx2 (`surface.py`), which takes about a minute; `--plain` leaves
that out, for a quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural and flat-shaded. Its proportions are read off pictures of the real one from the
side, the front and above, at its published size: 6.9 m long, 1.87 m wide and 2.4 m tall. Heights here
are given above the ground, as they were measured, and `at` turns them into the model's frame.

Conventions (as build_strf.py)
  * Blender: Z up, the vehicle faces +Y, its right hand side is +X. The glTF exporter turns that into
    Y up, facing -Z, which is the game's vehicle frame, so a game point (x, y, z) is Blender (x, -z, y).
  * Origin is the middle of the front car, `RIDE` (1.26 m) above the ground.
  * Two cars on the same running gear, sprocket at the front, four road wheels and an idler a side. The
    front car has the short nose with the engine in it and the cab; the rear car is the ambulance's
    ward. A swivel between them, which two rams steer by, is all that joins them.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the front car
      `track_L`, `track_R`  the front car's tracks, their uv's u round the loop in links (`track` in common.py)
      `wheel_L_<n>`     the front car's left wheels: four road wheels (0 to 3, front first), sprocket (4)
                        and idler (5), origin on the axle
      `wheel_R_<n>`     the same on the right
      `wheel_far`       the front car's wheels, plain, for far off
      `door_FL`, `door_FR`  the cab's front doors, origin on the hinge at their front edge's foot
      `steering`, `needle_speed`  the steering wheel and the speedometer's needle, origins where they turn
                        about the car's length
      `rear`            the rear car, origin on the swivel (`JOINT`): turned about it, the vehicle bends
      `rear_track_L`, `rear_wheel_L_<n>`, `rear_wheel_far` and so on  the rear car's running gear,
                        children of `rear`
      `door_B`          the ward's back door, a child of `rear`, origin on the hinge at its left edge's foot
  * Both bodies are hollow, with an opening cut through the wall behind each pane, so whoever is aboard
    is seen, and sees out: `Shell` cuts them.
  * Only what is seen from its edge or casts a shadow is a solid. A change of colour on a flat wall (rubber
    round a door or a window, a grille, the red cross) is a `sheet` or a `band` just off it, with nothing
    behind; hinges, latches, louvres, ribs and bolts are in the baked surface alone (`detail`); and a face
    nothing can be seen of is not written.
  * Materials: `paint` is given its colour per vehicle at runtime; `dark` (tracks, tyres, rubber,
    grilles), `glass` (the windows, which both clients draw seen through), `lining` (the inside of the
    bodies), `metal` (fittings, canvas), `steel` (lamps), `wheel` (the running gear), `amber` (the
    lamps at the back and the sprockets' teeth) and `white` and `red` (the red cross) keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import surface
from body import Body, between, cut, section
from common import MATERIALS, Shell, arg, argv, export, fit_sprocket, material, track, track_loops, track_points, tracked_preview, tracked_wheels
from surface import box_of, rounded

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/bv206.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres), heights above the ground.
# --------------------------------------------------------------------------------------------------
RIDE = 1.26  # the ground below the origin
JOINT = Vector((0.0, -1.93, 0.68 - RIDE))  # the swivel between the cars, in the front car's frame
HALF_WIDTH = 0.935  # over the tracks and the rails above them
BODY_HALF = 0.91  # the bodies' sides at the rail
RAIL = (0.785, 0.86)  # the rail along each body's foot: its underside, and its top, where the body stands
TUB_HALF = 0.3  # the belly between the tracks is this wide either side
TUB_FLOOR = 0.36
KEEL = 0.67  # how low the body's underside comes over the back of the tracks

# The front car: its nose, the windscreen's foot and head, and its back.
NOSE_Y, NOSE_TOP = 1.389, 1.415
SCREEN_FOOT, SCREEN_HEAD = 1.185, 1.14
BELT = 1.487  # the bonnet's back and the windscreen's foot; the cab's sides lean in from here up
CAB_BACK = -1.138
EAVES, ROOF = 2.06, 2.158
EAVES_HALF, ROOF_HALF = 0.85, 0.755
# The rear car.
WARD_EAVES, WARD_ROOF = 1.99, 2.14
SHOULDER = 1.36  # its sides lean in from here up
WARD_EAVES_HALF = 0.835
WARD_FRONT = (-2.437, -2.56)  # its front wall at the rail and at the eaves
WARD_BACK = (-5.266, -5.2)
WALL = 0.04  # how thick the bodies' walls are
FLOOR = RAIL[1] + 0.03  # the floor inside both

# The doors, as (across, height) outlines' (from, to) on the wall each is in: the cab's front doors by
# how far forward, the back door by how far right.
CAB_DOOR = ((0.233, 1.1), (0.96, 2.05))
BACK_DOOR = ((-0.64, 0.64), (0.91, 1.965))
# Where each seat's head is: BV206_SEAT_HEADS in crates/shared/src/vehicles/bv206.rs, in this frame.
HEADS = [(-0.42, 0.45, 1.84), (0.42, 0.45, 1.84), (-0.5, -3.3, 1.8), (0.5, -3.3, 1.8), (-0.5, -4.3, 1.8), (0.5, -4.3, 1.8)]

TRACK_X = 0.625  # centre line of each track
TRACK_WIDTH = 0.62
TRACK_PITCH = 0.095  # how far apart the rubber track's cleats are, metres
TRACK_THICKNESS = 0.07
WHEEL_RADIUS = 0.19
WHEEL_DEPTH = 0.44
AXLE = WHEEL_RADIUS + TRACK_THICKNESS  # the road wheels' axles
# Each car's running gear, from its sprocket back: the road wheels, and the idler with its height and radius.
SPROCKET_HEIGHT, SPROCKET_RADIUS = 0.505, 0.19
ROAD_BACK = (0.42, 0.91, 1.31, 1.725)
IDLER_BACK, IDLER_HEIGHT, IDLER_RADIUS = 2.24, 0.25, 0.18
FRONT_SPROCKET, REAR_SPROCKET = 1.12, -2.592

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)

MATERIALS[:] = [
    material("paint", (0.13, 0.17, 0.11)),
    material("dark", (0.07, 0.07, 0.07)),
    material("metal", (0.17, 0.2, 0.15)),
    material("steel", (0.6, 0.6, 0.56)),
    material("wheel", (0.12, 0.155, 0.1)),
    material("glass", (0.3, 0.45, 0.52)),
    material("white", (0.85, 0.85, 0.82)),
    material("red", (0.7, 0.03, 0.03)),
    material("lining", (0.42, 0.45, 0.4)),
    material("amber", (0.6, 0.2, 0.02)),
]
PAINT, DARK, METAL, STEEL, WHEEL, GLASS, WHITE, RED, LINING, AMBER = range(10)


Body.ride, Body.rubber_mat, Body.glass_mat = RIDE, DARK, GLASS
placed = Body.placed


def cross(body, face, u, h, size):
    """The red cross on a white square `size` metres across, its middle at (u, h) on `face`."""
    half, arm, thick = size / 2, size * 0.39, size * 0.13
    body.sheet(face, cut(u - half, u + half, h - half, h + half), 0.005, WHITE)
    body.sheet(face, cut(u - arm, u + arm, h - thick, h + thick), 0.01, RED)
    for lo, hi in ((h - arm, h - thick), (h + thick, h + arm)):
        body.sheet(face, cut(u - thick, u + thick, lo, hi), 0.01, RED)


def chassis(body, shell, front, back, sprocket_y):
    """What both cars stand on, joined to the `shell` of the one it is under: the belly between the tracks, the rail along the body's foot, from `front`
    to `back`, the underside that comes down over the back of the tracks, and the beams behind the wheels
    that carry them, from the sprockets at `sprocket_y` back to the idlers."""
    shell.join(placed([(x, y, h) for x in (-HALF_WIDTH, HALF_WIDTH) for y in (back, front) for h in RAIL]), PAINT)
    length = front - back
    foot = RAIL[0]
    shell.join(placed([(s * (BODY_HALF - 0.01), y, h) for s in (-1, 1) for y, h in ((front - 0.27 * length, foot), (back + 0.28 * length, KEEL), (back + 0.06 * length, KEEL), (back + 0.03 * length, foot))]), PAINT)
    shell.join(placed([(s * TUB_HALF, y, h) for s in (-1, 1) for y, h in ((front - 0.1, foot), (front - 0.1, 0.6), (front - 0.5, TUB_FLOOR), (back + 0.3, TUB_FLOOR), (back + 0.1, 0.5), (back + 0.1, foot))]), METAL)
    axle = sprocket_y - ROAD_BACK[0]
    for s in (-1, 1):
        x = sorted((s * 0.34, s * 0.39))
        body.solid([(a, y, h) for a in x for y, h in ((sprocket_y, 0.56), (sprocket_y, 0.44), (axle, 0.18), (axle - 0.1, 0.38), (sprocket_y - IDLER_BACK, 0.2), (sprocket_y - IDLER_BACK, 0.32))], WHEEL)


def flap(body, side, top, bottom, thick=0.025):
    """A rubber mud flap across one track, hanging from `top` to `bottom` (y, height)."""
    x = sorted((side * (TRACK_X - TRACK_WIDTH / 2 - 0.02), side * (HALF_WIDTH + 0.015)))
    body.solid([(a, y + d, h) for a in x for y, h in (top, bottom) for d in (0.0, thick)], DARK)


# --------------------------------------------------------------------------------------------------
# The front car
# --------------------------------------------------------------------------------------------------
hull = Body("hull", 0.0)
CORNER = 0.04


def cab_side(s):
    return lambda y, h: (s * (BODY_HALF if h <= BELT else between(BODY_HALF, EAVES_HALF, BELT, EAVES, h)), y, h)


def screen(x, h):
    return (x, between(SCREEN_FOOT, SCREEN_HEAD + 0.007, BELT, EAVES, h), h)


# The intake's grille on the bonnet, (from, to) across and forward.
GRILLE = ((-0.56, 0.56), (1.215, 1.375))


# The heights of the straps round the bins behind the cab.
STRAPS = (1.27, 1.57)


def bin_back(h):
    """How far back the bins reach."""
    return between(-1.48, -1.44, RAIL[1], 1.62, h)


def bonnet(x, y):
    """The bonnet's sloping top, by how far forward."""
    return (x, y, between(BELT, NOSE_TOP, SCREEN_FOOT, NOSE_Y, y))


# The body up to the belt, with the nose's sloping bonnet, and the cab on it: they meet on one level
# section at the belt, so the sides carry on from one to the other. Inside it is one room, from the
# engine's bulkhead back.
cab = Shell(placed(section(BODY_HALF, NOSE_Y, CAB_BACK, 0.09, RAIL[1]) + section(BODY_HALF, NOSE_Y, CAB_BACK, 0.09, NOSE_TOP) + section(BODY_HALF, SCREEN_FOOT, CAB_BACK, CORNER, BELT)), PAINT)
cab.join(placed(section(BODY_HALF, SCREEN_FOOT, CAB_BACK, CORNER, BELT) + section(EAVES_HALF, SCREEN_HEAD + 0.007, CAB_BACK, CORNER, EAVES) + section(0.822, SCREEN_HEAD + 0.004, CAB_BACK + 0.016, CORNER, 2.122) + section(ROOF_HALF, SCREEN_HEAD - 0.03, CAB_BACK + 0.06, CORNER, ROOF)), PAINT)
chassis(hull, cab, 1.5, -1.5, FRONT_SPROCKET)
BULKHEAD = 1.125
cab.cut(placed(section(BODY_HALF - WALL, BULKHEAD, CAB_BACK + WALL, 0.03, FLOOR) + section(BODY_HALF - WALL, BULKHEAD, CAB_BACK + WALL, 0.03, BELT) + section(EAVES_HALF - WALL, SCREEN_HEAD - WALL, CAB_BACK + WALL, 0.03, EAVES - 0.01) + section(ROOF_HALF - WALL, SCREEN_HEAD - WALL - 0.02, CAB_BACK + 0.06 + WALL, 0.03, ROOF - WALL)), LINING)

# The windscreen, in two panes either side of a post, in its rubber.
SCREENS = [(*sorted((s * 0.002, s * 0.79)), 1.515, 2.045) for s in (-1, 1)]
for box in SCREENS:
    cab.cut(hull.slab(screen, hull.window(screen, box), -0.15, 0.1), DARK)
# The engine's cover: a panel standing out from the middle of the nose, with the intake's grille on
# the slope above it.
hull.solid([(s * 0.58, y, h) for s in (-1, 1) for y, h in ((NOSE_Y - 0.02, 0.9), (NOSE_Y + 0.03, 0.9), (NOSE_Y + 0.03, NOSE_TOP - 0.01), (NOSE_Y - 0.02, NOSE_TOP + 0.007))], PAINT)
hull.sheet(bonnet, cut(*GRILLE[0], *GRILLE[1], low=0.02, high=0.02), 0.012, DARK)
front_doors = []
# The cab's doors a side, the front one and the one behind it, which is drawn alone: how far forward each reaches, and its window.
CAB_DOORS = ((CAB_DOOR[0], (0.31, 1.015)), ((-0.923, -0.078), (-0.844, -0.168)))
# The louvres behind them, how far forward and how high; and those on the ward's sides.
CAB_VENT, WARD_VENT = ((-1.095, -0.985), (1.65, 1.985)), ((-5.02, -4.87), (1.56, 1.93))
for s in (-1, 1):
    # A headlamp in its round housing, with the marker lamp above it.
    hull.disc((s * 0.73, NOSE_Y + 0.01, 1.04), 0.11, 0.09, PAINT, segments=14)
    hull.disc((s * 0.73, NOSE_Y + 0.056, 1.04), 0.085, 0.012, STEEL, segments=14)
    hull.disc((s * 0.67, NOSE_Y + 0.005, 1.24), 0.04, 0.05, DARK, segments=8)
    # The black bumper's halves, which hang down ahead of the tracks.
    flap(hull, s, (1.5, 0.84), (1.44, 0.58), thick=0.03)
    # The doors, each in its rubber, over the bend at the belt, with a window. The front one opens: a part of
    # its own with its piece of the wall, which is built on the left and mirrored to the right.
    side = cab_side(s)
    for (y0, y1), (w0, w1) in CAB_DOORS:
        opens = (y0, y1) == CAB_DOOR[0]
        if opens and s > 0:
            cab.cut(placed([(s * (0.85 + d), y, h) for d in (-0.15, 0.15) for y, h in rounded(y0, y1, *CAB_DOOR[1], 0.08)]), DARK)
            continue
        part = Body("door_FL", 0.0, placed([(s * (BODY_HALF + 0.016), y1, CAB_DOOR[1][0])])[0], hull) if opens else hull
        part.bent_band(side, BELT, (y0, y1, *CAB_DOOR[1]), 0.08, 0.02)
        cab.cut(part.slab(side, part.window(side, (w0, w1, 1.51, 1.995)), -0.15, 0.1), DARK)
        if not opens:
            continue
        # The door's outline on the wall, which bends at the belt: one solid straight across it.
        box = placed([(s * (0.85 + d), y, h) for d in (-0.15, 0.15) for y, h in rounded(y0, y1, *CAB_DOOR[1], 0.08)])
        cab.piece(box, DARK).into(part, part.origin)
        cab.cut(box, DARK)
        # A pocket along the inside of it.
        part.block(sorted((s * (BODY_HALF - WALL), s * (BODY_HALF - WALL - 0.05))), (0.36, 0.95), (1.04, 1.18), DARK)
        front_doors.append(part)
    hull.sheet(side, cut(*CAB_VENT[0], *CAB_VENT[1]), 0.005, DARK)
    # Behind the cab: a bin on the rail, strapped, and the canvas over the stowage above it.
    x = sorted((s * 0.34, s * 0.88))
    hull.solid([(a, y, h) for a in x for y, h in ((CAB_BACK, RAIL[1]), (-1.48, RAIL[1]), (-1.44, 1.62), (CAB_BACK, 1.62))], METAL)
    for h in STRAPS:
        hull.sheet(lambda y, h: (s * 0.88, y, h), [(CAB_BACK, h - 0.022), (bin_back(h - 0.022), h - 0.022), (bin_back(h + 0.022), h + 0.022), (CAB_BACK, h + 0.022)], 0.004, DARK)
        hull.sheet(lambda x, h: (x, bin_back(h), h), cut(*sorted((s * 0.35, s * 0.88)), h - 0.022, h + 0.022), 0.004, DARK)
    x = sorted((s * 0.34, s * 0.87))
    hull.solid([(a, y, h) for a in x for y, h in ((CAB_BACK, 1.62), (-1.48, 1.62), (-1.37, 2.0), (CAB_BACK, 2.06))], PAINT)
    flap(hull, s, (-1.52, 0.83), (-1.53, 0.26))
# The radiator's housing between the bins, its grille looking back.
hull.solid([(s * 0.33, y, h) for s in (-1, 1) for y, h in ((CAB_BACK, RAIL[1]), (-1.5, RAIL[1]), (-1.5, 1.72), (-1.41, 2.04), (CAB_BACK, 2.1))], PAINT)
RADIATOR = ((-0.26, 0.26), (1.08, 1.68))
hull.sheet(lambda x, h: (x, -1.5, h), cut(*RADIATOR[0], *RADIATOR[1], low=0.02, high=0.02), 0.005, DARK)
# On the roof: two hatches and the red cross beside the front one.
HATCHES = (((0.14, 0.7), (0.1, 0.71)), ((-0.38, 0.16), (-1.05, -0.45)))
for x, y in HATCHES:
    hull.block(x, y, (ROOF - 0.01, ROOF + 0.05), PAINT)
cross(hull, lambda u, v: (u - 0.32, v, ROOF), 0.0, 0.45, 0.6)
# The towing bracket under the nose.
hull.block((-0.2, 0.2), (1.38, 1.47), (0.56, 0.8), METAL)
hull.disc((0.0, 1.48, 0.68), 0.06, 0.04, DARK, segments=10)

# The front half of the joint: a yoke back to the swivel, and the two rams that steer, from the back of
# the car to the swivel's drum, which looks the same however far the rear car is turned.
SWIVEL_Y, SWIVEL_H = JOINT.y, JOINT.z + RIDE
hull.solid([(s * w, y, h) for s in (-1, 1) for w, y, h0, h1 in ((0.22, -1.4, 0.5, 0.78), (0.09, SWIVEL_Y, 0.58, 0.78)) for h in (h0, h1)], PAINT)
hull.disc((0.0, SWIVEL_Y, SWIVEL_H), 0.15, 0.3, METAL, axis="Z", segments=14)
for s in (-1, 1):
    a, b = Vector((s * 0.3, -1.45, 0.74)), Vector((s * 0.12, SWIVEL_Y, 0.74))
    hull.rod(a, a.lerp(b, 0.62), 0.09, METAL)
    hull.rod(a.lerp(b, 0.6), b, 0.045, STEEL)
cab.even().into(hull, hull.origin)


def chair(body, head, width=0.46):
    """A seat on its box under a rider's `head`: a cushion, and a back a little laid back."""
    x, y, h = head
    across = (x - width / 2, x + width / 2)
    body.block((x - width / 2 + 0.04, x + width / 2 - 0.04), (y - 0.15, y + 0.22), (FLOOR - 0.01, h - 0.76), METAL)
    body.block(across, (y - 0.19, y + 0.29), (h - 0.76, h - 0.64), DARK)
    body.solid([(a, b, c) for a in across for b, c in ((y - 0.17, h - 0.66), (y - 0.27, h - 0.66), (y - 0.33, h - 0.1), (y - 0.25, h - 0.1))], DARK)


# In the cab: the two seats, a bench behind them, the dash under the windscreen, and the wheel.
for head in HEADS[:2]:
    chair(hull, head)
chair(hull, (0.0, -0.72, 1.8), 1.5)
hull.solid([(s * 0.84, y, h) for s in (-1, 1) for y, h in ((BULKHEAD + 0.01, 1.2), (0.98, 1.24), (0.93, 1.44), (0.96, 1.5), (BULKHEAD + 0.01, 1.505))], DARK)
WHEEL_AT = (HEADS[0][0], HEADS[0][1] + 0.4, HEADS[0][2] - 0.31)
hull.rod(WHEEL_AT, (WHEEL_AT[0], 0.98, 1.4), 0.05, DARK)
# The speedometer in its binnacle on the dash; its needle is a part of its own, black on the white face.
DIAL = (WHEEL_AT[0], 0.958, 1.552)
hull.block((DIAL[0] - 0.1, DIAL[0] + 0.1), (DIAL[1], 1.08), (1.49, 1.605), DARK)
hull.disc(DIAL, 0.038, 0.004, WHITE, segments=8, smooth=False)
hull_obj = hull.build()
steering = Body("steering", 0.0, placed([WHEEL_AT])[0], hull)
rim = [(WHEEL_AT[0] + 0.19 * math.cos(math.radians(k * 45)), WHEEL_AT[1], WHEEL_AT[2] + 0.19 * math.sin(math.radians(k * 45))) for k in range(8)]
for k in range(8):
    steering.rod(rim[k - 1], rim[k], 0.03, DARK)
steering.rod(rim[0], rim[4], 0.028, DARK)
steering.rod(WHEEL_AT, (WHEEL_AT[0], WHEEL_AT[1], WHEEL_AT[2] - 0.19), 0.028, DARK)
needle = Body("needle_speed", 0.0, placed([(DIAL[0], DIAL[1] - 0.006, DIAL[2])])[0], hull)
needle.block((DIAL[0] - 0.0025, DIAL[0] + 0.0025), (DIAL[1] - 0.0075, DIAL[1] - 0.0045), (DIAL[2] - 0.003, DIAL[2] + 0.027), DARK)


def mirrored(obj, name):
    """A part like `obj` on the other side of the car."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.scale(bm, vec=(-1, 1, 1), verts=bm.verts)
    bmesh.ops.reverse_faces(bm, faces=bm.faces)
    mesh = obj.data.copy()
    bm.to_mesh(mesh)
    bm.free()
    made = bpy.data.objects.new(name, mesh)
    made.location, made.parent = (-obj.location.x, *obj.location.yz), obj.parent
    bpy.context.scene.collection.objects.link(made)
    return made


door_left = front_doors[0].build()
door_right = mirrored(door_left, "door_FR")
doors = [door_left, door_right, steering.build(), needle.build()]

# --------------------------------------------------------------------------------------------------
# The rear car: the ward
# --------------------------------------------------------------------------------------------------
rear = Body("rear", -3.85, JOINT, hull)
WARD_CORNER = 0.12


def ward_side(s):
    return lambda y, h: (s * (BODY_HALF if h <= SHOULDER else between(BODY_HALF, WARD_EAVES_HALF, SHOULDER, WARD_EAVES, h)), y, h)


def ward_back(x, h):
    return (x, between(*WARD_BACK, RAIL[1], WARD_EAVES, h), h)


def ward_front(x, h):
    return (x, between(*WARD_FRONT, RAIL[1], WARD_EAVES, h), h)


def ward_solid(into, corner, floor):
    """The ward's shape, `into` metres inside its outside."""
    lift = into if into else 0.0
    return placed(
        section(BODY_HALF - into, WARD_FRONT[0] - into, WARD_BACK[0] + into, corner, floor)
        + section(BODY_HALF - into, ward_front(0, SHOULDER)[1] - into, ward_back(0, SHOULDER)[1] + into, corner, SHOULDER)
        + section(WARD_EAVES_HALF - into, WARD_FRONT[1] - into, WARD_BACK[1] + into, corner, WARD_EAVES - lift / 2)
        + section(0.79 - into, WARD_FRONT[1] - 0.05 - into, WARD_BACK[1] + 0.04 + into, corner, 2.09 - lift)
        + section(0.7 - into, WARD_FRONT[1] - 0.14 - into, WARD_BACK[1] + 0.12 + into, corner, WARD_ROOF - lift)
    )


ward = Shell(ward_solid(0.0, WARD_CORNER, RAIL[1]), PAINT)
chassis(rear, ward, -2.38, -5.38, REAR_SPROCKET)
ward.cut(ward_solid(WALL, WARD_CORNER - 0.02, FLOOR), LINING)


# The ward's windows a side, how far forward each reaches; and the door on its right, as `rounded`'s bounds.
WARD_WINDOWS = ((-3.66, -3.145), (-4.616, -4.104))
WARD_DOOR = (-3.708, -3.0, 0.95, 1.965)
for s in (-1, 1):
    side = ward_side(s)
    # Its two windows with the red cross between them, the louvres behind, and on the right a door round the
    # front window, which is drawn alone, with a marker lamp by it.
    for y0, y1 in WARD_WINDOWS:
        ward.cut(rear.slab(side, rear.window(side, (y0, y1, 1.475, 1.925)), -0.15, 0.1), DARK)
    cross(rear, side, -3.882, 1.7, 0.34)
    rear.sheet(side, cut(*WARD_VENT[0], *WARD_VENT[1]), 0.005, DARK)
    if s > 0:
        rear.bent_band(side, SHOULDER, WARD_DOOR, 0.08, 0.02)
        rear.sheet(side, cut(-3.98, -3.9, 1.25, 1.31), 0.005, AMBER)
    # A lamp up at the eaves, and the mud flap behind the track.
    rear.disc((s * 0.68, -5.19, 2.05), 0.075, 0.14, PAINT, segments=12)
    rear.disc((s * 0.68, -5.266, 2.05), 0.062, 0.014, AMBER, segments=12)
    flap(rear, s, (-5.38, 0.83), (-5.4, 0.25))
    # The rack on the roof: two rails on posts, thicker than the real one's so that they carry.
    for h in (2.23, 2.33):
        rear.rod((s * 0.68, -2.98, h), (s * 0.68, -5.05, h), 0.03, PAINT)
    for y in (-3.0, -3.52, -4.04, -4.56, -5.035):
        rear.rod((s * 0.68, y, WARD_ROOF - 0.02), (s * 0.68, y, 2.33), 0.03, PAINT)
for h in (2.23, 2.33):
    rear.rod((-0.68, -5.035, h), (0.68, -5.035, h), 0.03, PAINT)
# The locker across the front of the roof.
rear.solid([(s * 0.72, y, h) for s in (-1, 1) for y, h in ((-2.62, WARD_ROOF - 0.05), (-2.62, 2.34), (-2.964, 2.34), (-2.964, WARD_ROOF - 0.05))], PAINT)
# The back door in its seam, hung on its left edge, with its piece of the wall: a window, the red cross
# under it, and its handle.
BACK_WINDOW = (-0.33, 0.33, 1.53, 1.88)
CROSS_HEIGHT = 1.29
back = Body("door_B", -3.85, placed([(BACK_DOOR[0][0], ward_back(0.0, BACK_DOOR[1][0])[1] - 0.016, BACK_DOOR[1][0])])[0], rear)
back.band(ward_back, rounded(*BACK_DOOR[0], *BACK_DOOR[1], 0.08), rounded(*BACK_DOOR[0], *BACK_DOOR[1], 0.08, 0.022))
window = back.window(ward_back, BACK_WINDOW)
cross(back, ward_back, 0.0, CROSS_HEIGHT, 0.36)
ward.cut(back.slab(ward_back, window, -0.15, 0.1), DARK)
box = back.slab(ward_back, rounded(*BACK_DOOR[0], *BACK_DOOR[1], 0.08), -0.15, 0.1)
ward.piece(box, DARK).into(back, back.origin)
ward.cut(box, DARK)
ward.even()
ward.into(rear, rear.origin)
# The heater's box on the front wall, and the towing eye at the back.
rear.panel(ward_front, cut(-0.28, 0.28, 0.95, 1.4), 0.1, PAINT)
rear.sheet(ward_front, cut(-0.2, 0.2, 1.05, 1.3), 0.105, DARK)
rear.block((-0.13, 0.13), (-5.46, -5.3), (0.56, 0.78), METAL)
rear.disc((0.0, -5.47, 0.67), 0.05, 0.05, STEEL, segments=10)
# The rear half of the joint: a beam forward into the swivel's drum.
rear.solid([(s * w, y, h) for s in (-1, 1) for w, y, h0, h1 in ((0.2, -2.5, 0.5, 0.78), (0.2, -2.3, 0.5, 0.78), (0.1, SWIVEL_Y, 0.6, 0.76)) for h in (h0, h1)], PAINT)
# In the ward: two seats a side behind each other, with the way in from the door between them, and a
# medicine chest on the front wall.
for head in HEADS[2:]:
    chair(rear, head)
rear.block((-0.3, 0.3), (-2.75, WARD_FRONT[1] + 0.02), (1.35, 1.75), WHITE)
for x, h in ((0.1, 0.035), (0.035, 0.1)):
    rear.block((-x, x), (-2.76, -2.74), (1.55 - h, 1.55 + h), RED)
rear_obj = rear.build()
doors.append(back.build())

# --------------------------------------------------------------------------------------------------
# Running gear: the same under both cars.
# --------------------------------------------------------------------------------------------------


def running_gear(sprocket_y, origin, prefix="", parent=None):
    """A car's two tracks and their wheels, its sprockets at `sprocket_y`, in the frame of `parent`, whose
    origin is at `origin`."""
    y, z = sprocket_y - origin.y, -RIDE - origin.z
    road = [y - back for back in ROAD_BACK]
    sprocket, idler = (y, SPROCKET_HEIGHT + z, SPROCKET_RADIUS), (y - IDLER_BACK, IDLER_HEIGHT + z, IDLER_RADIUS)
    # The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
    circles, teeth, links = fit_sprocket([sprocket, *((r, AXLE + z, WHEEL_RADIUS) for r in road), idler], 0, TRACK_THICKNESS, TRACK_PITCH)
    outer, inner = track_points(*track_loops(circles, TRACK_THICKNESS), road)
    tracks = [track(f"{prefix}track_{label}", outer, inner, side * TRACK_X, TRACK_WIDTH, DARK, links, parent=parent) for side, label in ((-1, "L"), (1, "R"))]
    return tracks + tracked_wheels(TRACK_X, AXLE + z, WHEEL_RADIUS, WHEEL_DEPTH, road, circles[0], idler, outer, links, TRACK_THICKNESS, teeth, DARK, WHEEL, METAL, prefix, parent, small=True, cog=AMBER)


gear = running_gear(FRONT_SPROCKET, Vector()) + running_gear(REAR_SPROCKET, JOINT, "rear_", rear_obj)

# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
front_gear, rear_gear = gear[: len(gear) // 2], gear[len(gear) // 2 :]
front_car, rear_car = [hull_obj, *doors[:4]], [rear_obj, doors[4]]
# The doors open, so each car is looked into without them, and they are seen all round.
for o in front_car + rear_car:
    surface.drop_unseen(o, [o], {GLASS})
    surface.shade_round(o)

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: satin paint, rubber, bare fittings
# and canvas, polished lamps, the running gear's paint, panes (not baked), the red cross, the lining and the lamps' amber.
ROUGHNESS = [0.46, 0.8, 0.6, 0.2, 0.48, 0.1, 0.45, 0.4, 0.85, 0.3]


class Wall(surface.Wall):
    """A flat side of a body, given by its (across, height above the ground)."""

    def __init__(self, r, face, away):
        super().__init__(r, lambda u, h: placed([face(u, h)])[0], away)


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the front car's left side is on its right too, which shows
    the same place (`surface.mirror_faces`)."""
    up, front, behind = Vector((0, 0, 1)), Vector((0, 1, 0)), Vector((0, -1, 0))
    cab_middle, ward_middle = (0.0, 0.0, 0.3), (0.0, -3.85, 0.3)

    for s in (-1, 1):
        out = Vector((s, 0, 0))
        # The rail along the foot of both bodies, bolted all along, and the body's seam on it.
        for y0, y1 in ((-1.42, 1.42), (-5.3, -2.46)):
            a, b = placed([(s * HALF_WIDTH, y0, sum(RAIL) / 2), (s * HALF_WIDTH, y1, sum(RAIL) / 2)])
            r.bolts(a, b, out, 0.19, radius=0.017, high=0.013)
        cab = Wall(r, cab_side(s), cab_middle)
        # The doors: their rubber, hinges at the front edge, a handle in its pocket, a pressed panel under the window.
        for (y0, y1), (w0, w1) in CAB_DOORS:
            cab.rubber(y0, y1, *CAB_DOOR[1], 0.08, 0.02)
            cab.rubber(w0, w1, 1.51, 1.995, 0.07, 0.034)
            for h in (1.05, 1.42):
                cab.hinge(y1 - 0.01, h, -1)
            cab.plate(box_of(y0 + 0.05, y0 + 0.21, 1.33, 1.43), high=-0.012, edge=0.018)
            cab.rib((y0 + 0.07, 1.4), (y0 + 0.19, 1.4), width=0.03, high=0.02)
            cab.plate(box_of(y0 + 0.1, y1 - 0.14, 1.0, 1.28), high=-0.01, edge=0.022)
        cab.louvres(box_of(*CAB_VENT[0], *CAB_VENT[1], 0.008))
        cab.round("rib", box_of(*CAB_VENT[0], *CAB_VENT[1], 0.004), width=0.02, high=0.007)
        # The body's joint between the doors, and the bolts that hold it at the back.
        for h0, h1 in ((0.88, BELT - 0.01), (BELT + 0.01, 2.04)):
            cab.seam((0.078, h0), (0.078, h1))
        cab.bolts((-1.07, 0.95), (-1.07, 1.42), pitch=0.15, radius=0.014, high=0.007)
        # The ward's side: its windows' rubber, the louvres and, on the right, the door.
        ward = Wall(r, ward_side(s), ward_middle)
        for y0, y1 in WARD_WINDOWS:
            ward.rubber(y0, y1, 1.475, 1.925, 0.07, 0.034)
        ward.louvres(box_of(*WARD_VENT[0], *WARD_VENT[1], 0.008))
        ward.round("rib", box_of(*WARD_VENT[0], *WARD_VENT[1], 0.004), width=0.02, high=0.007)
        if s > 0:
            y0, y1, h0, h1 = WARD_DOOR
            ward.rubber(*WARD_DOOR, 0.08, 0.02)
            for h in (1.08, 1.7):
                ward.hinge(y1 - 0.01, h, -1)
            ward.plate(box_of(y0 + 0.06, y0 + 0.24, 1.37, 1.455), high=-0.012, edge=0.018)
            ward.rib((y0 + 0.08, 1.42), (y0 + 0.22, 1.42), width=0.03, high=0.02)
            ward.round("rib", box_of(-3.99, -3.89, 1.24, 1.32), width=0.018, high=0.006)
        # The bins behind the cab: a lid and a pressed panel in each, and the straps' buckles.
        side = Wall(r, lambda y, h: (s * 0.88, y, h), cab_middle)
        for h0, h1 in ((0.9, 1.23), (1.31, 1.53)):
            side.plate(box_of(-1.43, CAB_BACK - 0.03, h0, h1), high=-0.008, edge=0.025)
        for h in STRAPS:
            side.plate(box_of(-1.33, -1.26, h - 0.035, h + 0.035), high=0.012)
        # The belly.
        for y0, y1 in ((-1.35, 1.35), (-5.05, -2.6)):
            a, b = placed([(s * TUB_HALF, y0, 0.62), (s * TUB_HALF, y1, 0.62)])
            r.bolts(a, b, out, 0.2)
        # The mud flaps, front and back of both cars: a bolted bar along the top, and ribs pressed in below it.
        for (y0, h0), (y1, h1), away in (((1.53, 0.84), (1.47, 0.58), (0, 0, -0.5)), ((-1.52, 0.83), (-1.53, 0.26), (0, 0, -0.5)), ((-5.38, 0.83), (-5.4, 0.25), (0, -3.85, -0.5))):
            rubber = Wall(r, lambda x, h, a=(y0, h0), b=(y1, h1): (x, between(a[0], b[0], a[1], b[1], h), h), away)
            x0, x1 = sorted((s * (TRACK_X - TRACK_WIDTH / 2 - 0.02), s * (HALF_WIDTH + 0.015)))
            tall = h0 - h1
            rubber.plate(box_of(x0 + 0.015, x1 - 0.015, h0 - 0.36 * tall, h0 - 0.02), high=0.014, edge=0.02)
            for k in range(4):
                rubber.bolt(x0 + (k + 0.5) * (x1 - x0) / 4, h0 - 0.27 * tall, radius=0.018, high=0.026)
            if tall > 0.4:
                for k in range(5):
                    x = x0 + (k + 0.5) * (x1 - x0) / 5
                    rubber.plate(box_of(x - 0.043, x + 0.043, h1 + 0.05, h0 - 0.42 * tall), high=0.012, edge=0.02)

    # The nose: the engine's cover bolted round, its three vents, and the grille on the bonnet over it.
    nose = Wall(r, lambda x, h: (x, NOSE_Y + 0.03, h), cab_middle)
    for h in (0.94, 1.36):
        nose.bolts((-0.54, h), (0.54, h), pitch=0.18, radius=0.015)
    for x in (-0.36, 0.0, 0.36):
        nose.louvres(box_of(x - 0.13, x + 0.13, 1.03, 1.23), pitch=0.05, deep=0.016)
        nose.round("rib", box_of(x - 0.135, x + 0.135, 1.025, 1.235), width=0.02, high=0.007)
    top = Wall(r, bonnet, (0.0, 0.0, -1.0))
    for k in range(13):
        x = between(-0.52, 0.52, 0, 12, k)
        top.rib((x, 1.235), (x, 1.355), width=0.04, high=0.014)
    top.seam((-0.8, 1.2), (0.8, 1.2))
    for s in (-1, 1):
        top.bolts((s * 0.7, 1.35), (s * 0.7, 1.24), pitch=0.1, radius=0.015)
    glass = Wall(r, screen, cab_middle)
    for box in SCREENS:
        glass.rubber(*box, 0.07, 0.034)
    # The headlamps' glass, ringed.
    for s in (-1, 1):
        r.ringed(placed([(s * 0.73, NOSE_Y + 0.062, 1.04)])[0], front, 0.05, width=0.02, high=0.006)

    # The roofs: ribs across them, tread where one walks, and the hatches' rims and bolts.
    r.tread(*placed([(0.2, -1.05, ROOF), (0.72, 0.06, ROOF + 0.01)]), up)
    for (x0, x1), (y0, y1) in HATCHES:
        lid = Wall(r, lambda x, y: (x, y, ROOF + 0.05), (0.0, 0.0, -1.0))
        lid.plate(box_of(x0, x1, y0, y1, 0.05), high=0.008, edge=0.02)
        lid.latch((x0 + x1) / 2, y0 + 0.16, tall=0.12)
        for corner in box_of(x0, x1, y0, y1, 0.028):
            lid.bolt(*corner, radius=0.013)
    for y in (-3.2, -3.5, -3.8, -4.1, -4.4, -4.7):
        a, b = placed([(-0.58, y, WARD_ROOF), (0.58, y, WARD_ROOF)])
        r.rib(a, b, up, width=0.06, high=0.01)
    a, b = placed([(-0.68, -2.62, 2.25), (0.68, -2.62, 2.25)])
    r.bolts(a, b, front, 0.17, radius=0.014)

    # The back: the door's rubber, three hinges on its left, two latches on its right, and holders round the red cross.
    back = Wall(r, ward_back, (0.0, -3.85, 0.3))
    back.rubber(*BACK_DOOR[0], *BACK_DOOR[1], 0.08, 0.022)
    back.rubber(*BACK_WINDOW, 0.07, 0.034)
    for h in (1.06, 1.42, 1.78):
        back.hinge(BACK_DOOR[0][0] + 0.011, h, 1)
    for h in (1.12, 1.72):
        back.latch(BACK_DOOR[0][1] - 0.075, h)
    for u, h in ((-0.36, 1.37), (0.36, 1.37), (0.0, 1.0)):
        back.bracket(u, h)
    # The heater on the ward's front wall and the radiator's housing opposite it.
    heater = Wall(r, lambda x, h: (x, ward_front(x, h)[1] + 0.105, h), (0.0, -3.85, 0.3))
    heater.louvres(box_of(-0.2, 0.2, 1.05, 1.3, 0.01))
    for corner in box_of(-0.28, 0.28, 0.95, 1.4, 0.035):
        heater.bolt(*corner, radius=0.014)
    radiator = Wall(r, lambda x, h: (x, -1.5, h), (0.0, 0.0, 0.3))
    radiator.louvres(box_of(*RADIATOR[0], *RADIATOR[1], 0.01), pitch=0.06, deep=0.018)
    radiator.round("rib", box_of(*RADIATOR[0], *RADIATOR[1], 0.0), width=0.024, high=0.008)

    surface.wheel_relief(r, KINDS, WHEEL_DEPTH)


if "--plain" not in argv:
    wheels = [o for o in gear if "_wheel_" in f"_{o.name}" and not o.name.endswith("far")]
    KINDS, copies = surface.wheel_kinds(wheels)
    with_front = front_car + [o for o in front_gear if not o.name.endswith("far")]
    with_rear = rear_car + [o for o in rear_gear if not o.name.endswith("far")]
    around = {o.name: with_front for o in [*front_car, *KINDS]} | {o.name: with_rear for o in rear_car}
    # The right front door is the left one's mirror image.
    drawn = [o for o in front_car if o is not doors[1]]
    surface.unwrap(
        drawn + rear_car + KINDS,
        around,
        {GLASS},
        # The ward has a door on its right alone, and its back door's hinges on the left, so those walls are laid out apart.
        apart=lambda p: p.y < JOINT.y and p.z > RAIL[1] - RIDE and (p.x > 0.8 or p.y < WARD_BACK[1] + 0.05),
        # Nobody on foot sees the roofs.
        coarse=lambda p, normal: 0.6 if normal.z > 0.8 and p.z > 2.0 - RIDE else 1.0,
    )
    if not surface.copy_uvs(doors[0], doors[1]):
        sys.exit("the right front door is not the left one's mirror image")
    surface.lay_as(copies, KINDS)
    for o in gear:
        if o.name.endswith("far"):
            surface.lay_flat(o)
    groups = [(drawn, with_front), (rear_car, with_rear)] + [([o], [o]) for o in KINDS]
    baked = surface.Bake(groups, ROUGHNESS, {GLASS}, 1024)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, rear_obj, *doors, *gear]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("body tris:", sum(len(p.vertices) - 2 for o in (hull_obj, rear_obj, *doors) for p in o.data.polygons))
# Its doors, for BV206_DOOR and BV206_BACK_DOOR in crates/shared/src/vehicles/bv206.rs, in the game's frame.
for door, (across, up) in ((front_doors[0], CAB_DOOR), (back, BACK_DOOR)):
    x, y, z = door.origin
    print(f"{door.name}: hinge (game) [{x:.3f}, {z:.3f}, {-y:.3f}], length {across[1] - across[0]:.3f}, height {up[1] - up[0]:.3f}")
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 6.9, RIDE, back=2.93)
