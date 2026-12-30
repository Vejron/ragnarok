"""
Builds the Strv S, a Swedish turretless tank (the "S-tank", the Stridsvagn 103), and exports it to
client/public/models/strvs.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_strvs.py -- \
        [--out client/public/models/strvs.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (ribs, bolts, seams, hinges, louvres, rounded edges, ambient occlusion and roughness) is baked beside it
into strvs.normal.ktx2 and strvs.surface.ktx2 (`surface.py`), which takes about a minute; `--plain` leaves that
out, for a quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural. Its shape is measured off four pictures of the real one's likeness, whose cameras were
worked out from some forty points seen in more than one of them, scaled so that its road wheels are a metre apart.

Conventions
  * Blender: Z up, the gun points along +Y, the tank's right hand side is +X. The glTF exporter turns
    that into Y up, gun along -Z, which is the game's vehicle frame, so a game point (x, y, z) is Blender (x, -z, y).
  * Origin is the centre of the hull's bounding box (3.4 x 1.4 x 7.04 m), `RIDE` above the ground. Heights here
    are given above the ground, as they were measured, and `at` turns them into the hull's frame.
  * The shape is the real one's: a low wedge whose long glacis is half its length, sides that lean in to the roof,
    bars along them over a skirt of jerrycans, bins on the front corners and two hung on the tail, four big road
    wheels a side with the sprocket at the front, and a commander's cupola on the right. There is no turret: the gun
    is fixed in the hull, lying in a trough down the glacis, and the whole tank turns to aim.
  * `PROFILE` in crates/shared/src/vehicles/strv.rs is what the game drives on and shoots at. The hull is drawn to
    it within a few centimetres, but for its rear deck, which stays level a little further back and so stands a
    hand's breadth higher there, and its tail, which is a little shorter with its bins behind.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the hull
      `track_L`, `track_R`  each side's track, its uv's u round the loop in links: the game scrolls its
                        texture as the side rolls (`track` in common.py)
      `wheel_L_<n>`     the left track's four road wheels (0 to 3, front first), sprocket (4) and idler (5),
                        origin on the axle: the game rolls them about X
      `wheel_R_<n>`     the same on the right
      `wheel_far`       every wheel, plain, for far off (`far_wheels` in common.py)
      `gun`             origin on the trunnion (the game's STRV_GUN_PIVOT); the game pitches it and slides it back in recoil
  * The travel lock on the nose stands open, a post either side of the barrel, as the gun nods between them; and the
    gunner's sight stands where the game's weak spot is, half a metre ahead of the real one's.
  * Only what is seen from its edge or casts a shadow is a solid. A change of colour on a flat wall (a grille, a
    lamp, a window) is a `sheet` just off it, with nothing behind; and the glacis's ribs, hinges, bolts, louvres,
    seams, hoses, lids and the bars along the sides are in the baked surface alone (`detail`).
  * Materials: `paint` is given its camouflage per tank at runtime, the gun's barrel too; `dark` (tracks, tyres,
    grilles, the fording hose), `metal` (fittings, spare links), `steel` (lamps), `wheel` (the running gear) and
    `red` (tail lamps) keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import surface
from common import MATERIALS, Part, Shell, arg, argv, between, convex, disc, export, finish, fit_sprocket, material, ring, sheet, tidy, track, track_loops, track_points, tracked_preview, tracked_wheels
from surface import Wall, box_of, rounded

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/strvs.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with STRV_* in crates/shared/src/vehicles/strv.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.2  # the ground below the origin
GUN_PIVOT = Vector((0.0, 1.0, 0.5))  # game [0, 0.5, -1.0]: +Z in the game is backwards
BARREL_LENGTH = 4.5
HALF_WIDTH = 1.7  # over the bars along its sides: the collider's

# Heights above the ground.
BELLY, SPONSON, ROOF = 0.5, 1.33, 1.93
GLACIS_SLOPE = 0.25  # how much the glacis rises for each metre back
NOSE_Y, NOSE_LIP = 3.48, 1.0  # the nose's edge, and the height of the foot of the lip along it
NOSE_H = ROOF - NOSE_Y * GLACIS_SLOPE
ROOF_HALF, SIDE_HALF, SIDE_H = 0.95, 1.64, 1.674  # the roof's edge, the hull's side, and where the slope between them ends
DECK_Y, TAIL_Y, TAIL_H, TAIL_HALF = -2.3, -3.26, 1.735, 1.13  # where the rear deck starts to fall, and the tail's edge
CORNER = (SIDE_HALF, -2.62, 1.62)  # where the side turns in to the tail
SLOPE = (ROOF - SIDE_H) / (SIDE_HALF - ROOF_HALF)

TRACK_X = 1.36  # centre line of each track
TRACK_WIDTH = 0.62
TRACK_PITCH = 0.16  # how far apart the pins of the Strv S's cast links are, metres
WHEEL_RADIUS = 0.4
WHEEL_DEPTH = 0.42  # how wide a road wheel is, metres
TRACK_THICKNESS = 0.08
TRACK_Z = WHEEL_RADIUS + TRACK_THICKNESS - RIDE  # height of the road wheels' axles
ROAD_WHEELS = (1.5, 0.5, -0.5, -1.5)  # front first: the track's run on the ground is short
# The sprocket drives the track from the front, and the idler is at the back; both sit higher than the road wheels.
SPROCKET = (2.36, 0.88 - RIDE, 0.31)  # y, z, radius
IDLER = (-2.36, 0.92 - RIDE, 0.31)
TUB_HALF = 1.03  # the lower hull's side plates, inside the tracks


def at(x, y, h):
    """A point by its height above the ground, in the hull's frame."""
    return (x, y, h - RIDE)


def plane(a, b, c):
    """The height at (x, y) of the plane through three points."""
    a, b, c = Vector(a), Vector(b), Vector(c)
    n = (b - a).cross(c - a)
    return lambda x, y: a.z - (n.x * (x - a.x) + n.y * (y - a.y)) / n.z


# The planes of the hull's top on its right side, whose left is the same: whichever is lowest is there.
ROOF_CORNER = (ROOF_HALF, DECK_Y, ROOF)
TOPS = [
    lambda x, y: ROOF,
    lambda x, y: ROOF - GLACIS_SLOPE * y,
    lambda x, y: ROOF - SLOPE * (x - ROOF_HALF),
    plane((0.0, *ROOF_CORNER[1:]), ROOF_CORNER, (TAIL_HALF, TAIL_Y, TAIL_H)),
    plane(ROOF_CORNER, (SIDE_HALF, DECK_Y, SIDE_H), CORNER),
    plane(ROOF_CORNER, CORNER, (TAIL_HALF, TAIL_Y, TAIL_H)),
]


def top_h(x, y):
    """The height of the hull's top at (x, y)."""
    return min(of(abs(x), y) for of in TOPS)


def top(lift=0.0):
    return lambda x, y: at(x, y, top_h(x, y) + lift)


# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


MATERIALS[:] = [
    # What the Quest paints it, which has no camouflage: its four colours' mean.
    material("paint", (0.127, 0.13, 0.09)),
    material("dark", (0.04, 0.04, 0.038)),
    material("metal", (0.1, 0.1, 0.09)),
    material("steel", (0.6, 0.6, 0.56)),
    # The running gear is plain olive, never camouflaged.
    material("wheel", (0.13, 0.135, 0.09)),
    material("red", (0.45, 0.03, 0.02)),
]
PAINT, DARK, METAL, STEEL, WHEEL, RED = range(6)

MIDDLE, UNDER = (0.0, 0.0, 0.0), (0.0, 0.0, -3.0)

# --------------------------------------------------------------------------------------------------
# Hull: one solid, joined of its pieces, the same on both sides.
# --------------------------------------------------------------------------------------------------
hull, on_hull = Part("hull"), []
pieces = []


def mirrored(points):
    """`points` given for the right side, and their mirror images."""
    return [at(s * x, y, h) for s in (-1, 1) for x, y, h in points]


def both(points):
    """Adds the convex solid round `points`, given for the right side, and its mirror image."""
    for s in (-1, 1):
        pieces.append([at(s * x, y, h) for x, y, h in points])


def plate(outline, x0, x1):
    """The corners of an upright plate between x0 and x1, `outline` its corners as (y, height)."""
    return [(x, y, h) for x in (x0, x1) for y, h in outline]


# The upper hull over the tracks: the glacis, the roof, the rear deck and the sides that lean in to them.
FOOT_Y = (ROOF - SPONSON) / GLACIS_SLOPE  # where the glacis is down at the sponsons' floor
body = Shell(mirrored([
    (ROOF_HALF, 0.0, ROOF), ROOF_CORNER, (TAIL_HALF, TAIL_Y, TAIL_H), CORNER, (SIDE_HALF, DECK_Y, SIDE_H),
    (SIDE_HALF, (ROOF - SIDE_H) / GLACIS_SLOPE, SIDE_H), (SIDE_HALF, FOOT_Y, SPONSON), (SIDE_HALF, CORNER[1], SPONSON), (TAIL_HALF, TAIL_Y + 0.04, SPONSON),
]), PAINT)
# The lower hull between the tracks, from under the nose to the rear plate, narrower at the belly.
REAR = ((-3.14, SPONSON + 0.03), (-2.96, 0.64))  # the rear plate's top and its foot, y and height
UNDER_NOSE = ((NOSE_Y - 0.02, NOSE_LIP), (2.55, BELLY))
pieces.append(mirrored([(TUB_HALF, NOSE_Y, NOSE_H), (TUB_HALF, *UNDER_NOSE[0]), (0.9, *UNDER_NOSE[1]), (0.9, -2.62, BELLY), (0.92, *REAR[1]), (TUB_HALF, *REAR[0]), (TUB_HALF, 1.0, ROOF - GLACIS_SLOPE)]))
# The nose's plate out over the tracks to either side.
both([(x, y, h) for x in (0.95, SIDE_HALF) for y, h in ((NOSE_Y, NOSE_H), UNDER_NOSE[0], (2.3, ROOF - 2.3 * GLACIS_SLOPE), (2.3, SPONSON - 0.03))])
# The bars along the sides, which are in relief on one long box, and the front corners' plates and skirts.
BARS = ((-1.75, 2.42), (1.34, 1.66))
both(plate([(y, h) for y in BARS[0] for h in BARS[1]], 1.6, HALF_WIDTH))
CORNER_PLATE = [(3.4, 1.02), (3.02, 1.49), (2.4, 1.62), (2.4, 1.05), (3.05, 1.05)]
SKIRT = [(3.05, 1.08), (2.76, 0.93), (1.5, 0.55), (1.5, 1.36), (2.45, 1.36)]
both(plate(CORNER_PLATE, 1.62, HALF_WIDTH))
both(plate(SKIRT, 1.66, HALF_WIDTH))
# The bins on the front corners.
BIN_X, BIN_Y, BIN_TOP = (0.95, 1.5), (1.54, 2.5), 1.65
both(plate([(2.57, 1.24), (BIN_Y[1], BIN_TOP), (BIN_Y[0], BIN_TOP), (1.43, 1.575), (1.43, 1.45), (2.3, 1.24)], *BIN_X))
# The lamps' boxes at the nose's corners, with a ridge along the top.
LAMP_X, LAMP_Y = (1.17, 1.55), (3.16, 3.46)
LAMP_FACE = [(LAMP_X[0], 1.29), (1.36, 1.41), (LAMP_X[1], 1.29)]
both([(x, y, h) for y in LAMP_Y for x, h in (*LAMP_FACE, *((x, ROOF - y * GLACIS_SLOPE - 0.03) for x in LAMP_X))])
# The bins hung on the tail.
TAIL_BIN = [(-3.2, 1.72), (-3.2, 1.42), (-3.87, 1.41), (-3.96, 1.47), (-3.96, 1.62), (-3.87, 1.69)]
TAIL_BIN_X = ((0.22, 1.13), (0.27, 1.04))  # across, at the tail and at its rear
both([(x, y, h) for y, h in TAIL_BIN for x in TAIL_BIN_X[y < -3.5]])
# The cover the gun comes out from under, with the trough ahead of it that it lies in.
TROUGH, TROUGH_FLOOR = 0.17, ((0.98, 1.5), (3.06, ROOF - 3.06 * GLACIS_SLOPE))
pieces.append(mirrored([(0.17, 0.28, 1.86), (0.13, 0.62, 1.885), (0.13, TROUGH_FLOOR[0][0], 1.835), (TROUGH, TROUGH_FLOOR[0][0], 1.6), (0.17, 0.28, 1.7)]))
body.join_all(pieces, PAINT)
body.cut(mirrored([(TROUGH, *p) for p in (*TROUGH_FLOOR, (3.06, 2.2), (0.98, 2.2))]), PAINT)
tidy(body).even()
SOLID = BVHTree.FromPolygons([v.co.copy() for v in body.obj.data.vertices], [tuple(p.vertices) for p in body.obj.data.polygons])
body.into(hull, Vector())


def shut_in(point):
    """Whether `point` is inside the hull's solid."""
    way, crossed = Vector((0.13, 0.17, 0.97)).normalized(), 0
    while (hit := SOLID.ray_cast(point, way))[0] is not None:
        point, crossed = hit[0] + way * 1e-4, crossed + 1
    return crossed % 2 == 1


def solid(points, mat=PAINT):
    """A convex solid on the hull, its corners by their heights above the ground."""
    convex(hull, [at(*p) for p in points], mat)


# --------------------------------------------------------------------------------------------------
# What is on both sides of it
# --------------------------------------------------------------------------------------------------
# The jerrycans that hang under the bars as a skirt over the track's top run.
CANS, CAN_X, CAN_H = [1.52 - 0.35 * k for k in range(9)], 1.87, (0.78, 1.42)  # their middles, how far out and how high
CAN_HALF, CAN_FACE = 0.165, 0.125  # half as wide as one is at its back, and at its face
# The frames that stand off the bars, each with two windows through it.
FRAMES = ((0.08, 0.68), (-2.2, -1.6))
FRAME_X, FRAME_H = (1.715, 1.745), (1.31, 1.7)
for s in (-1, 1):
    for y in CANS:
        # Without its back, which is against the bars.
        lo, hi = ([at(s * x, y + a, h) for x, a in ((HALF_WIDTH, -CAN_HALF), (CAN_X, -CAN_FACE), (CAN_X, CAN_FACE), (HALF_WIDTH, CAN_HALF))] for h in CAN_H)
        for face in (lo[::-1], hi, *([lo[k], lo[k + 1], hi[k + 1], hi[k]] for k in range(3))):
            on_hull.append(([Vector(p) for p in face[::s]], PAINT))
    frame = Wall(None, lambda y, h: at(s * FRAME_X[1], y, h), MIDDLE)
    for y0, y1 in FRAMES:
        solid(plate([(y, h) for y in (y0, y1) for h in FRAME_H], s * FRAME_X[0], s * FRAME_X[1]))
        for a in (0.06, 0.4):
            sheet(on_hull, frame, box_of(y0 + a, y0 + a + 0.14, 1.41, 1.61), 0.004, DARK)
    # The mud flap ahead of the track.
    solid([(s * x, y, h) for x in (1.08, 1.68) for y, h in ((3.0, 1.1), (2.97, 1.1), (2.7, 0.6), (2.73, 0.6))])
    # The lamps in the open face of their box.
    lamps = Wall(None, lambda x, h: at(s * x, LAMP_Y[1], h), MIDDLE)
    sheet(on_hull, lamps, [(1.2, 1.12), (1.2, 1.275), (1.36, 1.375), (1.52, 1.275), (1.52, 1.12)], 0.004, DARK)
    for x in (1.28, 1.44):
        sheet(on_hull, lamps, disc(x, 1.2, 0.055, 6), 0.008, STEEL)
    # The towing eyes on the nose, a ring hanging from each.
    solid([(s * 0.87 + x, y, h) for x in (-0.05, 0.05) for y in (3.44, 3.58) for h in (0.97, 1.07)], METAL)
    solid([(s * 0.87 + x, y, h) for x in (-0.045, 0.045) for y in (3.545, 3.57) for h in (0.82, 0.99)], METAL)
    # The travel lock, open: a post either side of the barrel.
    solid([(s * x, y, h) for x in (0.13, 0.17) for y, h in ((3.1, 1.12), (3.36, 1.05), (3.31, 1.8), (3.22, 1.8))])
    # Spare links on the glacis.
    solid([(s * x, y, ROOF - y * GLACIS_SLOPE + lift) for x in (0.24, 0.77) for y in (2.54, 2.91) for lift in (-0.02, 0.075)], METAL)
    # The tail lamps under their hoods, and the whip aerials.
    hull.cylinder(at(s * 1.12, -2.98, 1.83), 0.08, 0.17, PAINT, axis="Y", segments=8, smooth=True)
    sheet(on_hull, Wall(None, lambda x, h: at(x, -3.065, h), MIDDLE), disc(s * 1.12, 1.83, 0.06, 8), 0.004, RED)
    hull.cylinder(at(s * 0.93, -1.31, ROOF + 0.04), 0.065, 0.1, METAL, segments=6, radius2=0.03)
    hull.cylinder(at(s * 0.93, -1.31, ROOF + 0.5), 0.009, 0.95, METAL, segments=3)
    # The four grilles over the engines.
    deck = Wall(None, top(), UNDER)
    FRONT_GRILLE = [(0.93, -1.87), (0.55, -1.87), (0.34, -2.26), (0.93, -2.26)]
    REAR_GRILLE = [(0.32, -2.63), (0.98, -2.63), (0.98, -3.02), (0.32, -3.02)]
    for grille in (FRONT_GRILLE, REAR_GRILLE):
        sheet(on_hull, deck, [(s * x, y) for x, y in grille], 0.004, DARK)
# The dozer's blade, folded back flat against the plate under the nose.
blade = lambda t, out: (between(*UNDER_NOSE, t)[0] + 0.48 * out, between(*UNDER_NOSE, t)[1] - 0.88 * out)
solid([(x, *blade(t, out)) for x in (-0.95, 0.95) for t in (0.12, 0.95) for out in (-0.01, 0.06)], METAL)
# The hood at the middle of the tail.
hull.cylinder(at(0.02, -2.95, 1.86), 0.075, 0.18, PAINT, axis="Y", segments=8, smooth=True)
sheet(on_hull, Wall(None, lambda x, h: at(x, -3.04, h), MIDDLE), disc(0.02, 1.86, 0.057, 8), 0.004, DARK)

# --------------------------------------------------------------------------------------------------
# What differs from side to side
# --------------------------------------------------------------------------------------------------
def periscope(x, y, ahead, wide, deep, foot, high):
    """A periscope in its hood, its middle at (x, y), looking along `ahead`, with its window: `wide` and `deep`, from
    `foot` to `high` above the ground at its front, its roof sloping back a little."""
    out = Vector((*ahead, 0.0)).normalized()
    along = Vector((-out.y, out.x, 0.0))
    spot = lambda u, d, h: at(x + along.x * u + out.x * d, y + along.y * u + out.y * d, h)
    w, d = wide / 2, deep / 2
    convex(hull, [spot(u, *p) for u in (-w, w) for p in ((-d, foot), (-d, high - 0.03), (d + 0.02, high), (d - 0.02, foot))], PAINT)
    lean = lambda u, h: spot(u, d - 0.02 + 0.04 * (h - foot) / (high - foot), h)
    sheet(on_hull, Wall(None, lean, spot(0.0, -1.0, foot)), box_of(-w + 0.03, w - 0.03, high - 0.15, high - 0.03), 0.004, DARK)


# The commander's cupola on the right: a low drum, its hatch and five periscopes round it.
CUPOLA, DRUM, LID = (0.55, -0.7), 2.03, 2.08
# Its foot is below the roof, for where that starts to slope.
solid(ring(*CUPOLA, 0.58, ROOF - 0.07, 12) + ring(*CUPOLA, 0.44, DRUM, 12))
solid(ring(*CUPOLA, 0.27, DRUM - 0.01, 10) + ring(*CUPOLA, 0.25, LID, 10), DARK)
sheet(on_hull, Wall(None, lambda x, y: at(x, y, LID), UNDER), disc(*CUPOLA, 0.215, 10), 0.004, PAINT)
for k in range(5):
    a = 2 * math.pi * k / 5
    out = (math.sin(a), math.cos(a))
    periscope(CUPOLA[0] + 0.4 * out[0], CUPOLA[1] + 0.4 * out[1], out, 0.4 if k == 0 else 0.27, 0.2, ROOF, 2.17)
# The gunner's sight on the glacis, left of the gun, its window as high as the weak spot the game's periscope slit is:
# both clients lay that where a level round meets the model. And the driver's three round his hatch.
periscope(-0.6, 0.47, (0.0, 1.0), 0.42, 0.28, 1.74, 1.96)
for x, y, ahead in ((-0.89, -0.11, (-0.85, 0.5)), (-0.89, -0.86, (-0.9, -0.4)), (-0.45, -1.09, (0.0, -1.0))):
    periscope(x, y, ahead, 0.28, 0.21, ROOF - 0.04, 2.13)
HATCH, HATCH_TOP = ((-0.74, -0.07), (-0.94, -0.17)), ROOF + 0.05
solid([(x, y, h) for x in HATCH[0] for y in HATCH[1] for h in (ROOF - 0.01, HATCH_TOP)])
# A stowage box behind the cupola, and one on the left of the tail.
solid([(x, y, h) for x in (0.33, 0.82) for y in (-1.71, -1.42) for h in (ROOF - 0.01, 2.01)])
solid([(-1.12, -2.25, 1.92), (-1.16, -2.64, 1.92), (-1.4, -2.57, 1.86), (-1.23, -2.25, 1.9), (-1.1, -2.25, 1.75), (-1.12, -2.66, 1.7), (-1.44, -2.6, 1.6), (-1.27, -2.25, 1.7)])
# The left tail bin is deeper towards the middle.
solid([(-x, y, h) for x in (0.27, 0.67) for y, h in ((-3.3, 1.43), (-3.3, 1.26), (-3.9, 1.26), (-3.935, 1.3), (-3.935, 1.46), (-3.6, 1.46))])
# The two machine guns fixed ahead of the left bin.
for x in (-1.11, -1.31):
    solid([(x + by, y, h) for by in (-0.065, 0.065) for y, h in ((2.52, 1.25), (2.52, 1.53), (2.66, 1.53), (2.74, 1.45), (2.74, 1.2))])
    sheet(on_hull, Wall(None, lambda u, h: at(u, 2.74, h), MIDDLE), disc(x, 1.36, 0.035, 6), 0.004, DARK)

# The exhaust on the left: its box under a mesh, the pipe behind it and the plate that shields them.
MESH = [(-1.49, -0.17, 1.965), (-1.03, -0.03, 1.955), (-1.0, -0.74, 1.965), (-1.32, -0.81, 1.975)]
solid(MESH + [(-1.57, 0.0, 1.66), (-1.0, 0.0, 1.85), (-1.0, -0.76, 1.85), (-1.38, -0.86, 1.66)])
MESH_TOP = plane(*(MESH[k] for k in (0, 1, 2)))
mesh_wall = lambda x, y: at(x, y, MESH_TOP(x, y))
MESH_MIDDLE = tuple(sum(p[k] for p in MESH) / 4 for k in (0, 1))
sheet(on_hull, Wall(None, mesh_wall, UNDER), [between(p[:2], MESH_MIDDLE, 0.09) for p in MESH], 0.004, DARK)
hull.cylinder(at(-1.43, -0.68, 1.86), 0.09, 0.56, PAINT, axis="Y", segments=8, smooth=True)
sheet(on_hull, Wall(None, lambda x, h: at(x, -0.96, h), (0.0, 0.0, 0.0)), disc(-1.43, 1.86, 0.075, 8), 0.004, DARK)
SHIELD = [(0.02, 1.67), (-0.33, 1.97), (-0.98, 1.99), (-1.02, 1.67)]
solid(plate(SHIELD, -1.6, -1.575))
# The turbine's drum on the right, its fording hose bent down over the tail, and the plate outside them.
DRUM_AT, DRUM_Y, DRUM_R = (1.32, 1.79), (-0.62, -2.3), 0.205
hull.loft([(DRUM_Y[0], DRUM_AT[0], DRUM_AT[1] - RIDE, DRUM_R, DRUM_R), (DRUM_Y[1], DRUM_AT[0], DRUM_AT[1] - RIDE, DRUM_R, DRUM_R), (-2.47, 1.34, 1.86 - RIDE, 0.115, 0.115)], PAINT, segments=10, smooth=True)
hull.tube([at(*p) for p in ((1.34, -2.44, 1.86), (1.36, -2.76, 1.93), (1.39, -3.06, 1.83), (1.41, -3.2, 1.6), (1.41, -3.21, 1.31))], 0.1, DARK, sides=6)
FENCE = [(-0.55, 1.67), (-0.6, 1.96), (-2.4, 1.98), (-2.45, 1.67)]
solid(plate(FENCE, 1.6, 1.625))

# The grilles and vents in the glacis and beside it: a slanting one on the left, two on the right.
glacis = Wall(None, top(), UNDER)
LEFT_VENT = [(-1.08, 1.32), (-1.32, 1.22), (-1.32, 0.88), (-1.09, 0.96)]
RIGHT_VENT = box_of(1.02, 1.42, 0.95, 1.27)
SIDE_VENT = [(1.44, -0.24), (1.12, -0.24), (1.12, -0.42), (1.2, -0.53), (1.44, -0.53)]
for vent in (LEFT_VENT, RIGHT_VENT, SIDE_VENT):
    sheet(on_hull, glacis, vent, 0.004, DARK)

track_objects = []
# The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
track_wheels, SPROCKET_TEETH, TRACK_LINKS = fit_sprocket([SPROCKET, *((y, TRACK_Z, WHEEL_RADIUS) for y in ROAD_WHEELS), IDLER], 0, TRACK_THICKNESS, TRACK_PITCH)
SPROCKET = track_wheels[0]
track_outer, track_inner = track_points(*track_loops(track_wheels, TRACK_THICKNESS), ROAD_WHEELS)
for s in (-1, 1):
    track_objects.append(track(f"track_{'L' if s < 0 else 'R'}", track_outer, track_inner, s * TRACK_X, TRACK_WIDTH, DARK, TRACK_LINKS))
hull_obj = finish(hull, on_hull)

# --------------------------------------------------------------------------------------------------
# Wheels: a tyre round a plain disc with a hub, and a toothed sprocket (`tracked_wheels`); their rims and bolts are in
# the baked surface.
# --------------------------------------------------------------------------------------------------
wheel_objects = tracked_wheels(TRACK_X, TRACK_Z, WHEEL_RADIUS, WHEEL_DEPTH, ROAD_WHEELS, SPROCKET, IDLER, track_outer, TRACK_LINKS, TRACK_THICKNESS, SPROCKET_TEETH, DARK, WHEEL, METAL, small=True)

# --------------------------------------------------------------------------------------------------
# The gun: a very long barrel out past the nose, the fume extractor round it over the glacis and the collar behind that,
# origin on the trunnion.
# --------------------------------------------------------------------------------------------------
gun = Part("gun", location=GUN_PIVOT)


def bore(y, r):
    """A station of the gun `y` ahead of the trunnion, `r` round."""
    return (y, 0.0, 0.0, r, r)


SLEEVE, COLLAR, FUME, BRAKE = (-0.32, 1.42), (1.0, 1.05), (1.45, 2.05), 4.27
gun.loft([bore(SLEEVE[0], 0.095), bore(SLEEVE[1], 0.085)], PAINT, segments=10, smooth=True)
gun.loft([bore(COLLAR[0], 0.16), bore(COLLAR[1], 0.16)], PAINT, segments=10, smooth=True)
gun.loft([bore(FUME[0], 0.128), bore(FUME[1], 0.128)], PAINT, segments=10, smooth=True)
gun.loft([bore(FUME[1], 0.078), bore(BRAKE, 0.068)], PAINT, segments=10, smooth=True)
gun.loft([bore(BRAKE, 0.098), bore(BARREL_LENGTH - 0.05, 0.098), bore(BARREL_LENGTH, 0.08)], PAINT, segments=10, smooth=True)
muzzle = []
sheet(muzzle, Wall(None, lambda x, z: GUN_PIVOT + Vector((x, BARREL_LENGTH, z)), MIDDLE), disc(0.0, 0.0, 0.055, 8), 0.003, DARK)
gun_obj = finish(gun, muzzle, GUN_PIVOT)

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
# The feet of what stands on the hull are inside it, where `drop_unseen` would have them see each other.
bm = bmesh.new()
bm.from_mesh(hull_obj.data)
inside = [f for f in bm.faces if all(shut_in(f.calc_center_median().lerp(v.co, 0.97) - f.normal * 2e-3) and shut_in(f.calc_center_median().lerp(v.co, 0.97) + f.normal * 2e-3) for v in f.verts)]
bmesh.ops.delete(bm, geom=inside, context="FACES")
bm.to_mesh(hull_obj.data)
bm.free()
# Each is looked at by itself, as the gun lifts and runs back.
for o in (hull_obj, gun_obj):
    surface.drop_unseen(o, [o], set())

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: worn satin paint, rubber and grilles, bare
# fittings, polished lamps, the running gear's paint and the tail lamps.
ROUGHNESS = [0.5, 0.75, 0.42, 0.2, 0.52, 0.3]
RIBS = 0.165  # how far apart the ribs across the glacis are


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the hull's left side is on its right too, which shows the
    same place (`surface.mirror_faces`)."""

    def on(face, away=MIDDLE):
        return Wall(r, face, away)

    def eye(wall, u, h, wide=0.1):
        """A handle: a short bar on a plate."""
        wall.plate(box_of(u - wide / 2 - 0.012, u + wide / 2 + 0.012, h - 0.024, h + 0.024), high=0.006, edge=0.008)
        wall.rib((u - wide / 2, h), (u + wide / 2, h), width=0.03, high=0.022)

    def clasp(wall, u, h, long=0.1):
        """A latch over a joint at `h`."""
        wall.plate(box_of(u - 0.03, u + 0.03, h - long / 2, h + long / 2), high=0.018, edge=0.01)
        wall.rib((u, h - 0.4 * long), (u, h + 0.4 * long), width=0.03, high=0.016)

    up = Vector((0, 0, 1))
    skin = on(top(), UNDER)

    def line(wall, points, width=0.024, high=-0.009, closed=False):
        """A groove along the line through `points` on `wall`, or a ridge with `high` over nought: one piece round its
        corners, where a row of `seam`s would lie over each other, and on over an edge between two planes."""
        points = [*points, points[0]] if closed else points
        steps = [max(1, math.ceil(math.dist(a, b) / 0.04)) for a, b in zip(points, points[1:])]
        spots = np.array([wall.spot(*between(a, b, k / n)) for a, b, n in zip(points, points[1:], steps) for k in range(n)] + [wall.spot(*points[-1])], dtype=np.float32)
        near = np.nonzero(np.all((r.place > spots.min(axis=0) - width) & (r.place < spots.max(axis=0) + width), axis=1))[0]
        near = near[r.facing[near] @ np.array(wall.facing(*points[0]), dtype=np.float32) > 0.8]
        off = np.full(len(near), np.inf, dtype=np.float32)
        for a, b in zip(spots, spots[1:]):
            along = np.clip((r.place[near] - a) @ (b - a) / ((b - a) @ (b - a)), 0.0, 1.0)
            off = np.minimum(off, np.linalg.norm(r.place[near] - a - along[:, None] * (b - a), axis=1))
        r.height[near] += high * (1.0 - surface.step(0.27 * width, 0.7 * width, off))

    # The two ribbed plates on the glacis: the joint round each, a row of bolts down either edge, the ribs across it, the
    # thick bar along its top and the latches that hold it.
    for s, start, first in ((1, 0.06, 0.2), (-1, 0.7, 0.86)):
        inner, outer, foot = s * 0.215, s * 0.875, 2.31
        line(skin, box_of(*sorted((inner, outer)), start - 0.03, foot), 0.024, -0.01, closed=True)
        skin.rib((inner + s * 0.02, start + 0.02), (outer - s * 0.02, start + 0.02), width=0.07, high=0.03)
        for x in (inner + s * 0.045, outer - s * 0.045):
            skin.bolts((x, start + 0.12), (x, foot - 0.06), pitch=RIBS, radius=0.015, high=0.014)
        for k in range(round((2.18 - first) / RIBS) + 1):
            skin.rib((s * 0.32, first + k * RIBS), (s * 0.765, first + k * RIBS), width=0.055, high=0.032)
        for y in (0.6, 1.94):
            skin.plate(box_of(s * 0.19 - 0.035, s * 0.19 + 0.035, y - 0.06, y + 0.06), high=0.02, edge=0.01)
            skin.rib((s * 0.19, y - 0.06), (s * 0.19, y + 0.03), width=0.036, high=0.026)
        # A hose across under the plate's foot, between its two ends.
        skin.rib((s * 0.24, 2.41), (s * 0.84, 2.41), width=0.034, high=0.02)
        for x in (0.24, 0.84):
            skin.plate(box_of(s * x - 0.035, s * x + 0.035, 2.375, 2.445), high=0.024, edge=0.01)
        # The splash board across the nose, which turns back to the hull's side; the plate behind it, and its bolts.
        board = [[(1.1, 3.04), (0.2, 3.04), (0.2, 3.13), (1.15, 3.13)], [(1.1, 3.04), (1.15, 3.13), (1.6, 2.7), (1.5, 2.67)]]
        for strip in board:
            skin.plate([(s * x, y) for x, y in strip], high=0.022, edge=0.012)
        for a, b in (((0.2, 3.02), (1.09, 3.02)), ((1.09, 3.02), (1.48, 2.66))):
            skin.seam((s * a[0], a[1]), (s * b[0], b[1]), width=0.024, deep=0.01)
        line(skin, [(s * x, y) for x, y in ((0.92, 2.98), (1.09, 2.98), (1.34, 2.72), (0.92, 2.7))], 0.018, -0.006, closed=True)
        for x, y in ((0.95, 2.95), (1.06, 2.95), (0.95, 2.74), (1.25, 2.75)):
            skin.bolt(s * x, y, radius=0.016, high=0.016)
        # Spare links: the joints between them, their pins' ends and the horn on each.
        link = on(lambda x, y: at(x, y, top_h(x, y) + 0.075), UNDER)
        for x in (0.417, 0.593):
            link.seam((s * x, 2.54), (s * x, 2.91), width=0.03, deep=0.022)
        link.seam((s * 0.24, 2.725), (s * 0.77, 2.725), width=0.034, deep=0.026)
        for x in (0.33, 0.505, 0.68):
            for y in (2.632, 2.818):
                link.plate(box_of(s * x - 0.045, s * x + 0.045, y - 0.05, y + 0.05), high=0.018, edge=0.014)
                link.rib((s * x - 0.07, y + 0.075), (s * x + 0.07, y + 0.075), width=0.024, high=0.012)
    # The nose's lip: a row of bolts along its edge and the joint behind them.
    skin.bolts((-1.56, 3.42), (1.56, 3.42), pitch=0.142, radius=0.018, high=0.018)
    for s in (-1, 1):
        skin.seam((s * 0.2, 3.27), (s * 1.16, 3.27), width=0.02, deep=0.007)
        for x in (0.3, 0.62):
            skin.plate(box_of(s * x - 0.09, s * x + 0.09, 3.16, 3.24), high=0.012, edge=0.01)

    # The cover over the gun's root, bolted down, and the pointed plate behind it.
    line(skin, [(-0.2, 0.26), (0.0, 0.14), (0.2, 0.26)], 0.02, -0.007, closed=True)
    cover = on(plane_wall((-0.17, 0.28, 1.86), (0.17, 0.28, 1.86), (0.13, 0.62, 1.885)), UNDER)
    for x in (-0.1, 0.1):
        for y in (0.33, 0.45, 0.57):
            cover.bolt(x, y, radius=0.016, high=0.016)
    shelf = on(plane_wall((-0.13, 0.62, 1.885), (0.13, 0.62, 1.885), (0.13, 0.98, 1.835)), UNDER)
    shelf.bolts((-0.09, 0.9), (0.09, 0.9), pitch=0.09, radius=0.016, high=0.016)
    shelf.rib((-0.11, 0.66), (0.11, 0.66), width=0.03, high=0.012)
    trough = on(lambda x, y: at(x, y, between(*TROUGH_FLOOR, (y - 0.98) / 2.08)[1]), UNDER)
    for y in (1.5, 2.0, 2.5):
        trough.rib((-0.15, y), (0.15, y), width=0.05, high=0.016)

    # The joint across the glacis's top, behind the sight.
    skin.seam((-0.86, 0.02), (-0.24, 0.02), width=0.022, deep=0.008)
    # The right of the glacis: a vent in its frame, the long lid behind it, a vent beside the cupola, and a hose.
    lid = [(1.46, -0.08), (1.08, -0.08), (1.0, 0.0), (1.0, 0.86), (1.5, 0.86)]
    line(skin, lid, 0.022, -0.009, closed=True)
    for x, y in ((1.08, 0.12), (1.08, 0.7), (1.42, 0.7), (1.42, 0.15)):
        eye(skin, x, y, 0.07)
    line(skin, box_of(1.0, 1.44, 0.93, 1.29), 0.036, 0.014, closed=True)
    on(top(0.004), UNDER).louvres(RIGHT_VENT, pitch=0.036, deep=0.016)
    for x, y in ((0.97, 0.98), (0.97, 1.24), (1.47, 0.98), (1.47, 1.24)):
        skin.bolt(x, y, radius=0.016, high=0.016)
    side_vent = on(top(0.004), UNDER)
    side_vent.louvres(box_of(1.12, 1.44, -0.53, -0.24), pitch=0.036, deep=0.016)
    line(skin, [(1.46, -0.22), (1.1, -0.22), (1.1, -0.43), (1.19, -0.55), (1.46, -0.55)], 0.032, 0.013, closed=True)
    hose = [(1.48, 0.7), (1.3, 0.73), (1.17, 0.66), (1.05, 0.58), (0.98, 0.62), (0.95, 0.76)]
    line(skin, hose, 0.05, 0.028)
    # The left of it: the slanting vent on its bolted plate, and a stowed box beside the bin.
    frame = [(-0.96, 1.36), (-0.95, 0.98), (-1.03, 0.8), (-1.38, 0.79), (-1.44, 1.1), (-1.38, 1.38)]
    skin.plate(frame, high=0.012, edge=0.01)
    line(skin, frame, 0.02, -0.006, closed=True)
    for x, y in ((-1.0, 1.3), (-0.99, 1.0), (-1.06, 0.84), (-1.36, 0.83), (-1.4, 1.1), (-1.34, 1.34)):
        skin.bolt(x, y, radius=0.016, high=0.028)
    line(skin, LEFT_VENT, 0.036, 0.026, closed=True)
    on(top(0.004), UNDER).louvres(LEFT_VENT, pitch=0.034, deep=0.016)
    # The two studs on their square plate between the plates' tops.
    skin.plate([(0.1, -0.01), (0.2, 0.07), (0.1, 0.15), (0.0, 0.07)], high=0.012, edge=0.01)
    for x in (0.065, 0.135):
        r.ringed(skin.spot(x, 0.07), skin.facing(x, 0.07), 0.026, width=0.018, high=0.016)

    # The driver's hatch: a frame of slats over his folded seat, on two rails.
    hatch, (hx, hy) = on(lambda x, y: at(x, y, HATCH_TOP), UNDER), HATCH
    hatch.plate(box_of(hx[0] + 0.05, hx[1] - 0.05, hy[0] + 0.05, hy[1] - 0.05), high=-0.028, edge=0.016)
    for k in range(6):
        y = hy[0] + 0.12 + k * 0.105
        hatch.rib((hx[0] + 0.07, y), (hx[1] - 0.07, y), width=0.062, high=0.026)
    for x in (hx[0] + 0.15, hx[1] - 0.15):
        hatch.rib((x, hy[0] + 0.08), (x, hy[1] - 0.08), width=0.045, high=0.012)
    # The roof's hatch over the magazine: its lid, the round one in it, its handle and its hinges; and the plates' joints.
    big = rounded(-0.31, 0.31, -2.02, -1.26, 0.06)
    skin.plate(big, high=0.014, edge=0.012)
    line(skin, big, 0.024, -0.012, closed=True)
    r.bolt(skin.spot(0.0, -1.68), up, radius=0.12, high=0.034)
    r.ringed(skin.spot(0.0, -1.68), up, 0.15, width=0.026, high=0.012)
    skin.rib((0.0, -1.86), (0.0, -1.78), width=0.034, high=0.034)
    eye(skin, 0.0, -1.36, 0.17)
    for x in (-0.22, 0.22):
        skin.rib((x - 0.045, -2.04), (x + 0.045, -2.04), width=0.04, high=0.028)
    for a, b in (((-0.92, -1.23), (-0.33, -1.23)), ((0.02, -0.16), (0.02, -1.22)), ((-0.32, -1.24), (-0.94, -1.72)), ((0.33, -1.24), (0.93, -1.24))):
        skin.seam(a, b, width=0.02, deep=0.007)

    # The cupola: the bolts round its drum, the ring its lid turns on, and the lid's hinge and handle.
    drum = Vector(at(*CUPOLA, DRUM))
    r.ringed(drum, up, 0.3, width=0.034, high=-0.014)
    for k in range(10):
        a = 2 * math.pi * (k + 0.5) / 10
        r.bolt(drum + Vector((0.37 * math.sin(a), 0.37 * math.cos(a), 0.0)), up, radius=0.016, high=0.018)
    cap = on(lambda x, y: at(CUPOLA[0] + x, CUPOLA[1] + y, LID + 0.004), UNDER)
    r.ringed(cap.spot(0.0, 0.0), up, 0.15, width=0.03, high=-0.01)
    eye(cap, 0.0, 0.04, 0.13)
    cap.rib((-0.09, -0.17), (0.09, -0.17), width=0.045, high=0.026)
    # The stowage box behind it, its lid's joint, hinges and catch.
    box_lid = on(lambda x, y: at(x, y, 2.01), UNDER)
    line(box_lid, box_of(0.36, 0.79, -1.68, -1.45), 0.02, -0.007, closed=True)
    eye(box_lid, 0.575, -1.565, 0.12)
    box_back = on(lambda x, h: at(x, -1.71, h), (0.57, -1.5, 0.76))
    for x in (0.42, 0.73):
        box_back.rib((x - 0.035, 1.98), (x + 0.035, 1.98), width=0.03, high=0.018)

    # The rear deck: the frames of the four grilles with their louvres and bolts, the joint where it starts to fall, the
    # hinges along it, the two small lids down its middle, and the round caps beside them.
    slats = on(top(0.004), UNDER)
    for s in (-1, 1):
        front, back = [(s * x, y) for x, y in FRONT_GRILLE], [(s * x, y) for x, y in REAR_GRILLE]
        slats.louvres(front, pitch=0.045, deep=0.02)
        slats.louvres(back, pitch=0.045, deep=0.02)
        for outline in (front, back):
            line(skin, outline, 0.044, 0.016, closed=True)
        line(skin, [(s * 0.29, -2.08), (s * 0.29, -3.07), (s * 1.03, -3.07), (s * 1.03, -2.34)], 0.024, -0.01)
        for y in (-2.68, -2.8, -2.97):
            skin.bolt(s * 0.255, y, radius=0.015, high=0.018)
        skin.seam((s * 0.29, -2.335), (s * 1.0, -2.335), width=0.026, deep=0.012)
        for x in (0.42, 0.66, 0.9):
            skin.rib((s * x - 0.035, -2.36), (s * x + 0.035, -2.36), width=0.045, high=0.024)
        r.ringed(skin.spot(s * 0.41, -2.49), skin.facing(s * 0.41, -2.49), 0.055, width=0.024, high=-0.012)
        small = rounded(*sorted((s * 0.105, s * 0.235)), -2.88, -2.56, 0.05)
        skin.plate(small, high=0.012, edge=0.01)
        line(skin, small, 0.02, -0.008, closed=True)
        eye(skin, s * 0.17, -2.8, 0.05)
        skin.rib((s * 0.17 - 0.03, -2.56), (s * 0.17 + 0.03, -2.56), width=0.036, high=0.024)
    # The hose laid from the left aerial over the side, and the bolted plate round the filler's cap there.
    line(skin, [(-0.8, -1.42), (-0.92, -1.68), (-1.05, -1.93), (-1.22, -2.12), (-1.44, -2.24)], 0.05, 0.03)
    oval = [(-1.24 + 0.17 * math.cos(a), -1.62 + 0.26 * math.sin(a)) for a in (2 * math.pi * k / 14 for k in range(14))]
    line(skin, oval, 0.02, -0.007, closed=True)
    for x, y in oval:
        skin.bolt(-1.24 + (x + 1.24) * 0.86, -1.62 + (y + 1.62) * 0.9, radius=0.013, high=0.014)
    r.bolt(skin.spot(-1.24, -1.68), skin.facing(-1.24, -1.68), radius=0.065, high=0.036)
    skin.rib((-1.3, -1.74), (-1.18, -1.74), width=0.034, high=0.026)

    # The exhaust's mesh in its frame, the drum's straps on the right, and the bolts of the plates that shield both.
    mesh = on(mesh_wall, UNDER)
    outline = [between(p[:2], MESH_MIDDLE, 0.09) for p in MESH]
    line(mesh, outline, 0.04, 0.014, closed=True)
    grid = on(lambda x, y: at(x, y, MESH_TOP(x, y) + 0.004), UNDER)
    for turned in (outline, outline[1:] + outline[:1]):
        grid.louvres(turned, pitch=0.045, deep=0.016)
    y, out = r.place[:, 1], np.hypot(r.place[:, 0] - DRUM_AT[0], r.place[:, 2] - (DRUM_AT[1] - RIDE))
    for strap in (-0.72, -1.3, -1.9, -2.24):
        band = (np.abs(y - strap) < 0.04) & (np.abs(out - DRUM_R) < 0.02)
        r.height[band] += 0.014 * (1.0 - surface.step(0.018, 0.034, np.abs(y[band] - strap)))
    shield, fence = on(lambda y, h: at(-1.6, y, h)), on(lambda y, h: at(1.625, y, h))
    shield.bolts((-0.3, 1.71), (-0.95, 1.71), pitch=0.16, radius=0.016, high=0.018)
    shield.rib((-0.62, 1.7), (-0.62, 1.96), width=0.04, high=0.012)
    fence.bolts((-0.65, 1.71), (-2.35, 1.71), pitch=0.21, radius=0.016, high=0.018)
    for y0 in (-1.1, -1.75):
        fence.seam((y0, 1.67), (y0, 1.97), width=0.022, deep=0.009)

    for s in (-1, 1):
        # The bars along the side, clamped at intervals, and the bolts of the frames that stand off them.
        side = on(lambda y, h: at(s * HALF_WIDTH, y, h))
        for h in (1.385, 1.46, 1.535, 1.61):
            side.rib((BARS[0][0] + 0.02, h), (BARS[0][1] - 0.02, h), width=0.066, high=0.036)
        for y in (2.2, 1.35, -0.45, -1.3):
            side.rib((y, 1.35), (y, 1.65), width=0.05, high=0.03)
        stand = on(lambda y, h: at(s * FRAME_X[1], y, h))
        for y0, y1 in FRAMES:
            for a in (0.06, 0.4):
                line(stand, box_of(y0 + a, y0 + a + 0.14, 1.41, 1.61), 0.024, 0.01, closed=True)
            for y in (y0 + 0.03, (y0 + y1) / 2, y1 - 0.03):
                stand.bolt(y, 1.35, radius=0.015, high=0.018)
        # The cans: a pressed panel with a cross on each, its lid's edge, its cap and the strap it hangs by.
        can = on(lambda y, h: at(s * CAN_X, y, h))
        low, high = CAN_H
        for y in CANS:
            line(can, box_of(y - 0.085, y + 0.085, low + 0.05, high - 0.17), 0.03, 0.012, closed=True)
            for a, b in ((-1, 1), (1, -1)):
                can.rib((y + a * 0.075, low + 0.065), (y + b * 0.075, high - 0.185), width=0.03, high=0.01)
            can.seam((y - CAN_FACE, high - 0.155), (y + CAN_FACE, high - 0.155), width=0.022, deep=0.01)
            can.plate(box_of(y - 0.035, y + 0.035, high - 0.14, high - 0.03), high=0.02, edge=0.01)
        # The skirt: the joint of its two plates, a cover, and bolts along its edges; and the front corner's plate.
        skirt = on(lambda y, h: at(s * HALF_WIDTH, y, h))
        skirt.seam((2.02, 0.7), (2.02, 1.33), width=0.024, deep=0.01)
        skirt.bolts((2.62, 0.935), (1.72, 0.665), pitch=0.19, radius=0.016, high=0.014)
        skirt.bolts((1.78, 1.28), (2.5, 1.28), pitch=0.18, radius=0.016, high=0.014)
        line(skirt, rounded(2.2, 2.48, 1.02, 1.22, 0.05), 0.02, -0.007, closed=True)
        eye(skirt, 2.34, 1.12, 0.11)
        skirt.seam((2.42, 1.36), (2.98, 1.12), width=0.022, deep=0.009)
        skirt.bolts((2.5, 1.55), (2.98, 1.45), pitch=0.16, radius=0.016, high=0.014)
        # The front bin: its lid's joint, clasps along the front, hinges at the back and a handle.
        bin_lid, bin_front = on(lambda x, y: at(s * x, y, BIN_TOP), UNDER), on(lambda x, h: at(s * x, 2.5 + (1.65 - h) * 0.07 / 0.41, h), (0.0, 1.5, 0.2))
        line(bin_lid, box_of(0.98, 1.47, 1.58, 2.46), 0.022, -0.008, closed=True)
        eye(bin_lid, 1.22, 2.3, 0.14)
        bin_lid.rib((1.0, 2.0), (1.45, 2.0), width=0.04, high=0.01)
        bin_front.seam((0.95, 1.58), (1.5, 1.58), width=0.022, deep=0.009)
        for x in (1.05, 1.4):
            clasp(bin_front, x, 1.58)
            bin_lid.rib((x - 0.05, 1.6), (x + 0.05, 1.6), width=0.04, high=0.024)
        inner = on(lambda y, h: at(s * BIN_X[0], y, h), (s * 1.2, 2.0, 0.3))
        inner.seam((1.54, 1.585), (2.5, 1.585), width=0.022, deep=0.008)
        # The lamps' box: its rim, and the bolts down its side.
        lamp = on(lambda x, h: at(s * x, LAMP_Y[1], h))
        line(lamp, [(1.185, 1.11), (1.185, 1.285), (1.36, 1.393), (1.535, 1.285), (1.535, 1.11)], 0.026, 0.01, closed=True)
        # The mud flap's bar.
        flap = on(lambda x, t: at(s * x, *between((3.0, 1.1), (2.73, 0.6), t)))
        flap.plate(box_of(1.1, 1.66, 0.04, 0.16), high=0.014)
        flap.bolts((1.16, 0.1), (1.6, 0.1), pitch=0.11, radius=0.015, high=0.024)
        # The tail's bin: the lid in its top with two catches and two hinges, and the bracket it hangs by.
        tail_top = on(lambda x, y: at(s * x, y, 1.69 + (y + 3.87) * 0.03 / 0.67), UNDER)
        cover = rounded(0.36, 0.95, -3.83, -3.4, 0.07)
        line(tail_top, cover, 0.022, -0.009, closed=True)
        for x in (0.5, 0.8):
            tail_top.plate(box_of(x - 0.03, x + 0.03, -3.48, -3.44), high=0.02, edge=0.01)
            tail_top.rib((x - 0.045, -3.83), (x + 0.045, -3.83), width=0.04, high=0.026)
        for x in (0.4, 0.92):
            tail_top.plate(box_of(x - 0.045, x + 0.045, -3.31, -3.25), high=-0.028, edge=0.012)
        tail_top.rib((0.26, -3.345), (1.06, -3.345), width=0.04, high=0.012)
        tail_back = on(lambda x, h: at(s * x, -3.96, h))
        tail_back.bolts((0.34, 1.5), (0.98, 1.5), pitch=0.16, radius=0.015, high=0.014)

    # The machine guns' covers.
    guns = on(lambda x, y: at(x, y, 1.53), UNDER)
    for x in (-1.11, -1.31):
        r.ringed(guns.spot(x, 2.59), up, 0.032, width=0.02, high=0.014)
    # The rear plate: the two big lids with their clamps, the strips bolted along its foot, and the small lid between.
    rear = on(lambda x, h: at(x, between(REAR[1], REAR[0], (h - REAR[1][1]) / (REAR[0][1] - REAR[1][1]))[0], h))
    for x0, x1, h0, h1 in ((-0.86, -0.06, 1.0, 1.28), (0.07, 0.9, 1.12, 1.31)):
        line(rear, rounded(x0, x1, h0, h1, 0.05), 0.024, -0.01, closed=True)
        rear.plate(rounded(x0, x1, h0, h1, 0.05), high=0.01, edge=0.012)
        for x in (x0 + 0.15, x1 - 0.15):
            rear.plate(box_of(x - 0.055, x + 0.055, h0 - 0.05, h0 + 0.045), high=0.03, edge=0.012)
    for x0, x1 in ((-0.76, -0.15), (0.15, 0.76)):
        rear.plate(box_of(x0, x1, 0.71, 0.81), high=0.014, edge=0.01)
        rear.bolts((x0 + 0.05, 0.76), (x1 - 0.05, 0.76), pitch=0.125, radius=0.018, high=0.03)
    line(rear, rounded(-0.11, 0.11, 0.73, 0.93, 0.03), 0.022, -0.009, closed=True)
    rear.seam((-0.93, 0.9), (-0.18, 0.9), width=0.02, deep=0.007)
    tail_edge = on(lambda x, h: at(x, TAIL_Y + 0.04 * (TAIL_H - h) / (TAIL_H - SPONSON), h))
    tail_edge.bolts((-0.16, 1.45), (0.16, 1.45), pitch=0.16, radius=0.018, high=0.016)
    # The dozer's blade and the plate it is folded against.
    nose = on(lambda x, t: at(x, *blade(t, 0.06)), (0.0, 0.0, 0.5))
    for x in (-0.6, 0.0, 0.6):
        nose.rib((x, 0.16), (x, 0.9), width=0.06, high=0.016)

    # The gun: the bands round its sleeve and its barrel, the rims of the extractor, and the bolts of the collar.
    y, out = r.place[:, 1] - GUN_PIVOT.y, np.hypot(r.place[:, 0], r.place[:, 2] - GUN_PIVOT.z)
    for band_at, wide in ((0.6, 0.03), (SLEEVE[1] - 0.06, 0.03), (FUME[0] + 0.03, 0.028), (FUME[1] - 0.03, 0.028), (2.14, 0.04), (2.75, 0.026), (3.6, 0.026), (BRAKE - 0.05, 0.04), (BRAKE + 0.03, 0.028)):
        band = (np.abs(y - band_at) < wide) & (out < 0.14) & (y > 0.1)
        r.height[band] += 0.013 * (1.0 - surface.step(0.5 * wide, 0.8 * wide, np.abs(y[band] - band_at)))
    for k in range(8):
        a = 2 * math.pi * k / 8
        for facing, end in ((1, COLLAR[1]), (-1, COLLAR[0])):
            r.bolt(GUN_PIVOT + Vector((0.125 * math.sin(a), end, 0.125 * math.cos(a))), Vector((0, facing, 0)), radius=0.017, high=0.018)

    surface.wheel_relief(r, KINDS, WHEEL_DEPTH, bolts=8, size=0.016)


def plane_wall(a, b, c):
    """The plane through three points, given by their heights above the ground, by (x, y)."""
    height = plane(a, b, c)
    return lambda x, y: at(x, y, height(x, y))


def seldom_seen(p, normal):
    """How finely a face whose middle is at `p` is laid out: what looks down or in towards the tracks, and the lower
    hull behind the wheels, are glimpsed at most."""
    if normal.z < -0.6 or (abs(p.x) > 1.5 and normal.x * p.x < -0.5) or (abs(p.x) < 1.1 and p.z < SPONSON - RIDE and abs(normal.x) > 0.8):
        return 0.3
    # The cans' sides, which look at the next one's.
    if abs(p.x) > HALF_WIDTH + 0.02 and abs(normal.y) > 0.9:
        return 0.45
    return 1.0


if "--plain" not in argv:
    KINDS, copies = surface.wheel_kinds([o for o in wheel_objects if not o.name.endswith("far")])
    near_hull = [hull_obj, *track_objects, *(o for o in wheel_objects if not o.name.endswith("far"))]
    around = {o.name: near_hull for o in [hull_obj, *KINDS]} | {gun_obj.name: [gun_obj]}
    surface.unwrap(
        [hull_obj, gun_obj, *KINDS],
        around,
        set(),
        # The top differs from side to side; the sides, the tail and the bins do not.
        apart=lambda p: abs(p.x) < 1.6 and p.z > BIN_TOP - RIDE + 0.03 and p.y > TAIL_Y + 0.02,
        coarse=seldom_seen,
    )
    surface.lay_as(copies, KINDS)
    for o in wheel_objects:
        if o.name.endswith("far"):
            surface.lay_flat(o)
    # The gun lies in its trough but for when it is lifted, and shades that.
    baked = surface.Bake([([hull_obj], [*near_hull, gun_obj])] + [([o], []) for o in (gun_obj, *KINDS)], ROUGHNESS, set(), 1024)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *track_objects, gun_obj, *wheel_objects]
print("tris:", sum(len(p.vertices) - 2 for o in everything if not o.name.endswith("far") for p in o.data.polygons))
print("body tris:", ", ".join(f"{o.name} {sum(len(p.vertices) - 2 for p in o.data.polygons)}" for o in (hull_obj, gun_obj)))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 7.04, RIDE)
