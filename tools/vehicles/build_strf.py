"""
Builds the Strf 90 (a tracked infantry fighting vehicle, the Swedish CV90 with its 40 mm gun) and
exports it to client/public/models/strf.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_strf.py -- \
        [--out client/public/models/strf.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (bolts, seams, hinges, rounded edges, ambient occlusion and roughness) is baked beside it into
strf.normal.ktx2 and strf.surface.ktx2 (`surface.py`), which takes about a minute; `--plain` leaves
that out, for a quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural, a couple of thousand triangles of body.

Its shape is measured off a detailed model, "Stridsfordon 9040C (War Thunder)" by KojfDiscord,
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
    beneath it on the right and a slab of armour on either corner; a roof that climbs gently to the back;
    side armour the full length, with skirts under it over the tracks' top run; seven road wheels a side
    with the sprocket at the front; a two-man turret of flat armour, tall on its left and drawn out to a
    low wedge on its right, sitting a little left of the middle with its 40 mm gun on its left, the gun's
    housing lying in a slot cut down through the turret's front and its barrel ending in a flash cone; and
    the troops' door in the rear between a ladder and stowage bins. Its roof machine gun is left out, as
    nobody can man one in the game.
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
  * Only what is seen from its edge or casts a shadow is a solid. A change of colour on a flat wall (a grille,
    a pane, a lamp, a shovel) is a `sheet` just off it, with nothing behind; and hinges, bolts, louvres, seams,
    lids and the sleeve's ribs are in the baked surface alone (`detail`).
  * Materials: `paint` is given its camouflage per vehicle at runtime, the gun's barrel too; `dark` (tracks, tyres, glass, grilles, the
    sleeve), `metal` (flash cone, fittings), `steel` (lamps), `wheel` (the running gear), `red` (the lamps and
    reflectors) and `wood` (the shovels' shafts) keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import surface
from common import MATERIALS, Part, Shell, arg, argv, convex, export, fit_sprocket, material, track, track_loops, track_points, tracked_preview, tracked_wheels
from surface import Wall, box_of, rounded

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
    # What the Quest paints it, which has no camouflage: its four colours' mean.
    material("paint", (0.127, 0.13, 0.09)),
    material("dark", (0.05, 0.05, 0.048)),
    material("metal", (0.1, 0.1, 0.09)),
    material("steel", (0.6, 0.6, 0.56)),
    # The running gear is plain olive, never camouflaged.
    material("wheel", (0.13, 0.135, 0.09)),
    material("red", (0.55, 0.05, 0.02)),
    material("wood", (0.3, 0.15, 0.06)),
]
PAINT, DARK, METAL, STEEL, WHEEL, RED, WOOD = range(7)


def on_top(x, y, lift=0.0):
    """The point of the hull's top at (x, y), `lift` higher."""
    return (x, y, top_z(y) + lift)


def raised(foot, top, high):
    """The corners of a flat piece standing on the hull's top: its outline (x, y) at its foot, sunk a little into it,
    and at its top, `high` metres up."""
    return [on_top(x, y, -0.02) for x, y in foot] + [on_top(x, y, high) for x, y in top]


def ringed(x, y, *levels, sides):
    """The corners of a many-sided drum round (x, y), by its radius at each height."""
    return [(x + radius * math.sin(a), y + radius * math.cos(a), z) for radius, z in levels for a in (2 * math.pi * k / sides for k in range(sides))]


def tube(part, a, b, radius, mat, segments=8):
    """A round tube from `a` to `b`, shaded round."""
    a, b = Vector(a), Vector(b)
    frame = (b - a).to_track_quat("Z", "Y")
    rings = [[part.bm.verts.new(end + frame @ Vector((radius * math.cos(t), radius * math.sin(t), 0.0))) for t in (2 * math.pi * k / segments for k in range(segments))] for end in (a, b)]
    faces = [part.bm.faces.new(rings[0][::-1]), part.bm.faces.new(rings[1])]
    for k in range(segments):
        face = part.bm.faces.new((rings[0][k], rings[0][(k + 1) % segments], rings[1][(k + 1) % segments], rings[1][k]))
        face.smooth = True
        faces.append(face)
    for face in faces:
        face.material_index = mat


def sheet(sheets, wall, outline, out, mat):
    """Adds to `sheets` a flat face `out` metres off `wall` (a `Wall`), seen from outside alone, `outline` its corners on it."""
    normal = wall.facing(*outline[0])
    corners = [wall.spot(*p) + normal * out for p in outline]
    if (corners[1] - corners[0]).cross(corners[2] - corners[1]).dot(normal) < 0:
        corners.reverse()
    sheets.append((corners, mat))


def disc(u, h, radius, sides=10):
    """A round outline."""
    return [(u + radius * math.cos(2 * math.pi * k / sides), h + radius * math.sin(2 * math.pi * k / sides)) for k in range(sides)]


def shovel(sheets, wall, u, h, turn, size=1.0):
    """A shovel lying flat on `wall`, its grip at (u, h) and its shaft along `turn` (radians)."""
    along, across = (math.cos(turn), math.sin(turn)), (-math.sin(turn), math.cos(turn))
    at = lambda a, c: (u + size * (a * along[0] + c * across[0]), h + size * (a * along[1] + c * across[1]))
    sheet(sheets, wall, [at(0.0, -0.05), at(0.07, -0.02), at(0.07, 0.02), at(0.0, 0.05)], 0.02, DARK)
    sheet(sheets, wall, [at(0.07, -0.016), at(0.48, -0.016), at(0.48, 0.016), at(0.07, 0.016)], 0.02, WOOD)
    sheet(sheets, wall, [at(0.48, -0.025), at(0.54, -0.085), at(0.72, -0.08), at(0.77, 0.0), at(0.72, 0.08), at(0.54, 0.085), at(0.48, 0.025)], 0.02, DARK)


def finish(part, sheets, origin=(0.0, 0.0, 0.0)):
    """Builds `part`, whose origin is at `origin` in the hull's frame, with its flat `sheets`."""
    obj = part.build()
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    for corners, mat in sheets:
        bm.faces.new([bm.verts.new(c - Vector(origin)) for c in corners]).material_index = mat
    bm.to_mesh(obj.data)
    bm.free()
    return obj


# --------------------------------------------------------------------------------------------------
# The hull's flat sides, for the sheets on them and the detail (`detail`): each by (across, up) or, on top,
# (across, forward). `s` is the side, -1 the left and 1 the right.
# --------------------------------------------------------------------------------------------------
MIDDLE, UNDER = (0.0, 0.0, 0.0), (0.0, 0.0, -3.0)
SKIRT_X = 1.67
REAR_HALF = 1.55  # how wide the hull is at its rear plate, either side
CORNER_Y = 3.2  # how far forward its cut-back front corners reach
BIN_OUT = 0.08  # how far the bins at the rear stand out
DOOR_OUT = 0.045  # and the door
BEAK_SLOPE = (NOSE_Z - BEAK[1]) / (BEAK[0] - NOSE_Y)
LOW_SLOPE = (BEAK[2] - LOWER_FRONT[1]) / (BEAK[0] - LOWER_FRONT[0])


def top_wall(lift=0.0):
    return lambda x, y: on_top(x, y, lift)


def side_wall(s):
    return lambda y, z: (s * HALF_WIDTH, y, z)


def tail_wall(s):
    """The side behind the armour, narrowing to the rear."""
    return lambda y, z: (s * (HALF_WIDTH + (y + 2.2) / (TAIL_Y + 2.2) * (REAR_HALF - HALF_WIDTH)), y, z)


def skirt_wall(s):
    return lambda y, z: (s * SKIRT_X, y, z)


def corner_wall(s):
    """The front beside the beak, where the lamps are."""
    return lambda x, z: (s * x, NOSE_Y + (x - TUB_HALF) / (1.42 - TUB_HALF) * (CORNER_Y - NOSE_Y), z)


def beak_wall(x, y):
    return (x, y, NOSE_Z - (y - NOSE_Y) * BEAK_SLOPE)


def low_wall(x, y):
    """The lower front plate."""
    return (x, y, BEAK[2] - (BEAK[0] - y) * LOW_SLOPE)


def rear_wall(out=0.0):
    return lambda x, z: (x, TAIL_Y - out, z)


# --------------------------------------------------------------------------------------------------
# Hull: one solid, joined of three that meet on the sponsons' underside and the beak's back and of what stands
# on them, so that nothing of it is hidden inside.
# --------------------------------------------------------------------------------------------------
hull, on_hull = Part("hull"), []
# The upper hull, the full width over the tracks, from the sponsons' underside to the glacis and the
# roof. Seen from above its front corners are cut back to the beak, and it narrows behind the side
# armour to the rear plate.
upper = [(HALF_WIDTH, 2.9), (1.42, CORNER_Y), (TUB_HALF, NOSE_Y), (HALF_WIDTH, ROOF_FRONT_Y), (HALF_WIDTH, -2.2), (REAR_HALF, TAIL_Y)]
body = Shell([(s * x, y, z) for s in (-1, 1) for x, y in upper for z in (SPONSON_Z, top_z(y))], PAINT)
# The beak: the glacis breaks down more steeply to a blunt edge ahead of the nose.
body.join([(s * TUB_HALF, y, z) for s in (-1, 1) for y, z in ((NOSE_Y - 0.1, SPONSON_Z), (NOSE_Y - 0.1, NOSE_Z), (NOSE_Y, NOSE_Z), (BEAK[0], BEAK[1]), (BEAK[0], SPONSON_Z - 0.02), (NOSE_Y - 0.1, SPONSON_Z - 0.02))], PAINT)
# The lower hull between the tracks: the lower front plate from under the beak to the belly, and the
# plates leaning in under the rear.
body.join([(s * TUB_HALF, y, z) for s in (-1, 1) for y, z in ((BEAK[0], SPONSON_Z), (BEAK[0], BEAK[2]), LOWER_FRONT, *PROFILE[5:2:-1], (TAIL_Y, SPONSON_Z))], PAINT)

# The glacis: a slab of armour on either corner, its outer edge falling away; the driver's hatch at the front
# left, three periscopes in its sloping front; and the engine's intake on the right, just ahead of the turret.
SLAB = [(0.92, 3.2), (1.36, 3.13), (1.49, 2.95), (1.49, 1.7), (1.34, 1.22), (0.92, 1.36)]
SLAB_FOOT = [(0.9, 3.22), (1.41, 3.18), (1.62, 2.93), (1.62, 1.62), (1.4, 1.14), (0.9, 1.3)]
SLAB_HIGH = 0.05
HATCH = [(-0.86, 1.8), (-0.4, 1.8), (-0.3, 1.62), (-0.3, 1.27), (-0.9, 1.27), (-0.9, 1.7)]
HATCH_FOOT = [(-0.88, 2.0), (-0.42, 2.0), (-0.22, 1.7), (-0.22, 1.22), (-0.9, 1.22), (-0.9, 1.92)]
HATCH_HIGH = 0.08
for s in (-1, 1):
    body.join(raised([(s * x, y) for x, y in SLAB_FOOT], [(s * x, y) for x, y in SLAB], SLAB_HIGH), PAINT)
# Behind the turret, the lid the troops' two roof hatches are in.
LID = ((-0.83, 0.83), (-2.95, -1.78))
body.join(raised(box_of(*LID[0], *LID[1]), box_of(*LID[0], *LID[1], 0.012), 0.035), PAINT)
body.even()
body.join(raised(HATCH_FOOT, HATCH, HATCH_HIGH), PAINT)
TOP = Wall(None, top_wall(), UNDER)
# The sloping front of the hatch, by (across, how far up it).
PERISCOPES = Wall(None, lambda x, t: (x, 2.0 - 0.2 * t, top_z(2.0) + t * (top_z(1.8) + HATCH_HIGH - top_z(2.0))), UNDER)
for x in (-0.8, -0.645, -0.49):
    sheet(on_hull, PERISCOPES, box_of(x - 0.06, x + 0.06, 0.42, 0.9), 0.006, DARK)
INTAKE = [((0.44, 0.82), (1.36, 1.5)), ((0.03, 0.41), (1.36, 1.5))]
for (x0, x1), (y0, y1) in INTAKE:
    sheet(on_hull, TOP, box_of(x0, x1, y0, y1), 0.004, DARK)
# The lamps in the front corners, on a dark ground, over the rubber guards ahead of the tracks.
GUARD = [(3.18, SPONSON_Z), (3.36, SPONSON_Z), (3.42, -0.12), (3.42, -0.27), (3.36, -0.27)]
for s in (-1, 1):
    lamps = Wall(None, corner_wall(s), MIDDLE)
    sheet(on_hull, lamps, box_of(1.0, 1.4, -0.045, 0.085), 0.004, DARK)
    sheet(on_hull, lamps, box_of(1.05, 1.17, -0.02, 0.06), 0.009, STEEL)
    sheet(on_hull, lamps, box_of(1.19, 1.27, -0.035, 0.035), 0.009, RED)
    sheet(on_hull, lamps, disc(1.335, 0.03, 0.04, 8), 0.009, STEEL)
    hull.prism(GUARD, *sorted((s * 0.96, s * 1.54)), DARK)
    # The guard bar over the lamps.
    hull.bar((s * 0.97, 3.31, 0.105), (s * 1.42, 3.24, 0.09), 0.02, 0.02, METAL)
# The plate between two tow points under the beak.
sheet(on_hull, Wall(None, low_wall, (0.0, 0.0, 0.5)), box_of(-0.07, 0.07, 3.45, 3.62), 0.012, STEEL)

# The turret ring, whose top is seen only once the turret has been shot off.
RING_TOP = top_z(TURRET_PIVOT.y) + 0.045
body.join(ringed(TURRET_PIVOT.x, TURRET_PIVOT.y, (1.05, RING_TOP - 0.15), (1.05, RING_TOP), sides=16), METAL)
# The raised box of two grilles behind it on the right.
GRILLE = ((0.93, 1.5), (-3.05, -1.85))
body.join(raised(box_of(*GRILLE[0], *GRILLE[1], -0.02), box_of(*GRILLE[0], *GRILLE[1], 0.02), 0.075), PAINT)
body.into(hull, Vector())
GRILLES = [((0.98, 1.45), (-2.99, -2.48)), ((0.98, 1.45), (-2.42, -1.91))]
GRILLE_TOP = Wall(None, top_wall(0.075), UNDER)
for across, forward in GRILLES:
    sheet(on_hull, GRILLE_TOP, box_of(*across, *forward), 0.004, METAL)

# The rear: the troops' door, down the rear plate and on over the lean of the plate under it, hung on its right
# on two arms, with a shovel strapped across it; and a stowage bin at each corner, the right one's all louvres,
# with a tail lamp at its top.
DOOR_KNEE = PROFILE[3]  # where the rear plate's lean begins
DOOR_LEAN = (PROFILE[4][0] - DOOR_KNEE[0], PROFILE[4][1] - DOOR_KNEE[1])  # down the leaning plate
DOOR = ((-0.3, 0.68), (-0.42, 0.55))


def door(cut, out):
    """The door's corners, those of its outline cut off by `cut` metres, standing `out` proud of the hull."""
    dy, dz = DOOR_LEAN
    long = math.hypot(dy, dz)
    (x0, x1), (low, high) = DOOR
    points = []
    for d in (-0.02, out):
        for x, z in ((x0 + cut, high), (x1 - cut, high), (x0, high - cut), (x1, high - cut), (x0, DOOR_KNEE[1]), (x1, DOOR_KNEE[1])):
            points.append((x, TAIL_Y - d, z - (d / 3 if z == DOOR_KNEE[1] else 0.0)))
        for x, z in ((x0, low + cut), (x1, low + cut), (x0 + cut, low), (x1 - cut, low)):
            t = (z - DOOR_KNEE[1]) / dz
            points.append((x, DOOR_KNEE[0] + dy * t + dz / long * d, z - dy / long * d))
    return points


convex(hull, door(0.09, DOOR_OUT), PAINT)
on_door = Wall(None, rear_wall(DOOR_OUT), MIDDLE)
shovel(on_hull, on_door, -0.13, 0.42, math.radians(-49), 0.72)
for z in (0.36, 0.0):
    hull.bar((0.5, TAIL_Y - 0.075, z), (0.97, TAIL_Y - 0.075, z), 0.05, 0.05, PAINT)
REAR = Wall(None, rear_wall(), MIDDLE)
BINS = Wall(None, rear_wall(BIN_OUT), MIDDLE)
for s in (-1, 1):
    hull.box((s * 1.23, TAIL_Y - BIN_OUT / 2 + 0.01, 0.24), (0.62, BIN_OUT + 0.02, 0.75), PAINT)
    sheet(on_hull, BINS, box_of(*sorted((s * 1.13, s * 1.33)), 0.53, 0.59), 0.004, DARK)
    sheet(on_hull, BINS, box_of(*sorted((s * 1.15, s * 1.31)), 0.54, 0.58), 0.009, RED)
# A shovel along the roof's rear edge.
shovel(on_hull, TOP, -0.62, -3.12, 0.0, 1.1)

track_objects = []
# The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
track_wheels, SPROCKET_TEETH, TRACK_LINKS = fit_sprocket([SPROCKET, *((y, TRACK_Z, WHEEL_RADIUS) for y in ROAD_WHEELS), IDLER], 0, TRACK_THICKNESS, TRACK_PITCH)
SPROCKET = track_wheels[0]
track_outer, track_inner = track_points(*track_loops(track_wheels, TRACK_THICKNESS), ROAD_WHEELS)
for s in (-1, 1):
    track_objects.append(track(f"track_{'L' if s < 0 else 'R'}", track_outer, track_inner, s * TRACK_X, TRACK_WIDTH, DARK, TRACK_LINKS))
    # The skirt over the track's top run, its front edge cut back over the sprocket.
    hull.prism([(3.0, SPONSON_Z), (3.0, -0.22), (2.72, -0.42), (-2.45, -0.42), (-2.62, -0.3), (-2.62, SPONSON_Z)], *sorted((s * 1.6, s * SKIRT_X)), PAINT)
    # The mud flap behind the track.
    hull.box((s * TRACK_X, -3.0, -0.26), (TRACK_WIDTH + 0.06, 0.03, 0.4), DARK)
hull_obj = finish(hull, on_hull)

# --------------------------------------------------------------------------------------------------
# Wheels: a tyre round a plain disc with a hub, and a toothed sprocket (`tracked_wheels`); their rims, bolts
# and the idler's spokes are in the baked surface.
# --------------------------------------------------------------------------------------------------
wheel_objects = tracked_wheels(TRACK_X, TRACK_Z, WHEEL_RADIUS, WHEEL_DEPTH, ROAD_WHEELS, SPROCKET, IDLER, track_outer, TRACK_LINKS, TRACK_THICKNESS, SPROCKET_TEETH, DARK, WHEEL, METAL, small=True)

# --------------------------------------------------------------------------------------------------
# Turret and gun, drawn in the hull's frame and moved onto the ring: `T` turns a hull point into the turret's.
# --------------------------------------------------------------------------------------------------
turret, on_turret = Part("turret", location=TURRET_PIVOT), []


def T(x, y, z):
    return (x - TURRET_PIVOT.x, y - TURRET_PIVOT.y, z - TURRET_PIVOT.z)


ROOF = 1.2
FALL = 0.3  # how steeply the roof falls to the front, ahead of its flat
FLAT_TO = 0.05  # how far forward it is flat
roof_z = lambda y: ROOF - max(y - FLAT_TO, 0.0) * FALL
SLOT = (-0.47, -0.05)  # the walls of the slot the gun lies in, x
SLOT_BACK = 0.5  # its back wall, y
# Its armour, plate by plate as the corners they meet in. The tall left side leans in from a crease at a
# third of its height, and its front slopes up in two steps from a blunt nose.
LEFT = [
    (SLOT[0], 0.97, 0.55), (-1.03, 0.96, 0.55), (-1.53, 0.17, 0.57), (-1.52, -0.67, 0.59), (-1.17, -1.32, 0.61), (SLOT[0], -1.32, 0.61),
    (SLOT[0], 1.16, 0.66), (SLOT[0], 1.16, 0.72), (-1.18, 1.06, 0.64), (-1.18, 1.06, 0.77), (-1.57, 0.43, 0.65), (-1.57, -0.54, 0.69), (-1.52, 0.52, 0.88), (-1.52, -0.22, 0.89),
    (SLOT[0], 0.65, roof_z(0.65)), (-1.05, 0.65, roof_z(0.65)), (SLOT[0], FLAT_TO, ROOF), (-1.32, FLAT_TO, ROOF), (-1.32, -0.56, ROOF), (-1.11, -1.22, ROOF), (SLOT[0], -1.22, ROOF),
]
# The block behind the gun, under the roof.
CORE = [(x, y, z) for x in (-0.7, 0.64) for y, z in ((-1.25, 0.6), (SLOT_BACK, 0.56), (SLOT_BACK, roof_z(SLOT_BACK)), (FLAT_TO, ROOF), (-1.25, ROOF))]
# The front on the gun's right, its outer edge drawn out into the wedge.
FRONT = [
    (SLOT[1], 1.32, 0.81), (SLOT[1], 1.32, 0.68), (SLOT[1], 1.1, 0.55), (0.6, 1.1, 0.55), (0.71, 1.31, 0.67), (0.71, 1.31, 0.81), (0.84, 1.31, 0.74),
    (1.37, 0.4, 0.77), (1.06, 0.31, 0.57), (1.03, 0.31, 0.97), (0.61, 0.37, 1.17), (0.47, 0.83, 1.1), (SLOT[1], 0.83, 1.1), (SLOT[1], 0.2, 1.17), (0.6, 0.2, 1.17), (SLOT[1], 0.2, 0.56), (0.9, 0.2, 0.57),
]
# The wedge down the right side, a step under the roof.
WEDGE = [
    (1.37, 0.4, 0.77), (1.37, -0.1, 0.78), (1.06, 0.31, 0.57), (1.06, -0.79, 0.6), (0.76, -1.33, 0.61), (0.97, -0.79, 1.04), (0.7, -1.24, 1.05), (0.97, -0.32, 1.03), (1.03, 0.31, 0.97),
    (0.5, 0.31, 1.0), (0.5, -1.24, 1.05), (0.5, -1.33, 0.61), (0.5, 0.31, 0.57),
]
# The bins across the back.
BACK = [
    (-1.12, -1.36, 0.62), (-0.61, -1.6, 0.65), (0.21, -1.6, 0.65), (0.72, -1.36, 0.62), (-1.06, -1.28, ROOF), (-0.6, -1.51, 1.17), (0.21, -1.51, 1.17), (0.65, -1.28, ROOF),
    (-1.06, -1.18, ROOF), (0.65, -1.18, ROOF), (-1.12, -1.18, 0.62), (0.72, -1.18, 0.62),
]
# A low chin under the gun closes the slot's floor.
CHIN = [(x, y, z) for x in (-0.6, 0.1) for y, z in ((0.3, 0.555), (1.02, 0.555), (1.06, 0.6), (0.3, 0.6))]
armour = Shell(LEFT, PAINT)
for plates in (CORE, FRONT, WEDGE, BACK, CHIN):
    armour.join(plates, PAINT)
# The commander's cupola on the left, a low drum with panes round it under its lid. The gunner's flat hatch on
# the right is in the baked surface, with his sight's head in front of it.
CUPOLA, SIDES = (-0.73, -0.47), 10
armour.join(ringed(*CUPOLA, (0.39, ROOF - 0.01), (0.35, ROOF + 0.12), sides=SIDES), PAINT)
armour.join(ringed(*CUPOLA, (0.33, ROOF + 0.11), (0.29, ROOF + 0.17), sides=SIDES), PAINT)
for k in range(SIDES):
    corners = [Vector((CUPOLA[0] + radius * math.sin(a), CUPOLA[1] + radius * math.cos(a), z)) for radius, z, by in ((0.378, 1.23, -0.13), (0.378, 1.23, 0.13), (0.36, 1.298, 0.13), (0.36, 1.298, -0.13)) for a in ((k + 0.5) * 2 * math.pi / SIDES + by,)]
    middle = Vector((*CUPOLA, 1.2))
    if (corners[1] - corners[0]).cross(corners[2] - corners[1]).dot(corners[0] - middle) < 0:
        corners.reverse()
    on_turret.append((corners, DARK))
# The sight's head tapers to its top, its front leaning back with the window in it, under a hood.
SIGHT_TOP = 1.54
armour.join([(x, y, ROOF - 0.05) for x in (0.05, 0.55) for y in (-0.24, 0.2)] + [(x, y, SIGHT_TOP) for x in (0.1, 0.5) for y in (-0.2, 0.08)], PAINT)
armour.into(turret, TURRET_PIVOT)
SIGHT_FRONT = Wall(None, lambda x, z: (x, 0.2 - (z - ROOF + 0.05) * 0.12 / (SIGHT_TOP - ROOF + 0.05), z), (0.3, -1.0, 1.3))
sheet(on_turret, SIGHT_FRONT, box_of(0.16, 0.44, 1.29, 1.49), 0.006, DARK)
turret.box(T(0.3, 0.07, SIGHT_TOP + 0.01), (0.44, 0.16, 0.025), PAINT)
# The smoke dischargers, two tubes a side on the shoulders, looking forward, out and up.
AIM = Vector((0.72, 0.52, 0.42)).normalized()
for s, places in ((1, ((1.0, 0.02, 1.02), (1.05, -0.2, 1.05))), (-1, ((-1.33, 0.3, 1.0), (-1.38, 0.1, 1.05)))):
    aim = Vector((s * AIM.x, AIM.y, AIM.z))
    for at in places:
        at = Vector(at)
        tube(turret, T(*at), T(*(at + aim * 0.3)), 0.052, METAL)
        end, turn = at + aim * 0.302, aim.to_track_quat("Z", "Y")
        on_turret.append(([end + turn @ Vector((0.036 * math.cos(a), 0.036 * math.sin(a), 0.0)) for a in (2 * math.pi * k / 6 for k in range(6))], DARK))
# Two whip aerials at the back of the roof.
for x in (-0.97, 0.53):
    turret.cylinder(T(x, -1.13, ROOF + 0.05), 0.05, 0.12, METAL, segments=6, radius2=0.025)
    turret.cylinder(T(x, -1.13, ROOF + 0.85), 0.01, 1.6, METAL, segments=3)
MID_TURRET = (-0.2, -0.2, 0.85)


def plate(*corners):
    """A `Wall` for one flat plate of the turret, by (from its first corner to its second, 0 to 1; from those to its last two, 0 to 1)."""
    a, b, c, d = (Vector(p) for p in corners)
    return Wall(None, lambda u, v: a.lerp(b, u).lerp(d.lerp(c, u), v), MID_TURRET)


# What is strapped to the flanks behind.
FLANKS = [plate((-1.17, -1.32, 0.61), (-1.52, -0.67, 0.59), (-1.33, -0.75, 1.15), (-1.11, -1.22, ROOF)), plate((0.76, -1.33, 0.61), (1.06, -0.79, 0.6), (0.97, -0.79, 1.04), (0.7, -1.24, 1.05))]
turret_obj = finish(turret, on_turret, TURRET_PIVOT)

# The gun, its bore on the ring's middle line: the housing where it leaves the turret, the ribbed sleeve, the
# barrel and the flash cone.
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
gun.cylinder(T(-0.41, 1.36, 0.96), 0.028, 0.12, DARK, axis="Y", segments=6)
MUZZLE = TURRET_PIVOT.y + BARREL_LENGTH
SLEEVE = (1.56, 1.92, 0.1)  # from, to, and its radius
gun.loft([bore(SLEEVE[0], SLEEVE[2]), bore(SLEEVE[1], SLEEVE[2])], DARK, segments=12, smooth=True)
gun.loft([bore(1.9, 0.058), bore(3.13, 0.056), bore(3.15, 0.046), bore(3.31, 0.04)], PAINT, segments=10, smooth=True)
gun.loft([bore(3.3, 0.038), bore(MUZZLE, 0.085)], METAL, segments=10, smooth=True)
gun.cylinder(T(TURRET_PIVOT.x, MUZZLE + 0.001, BORE_Z), 0.07, 0.004, DARK, axis="Y", segments=10)
gun_obj = gun.build()

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
# Each is looked at by itself: the turret turns and can be shot off, and the gun lifts out of its slot.
for o in (hull_obj, turret_obj, gun_obj):
    surface.drop_unseen(o, [o], set())

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: satin paint, rubber and grilles, the bare
# flash cone and fittings, polished lamps, the running gear's paint, reflectors and varnished wood.
ROUGHNESS = [0.46, 0.75, 0.42, 0.2, 0.5, 0.3, 0.55]


def edged(r, *corners, inset=0.05, pitch=0.3, **shape):
    """A flat plate's bolts, in a row `inset` metres inside each edge of its outline `corners` that is long enough."""
    points = [Vector(p) for p in corners]
    middle = sum(points, Vector()) / len(points)
    normal = sum(((a - middle).cross(b - middle) for a, b in zip(points, points[1:] + points[:1])), Vector()).normalized()
    if normal.dot(middle - Vector(MID_TURRET)) < 0:
        normal.negate()
    # Near enough an equal way in from both edges at every corner.
    points = [p + (middle - p).normalized() * inset * 1.4 for p in points]
    for a, b in zip(points, points[1:] + points[:1]):
        if (b - a).length > 0.2:
            r.bolts(a, b, normal, pitch, **({"radius": 0.016, "high": 0.014} | shape))


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the hull's left side is on its right too, which shows the
    same place (`surface.mirror_faces`)."""

    def on(face, away=MIDDLE):
        return Wall(r, face, away)

    def lid(wall, outline, **shape):
        """A lid shut flush in `wall`: the gap round it, and it standing a little proud."""
        wall.round("seam", outline, width=0.022, deep=0.007)
        wall.plate(outline, high=0.004, edge=0.02, **shape)

    def eye(wall, u, h, wide=0.09):
        """A lifting eye: a short bar on a plate."""
        wall.plate(box_of(u - wide / 2 - 0.012, u + wide / 2 + 0.012, h - 0.024, h + 0.024), high=0.006, edge=0.008)
        wall.rib((u - wide / 2, h), (u + wide / 2, h), width=0.028, high=0.02)

    for s in (-1, 1):
        # The side armour: its panels' joints, eyes along the top and bolts along the foot.
        side, tail, skirt = on(side_wall(s)), on(tail_wall(s)), on(skirt_wall(s))
        for y in (1.71, -0.05, -1.32):
            side.seam((y, SPONSON_Z), (y, top_z(y)), width=0.02, deep=0.007)
        tail.seam((-2.22, SPONSON_Z), (-2.22, 0.6), width=0.02, deep=0.007)
        for y in (2.3, 1.2, 0.5, -0.6, -1.7):
            eye(side, y, top_z(y) - 0.06)
        for a, b in ((2.75, 1.8), (1.6, 0.05), (-0.15, -1.22), (-1.42, -2.1)):
            side.bolts((a, 0.0), (b, 0.0), pitch=0.38, radius=0.018, high=0.014)
        for y, z in ((-2.6, 0.5), (-3.1, 0.5), (-2.6, 0.02), (-3.1, 0.02)):
            tail.bolt(y, z, radius=0.026, high=0.014)
        # The skirt: its joints, slots along the top edge and the hinges it swings up on.
        for y in (1.72, -0.05, -1.32):
            skirt.seam((y, -0.42), (y, SPONSON_Z), width=0.02, deep=0.007)
        for y in (2.4, 1.32, 0.62, 0.02, -0.62, -1.12, -1.75):
            skirt.plate(box_of(y - 0.08, y + 0.08, -0.145, -0.085), high=-0.02, edge=0.014)
        for y in (2.62, 1.58, 0.33, -0.28, -0.96, -1.5, -2.1):
            side.plate(box_of(y - 0.075, y + 0.075, SPONSON_Z, 0.03), high=0.016, edge=0.01)
            skirt.plate(box_of(y - 0.045, y + 0.045, -0.24, -0.07), high=0.02, edge=0.01)
            skirt.rib((y - 0.07, -0.085), (y + 0.07, -0.085), width=0.045, high=0.02)
            for z in (-0.16, -0.21):
                skirt.bolt(y, z, radius=0.016, high=0.03)
        skirt.bolts((2.5, -0.37), (-2.3, -0.37), pitch=0.6, radius=0.015, high=0.012)
        # The slabs on the glacis: a joint across, bolts, eyes, and the rods their outer edges turn on.
        slab = on(lambda x, y: on_top(s * x, y, SLAB_HIGH), UNDER)
        slab.seam((0.92, 2.42), (1.49, 2.42), width=0.02, deep=0.007)
        slab.seam((1.0, 2.86), (1.49, 2.98), width=0.018, deep=0.006)
        for x, y in ((1.0, 3.05), (1.4, 2.8), (1.4, 2.55), (1.0, 2.55), (1.0, 2.3), (1.4, 2.3), (1.4, 1.8), (1.0, 1.5), (1.32, 1.36)):
            slab.bolt(x, y, radius=0.02, high=0.016)
        for x, y in ((1.2, 2.68), (1.2, 1.95), (1.2, 1.55)):
            eye(slab, x, y)
        slab.plate(disc(1.3, 2.94, 0.035), high=-0.02, edge=0.01)
        for y in (2.34, 2.5):
            r.ringed(slab.spot(1.0, y), slab.facing(1.0, y), 0.03, width=0.016, high=0.012)
        fall = on(lambda y, t: (s * (1.62 - 0.13 * t), y, top_z(y) + (SLAB_HIGH + 0.02) * t - 0.02), (0.0, 0.0, -1.0))
        for y0, y1 in ((2.85, 2.5), (2.4, 2.05)):
            fall.rib((y0, 0.6), (y1, 0.6), width=0.04, high=0.022)
            for k in range(4):
                y = y0 + (y1 - y0) * k / 3
                fall.rib((y, 0.35), (y, 0.85), width=0.04, high=0.018)
        # The lamps' frames, and the rubber guard's bolts.
        lamps = on(corner_wall(s))
        lamps.round("rib", box_of(1.0, 1.4, -0.045, 0.085), width=0.02, high=0.012)
        lamps.round("seam", box_of(1.05, 1.17, -0.02, 0.06), width=0.014, deep=0.006)
        lamps.round("rib", box_of(1.185, 1.275, -0.04, 0.04), width=0.014, high=0.006)
        r.ringed(lamps.spot(1.335, 0.03), lamps.facing(1.335, 0.03), 0.04, width=0.016, high=0.01)
        guard = on(lambda x, z: (s * x, 3.42, z))
        guard.bolts((1.02, -0.15), (1.48, -0.15), pitch=0.115, radius=0.014, high=0.014)
        # The mud flaps' bars.
        flap = on(lambda x, z: (s * x, -3.015, z))
        flap.plate(box_of(1.08, 1.58, -0.17, -0.09), high=0.012)
        flap.bolts((1.13, -0.13), (1.53, -0.13), pitch=0.1, radius=0.014, high=0.024)

    # The beak: its bolted plate, and the joints and plates of the front under it.
    beak = on(beak_wall, UNDER)
    beak.plate(box_of(-0.89, 0.89, 3.29, 3.7), high=0.01, edge=0.012)
    for y in (3.33, 3.66):
        beak.bolts((-0.84, y), (0.84, y), pitch=0.14, radius=0.017, high=0.016)
    for x in (-0.84, -0.32, 0.32, 0.84):
        beak.bolts((x, 3.42), (x, 3.58), pitch=0.09, radius=0.017, high=0.016)
    beak.seam((-0.28, 3.4), (0.28, 3.4), width=0.018, deep=0.006)
    beak.seam((-0.28, 3.52), (0.28, 3.52), width=0.018, deep=0.006)
    low = on(low_wall, (0.0, 0.0, 0.5))
    for x in (-0.5, 0.5):
        low.plate(box_of(x - 0.17, x + 0.17, 3.36, 3.64), high=0.012)
        low.seam((x - 0.17, 3.64), (x + 0.17, 3.64), width=0.02, deep=0.01)
    for y in (3.32, 3.67):
        low.bolts((-0.86, y), (0.86, y), pitch=0.2, radius=0.02, high=0.018)
    for x in (-0.86, -0.24, 0.24, 0.86):
        low.bolts((x, 3.4), (x, 3.6), pitch=0.1, radius=0.02, high=0.018)

    # The glacis between the slabs: its joints, the square notches the panels are lifted by, bolts and eyes.
    glacis = on(top_wall(), UNDER)
    for a, b in (((-0.46, 2.65), (0.9, 2.65)), ((-0.46, 2.26), (0.9, 2.26)), ((-0.46, 3.24), (-0.46, 2.02)), ((-0.9, 3.24), (0.9, 3.24)), ((-0.2, 1.62), (0.9, 1.62)), ((-0.46, 2.26), (-0.2, 1.72))):
        glacis.seam(a, b, width=0.02, deep=0.008)
    for x, y in ((-0.42, 2.6), (-0.42, 2.21), (0.6, 3.19), (0.15, 3.19), (-0.31, 3.19)):
        glacis.plate(box_of(x - 0.05, x + 0.05, y - 0.035, y + 0.035), high=-0.024, edge=0.012)
    for x, y in ((0.2, 2.95), (0.2, 2.45), (0.2, 1.95), (0.8, 3.1), (0.8, 2.75), (0.8, 2.35), (0.8, 1.75), (-0.8, 3.1), (-0.8, 2.2), (-0.55, 3.1)):
        glacis.bolt(x, y, radius=0.02, high=0.016)
    for x, y in ((-0.68, 2.5), (-0.68, 2.9), (0.55, 2.1)):
        eye(glacis, x, y)
    for across, forward in INTAKE:
        glacis.round("rib", box_of(*across, *forward), width=0.026, high=0.014)
        glacis.louvres(box_of(*across, *forward, 0.02), pitch=0.035, deep=0.01)
    # The driver's hatch: its lid's rim, its bar and his periscopes' frames.
    hatch = on(top_wall(HATCH_HIGH), UNDER)
    hatch.round("seam", [(-0.84, 1.74), (-0.42, 1.74), (-0.35, 1.6), (-0.35, 1.33), (-0.85, 1.33)], width=0.02, deep=0.006)
    eye(hatch, -0.6, 1.55, 0.14)
    hatch.rib((-0.8, 1.3), (-0.4, 1.3), width=0.036, high=0.02)
    periscopes = on(PERISCOPES.face, UNDER)
    for x in (-0.8, -0.645, -0.49):
        periscopes.round("rib", box_of(x - 0.063, x + 0.063, 0.4, 0.92), width=0.018, high=0.01)

    # The roof beside the turret and behind it: the crew's hatches, with the rods that hold them open.
    for (x0, x1), (y0, y1) in (((1.0, 1.5), (0.68, 1.0)), ((1.0, 1.5), (-0.2, 0.36)), ((1.0, 1.5), (-1.55, -1.1)), ((-1.5, -1.0), (-0.2, 0.36)), ((-1.5, -1.0), (-1.55, -1.1)), ((-1.5, -1.0), (-2.45, -1.9))):
        lid(glacis, rounded(x0, x1, y0, y1, 0.07))
        for y in (y0 + 0.1, y1 - 0.1):
            glacis.rib((x0 + 0.08, y), (x0 + 0.34, y), width=0.03, high=0.02)
    for s in (-1, 1):
        for y in (0.8, 0.1, -0.9, -1.7, -2.5, -3.0):
            eye(glacis, s * 1.6, y, 0.07)
        glacis.seam((s * 1.55, 1.05), (s * 1.55, -2.2), width=0.018, deep=0.005)
    # The troops' two lids: the joint round each, their hinges' rods along the outer edges, a latch, a hinge's strap
    # and a row of bolts on each, and the round hatch between them.
    lids = on(top_wall(0.035), UNDER)
    (_, half), (y0, y1) = LID
    for s in (-1, 1):
        lids.round("seam", box_of(*sorted((s * 0.17, s * (half - 0.03))), y0 + 0.04, y1 - 0.04), width=0.022, deep=0.008)
        lids.rib((s * 0.76, y0 + 0.1), (s * 0.76, y1 - 0.1), width=0.045, high=0.026)
        for y in (y0 + 0.12, (y0 + y1) / 2, y1 - 0.12):
            lids.plate(box_of(s * 0.75 - 0.045, s * 0.75 + 0.045, y - 0.03, y + 0.03), high=0.02, edge=0.01)
        lids.rib((s * 0.5, y0 + 0.08), (s * 0.5, y1 - 0.08), width=0.06, high=0.008)
        lids.plate(box_of(s * 0.5 - 0.05, s * 0.5 + 0.05, y0 + 0.2, y0 + 0.42), high=0.02, edge=0.012)
        lids.bolt(s * 0.5, y0 + 0.31, radius=0.024, high=0.035)
        lids.plate(box_of(s * 0.27 - 0.025, s * 0.27 + 0.025, y1 - 0.6, y1 - 0.12), high=0.012, edge=0.01)
        for y in (y1 - 0.16, y1 - 0.26, y1 - 0.36, y1 - 0.46, y1 - 0.56):
            lids.bolt(s * 0.27, y, radius=0.014, high=0.022)
        lids.bolts((s * 0.64, y0 + 0.08), (s * 0.64, y1 - 0.08), pitch=0.2, radius=0.014, high=0.012)
    r.ringed(lids.spot(0.0, -2.52), lids.facing(0.0, -2.52), 0.14, width=0.024, high=-0.008)
    eye(lids, 0.0, -2.52, 0.12)
    # The two grilles' mesh in their frames.
    grille = on(GRILLE_TOP.face, UNDER)
    for (x0, x1), (g0, g1) in GRILLES:
        grille.round("rib", box_of(x0, x1, g0, g1), width=0.026, high=0.012)
        grille.louvres(box_of(x0, x1, g0, g1, 0.015), pitch=0.034, deep=0.012)
        grille.louvres([(x1 - 0.015, g0 + 0.015), (x1 - 0.015, g1 - 0.015), (x0 + 0.015, g1 - 0.015), (x0 + 0.015, g0 + 0.015)], pitch=0.034, deep=0.012)
    # The tow cable, laid across behind the turret with an eye at either end.
    cable = [(1.38, -1.62), (1.2, -1.7), (0.7, -1.7), (0.2, -1.68), (-0.4, -1.68), (-0.9, -1.72), (-1.3, -1.76), (-1.46, -1.68), (-1.36, -1.6), (-1.1, -1.64), (-0.6, -1.63), (0.0, -1.63), (0.7, -1.65), (1.2, -1.76), (1.38, -1.62)]
    for a, b in zip(cable, cable[1:]):
        glacis.rib(a, b, width=0.034, high=0.02)

    # The rear. The left bin: a lid with two latches and a pressed plate; the right one: louvres all down it.
    bins, rear = on(rear_wall(BIN_OUT)), on(rear_wall())
    lid(bins, box_of(-1.51, -0.95, -0.1, 0.5))
    for x in (-1.4, -1.06):
        bins.latch(x, 0.38, 0.16)
        bins.hinge(x, -0.07, 1)
    bins.plate([(-1.35, 0.3), (-1.35, 0.17), (-1.3, 0.12), (-1.16, 0.12), (-1.11, 0.17), (-1.11, 0.3)], high=0.01)
    bins.round("rib", box_of(0.96, 1.5, -0.1, 0.5), width=0.026, high=0.012)
    bins.louvres(box_of(0.975, 1.485, -0.085, 0.485), pitch=0.042, deep=0.018)
    for s in (-1, 1):
        bins.round("rib", box_of(*sorted((s * 1.13, s * 1.33)), 0.53, 0.59), width=0.02, high=0.014)
        for x in (0.96, 1.5):
            for z in (-0.12, 0.57):
                bins.bolt(s * x, z, radius=0.017, high=0.014)
    # The ladder on the left: three hoops, the lowest over a tread.
    for z in (0.44, 0.24, 0.04):
        for a, b in (((-0.86, z - 0.14), (-0.86, z)), ((-0.86, z), (-0.38, z)), ((-0.38, z), (-0.38, z - 0.14))):
            rear.rib(a, b, width=0.042, high=0.028)
    # The door: a rim round it, a raised panel, a handle, a pressed plate, eyes along its top and its hinges' plates.
    door_face = on(rear_wall(DOOR_OUT))
    (x0, x1), (_, high) = DOOR
    inner = [(x0 + 0.08, high - 0.13), (x0 + 0.13, high - 0.08), (x1 - 0.13, high - 0.08), (x1 - 0.08, high - 0.13), (x1 - 0.08, -0.1), (x0 + 0.08, -0.1)]
    for a, b in zip(inner, inner[1:]):
        door_face.rib(a, b, width=0.04, high=0.012)
        door_face.seam(a, b, width=0.05, deep=0.004)
    for x in (0.0, 0.2, 0.4):
        eye(door_face, x, high - 0.05, 0.06)
    door_face.latch(-0.16, 0.12, 0.2)
    door_face.plate([(0.16, 0.33), (0.16, 0.22), (0.21, 0.17), (0.33, 0.17), (0.38, 0.22), (0.38, 0.33)], high=0.01)
    for z in (0.36, 0.0):
        door_face.plate(box_of(0.44, 0.58, z - 0.055, z + 0.055), high=0.01)
        for x in (0.46, 0.56):
            for by in (-0.04, 0.04):
                door_face.bolt(x, z + by, radius=0.013, high=0.02)

    # The turret. The plates' bolts, then their joints and the handles they are lifted by.
    side_up = lambda y: 0.88 + (0.52 - y) * 0.0135
    edged(r, (SLOT[0], 1.16, 0.72), (-1.18, 1.06, 0.77), (-1.05, 0.65, 1.02), (SLOT[0], 0.65, 1.02), pitch=0.25)
    edged(r, (SLOT[0], 0.65, 1.02), (-1.05, 0.65, 1.02), (-1.32, FLAT_TO, ROOF), (SLOT[0], FLAT_TO, ROOF))
    edged(r, (-1.18, 1.06, 0.77), (-1.52, 0.52, 0.88), (-1.32, FLAT_TO, ROOF), (-1.05, 0.65, 1.02))
    edged(r, (-1.52, 0.52, 0.88), (-1.52, -0.22, side_up(-0.22)), (-1.32, -0.56, ROOF), (-1.32, FLAT_TO, ROOF))
    edged(r, (SLOT[1], 1.32, 0.81), (0.71, 1.31, 0.81), (0.47, 0.83, 1.1), (SLOT[1], 0.83, 1.1), pitch=0.25)
    edged(r, (0.84, 1.31, 0.74), (1.37, 0.4, 0.77), (1.03, 0.31, 0.97), (0.61, 0.37, 1.17), (0.47, 0.83, 1.1), (0.71, 1.31, 0.81))
    edged(r, (1.37, 0.4, 0.77), (1.37, -0.1, 0.78), (0.97, -0.79, 1.04), (0.97, -0.32, 1.03), (1.03, 0.31, 0.97))
    edged(r, (0.6, 1.1, 0.55), (0.84, 1.31, 0.74), (1.37, 0.4, 0.77), (1.06, 0.31, 0.57))
    edged(r, (SLOT[0], 1.16, 0.66), (SLOT[0], 1.16, 0.72), (-1.18, 1.06, 0.77), (-1.18, 1.06, 0.64), inset=0.02)
    fronts = [
        on(lambda x, y: (x, y, 0.72 + (1.16 - y) * 0.3 / 0.51), MID_TURRET),
        on(lambda x, y: (x, y, 0.81 + (1.32 - y) * 0.29 / 0.49), MID_TURRET),
    ]
    fronts[0].seam((-0.98, 1.08), (-0.98, 0.65), width=0.022, deep=0.008)
    fronts[1].seam((0.42, 1.32), (0.42, 0.83), width=0.022, deep=0.008)
    for y in (0.98, 0.78):
        eye(fronts[0], -0.72, y, 0.15)
    for y in (1.18, 0.98):
        eye(fronts[1], 0.18, y, 0.15)
    # What is strapped to the flanks: two racks of tubes.
    for flank in FLANKS:
        strapped = on(flank.face, MID_TURRET)
        for u in (0.3, 0.46, 0.62):
            strapped.rib((u, 0.22), (u, 0.8), width=0.075, high=0.03)
        for v in (0.3, 0.52, 0.72):
            strapped.rib((0.22, v), (0.7, v), width=0.034, high=0.026)
    # The bins across the back: their joints, lids' edges and latches.
    behind = on(lambda x, z: (x, -1.6 + (z - 0.65) * 0.09 / 0.52, z), MID_TURRET)
    for x in (-0.37, -0.03):
        behind.seam((x, 0.65), (x, 1.17), width=0.024, deep=0.01)
    behind.seam((-0.6, 1.09), (0.2, 1.09), width=0.018, deep=0.007)
    behind.latch(-0.2, 0.97, 0.1)
    for x in (-0.28, -0.12):
        behind.plate(box_of(x - 0.05, x + 0.05, 1.03, 1.065), high=0.012)
    for corner, s in ((plate((-1.12, -1.36, 0.62), (-0.61, -1.6, 0.65), (-0.6, -1.51, 1.17), (-1.06, -1.28, ROOF)), -1), (plate((0.21, -1.6, 0.65), (0.72, -1.36, 0.62), (0.65, -1.28, ROOF), (0.21, -1.51, 1.17)), 1)):
        bin_side = on(corner.face, MID_TURRET)
        bin_side.seam((0.0, 0.86), (1.0, 0.86), width=0.018, deep=0.007)
        for u in (0.25, 0.75):
            bin_side.rib((u - 0.08, 0.78), (u + 0.08, 0.78), width=0.034, high=0.02)
    # The roof: the gunner's round hatch and its hinge, the joints, the cover down the middle and an eye at each corner.
    roof = on(lambda x, y: (x, y, ROOF), MID_TURRET)
    at, up = roof.spot(0.34, -0.55), Vector((0, 0, 1))
    r.ringed(at, up, 0.29, width=0.03, high=-0.01)
    r.ringed(at, up, 0.25, width=0.03, high=0.008)
    roof.rib((0.18, -0.86), (0.5, -0.86), width=0.055, high=0.03)
    for x in (0.24, 0.44):
        roof.plate(box_of(x - 0.03, x + 0.03, -0.87, -0.68), high=0.02, edge=0.01)
    eye(roof, 0.34, -0.42, 0.14)
    roof.plate(box_of(-0.28, -0.12, -1.15, -0.1), high=0.016, edge=0.014)
    roof.bolts((-0.2, -1.1), (-0.2, -0.15), pitch=0.19, radius=0.016, high=0.03)
    for a, b in (((-1.08, -1.2), (0.66, -1.2)), ((-0.33, -1.2), (-0.33, 0.02)), ((-0.07, -1.2), (-0.07, 0.02))):
        roof.seam(a, b, width=0.02, deep=0.008)
    for x, y in ((-1.12, -0.95), (-1.2, -0.1), (-0.5, -0.05), (0.5, -1.05), (0.12, -1.05), (-0.5, -1.05)):
        roof.bolt(x, y, radius=0.022, high=0.018)
    cupola = on(lambda x, y: (x, y, ROOF + 0.17), MID_TURRET)
    r.ringed(cupola.spot(*CUPOLA), up, 0.22, width=0.028, high=0.01)
    cupola.rib((CUPOLA[0] - 0.12, CUPOLA[1] - 0.17), (CUPOLA[0] + 0.12, CUPOLA[1] - 0.17), width=0.045, high=0.026)
    eye(cupola, CUPOLA[0], CUPOLA[1] + 0.08, 0.13)
    # The sight's window in its frame.
    sight = on(SIGHT_FRONT.face, (0.3, -1.0, 1.3))
    sight.round("rib", box_of(0.155, 0.445, 1.285, 1.495), width=0.022, high=0.01)

    # The gun: bolts on its housing, the ribs round its sleeve and the collar on its barrel.
    for s in (-1, 1):
        cover = on(lambda y, z: (TURRET_PIVOT.x + s * 0.15, y, z), (TURRET_PIVOT.x, 0.8, BORE_Z))
        cover.bolts((0.62, 0.95), (1.14, 0.95), pitch=0.17, radius=0.015, high=0.012)
        cover.bolts((0.62, 0.77), (1.14, 0.77), pitch=0.17, radius=0.015, high=0.012)
    y, out = r.place[:, 1], np.hypot(r.place[:, 0] - TURRET_PIVOT.x, r.place[:, 2] - BORE_Z)
    sleeve = (y > SLEEVE[0] + 0.01) & (y < SLEEVE[1] - 0.01) & (np.abs(out - SLEEVE[2]) < 0.012)
    r.height[sleeve] += 0.008 * np.cos((y[sleeve] - SLEEVE[0]) / 0.045 * 2 * math.pi)
    for ring in (3.08, 2.0):
        collar = (np.abs(y - ring) < 0.03) & (np.abs(out - 0.057) < 0.012)
        r.height[collar] += 0.008 * (1.0 - surface.step(0.014, 0.024, np.abs(y[collar] - ring)))

    surface.wheel_relief(r, KINDS, WHEEL_DEPTH, bolts=10, size=0.013)


if "--plain" not in argv:
    KINDS, copies = surface.wheel_kinds([o for o in wheel_objects if not o.name.endswith("far")])
    near_hull = [hull_obj, *track_objects, *(o for o in wheel_objects if not o.name.endswith("far"))]
    around = {o.name: near_hull for o in [hull_obj, *KINDS]} | {turret_obj.name: [turret_obj], gun_obj.name: [gun_obj]}
    surface.unwrap(
        [hull_obj, turret_obj, gun_obj, *KINDS],
        around,
        set(),
        # The bins at the rear differ; so does all of the turret and the gun.
        apart=lambda p: p.y < TAIL_Y + 0.01 or p.z > 0.6 or p.y > BEAK[0] + 0.02,
        # The deck is seen from afar, or from over the turret, less often than the sides; the lower front plate, which
        # looks down as the belly does, is met head on.
        coarse=lambda p, normal: 0.25 if abs(p.z - RING_TOP) < 1e-3 else 0.85 if normal.z > 0.9 else 2.8 if normal.z < -0.8 and p.y > 2.7 else 1.0,
    )
    surface.lay_as(copies, KINDS)
    for o in wheel_objects:
        if o.name.endswith("far"):
            surface.lay_flat(o)
    # What shades the hull in the turret's place, whichever way it points.
    disc_over = Part("over")
    disc_over.cylinder((TURRET_PIVOT.x, TURRET_PIVOT.y, 0.9), 1.3, 0.6, PAINT, segments=32)
    over = disc_over.build()
    bpy.context.view_layer.update()
    baked = surface.Bake([([hull_obj], [*near_hull, over]), ([turret_obj], []), ([gun_obj], [])] + [([o], []) for o in KINDS], ROUGHNESS, set(), 1024)
    bpy.data.objects.remove(over)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *track_objects, turret_obj, gun_obj, *wheel_objects]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("body tris:", ", ".join(f"{o.name} {sum(len(p.vertices) - 2 for p in o.data.polygons)}" for o in (hull_obj, turret_obj, gun_obj)))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 6.55, RIDE)
