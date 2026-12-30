"""
Builds the Pbv 302 (the Swedish amphibious tracked troop carrier of the 1960s) and exports it to
client/public/models/pbv.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_pbv.py -- \
        [--out client/public/models/pbv.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (hatches, hinges, bolts, louvres, rounded edges, ambient occlusion and roughness) is baked beside it
into pbv.normal.ktx2 and pbv.surface.ktx2 (`surface.py`), which takes about a minute; `--plain` leaves that
out, for a quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural, about a thousand triangles of body. Its proportions were measured off pictures of
the vehicle from above, ahead, behind and a front quarter.

Conventions (as build_strf.py)
  * Blender: Z up, the gun points along +Y, the vehicle's right hand side is +X. The glTF exporter turns
    that into Y up, gun along -Z, which is the game's vehicle frame, so a game point (x, y, z) is
    Blender (x, -z, y).
  * Origin is the centre of the hull's bounding box (2.86 x 1.4 x 5.35 m, PBV_HALF_EXTENTS). The ground is
    PBV_RIDE_HEIGHT (1.1 m) below it.
  * The shape is the real one's: a glacis the full width, bowed forward in the middle, from a low nose up to a
    flat roof, with a guard over each track ahead of it; the driver's domed hatch in the middle of the front, the
    gunner's small round turret with its thin 20 mm gun to their left and the commander's cupola to their right,
    the radiator's grilles between them; behind those the roof falls away to a lower deck over each track, rounded
    off at the back corners, with two long hatches folded over the fall; two doors in the upright rear, and five
    plain road wheels a side with the sprocket at the front.
  * `PROFILE` is the hull's side outline the game drives on and shoots at (`PROFILE` in
    crates/shared/src/vehicles/pbv.rs). The hull is drawn to it but at the back, where the plate the doors are in
    stands 0.23 m ahead of the outline's, and the guards behind the tracks reach past it.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the hull
      `track_L`, `track_R`  each side's track, its uv's u round the loop in links: the game scrolls its
                        texture as the side rolls (`track` in common.py)
      `wheel_L_<n>`     the left track's five road wheels (0 to 4, front first), sprocket (5) and idler (6),
                        origin on the axle: the game rolls them about X
      `wheel_R_<n>`     the same on the right
      `wheel_far`       every wheel, plain, for far off (`far_wheels` in common.py)
      `turret`          origin on the turret ring (the game's PBV_TURRET_PIVOT, the middle of the turret's
                        solid); the game yaws it
      `gun`             child of `turret`, origin on the ring too; the game pitches it and slides it back in recoil
  * Only what is seen from its edge or casts a shadow is a solid. A change of colour on a flat wall (a pane, a
    grille, a lamp) is a `sheet` just off it, with nothing behind; and the engine's hatches, hinges, handles,
    louvres, lids and doors are in the baked surface alone (`detail`).
  * Materials: `paint` is given its colour per vehicle at runtime; `dark` (tracks, tyres, glass, the smoke
    dischargers' mouths), `metal` (barrel, grilles, fittings), `steel` (lamps), `wheel` (the running gear) and `red`
    (the lamps and reflectors) keep their colours.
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
from common import MATERIALS, Part, Shell, arg, argv, convex, export, fit_sprocket, material, track, track_loops, track_points, tracked_preview, tracked_wheels
from surface import Wall, box_of

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/pbv.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with PBV_* in crates/shared/src/vehicles/pbv.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.1  # the ground below the origin
TURRET_PIVOT = Vector((-0.8, 0.53, 0.95))  # game [-0.8, 0.95, -0.53]: +Z in the game is backwards
BARREL_LENGTH = 1.65
# The hull's side outline as (y, z): the game's `[z, y]` corners with the nose turned to +Y.
PROFILE = [(2.675, -0.16), (1.76, 0.7), (-2.675, 0.7), (-2.675, -0.35), (-2.4, -0.7), (2.25, -0.7), (2.675, -0.2)]
NOSE_Y, NOSE_Z = 2.675, -0.18
ROOF_Z = PROFILE[1][1]
GLACIS = (ROOF_Z - NOSE_Z) / (NOSE_Y - PROFILE[1][0])  # how far the glacis climbs for each metre back
TAIL_Y = -2.445  # the plate the doors are in
BELLY_Z = -0.7
SIDE = 1.4  # the hull's sides
GUARD = 1.44  # and the edges of the guards over the tracks, a centimetre outside the collider's
GUARD_Z = -0.08  # the guards' top
SLAB_Z = -0.16  # and the underside of the hull over the tracks
SKIRT_Z = -0.4  # how far down their skirts hang
GUARD_Y = 2.49  # how far forward the guards reach
TUB_HALF = 0.97  # the hull between the tracks is this wide either side
STEP = (-0.205, -0.355)  # where the roof falls to the deck over the tracks, y at its top and its foot
DECK_Z = 0.54
FALL = (0.73, 0.97)  # and where it does along either side of the troops' roof, x at its top and its foot
TRACK_X = 1.24  # centre line of each track
TRACK_WIDTH = 0.35
TRACK_PITCH = 0.13  # how far apart the pins of the Pbv's light links are, metres
WHEEL_RADIUS = 0.33
WHEEL_DEPTH = 0.3  # how wide a road wheel is, metres
TRACK_THICKNESS = 0.07
TRACK_Z = WHEEL_RADIUS + TRACK_THICKNESS - RIDE  # height of the road wheels' axles
DOOR = ((0.012, 0.72), (-0.575, 0.585))  # one of the two in the rear: from the middle, and up
DOOR_OUT = 0.035  # how proud of their plate they stand
ROAD_WHEELS = (1.62, 0.88, 0.13, -0.62, -1.36)  # front first
# The sprocket drives the track from the front, and the idler is at the back; both sit higher than the road wheels.
SPROCKET = (2.3, -0.55, 0.24)  # y, z, radius
IDLER = (-2.16, -0.64, 0.23)

# How far back the glacis lies at each distance from the middle, where it bends: it is bowed forward.
BOW = ((0.0, 0.0), (0.3, 0.0), (1.18, 0.262), (SIDE, 0.5))


def bow(x):
    x = abs(x)
    for (x0, back0), (x1, back1) in zip(BOW, BOW[1:]):
        if x <= x1 + 1e-6:
            return back0 + (back1 - back0) * (x - x0) / (x1 - x0)
    return BOW[-1][1]


def glacis_y(x, z):
    """How far forward the glacis is there."""
    return NOSE_Y - bow(x) - (z - NOSE_Z) / GLACIS


# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


MATERIALS[:] = [
    material("paint", (0.1, 0.115, 0.094)),
    material("dark", (0.05, 0.05, 0.048)),
    material("metal", (0.12, 0.128, 0.113)),
    material("steel", (0.6, 0.6, 0.56)),
    material("wheel", (0.118, 0.134, 0.11)),
    material("red", (0.55, 0.05, 0.02)),
]
PAINT, DARK, METAL, STEEL, WHEEL, RED = range(6)


def ringed(x, y, *levels, sides, turn=0.0):
    """The corners of a many-sided drum round (x, y), by its radius at each height."""
    return [(x + radius * math.sin(a), y + radius * math.cos(a), z) for radius, z in levels for a in (turn + 2 * math.pi * k / sides for k in range(sides))]


def block(x, y, turn, wide, deep, low, high, lean=0.0):
    """The corners of a box standing at (x, y), turned by `turn` (radians, to the right from ahead), `wide` across and
    `deep` through, its top set back by `lean`."""
    ahead, right = Vector((math.sin(turn), math.cos(turn), 0.0)), Vector((math.cos(turn), -math.sin(turn), 0.0))
    return [tuple(Vector((x, y, z)) + right * s * wide / 2 + ahead * d) for z, back in ((low, 0.0), (high, lean)) for s in (-1, 1) for d in (deep / 2 - back, -deep / 2)]


def tube(part, a, b, radius, mat, segments=8, ends=True):
    """A round tube from `a` to `b`, shaded round; without `ends` it is open."""
    a, b = Vector(a), Vector(b)
    frame = (b - a).to_track_quat("Z", "Y")
    rings = [[part.bm.verts.new(end + frame @ Vector((radius * math.cos(t), radius * math.sin(t), 0.0))) for t in (2 * math.pi * k / segments for k in range(segments))] for end in (a, b)]
    faces = [part.bm.faces.new(rings[0][::-1]), part.bm.faces.new(rings[1])] if ends else []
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


def pane_wall(x, y, turn, deep, lean=0.0, low=0.0, high=1.0):
    """The front of a `block`, by (across, up)."""
    ahead, right = Vector((math.sin(turn), math.cos(turn), 0.0)), Vector((math.cos(turn), -math.sin(turn), 0.0))
    middle = Vector((x, y, 0.0))
    return Wall(None, lambda u, z: middle + right * u + ahead * (deep / 2 - lean * (z - low) / (high - low)) + Vector((0, 0, z)), tuple(middle - ahead + Vector((0, 0, low))))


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


def glacis_wall(s):
    return lambda x, z: (s * x, glacis_y(x, z), z)


def level_wall(z):
    return lambda x, y: (x, y, z)


def side_wall(s):
    return lambda y, z: (s * SIDE, y, z)


def skirt_wall(s):
    return lambda y, z: (s * GUARD, y, z)


def fall_wall(s):
    """Where the roof falls to the deck, by (how far down it from 0 to 1, forward)."""
    return lambda t, y: (s * (FALL[0] + t * (FALL[1] - FALL[0])), y, ROOF_Z + t * (DECK_Z - ROOF_Z))


def rear_wall(x, z):
    return (x, TAIL_Y, z)


def door_wall(x, z):
    return (x, TAIL_Y - DOOR_OUT, z)


def low_wall(x, z):
    """The plate under the nose."""
    return (x, 2.25 + (z - BELLY_Z) * (NOSE_Y - 2.25) / (NOSE_Z - BELLY_Z), z)


# --------------------------------------------------------------------------------------------------
# Hull: one solid, joined of those that meet on the guards' top and at the step in the roof, so that nothing of it
# is hidden inside.
# --------------------------------------------------------------------------------------------------
hull, on_hull = Part("hull"), []
BENDS = [x for x, _ in BOW[1:]]
# The front, the full width: the bowed glacis, the roof and the step down behind.
body = Shell([(s * x, glacis_y(x, z), z) for s in (-1, 1) for x in BENDS for z in (ROOF_Z, SLAB_Z)] + [(s * SIDE, y, z) for s in (-1, 1) for y, z in ((STEP[0], ROOF_Z), (STEP[1], DECK_Z), (STEP[1], SLAB_Z))], PAINT)
# The deck over the tracks behind it, rounded off at the back corners.
CORNER = [(SIDE, -0.3), (SIDE, -1.6), (1.355, -1.92), (1.22, -2.21), (TUB_HALF, TAIL_Y)]
body.join([(s * x, y, z) for s in (-1, 1) for x, y in CORNER for z in (DECK_Z, SLAB_Z)], PAINT)
# The troops' roof between them, falling away to the deck along either side.
body.join([(s * x, y, z) for s in (-1, 1) for y in (STEP[0], TAIL_Y) for x, z in ((FALL[0], ROOF_Z), (FALL[1], DECK_Z), (TUB_HALF, SLAB_Z))], PAINT)
# The nose and the hull between the tracks: the glacis carried on down to the nose, and the plate back under it.
body.join(
    [(s * x, glacis_y(x, z), z) for s in (-1, 1) for x in (0.3, TUB_HALF) for z in (0.0, NOSE_Z)] + [(s * TUB_HALF, y, z) for s in (-1, 1) for y, z in ((2.25, BELLY_Z), (-2.36, BELLY_Z), (TAIL_Y, -0.6), (TAIL_Y, 0.0))],
    PAINT,
)
# The guards over the tracks, with a blunt front.
body.join([(s * GUARD, y, z) for s in (-1, 1) for y, z in ((2.2, GUARD_Z), (TAIL_Y, GUARD_Z), (TAIL_Y, SLAB_Z), (2.2, SLAB_Z))], PAINT)
for s in (-1, 1):
    body.join([(s * x, y, z) for x in (TUB_HALF + 0.01, GUARD) for y in (-2.4, -2.5) for z in (GUARD_Z, SLAB_Z)], PAINT)
    body.join([(s * x, y, z) for x in (TUB_HALF + 0.01, GUARD) for y, z in ((2.1, GUARD_Z), (GUARD_Y - 0.03, GUARD_Z), (GUARD_Y, GUARD_Z - 0.035), (GUARD_Y, -0.3), (2.42, -0.3), (2.1, SLAB_Z))], PAINT)
    # The final drive's housing, which stands out of the hull under the nose, behind the sprocket; and the door behind.
    body.join([(s * x, y, z) for x in (0.68, TUB_HALF - 0.005) for y, z in ((2.2, -0.25), (2.5, -0.25), (2.555, -0.42), (2.47, -0.66), (2.3, -0.73), (2.1, -0.73))], PAINT)
    body.join([(s * x, y, z) for x in DOOR[0] for z in DOOR[1] for y in (TAIL_Y + 0.02, TAIL_Y - DOOR_OUT)], PAINT)
body.even()

# The turret's ring, whose top is seen only once the turret has been shot off.
RING_TOP = ROOF_Z + 0.03
body.join(ringed(TURRET_PIVOT.x, TURRET_PIVOT.y, (0.53, ROOF_Z - 0.05), (0.53, RING_TOP), sides=14), PAINT)
# The commander's cupola on the right, a shallow cone under a domed lid, and the driver's domed lid.
CUPOLA = (0.83, 0.52)
body.join(ringed(*CUPOLA, (0.565, ROOF_Z - 0.01), (0.46, ROOF_Z + 0.075), sides=14), PAINT)
body.join(ringed(*CUPOLA, (0.32, ROOF_Z), (0.32, ROOF_Z + 0.105), (0.17, ROOF_Z + 0.17), sides=10), PAINT)
DRIVER = (0.0, 1.235)
body.join(ringed(*DRIVER, (0.29, ROOF_Z - 0.05), (0.29, ROOF_Z + 0.04), (0.15, ROOF_Z + 0.1), sides=10), PAINT)
# The radiator's frame between them, which its grilles lie in.
GRILLE = ((-0.26, 0.26), (-0.335, 0.82))
body.join([(x, y, z) for x in GRILLE[0] for y in GRILLE[1] for z in (ROOF_Z - 0.05, ROOF_Z + 0.03)], PAINT)
body.into(hull, Vector())
GRILLES = [((-0.215, 0.215), (0.38, 0.78)), ((-0.215, 0.215), (-0.295, 0.17))]
FRAME = Wall(None, level_wall(ROOF_Z + 0.03), UNDER)
for across, forward in GRILLES:
    sheet(on_hull, FRAME, box_of(*across, *forward), 0.004, METAL)
# The exhaust, a short funnel in the rear one.
tube(hull, (-0.13, 0.08, ROOF_Z + 0.03), (-0.13, 0.08, ROOF_Z + 0.095), 0.07, METAL, ends=False)
sheet(on_hull, Wall(None, level_wall(ROOF_Z + 0.095), UNDER), disc(-0.13, 0.08, 0.07, 8), 0.0, DARK)


def periscope(x, y, turn, wide, low, high):
    """A periscope's box with its pane looking along `turn`."""
    convex(hull, block(x, y, turn, wide, 0.09, low - 0.03, high), PAINT)
    sheet(on_hull, pane_wall(x, y, turn, 0.09), box_of(-wide / 2 + 0.02, wide / 2 - 0.02, high - 0.075, high - 0.014), 0.004, DARK)


for x, y, turn in ((-0.25, 1.485, -0.62), (0.0, 1.595, 0.0), (0.25, 1.485, 0.62)):
    periscope(x, y, turn, 0.23, ROOF_Z, ROOF_Z + 0.1)
for degrees in (0, 58, -58, 130, -145):
    a = math.radians(degrees)
    periscope(CUPOLA[0] + 0.385 * math.sin(a), CUPOLA[1] + 0.385 * math.cos(a), a, 0.21, ROOF_Z + 0.075, ROOF_Z + 0.16)
# The bars the two lids swing over on.
hull.bar((-0.2, 0.885, ROOF_Z + 0.045), (0.2, 0.885, ROOF_Z + 0.045), 0.04, 0.04, PAINT)
hull.bar((CUPOLA[0] - 0.36, CUPOLA[1] - 0.17, ROOF_Z + 0.12), (CUPOLA[0] - 0.06, CUPOLA[1] - 0.42, ROOF_Z + 0.12), 0.04, 0.05, PAINT)
# The splash plates ahead of the driver, a shallow arrowhead across the top of the glacis, and one down either side.
for s in (-1, 1):
    a, b = Vector((s * 0.01, glacis_y(0.0, 0.62), 0.64)), Vector((s * 0.46, 1.61, ROOF_Z + 0.03))
    hull.bar(a, b, 0.022, 0.09, PAINT)
    hull.bar((s * 0.43, 1.5, ROOF_Z + 0.02), (s * 0.43, 1.02, ROOF_Z + 0.02), 0.02, 0.05, PAINT)

# The headlamps, each under a hood of plate that stands off the glacis: its roof, a cheek either side and the lamp.
for s in (-1, 1):
    top = [(0.92, 1.86), (0.92, 1.55), (1.27, 1.4), (1.27, 1.74)]
    convex(hull, [(s * x, y, z) for x, y in top for z in (0.675, 0.695)], PAINT)
    for x, y in ((0.92, 1.86), (1.27, 1.74)):
        foot = 0.36 if x < 1.0 else 0.38
        convex(hull, [(s * (x + d), a, z) for d in (-0.01, 0.01) for a, z in ((y, 0.69), (glacis_y(x, 0.69) - 0.03, 0.69), (glacis_y(x, foot) - 0.02, foot), (y - 0.01, 0.5))], PAINT)
    tube(hull, (s * 1.13, 1.6, 0.585), (s * 1.13, 1.74, 0.585), 0.066, PAINT, segments=10, ends=False)
    sheet(on_hull, Wall(None, lambda x, z: (x, 1.74, z), MIDDLE), disc(s * 1.13, 0.585, 0.066, 10), 0.0, STEEL)
    # A marker lamp at either end of the nose.
    tube(hull, (s * 0.89, 2.44, -0.2), (s * 0.89, 2.56, -0.2), 0.05, METAL, ends=False)
    sheet(on_hull, Wall(None, lambda x, z: (x, 2.56, z), MIDDLE), disc(s * 0.89, -0.2, 0.05, 8), 0.0, STEEL)
    # The red reflectors low on the sides, front and back.
    sheet(on_hull, Wall(None, skirt_wall(s), MIDDLE), box_of(2.3, 2.42, -0.2, -0.11), 0.004, RED)
    sheet(on_hull, Wall(None, side_wall(s), MIDDLE), box_of(-1.56, -1.44, -0.02, 0.07), 0.004, RED)


def shackle(x, y, z, ahead):
    """A towing shackle hanging from its lug, `ahead` (1 or -1) the way it looks."""
    hull.box((x, y, z), (0.08, 0.1, 0.12), PAINT)
    y += 0.03 * ahead
    convex(hull, [(x + u, y + d, z + h) for d in (-0.012, 0.012) for u, h in ((-0.075, -0.03), (0.075, -0.03), (-0.045, -0.17), (0.045, -0.17))], METAL)


for s in (-1, 1):
    shackle(s * 0.44, low_wall(0, -0.4)[1] + 0.03, -0.4, 1)
    shackle(s * 0.43, TAIL_Y - 0.03, -0.63, -1)
# The two whip aerials at the back of the roof.
for x in (-0.63, 0.63):
    hull.cylinder((x, -2.32, ROOF_Z + 0.075), 0.055, 0.15, METAL, segments=5, radius2=0.018)
    hull.cylinder((x, -2.32, ROOF_Z + 1.2), 0.008, 2.15, METAL, segments=3)
# A lamp in either top corner of the rear plate.
for s in (-1, 1):
    sheet(on_hull, Wall(None, lambda x, z: (x, TAIL_Y, z), MIDDLE), disc(s * 0.87, 0.37, 0.055, 10), 0.012, RED)

track_objects = []
# The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
track_wheels, SPROCKET_TEETH, TRACK_LINKS = fit_sprocket([SPROCKET, *((y, TRACK_Z, WHEEL_RADIUS) for y in ROAD_WHEELS), IDLER], 0, TRACK_THICKNESS, TRACK_PITCH)
SPROCKET = track_wheels[0]
track_outer, track_inner = track_points(*track_loops(track_wheels, TRACK_THICKNESS), ROAD_WHEELS)
# The guard behind each track, a plate curving down.
FLAP = [(-2.49, GUARD_Z), (-2.64, -0.115), (-2.75, -0.21), (-2.8, -0.42)]
for s in (-1, 1):
    track_objects.append(track(f"track_{'L' if s < 0 else 'R'}", track_outer, track_inner, s * TRACK_X, TRACK_WIDTH, DARK, TRACK_LINKS))
    # The skirt over the track's top run, cut back at the front.
    hull.prism([(GUARD_Y, -0.13), (GUARD_Y, -0.3), (2.28, SKIRT_Z), (-2.35, SKIRT_Z), (-2.5, -0.3), (-2.5, -0.13)], *sorted((s * (GUARD - 0.02), s * GUARD)), PAINT)
    hull.prism(FLAP + [(y + 0.025, z - 0.015) for y, z in FLAP[::-1]], *sorted((s * (TUB_HALF + 0.01), s * GUARD)), PAINT)
    foot = Wall(None, lambda x, z: (x, -2.75 - (-0.21 - z) * 0.05 / 0.21, z), MIDDLE)
    sheet(on_hull, foot, box_of(*sorted((s * 1.24, s * 1.38)), -0.38, -0.29), 0.006, RED)
hull_obj = finish(hull, on_hull)

# --------------------------------------------------------------------------------------------------
# Wheels: a tyre round a plain disc with a hub, and a toothed sprocket (`tracked_wheels`); their rims and bolts
# are in the baked surface.
# --------------------------------------------------------------------------------------------------
wheel_objects = tracked_wheels(TRACK_X, TRACK_Z, WHEEL_RADIUS, WHEEL_DEPTH, ROAD_WHEELS, SPROCKET, IDLER, track_outer, TRACK_LINKS, TRACK_THICKNESS, SPROCKET_TEETH, DARK, WHEEL, METAL, small=True)
# The sprockets' inner sides are never seen, right against the final drives' housings.
for sprocket in (o for o in wheel_objects if "teeth" in o):
    out = math.copysign(1.0, sprocket.location.x)
    bm = bmesh.new()
    bm.from_mesh(sprocket.data)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.normal.x * out < -0.9], context="FACES")
    bm.to_mesh(sprocket.data)
    bm.free()

# --------------------------------------------------------------------------------------------------
# Turret and gun, drawn round the ring: `T` turns a point by its place from the ring's middle, and its height in the
# hull's frame, into the hull's. The gun lies in a slot down the turret's face, with the sight's tall housing over
# it to the right and the gunner's flat hatch, with its three panes, to the left.
# --------------------------------------------------------------------------------------------------
turret, on_turret = Part("turret", location=TURRET_PIVOT), []


def T(x, y, z):
    return (x + TURRET_PIVOT.x, y + TURRET_PIVOT.y, z)


SHOULDER = 1.02
armour = Shell(ringed(TURRET_PIVOT.x, TURRET_PIVOT.y, (0.53, RING_TOP), (0.51, 0.93), (0.435, SHOULDER), sides=14, turn=math.pi / 14), PAINT)
# The housing over the gun, falling away to the front and the right.
RIDGE = 1.205
armour.join([T(*p) for p in ((-0.055, 0.17, RIDGE), (0.14, 0.17, RIDGE), (-0.055, -0.3, RIDGE), (0.12, -0.3, RIDGE), (-0.055, 0.45, 1.0), (0.2, 0.42, 0.97), (0.38, 0.2, 0.97), (0.41, -0.1, 0.97), (0.3, -0.34, 0.97), (0.1, -0.46, 0.97), (-0.055, -0.46, 0.97))], PAINT)
# The hatch's low box.
LID = [(-0.34, 0.15), (-0.17, 0.15), (-0.075, 0.03), (-0.075, -0.38), (-0.32, -0.38), (-0.435, -0.24), (-0.435, 0.01)]
LID_TOP = 1.105
armour.join([T(x, y, z) for x, y in LID for z in (SHOULDER - 0.04, LID_TOP)], PAINT)
# The slot the gun rises and falls in.
armour.cut([T(x, y, z) for x in (-0.075, 0.075) for y in (0.3, 0.7) for z in (0.84, 1.16)], DARK)
armour.into(turret, TURRET_PIVOT)


def T_wall(face):
    return Wall(None, face, T(0, 0, 0.6))


for (ax, ay), (bx, by) in ((LID[0], LID[1]), (LID[1], LID[2]), (LID[6], LID[0])):
    pane = T_wall(lambda u, z, a=(ax, ay), b=(bx, by): T(a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, z))
    sheet(on_turret, pane, box_of(0.1, 0.9, SHOULDER + 0.012, LID_TOP - 0.012), 0.004, DARK)
# The bar the hatch swings over on.
Q = lambda x, y, z: tuple(Vector(T(x, y, z)) - TURRET_PIVOT)
turret.bar(Q(-0.33, -0.4, 1.155), Q(-0.09, -0.4, 1.155), 0.03, 0.03, PAINT)
for x in (-0.32, -0.1):
    convex(turret, [Q(x + d, y, z) for d in (-0.01, 0.01) for y, z in ((-0.36, LID_TOP - 0.02), (-0.44, SHOULDER - 0.05), (-0.425, 1.17), (-0.385, 1.17))], PAINT)
# The sight's window in the face, left of the gun.
SIGHT = pane_wall(*T(-0.27, 0.4, 0)[:2], -0.58, 0.1)
convex(turret, [tuple(Vector(p) - TURRET_PIVOT) for p in block(*T(-0.27, 0.4, 0)[:2], -0.58, 0.17, 0.1, 0.86, 1.0)], PAINT)
sheet(on_turret, SIGHT, box_of(-0.055, 0.055, 0.885, 0.98), 0.004, DARK)
# The smoke dischargers, three short tubes a side.
for places, aim in ((((-0.3, 0.47, 0.9), (-0.4, 0.38, 0.9), (-0.475, 0.27, 0.9)), (-0.62, 0.5, 0.5)), (((0.4, 0.16, 1.01), (0.42, 0.04, 1.01), (0.4, -0.08, 1.01)), (0.62, 0.3, 0.72))):
    aim = Vector(aim).normalized()
    for at in places:
        at = Vector(Q(*at))
        tube(turret, at, at + aim * 0.19, 0.043, PAINT, segments=6, ends=False)
        turn, end = aim.to_track_quat("Z", "Y"), at + aim * 0.19 + TURRET_PIVOT
        on_turret.append(([end + turn @ Vector((0.043 * math.cos(a), 0.043 * math.sin(a), 0.0)) for a in (2 * math.pi * k / 6 for k in range(6))], DARK))
# The bar the left ones stand on.
turret.bar(Q(-0.22, 0.5, 0.88), Q(-0.52, 0.22, 0.88), 0.03, 0.05, PAINT)
turret_obj = finish(turret, on_turret, TURRET_PIVOT)

# The gun, its bore on the ring's middle line: the sleeve it slides in, tapering, a collar, the barrel and its
# flash hider.
gun = Part("gun", parent=turret_obj)
bore = lambda y, r: (y, 0.0, 0.0, r, r)
convex(gun, [(x, y, z) for x in (-0.062, 0.062) for y, z in ((0.3, -0.075), (0.3, 0.085), (0.56, 0.06), (0.56, -0.06))], PAINT)
gun.loft([bore(0.54, 0.058), bore(1.1, 0.037)], PAINT, segments=8, smooth=True)
gun.loft([bore(1.1, 0.055), bore(1.16, 0.055)], METAL, segments=8, smooth=True)
gun.loft([bore(1.15, 0.036), bore(1.42, 0.022), bore(BARREL_LENGTH - 0.14, 0.02)], METAL, segments=6, smooth=True)
gun.loft([bore(BARREL_LENGTH - 0.14, 0.031), bore(BARREL_LENGTH, 0.031)], DARK, segments=6, smooth=True)
gun_obj = gun.build()

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
# Each is looked at by itself: the turret turns and can be shot off, and the gun lifts in its slot.
for o in (hull_obj, turret_obj, gun_obj):
    surface.drop_unseen(o, [o], set())
# The bowed glacis, the back corners, the domes and the turret's drum are round; the roof's fall is a crease.
for o in (hull_obj, turret_obj):
    surface.shade_round(o, math.radians(32))

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: satin paint, rubber, the bare barrel and
# fittings, polished lamps, the running gear's paint and the reflectors.
ROUGHNESS = [0.46, 0.75, 0.42, 0.2, 0.5, 0.3]


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the hull's left side is on its right too, which shows the
    same place (`surface.mirror_faces`)."""

    def on(face, away=MIDDLE):
        return Wall(r, face, away)

    def handle(wall, a, b):
        """A grab handle: a bar standing over its own shadow."""
        wall.seam(a, b, width=0.075, deep=0.007)
        wall.rib(a, b, width=0.032, high=0.026)

    def ring(wall, u, h, radius=0.056):
        """A lashing ring hanging from its eye."""
        wall.bolt(u, h + radius, radius=0.02, high=0.03)
        r.ringed(wall.spot(u, h), wall.facing(u, h), radius, width=0.024, high=0.022)

    def slab(wall, outline, gap=0.024, **shape):
        """A lid lying on `wall`: a gap round it, and it standing a little proud."""
        wall.round("seam", outline, width=gap, deep=0.01)
        wall.plate(outline, **({"high": 0.008, "edge": 0.016} | shape))

    up = Vector((0, 0, 1))
    roof, deck = on(level_wall(ROOF_Z), UNDER), on(level_wall(DECK_Z), UNDER)
    for s in (-1, 1):
        # The glacis: the engine's hatch, on two hinges along its top edge, a handle and a bolt in each lower corner.
        # Its outline is by (from the middle, up), with a corner wherever the plate bends.
        front = on(glacis_wall(s))
        lower, upper = (lambda x: -0.143 - 0.012 * x), (lambda x: 0.43 - 0.02 * x)
        hatch = [(0.19, lower(0.19)), (0.3, lower(0.3)), (0.9, lower(0.9)), (0.92, lower(0.9) + 0.04), (0.815, upper(0.8) - 0.04), (0.78, upper(0.78)), (0.3, upper(0.3)), (0.11, upper(0.1)), (0.085, upper(0.1) - 0.04)]
        for a, b in zip(hatch, hatch[1:] + hatch[:1]):
            # The side nearest the middle crosses the bend: it is drawn on the plate either end lies on.
            points = [a, b] if (a[0] <= 0.3) == (b[0] <= 0.3) or 0.3 in (a[0], b[0]) else [a, (0.3, a[1] + (b[1] - a[1]) * (0.3 - a[0]) / (b[0] - a[0])), b]
            for c, d in zip(points, points[1:]):
                middle = ((c[0] + d[0]) / 2, (c[1] + d[1]) / 2)
                r.seam(front.spot(*c), front.spot(*d), front.facing(middle[0] - 0.005, middle[1]), width=0.038, deep=0.011)
        for x in (0.2, 0.72):
            front.plate(box_of(x - 0.055, x + 0.055, upper(x) - 0.085, upper(x) + 0.085), high=0.014, edge=0.008)
            front.rib((x - 0.06, upper(x)), (x + 0.06, upper(x)), width=0.05, high=0.022)
            for by in (-0.055, 0.055):
                for across in (-0.032, 0.032):
                    front.bolt(x + across, upper(x) + by, radius=0.014, high=0.024)
        handle(front, (0.46, -0.075), (0.7, -0.078))
        front.bolt(0.84, -0.11, radius=0.022, high=0.012)
        front.bolt(0.33, -0.1, radius=0.022, high=0.012)
        # A handle, a lashing ring and a lifting eye beside the lamp.
        handle(front, (0.98, 0.27), (1.15, 0.265))
        ring(front, 1.27, 0.25)
        front.rib((0.84, 0.5), (0.84, 0.62), width=0.044, high=0.03)
        # The guard's blunt front: a bolted strip along its foot; and its own joint with the side.
        guard = on(lambda x, z: (s * x, GUARD_Y, z))
        guard.bolts((1.03, -0.26), (1.39, -0.26), pitch=0.12, radius=0.014, high=0.012)
        skirt, side = on(skirt_wall(s)), on(side_wall(s))
        skirt.rib((2.4, -0.115), (-2.45, -0.115), width=0.04, high=0.01)
        skirt.bolts((2.2, -0.17), (-2.35, -0.17), pitch=0.38, radius=0.017, high=0.014)
        skirt.rib((2.27, SKIRT_Z + 0.02), (-2.34, SKIRT_Z + 0.02), width=0.034, high=0.012)
        for y in (1.3, 0.1, -1.1):
            skirt.seam((y, SKIRT_Z), (y, GUARD_Z), width=0.022, deep=0.008)
        # The side: its welded joints, lashing rings, and the weld along the guard.
        side.seam((1.95, GUARD_Z + 0.012), (-1.6, GUARD_Z + 0.012), width=0.034, deep=0.01)
        side.seam((-0.36, GUARD_Z), (-0.36, DECK_Z), width=0.018, deep=0.006)
        for y, z in ((0.72, 0.52), (0.72, 0.1), (-1.2, 0.36)):
            ring(side, y, z)
        # The deck over the track: the two lids of its locker, with a rod and a ring.
        slab(deck, box_of(*sorted((s * 1.005, s * 1.36)), -0.94, -0.42), gap=0.022)
        slab(deck, box_of(*sorted((s * 1.005, s * 1.36)), -1.52, -0.96), gap=0.022)
        handle(deck, (s * 1.2, -0.9), (s * 1.2, -1.13))
        ring(deck, s * 1.2, -1.28)
        for y in (-1.75, -2.05):
            deck.bolt(s * 1.1, y, radius=0.018, high=0.014)
        # The guard behind, under the rounded corner, and the plate that curves down behind the track.
        behind = on(level_wall(GUARD_Z), UNDER)
        handle(behind, (s * 1.33, -2.17), (s * 1.18, -2.36))
        foot = on(lambda x, z: (x, -2.75 - (-0.21 - z) * 0.05 / 0.21, z))
        foot.round("rib", box_of(*sorted((s * 1.225, s * 1.395)), -0.395, -0.275), width=0.024, high=0.01)

        # The troops' long hatches, folded over the fall in the roof: a frame, its lid's edge and a bead along the fold;
        # the hinges' two straps and the rod along the inner edge, its catches, and a buffer at either end.
        slope = on(fall_wall(s), UNDER)
        y0, y1 = -2.18, -0.41
        inner, fold = 0.295, FALL[0]
        for y in (y0, y1):
            roof.rib((s * inner, y), (s * fold, y), width=0.045, high=0.02)
            slope.rib((0.0, y), (0.93, y), width=0.045, high=0.02)
        inside = 0.045
        for y in (y0 + inside, y1 - inside):
            roof.seam((s * inner, y), (s * fold, y), width=0.026, deep=0.014)
            slope.seam((0.0, y), (0.86, y), width=0.026, deep=0.014)
        slope.rib((0.93, y0), (0.93, y1), width=0.045, high=0.02)
        slope.seam((0.8, y0 + inside), (0.8, y1 - inside), width=0.026, deep=0.014)
        roof.rib((s * inner, y0), (s * inner, y1), width=0.05, high=0.024)
        roof.seam((s * (inner + 0.055), y0 + inside), (s * (inner + 0.055), y1 - inside), width=0.028, deep=0.014)
        roof.rib((s * 0.6, y0 + 0.07), (s * 0.6, y1 - 0.07), width=0.036, high=0.009)
        for y in (y0 + 0.07, y0 + 0.13, y1 - 0.1):
            roof.plate(box_of(*sorted((s * 0.27, s * 0.46)), y - 0.024, y + 0.024), high=0.03, edge=0.012)
            roof.bolt(s * 0.265, y, radius=0.022, high=0.03)
        for y in (y0 + 0.24, y1 - 0.2):
            roof.bolt(s * 0.4, y, radius=0.03, high=0.03)
            roof.rib((s * 0.14, y), (s * 0.21, y), width=0.04, high=0.024)
        # The filler caps behind the radiator, and the aerials' feet.
        at = roof.spot(s * 0.37, -0.29)
        r.ringed(at, up, 0.078, width=0.026, high=0.012)
        r.ringed(at, up, 0.1, width=0.02, high=-0.01)
        for k in range(5):
            a = 2 * math.pi * k / 5
            roof.bolt(s * 0.37 + 0.045 * math.cos(a), -0.29 + 0.045 * math.sin(a), radius=0.013, high=0.018)
        r.ringed(roof.spot(s * 0.63, -2.32), up, 0.085, width=0.026, high=0.012)
        # The roof's seam behind the glacis, and the ventilator beside the lamp.
        for (xa, xb) in ((0.3, 1.18), (1.18, 1.38)):
            roof.seam((s * xa, glacis_y(xa, ROOF_Z) - 0.035), (s * xb, glacis_y(xb, ROOF_Z) - 0.035), width=0.022, deep=0.006)
        for y in (-0.03, 0.3, 0.7, 1.0):
            roof.bolt(s * 1.36, y, radius=0.016, high=0.012)

        # The rear plate: the lamp's hood, the upright rod the door swings on with its two hinges, and a lifting eye.
        rear = on(rear_wall)
        r.ringed(rear.spot(s * 0.87, 0.37), rear.facing(s * 0.87, 0.37), 0.075, width=0.036, high=0.03)
        rear.rib((s * 0.945, 0.38), (s * 0.945, 0.52), width=0.03, high=0.026)
        rear.rib((s * 0.79, -0.27), (s * 0.79, 0.22), width=0.055, high=0.03)
        for z in (0.24, -0.29):
            rear.plate(box_of(*sorted((s * 0.75, s * 0.835)), z - 0.05, z + 0.05), high=0.028, edge=0.012)
        rear.bolts((s * 0.2, -0.64), (s * 0.9, -0.64), pitch=0.17, radius=0.016, high=0.012)
        # The door: a pressed panel inside its rim, the hinges' straps, the long handle on its boss and a catch at the foot.
        door = on(door_wall)
        (x0, x1), (z0, z1) = DOOR
        door.round("seam", box_of(*sorted((s * (x0 + 0.05), s * (x1 - 0.05))), z0 + 0.05, z1 - 0.05), width=0.03, deep=0.01)
        door.plate(box_of(*sorted((s * (x0 + 0.055), s * (x1 - 0.055))), z0 + 0.055, z1 - 0.055), high=0.006, edge=0.02)
        for z in (0.24, 0.1, -0.29):
            door.rib((s * 0.72, z), (s * 0.57, z), width=0.042, high=0.024)
            door.bolt(s * 0.57, z, radius=0.024, high=0.026)
        door.bolt(s * 0.13, 0.13, radius=0.045, high=0.045)
        door.seam((s * 0.125, 0.1), (s * 0.125, -0.13), width=0.075, deep=0.006)
        door.rib((s * 0.125, 0.12), (s * 0.125, -0.13), width=0.036, high=0.03)
        door.plate(box_of(*sorted((s * 0.57, s * 0.66)), z0 + 0.01, z0 + 0.08), high=0.026, edge=0.012)
        door.rib((s * 0.615, z0 + 0.005), (s * 0.615, z0 + 0.05), width=0.04, high=0.03)
        # The plate under the nose: its joints and bolts.
        low = on(low_wall, (0.0, 0.0, 0.0))
        low.seam((s * 0.02, -0.3), (s * 0.66, -0.3), width=0.02, deep=0.006)
        low.bolts((s * 0.08, -0.25), (s * 0.6, -0.25), pitch=0.13, radius=0.016, high=0.012)
        r.ringed(low.spot(s * 0.44, -0.4), low.facing(s * 0.44, -0.4), 0.09, width=0.03, high=0.01)

    # The radiator's grilles in their frame, all slats.
    frame = on(FRAME.face, UNDER)
    # The slats are drawn a hair off level, so that the box round them has some height and takes in the grille's sheet.
    slats = on(lambda x, y: (x, y, ROOF_Z + 0.034 + 0.01 * x), UNDER)
    for across, forward in GRILLES:
        frame.round("seam", box_of(*across, *forward), width=0.022, deep=0.01)
        slats.louvres(box_of(*across, *forward, 0.012), pitch=0.052, deep=0.022)
    for x in (-0.24, 0.24):
        frame.bolts((x, -0.3), (x, 0.78), pitch=0.18, radius=0.013, high=0.014)
    # The driver's lid: the ring it closes on and its hinges' arms.
    r.ringed(roof.spot(*DRIVER), up, 0.32, width=0.034, high=0.012)
    for x in (-0.17, 0.17):
        roof.rib((x, 0.87), (x, 0.96), width=0.045, high=0.03)
    # The commander's cupola: the ring round its foot.
    r.ringed(roof.spot(*CUPOLA), up, 0.6, width=0.03, high=-0.008)
    # The round ventilator ahead of the turret, and the cap behind it.
    for x, y, radius in ((-1.09, 1.27, 0.11), (-1.28, -0.02, 0.065)):
        r.ringed(roof.spot(x, y), up, radius, width=0.034, high=0.016)
        r.ringed(roof.spot(x, y), up, radius + 0.025, width=0.022, high=-0.01)

    # The turret. The ring it turns on, bolts round its foot, the seam round its shoulder and the plates on the housing.
    away = T(0, 0, 0.85)
    count = 14
    for k in range(count):
        # The drum's flat sides, by (across, how far up).
        a = 2 * math.pi * (k + 1) / count
        half = math.pi / count
        ahead, right = Vector((math.sin(a), math.cos(a), 0)), Vector((math.cos(a), -math.sin(a), 0))
        drum = on(lambda u, z: Vector(T(0, 0, z)) + right * u + ahead * (0.53 - 0.02 * (z - RING_TOP) / (0.93 - RING_TOP)) * math.cos(half), away)
        drum.seam((-0.13, 0.76), (0.13, 0.76), width=0.024, deep=0.01)
        drum.bolt(0.0, 0.79, radius=0.016, high=0.012)
        if k in (5, 7, 9, 11):
            drum.rib((-0.06, 0.87), (0.06, 0.87), width=0.034, high=0.024)
            for u in (-0.06, 0.06):
                drum.bolt(u, 0.87, radius=0.018, high=0.026)
    housing = on(lambda x, y: T(x, y, RIDGE), away)
    slab(housing, box_of(-0.03, 0.11, -0.26, 0.13), gap=0.022)
    housing.rib((0.04, -0.2), (0.04, -0.08), width=0.032, high=0.022)
    # The gunner's hatch: its lid's rim, a handle and the hinge's leaves.
    hatch = on(lambda x, y: T(x, y, LID_TOP), away)
    middle = (-0.25, -0.12)
    rim = [(x + (middle[0] - x) * 0.12, y + (middle[1] - y) * 0.12) for x, y in LID]
    hatch.round("seam", rim, width=0.026, deep=0.01)
    handle(hatch, (-0.32, -0.02), (-0.18, -0.02))
    for x in (-0.32, -0.12):
        hatch.plate(box_of(x - 0.028, x + 0.028, -0.375, -0.22), high=0.016, edge=0.01)
        hatch.bolt(x, -0.25, radius=0.014, high=0.026)
    sight = on(SIGHT.face, SIGHT.away)
    sight.round("rib", box_of(-0.06, 0.06, 0.88, 0.985), width=0.022, high=0.012)
    # The gun: the bolts of its cradle.
    for s in (-1, 1):
        cradle = on(lambda y, z: T(s * 0.062, y, z), T(0, 0.45, TURRET_PIVOT.z))
        cradle.bolts((0.36, 0.95), (0.52, 0.95), pitch=0.08, radius=0.013, high=0.012)

    surface.wheel_relief(r, KINDS, WHEEL_DEPTH, bolts=8, size=0.015)


if "--plain" not in argv:
    KINDS, copies = surface.wheel_kinds([o for o in wheel_objects if not o.name.endswith("far")])
    near_hull = [hull_obj, *track_objects, *(o for o in wheel_objects if not o.name.endswith("far"))]
    around = {o.name: near_hull for o in [hull_obj, *KINDS]} | {turret_obj.name: [turret_obj], gun_obj.name: [gun_obj]}
    surface.unwrap(
        [hull_obj, turret_obj, gun_obj, *KINDS],
        around,
        set(),
        # The turret and the gun differ from side to side; the hull's sides are alike, and its roof is one face.
        apart=lambda p: p.z > ROOF_Z + 0.001,
        # The ring's top is seen only without its turret; the plate under the nose, which looks down, is met head on.
        coarse=lambda p, normal: 0.25 if abs(p.z - RING_TOP) < 1e-3 and p.x < -0.3 else 1.4 if normal.z < -0.5 and p.y > 2.3 else 1.0,
    )
    surface.lay_as(copies, KINDS)
    for o in wheel_objects:
        if o.name.endswith("far"):
            surface.lay_flat(o)
    # What shades the hull in the turret's place, whichever way it points.
    disc_over = Part("over")
    disc_over.cylinder((TURRET_PIVOT.x, TURRET_PIVOT.y, 0.95), 0.52, 0.4, PAINT, segments=32)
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
    tracked_preview(PREVIEW, 5.35, RIDE)
