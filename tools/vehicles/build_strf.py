"""
Builds the Strf 90 (a tracked infantry fighting vehicle, the Swedish CV90 with its 40 mm gun) and
exports it to client/public/models/strf.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_strf.py -- \
        [--out client/public/models/strf.glb] [--preview DIR]

Everything is procedural and flat-shaded, a few thousand triangles of body.

Its outlines are traced from a detailed model, "Stridsfordon 9040C (War Thunder)" by KojfDiscord,
CC-BY-4.0 (https://sketchfab.com/3d-models/stridsfordon-9040c-war-thunder-52e8cf1e08b54088b74ed92bebff48a9),
credited in client/public/models/CREDITS.md: the hull's side and plan, the beak, the side armour and
skirts, the turret's planes, the gun's profile, the wheels' positions and where the hatches, grilles,
sights and smoke dischargers are. That model is not needed to build this one; keep it in
tools/vehicles/sources/strf/, which git ignores, to measure it again (the low-poly-model skill), with
`--map -x,-y,z --offset 0,0,-1.1`: its ground is at z 0 and its gun points along -Y.

Conventions (as build_tank.py)
  * Blender: Z up, the gun points along +Y, the vehicle's right hand side is +X. The glTF exporter turns
    that into Y up, gun along -Z, which is the game's vehicle frame, so a game point (x, y, z) is
    Blender (x, -z, y).
  * Origin is the centre of the hull's bounding box (3.42 x 1.3 x 6.55 m, STRF_HALF_EXTENTS). The ground
    is STRF_RIDE_HEIGHT (1.1 m) below it.
  * The shape is the real one's: a beak at the nose, under a long, shallow glacis with the engine
    beneath it on the right; a roof that climbs gently to the back; side armour the full length,
    with skirts under it over the tracks' top run; seven road wheels a side with the sprocket at the
    front; a two-man turret, tall on its left and with a low cheek on its right, sitting a little left
    of the middle with its 40 mm gun on its left, the gun's housing lying in a slot cut down through
    the turret's front and its barrel ending in a flash cone; and the troops' door in the rear between
    stowage bins.
  * `PROFILE` is the hull's side outline the game drives on and shoots at (`PROFILE` in
    crates/shared/src/vehicles/strf.rs). The hull is drawn to it, except at the front: its corners are
    cut back, its beak stands out ahead of it, and its lower front plate lies flatter than the
    outline's, which is steep so that it rides up onto a step.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the hull
      `track_L`, `track_R`  each side's track, its uv's u round the loop in links: the game scrolls its
                        texture as the side rolls (`track` in common.py)
      `wheel_L_<n>`     the left track's seven road wheels (0 to 6, front first), sprocket (7, at the
                        front) and idler (8), origin on the axle: the game rolls them about X
      `wheel_R_<n>`     the same on the right
      `wheel_far`       every wheel, plain, for far off (`far_wheels` in common.py)
      `turret`          origin on the turret ring (the game's STRF_TURRET_PIVOT), level with the gun's
                        bore; the game yaws it
      `gun`             child of `turret`, origin on the ring too; the game pitches it and slides it back in recoil
  * Materials: `paint` is camouflaged per vehicle at runtime; `dark` (tracks, tyres, glass, grilles),
    `metal` (barrel, fittings), `steel` (lamps, shackles) and `wheel` (the running gear) keep their colours.
"""

import math
import os
import sys

import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from common import MATERIALS, Part, arg, clipped, convex, export, fit_sprocket, material, track, track_loops, tracked_preview, tracked_wheels

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/strf.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with STRF_* in crates/shared/src/vehicles/strf.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.1  # the ground below the origin
TURRET_PIVOT = Vector((-0.22, -0.15, 0.835))  # game [-0.22, 0.835, 0.15]: +Z in the game is backwards
BARREL_LENGTH = 3.7
# The hull's side outline as (y, z): the game's `[z, y]` corners with the nose turned to +Y.
PROFILE = [(3.275, 0.115), (1.2, 0.48), (-3.275, 0.65), (-3.275, -0.05), (-2.9, -0.55), (-2.75, -0.65), (2.65, -0.65)]
# The lower front plate as it is drawn: flatter than the outline's, from the belly out under the beak.
LOWER_FRONT = (2.65, -0.65)
NOSE_Y, NOSE_Z = PROFILE[0]
ROOF_FRONT_Y, ROOF_FRONT_Z = PROFILE[1]
TAIL_Y, TAIL_Z = PROFILE[2]
HALF_WIDTH = 1.71  # over the side armour: the collider's
TUB_HALF = 0.92  # the lower hull between the tracks, and the beak, are this wide either side
SPONSON_Z = -0.06  # the underside of the hull over the tracks
BEAK = (3.72, -0.06, -0.14)  # how far forward the beak reaches, and its tip's top and bottom
TRACK_X = 1.33  # centre line of each track
TRACK_WIDTH = 0.5
TRACK_PITCH = 0.15  # how far apart the pins of the Strf 90's padded links are, metres
WHEEL_RADIUS = 0.3
TRACK_THICKNESS = 0.08
TRACK_Z = WHEEL_RADIUS + TRACK_THICKNESS - RIDE  # height of the road wheels' axles
WHEEL_DEPTH = 0.36  # how wide a road wheel is, metres
ROAD_WHEELS = (2.08, 1.4, 0.73, 0.08, -0.58, -1.23, -1.9)  # front first
# The sprocket drives the track from the front, and the idler is at the back; both sit higher than the road wheels.
SPROCKET = (2.99, -0.44, 0.25)  # y, z, radius
IDLER = (-2.6, -0.575, 0.29)

COVER = math.atan2(ROOF_FRONT_Z - NOSE_Z, NOSE_Y - ROOF_FRONT_Y)  # how steeply the glacis climbs going back, radians
DECK = math.atan2(TAIL_Z - ROOF_FRONT_Z, ROOF_FRONT_Y - TAIL_Y)  # and the roof, gently, behind it


def top_z(y):
    """The hull's top at `y`: the glacis ahead of the roof, the roof behind it."""
    if y > ROOF_FRONT_Y:
        return ROOF_FRONT_Z - (y - ROOF_FRONT_Y) * math.tan(COVER)
    return ROOF_FRONT_Z + (ROOF_FRONT_Y - y) * math.tan(DECK)


def top_tilt(y):
    return -COVER if y > ROOF_FRONT_Y else DECK


# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


MATERIALS[:] = [
    material("paint", (0.3, 0.36, 0.24)),
    material("dark", (0.1, 0.1, 0.1)),
    material("metal", (0.2, 0.22, 0.19)),
    material("steel", (0.6, 0.6, 0.56)),
    # The running gear is plain olive, never camouflaged.
    material("wheel", (0.24, 0.28, 0.2)),
]
PAINT, DARK, METAL, STEEL, WHEEL = range(5)


def on_top(part, x, y, size, mat, lift=0.0):
    """A box lying on the hull's top at (x, y), tilted with it, `lift` higher."""
    part.box((x, y, top_z(y) + size[2] / 2 + lift), size, mat, rx=top_tilt(y))


# --------------------------------------------------------------------------------------------------
# Hull: three solids that meet on the sponsons' underside and the beak's back.
# --------------------------------------------------------------------------------------------------
hull = Part("hull")
# The upper hull, the full width over the tracks, from the sponsons' underside to the glacis and the
# roof. Seen from above its front corners are cut back to the beak, and it narrows behind the side
# armour to the rear plate.
upper = [(HALF_WIDTH, 2.9), (1.42, 3.2), (TUB_HALF, NOSE_Y), (HALF_WIDTH, ROOF_FRONT_Y), (HALF_WIDTH, -2.2), (1.55, TAIL_Y)]
convex(hull, [(s * x, y, z) for s in (-1, 1) for x, y in upper for z in (SPONSON_Z, top_z(y))], PAINT)
# The beak: the glacis breaks down more steeply to a blunt edge ahead of the nose.
convex(hull, [(s * TUB_HALF, y, z) for s in (-1, 1) for y, z in ((NOSE_Y, SPONSON_Z), (NOSE_Y, NOSE_Z), (BEAK[0], BEAK[1]), (BEAK[0], SPONSON_Z))], PAINT)
# The lower hull between the tracks: the lower front plate from under the beak to the belly, and the
# plates leaning in under the rear.
convex(hull, [(s * TUB_HALF, y, z) for s in (-1, 1) for y, z in ((BEAK[0], SPONSON_Z), (BEAK[0], BEAK[2]), LOWER_FRONT, *PROFILE[5:2:-1], (TAIL_Y, SPONSON_Z))], PAINT)

# The glacis: the driver's hatch at the front left with his three periscopes ahead of it, and the
# engine's louvred intake on the right, just ahead of the turret.
on_top(hull, -0.75, 1.6, (0.55, 0.5, 0.06), PAINT)
on_top(hull, -0.75, 1.6, (0.3, 0.06, 0.03), METAL, lift=0.06)
for dx in (-0.18, 0.0, 0.18):
    on_top(hull, -0.75 + dx, 1.94, (0.13, 0.06, 0.08), DARK)
on_top(hull, 0.45, 1.45, (0.8, 0.2, 0.02), DARK)
# The glacis's armour panels: seams across the middle one and along its sides, and one down to the
# beak on the driver's side; and three lifting eyes at its front edge.
for y in (2.26, 2.64):
    on_top(hull, 0.0, y, (1.74, 0.02, 0.006), DARK)
for x, y0 in ((-0.88, 1.25), (0.88, 1.25), (-0.46, 1.98)):
    on_top(hull, x, (y0 + 3.2) / 2, (0.02, 3.2 - y0, 0.006), DARK)
for x in (0.6, 0.15, -0.31):
    on_top(hull, x, 3.17, (0.08, 0.06, 0.04), METAL)
# The beak's bolted add-on plate on its top.
BEAK_SLOPE = (NOSE_Z - BEAK[1]) / (BEAK[0] - NOSE_Y)
hull.box((0.0, 3.5, NOSE_Z - (3.5 - NOSE_Y) * BEAK_SLOPE + 0.01), (1.6, 0.34, 0.02), PAINT, rx=-math.atan(BEAK_SLOPE))
# Under the beak, on the lower front plate: two towing pockets and the towing eye between them.
LOW_SLOPE = (BEAK[2] - LOWER_FRONT[1]) / (BEAK[0] - LOWER_FRONT[0])
for x, size, mat in ((-0.49, (0.34, 0.22, 0.02), DARK), (0.49, (0.34, 0.22, 0.02), DARK), (0.0, (0.12, 0.12, 0.05), STEEL)):
    y = 3.3
    hull.box((x, y + 0.004, BEAK[2] - (BEAK[0] - y) * LOW_SLOPE - 0.008), size, mat, rx=math.atan(LOW_SLOPE))
# Headlamp clusters on the cut-back corners, two lamps under a guard bar, and towing shackles on the beak.
for s in (-1, 1):
    hull.box((s * 1.22, 3.2, 0.03), (0.5, 0.14, 0.13), PAINT)
    for x in (1.08, 1.36):
        hull.cylinder((s * x, 3.275, 0.03), 0.045, 0.02, STEEL, axis="Y", segments=8)
    hull.bar((s * 0.97, 3.31, 0.13), (s * 1.47, 3.31, 0.13), 0.025, 0.025, METAL)
    for x in (0.97, 1.47):
        hull.bar((s * x, 3.31, 0.13), (s * x, 3.22, 0.095), 0.025, 0.025, METAL)
    hull.box((s * 0.55, BEAK[0] - 0.02, -0.1), (0.12, 0.08, 0.1), STEEL)
# The turret ring.
hull.cylinder((TURRET_PIVOT.x, TURRET_PIVOT.y, top_z(TURRET_PIVOT.y) + 0.02), 1.05, 0.04, METAL, segments=12)
# Behind the turret: the troops' two roof hatches either side of a strip with a round hatch in it, two
# louvred grilles on the right and one on the left.
for x, w in ((0.5, 0.64), (-0.49, 0.66)):
    on_top(hull, x, -2.32, (w, 1.16, 0.05), PAINT)
hull.cylinder((0.01, -2.52, top_z(-2.52) + 0.02), 0.15, 0.04, PAINT, segments=10)
hull.box((0.01, -2.52, top_z(-2.52) + 0.045), (0.16, 0.06, 0.012), METAL)
for y in (-2.05, -2.55):
    on_top(hull, 1.21, y, (0.55, 0.38, 0.02), DARK)
on_top(hull, -1.27, -2.66, (0.42, 0.66, 0.02), DARK)
# The rear: the troops' door, down the rear plate and on over the lean of the plate under it, a raised
# panel in its frame with its vision block, handle and a shovel strapped across it; a stowage bin at
# each corner (the right one's grille), the tool box beside the door, its back leaning out, and tail lamps.
DOOR_KNEE = PROFILE[3]  # where the rear plate's lean begins
DOOR_LEAN = (PROFILE[4][0] - DOOR_KNEE[0], PROFILE[4][1] - DOOR_KNEE[1])  # down the leaning plate


def door(half, top, bottom, out):
    """The door's (x, y, z) corners, `half` wide either side of its middle, from `top` down to `bottom`
    on the leaning plate, standing `out` proud of the hull."""
    dy, dz = DOOR_LEAN
    s = (bottom - DOOR_KNEE[1]) / dz
    low = (DOOR_KNEE[0] + dy * s, bottom)
    n = math.hypot(dy, dz)
    outline = [(TAIL_Y, top), DOOR_KNEE, low, (low[0] + dz / n * out, low[1] - dy / n * out), (TAIL_Y - out, DOOR_KNEE[1] - out / 3), (TAIL_Y - out, top)]
    return [(0.15 + sx * half, y, z) for sx in (-1, 1) for y, z in outline]


convex(hull, door(0.51, 0.53, -0.5, 0.035), PAINT)
convex(hull, door(0.42, 0.45, -0.42, 0.05), PAINT)
hull.box((0.3, TAIL_Y - 0.055, 0.32), (0.26, 0.012, 0.12), DARK)
hull.box((0.5, TAIL_Y - 0.07, 0.1), (0.06, 0.04, 0.2), STEEL)
hull.bar((-0.26, TAIL_Y - 0.06, 0.42), (0.0, TAIL_Y - 0.06, 0.1), 0.03, 0.02, METAL)
convex(hull, [(x, TAIL_Y - 0.05 - d, z) for d in (0.0, 0.015) for x, z in ((-0.08, 0.02), (0.06, -0.02), (0.1, 0.11), (0.0, 0.17))], METAL)
for s in (-1, 1):
    hull.box((s * 1.23, TAIL_Y - 0.04, 0.22), (0.6, 0.08, 0.75), PAINT)
    hull.box((s * 1.35, TAIL_Y - 0.09, 0.52), (0.14, 0.02, 0.08), STEEL)
hull.box((1.18, TAIL_Y - 0.085, 0.2), (0.48, 0.02, 0.55), DARK)
convex(hull, [(x, y, z) for x in (-0.9, -0.4) for y, z in ((-3.2, -0.32), (-3.45, -0.27), (-3.65, 0.32), (-3.65, 0.44), (-3.2, 0.56))], PAINT)

track_objects = []
# The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
track_wheels, SPROCKET_TEETH, TRACK_LINKS = fit_sprocket([SPROCKET, *((y, TRACK_Z, WHEEL_RADIUS) for y in ROAD_WHEELS), IDLER], 0, TRACK_THICKNESS, TRACK_PITCH)
SPROCKET = track_wheels[0]
track_outer, track_inner = track_loops(track_wheels, TRACK_THICKNESS)
for s in (-1, 1):
    track_objects.append(track(f"track_{'L' if s < 0 else 'R'}", track_outer, track_inner, s * TRACK_X, TRACK_WIDTH, DARK, TRACK_LINKS))
    # The skirt over the track's top run, its front edge cut back over the sprocket, and the side
    # armour's panel seams above it.
    hull.prism([(3.0, SPONSON_Z), (3.0, -0.22), (2.72, -0.42), (-2.45, -0.42), (-2.45, SPONSON_Z)], *sorted((s * 1.6, s * 1.67)), PAINT)
    for y in (1.7, 0.0, -1.4):
        hull.box((s * (HALF_WIDTH + 0.005), y, (SPONSON_Z + top_z(y)) / 2), (0.02, 0.03, top_z(y) - SPONSON_Z), DARK)
    hull.box((s * 1.68, 0.0, SPONSON_Z - 0.02), (0.05, 5.2, 0.04), METAL)
    # The mud flap behind the track.
    hull.box((s * TRACK_X, -3.0, -0.26), (TRACK_WIDTH + 0.06, 0.03, 0.4), DARK)
hull_obj = hull.build()

# --------------------------------------------------------------------------------------------------
# Wheels: road wheels with a tyre on a dished wheel, a toothed sprocket and a spoked idler (`tracked_wheels`).
# --------------------------------------------------------------------------------------------------
wheel_objects = tracked_wheels(TRACK_X, TRACK_Z, WHEEL_RADIUS, WHEEL_DEPTH, ROAD_WHEELS, SPROCKET, IDLER, track_outer, TRACK_LINKS, TRACK_THICKNESS, SPROCKET_TEETH, DARK, WHEEL, METAL)

# --------------------------------------------------------------------------------------------------
# Turret and gun, drawn in the hull's frame and moved onto the ring: `T` turns a hull point into the turret's.
# --------------------------------------------------------------------------------------------------
turret = Part("turret", location=TURRET_PIVOT)


def T(x, y, z):
    return (x - TURRET_PIVOT.x, y - TURRET_PIVOT.y, z - TURRET_PIVOT.z)


BASE, ROOF, NOSE, CHEEK = 0.52, 1.2, 0.75, 1.0  # the turret's floor, roof, the front's nose and the cheek's top
# The turret's body, the gun's side and middle: a roof over a tall left side that leans in at the top,
# a long front sloping up from a nose either side of the gun, steeply and then gently, and a back cut
# off at the corners.
body = [
    (-1.3, 0.05, ROOF), (0.62, 0.22, ROOF), (0.62, -1.35, ROOF), (0.45, -1.5, ROOF - 0.02), (-0.85, -1.5, ROOF - 0.02), (-1.3, -0.85, ROOF),
    (-1.52, 0.35, 0.9), (-1.52, -0.8, 0.9), (-1.45, -1.0, 0.9), (-0.95, -1.6, 0.9),
    (-0.45, 1.15, NOSE), (-1.2, 0.97, NOSE), (-1.52, 0.45, NOSE), (0.0, 1.35, NOSE), (0.62, 1.36, NOSE),
    (-1.25, 0.45, 1.05), (-0.5, 0.5, 1.06), (0.0, 0.8, 1.11), (0.62, 0.8, 1.1),
    (-1.52, 0.45, BASE), (-1.52, -0.8, BASE), (-1.0, -1.55, BASE), (-0.85, -1.62, BASE), (0.45, -1.62, BASE), (0.62, -1.45, BASE),
    (0.62, 1.05, BASE), (0.0, 1.05, BASE), (-0.6, 0.9, BASE), (-1.2, 0.72, BASE),
]
# The gun lies in a slot cut down through the front of the body, from its floor up and from the front
# back to the slot's back wall: the body is three pieces cut from the one solid, the two sides of the
# slot and the block behind it, and a low chin under the gun closes the slot's floor.
SLOT = (-0.47, -0.02)  # the slot's walls, x
SLOT_BACK = 0.5  # its back wall, y
CHIN = 0.6  # the top of the chin under the gun
IN_SLOT = (((-1, 0, 0), -SLOT[0]), ((1, 0, 0), SLOT[1]))
for keep in (
    [((1, 0, 0), SLOT[0])],
    [((-1, 0, 0), -SLOT[1])],
    [*IN_SLOT, ((0, 1, 0), SLOT_BACK)],
    [*IN_SLOT, ((0, -1, 0), -SLOT_BACK), ((0, 0, 1), CHIN)],
):
    convex(turret, [T(*p) for p in clipped(body, *keep)], PAINT)
# The low cheek on the right, a step down from the roof: its top falls away to a crease at the nose's
# height round its front, side and back, and it tucks in under that to the floor.
cheek = [
    (0.6, 1.38, NOSE), (1.34, 0.4, NOSE), (1.34, -0.2, NOSE), (1.05, -0.8, NOSE), (0.96, -1.1, NOSE), (0.6, -1.42, NOSE),
    (0.6, 0.95, CHEEK), (1.05, 0.45, CHEEK - 0.02), (1.05, -0.75, CHEEK - 0.02), (0.9, -1.05, CHEEK), (0.6, -1.3, CHEEK),
    (0.6, 1.1, BASE), (1.1, 0.4, BASE + 0.03), (1.1, -0.4, BASE + 0.03), (0.9, -1.0, BASE + 0.03), (0.6, -1.38, BASE),
]
convex(turret, [T(*p) for p in cheek], PAINT)
# The cupola on the left, with its ring of periscopes; the gunner's flat hatch on the right, with his
# sight's head in front of it.
# The cupola is a low drum, 0.12 m tall, with its ring of periscopes on top and the lid above that: 0.22 m
# over the roof in all, shaded round.
turret.cylinder(T(-0.73, -0.47, ROOF + 0.06), 0.34, 0.12, PAINT, segments=16, smooth=True)
turret.cylinder(T(-0.73, -0.47, ROOF + 0.14), 0.35, 0.04, DARK, segments=16, smooth=True)
turret.cylinder(T(-0.73, -0.47, ROOF + 0.19), 0.29, 0.06, PAINT, segments=16, smooth=True)
turret.cylinder(T(0.37, -0.53, ROOF + 0.02), 0.3, 0.04, PAINT, segments=12, smooth=True)
turret.cylinder(T(0.37, -0.53, ROOF + 0.045), 0.18, 0.01, METAL, segments=8, smooth=True)
# The sight's head tapers to its top, its front leaning back with the window in it.
SIGHT_TOP = 1.54
convex(turret, [T(x, y, ROOF) for x in (0.07, 0.53) for y in (-0.24, 0.2)] + [T(x, y, SIGHT_TOP) for x in (0.12, 0.48) for y in (-0.2, 0.06)], PAINT)
SIGHT_LEAN = math.atan2(0.2 - 0.06, SIGHT_TOP - ROOF)
turret.box(T(0.3, 0.2 - 0.6 * 0.14 + 0.004, ROOF + 0.6 * (SIGHT_TOP - ROOF)), (0.24, 0.012, 0.1), DARK, rx=SIGHT_LEAN)
# The smoke dischargers, three tubes a side looking forward and out: on the tall left side, and on the cheek.
for x, y, z, s in ((-1.3, -0.6, ROOF - 0.05, -1), (0.85, 0.13, CHEEK - 0.02, 1)):
    turret.box(T(x, y - 0.05, z + 0.05), (0.22, 0.18, 0.1), PAINT)
    for dx, dz in ((-0.06, 0.12), (0.06, 0.12), (0.0, 0.22)):
        turret.cylinder(T(x + s * dx, y + 0.05, z + dz), 0.05, 0.24, METAL, axis="Y", segments=8)
        turret.cylinder(T(x + s * dx, y + 0.17, z + dz), 0.035, 0.01, DARK, axis="Y", segments=8)
# Two whip aerials at the back of the roof.
for x in (-0.97, 0.53):
    turret.cylinder(T(x, -1.13, ROOF + 0.04), 0.04, 0.08, METAL, segments=5)
    turret.cylinder(T(x, -1.13, ROOF + 0.85), 0.012, 1.6, METAL, segments=4)
turret_obj = turret.build()

# The gun, its bore on the ring's middle line: the mantlet where it leaves the turret, the tapering shroud,
# the barrel and the muzzle brake.
gun = Part("gun", parent=turret_obj)


def bore(y, r):
    """A station of the gun at hull y, `r` across."""
    return (y - TURRET_PIVOT.y, 0.0, 0.0, r, r)


def housing(y, half, top, bottom, chamfer):
    """A section of the gun's armoured housing at hull y: a box with its corners chamfered."""
    x0, c = TURRET_PIVOT.x, chamfer
    return [T(x0 + sx * w, y, z) for sx in (-1, 1) for w, z in ((half, bottom + c), (half, top - c), (half - c, top), (half - c, bottom))]


# The housing fills the slot from its back wall, flat-topped, and tapers to the sleeve; the coaxial
# machine gun rides on its upper left.
BORE_Z = TURRET_PIVOT.z
convex(gun, housing(0.4, 0.15, 1.06, 0.66, 0.06) + housing(1.2, 0.15, 1.06, 0.69, 0.06) + housing(1.57, 0.12, BORE_Z + 0.12, BORE_Z - 0.12, 0.05), PAINT)
gun.box(T(-0.41, 1.05, 0.96), (0.1, 0.5, 0.14), PAINT)
gun.cylinder(T(-0.41, 1.36, 0.96), 0.025, 0.12, DARK, axis="Y", segments=6)
# The ribbed sleeve where the barrel leaves the housing.
RIBS = 6
gun.loft([bore(1.57 + i * 0.058 + dy, r) for i in range(RIBS) for dy, r in ((0.0, 0.09), (0.008, 0.106), (0.048, 0.106), (0.056, 0.09))], METAL, segments=8)
# The barrel, a collar, the slimmer muzzle sleeve and the flash cone flaring out to the muzzle.
MUZZLE = TURRET_PIVOT.y + BARREL_LENGTH
gun.loft([bore(1.9, 0.057), bore(3.11, 0.057)], METAL, segments=12, smooth=True)
gun.loft([bore(3.11, 0.064), bore(3.15, 0.064)], METAL, segments=12, smooth=True)
gun.loft([bore(3.15, 0.046), bore(3.31, 0.046)], METAL, segments=12, smooth=True)
gun.loft([bore(3.31, 0.036), bore(MUZZLE, 0.085)], METAL, segments=12, smooth=True)
gun.cylinder(T(TURRET_PIVOT.x, MUZZLE + 0.001, BORE_Z), 0.072, 0.004, DARK, axis="Y", segments=12)
gun_obj = gun.build()

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *track_objects, turret_obj, gun_obj, *wheel_objects]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("body tris:", sum(len(p.vertices) - 2 for o in (hull_obj, turret_obj, gun_obj) for p in o.data.polygons))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 6.55, RIDE)
