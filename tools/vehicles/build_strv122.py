"""
Builds the Strv 122 (the Swedish Stridsvagn 122, a Leopard 2 with a wedge of add-on armour on its turret)
and exports it to client/public/models/strv122.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_strv122.py -- \
        [--out client/public/models/strv122.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (bolts, seams, hinges, louvres, rounded edges, ambient occlusion and roughness) is baked beside it
into strv122.normal.ktx2 and strv122.surface.ktx2 (`surface.py`), which takes about a minute; `--plain` leaves
that out, for a quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural. Its side (the skirts and their plates, the wheels, the gun and how far the bustle reaches)
is measured off a side view of the real one's likeness, at 182 of its pixels to the metre. What that does not show,
the plan, the turret's planes and the roof, is traced from a detailed model, "Stridsvagn 122B+ (War Thunder)" by
KojfDiscord, CC-BY-4.0 (https://sketchfab.com/3d-models/stridsvagn-122b-war-thunder-c3d0b95cb14441188690b0d6b74d2431),
credited in client/public/models/CREDITS.md. That model is not needed to build this one; keep it in
tools/vehicles/sources/strv122/, which git ignores, to trace it again (ours = (-x, 0.01 - y, z - 1.18)).

Conventions
  * Blender: Z up, the gun points along +Y, the tank's right hand side is +X. The glTF exporter turns
    that into Y up, gun along -Z, which is the game's vehicle frame, so a game point (x, y, z) is
    Blender (x, -z, y).
  * Origin is the centre of the hull's bounding box (STRV122_HALF_EXTENTS), and every place here is given from it, the
    turret's too. The ground is STRV122_RIDE_HEIGHT (1.18 m) below it.
  * The shape is the real one's: a long, shallow glacis to a low nose; boxes over the tracks as high as the roof, with
    thick armour hung on the front third of their sides and thin skirts behind, over the top of seven road wheels; an
    engine deck rising to a louvred tail; and a turret low over the gun, its front a wedge of add-on armour that runs on
    down its sides, a bustle ending in two stowage bins, a smoke discharger box on each flank, the commander's hatch
    and sights on the right and the loader's hatch with the machine gun on the left.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the hull
      `track_L`, `track_R`  each side's track, its uv's u round the loop in links: the game scrolls its
                        texture as the side rolls (`track` in common.py)
      `wheel_L_<n>`     the left track's seven road wheels (0 to 6, front first), sprocket (7) and idler (8),
                        origin on the axle: the game rolls them about X
      `wheel_R_<n>`     the same on the right
      `wheel_far`       every wheel, plain, for far off (`far_wheels` in common.py)
      `turret`          origin on the turret ring (the game's STRV122_TURRET_PIVOT), level with the gun's
                        bore; the game yaws it
      `gun`             child of `turret`, origin on the ring too: the mantlet between the wedge's halves and the
                        barrel; the game pitches it and slides it back in recoil
      `mg`, `mg_gun`    the roof machine gun ahead of the loader's hatch (STRV122_MG_AT): the post turns, the gun on it
                        nods. It is the Strv 104's and the RG-32's gun (`mg.py`)
  * Only what is seen from its edge or casts a shadow is a solid. A change of colour on a flat wall (a grille, a
    lamp) is a `sheet` just off it, with nothing behind; and hinges, bolts, louvres, seams, latches, handles and the
    joints between the plates are in the baked surface alone (`detail`).
  * Materials: `paint` is given its camouflage per tank at runtime, the gun's barrel too; `dark` (tracks, tyres,
    grilles, glass), `metal` (fittings), `steel` (lamps and clips), `wheel` (the running gear), `red` (the tail lamps),
    `yellow` (the indicators) and `belt` keep their colours.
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
from common import MATERIALS, Part, Shell, arg, argv, between, convex, disc, export, finish, fit_sprocket, material, ring, sheet, tidy, track, track_loops, track_points, tracked_preview, tracked_wheels
from mg import MUZZLE, machine_gun, machine_gun_detail
from surface import Wall, box_of, rounded

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/strv122.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with STRV122_* in crates/shared/src/vehicles/strv122.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.18  # the ground below the origin
TURRET_PIVOT = Vector((0.0, 0.3, 0.81))  # game [0, 0.81, -0.3]: +Z in the game is backwards
BARREL_LENGTH = 5.85
MG_AT = Vector((-0.6, -0.26, 1.01))  # game turret frame [-0.6, 1.01, 0.26]
MG_LENGTH = 1.33
HALF_WIDTH = 1.82  # over the thick armour on the front of the skirts: the collider's

ROOF = 0.455
GLACIS = ((1.95, ROOF), (3.5, 0.18))  # its top and its foot, y and height
NOSE = (3.85, -0.05)
BELLY = -0.71
TUB_HALF = 1.01  # the lower hull, between the tracks
TUB_FRONT = ((3.3, -0.5), (2.4, BELLY))  # the lower front plate, down from the nose
TUB_REAR = ((-3.72, 0.2), (-3.58, -0.45), (-3.3, -0.66))  # the lower rear plate
BOX_HALF, BOX_FLOOR = 1.66, 0.12  # the boxes over the tracks
DECK = ((-1.1, ROOF), (-3.88, 0.62))  # the engine deck, rising from behind the turret to the tail
TAIL_LEAN = 0.137  # how far forward the tail's louvres lean for each metre down
TAIL_FOOT = -0.015
SKIRT_IN, SKIRT_OUT, SKIRT_FOOT = 1.69, 1.745, -0.444
ARMOUR_Y = (1.385, 3.21)  # the thick armour on the skirts, in three blocks

TRACK_X = 1.37  # centre line of each track
TRACK_WIDTH = 0.6
TRACK_PITCH = 0.18  # how far apart the pins of the Strv 122's padded links are, metres
WHEEL_RADIUS = 0.36  # as the physics' (`STRV122_WHEEL_RADIUS`) and the browser's, which rolls them
TRACK_THICKNESS = 0.08
TRACK_Z = WHEEL_RADIUS + TRACK_THICKNESS - RIDE  # height of the road wheels' axles
WHEEL_DEPTH = 0.4  # how wide a road wheel is, metres
# The left side's, front first, with the gap behind the third. The real one's right side is a little out of step with
# it, on torsion bars; both are drawn alike.
ROAD_WHEELS = (2.32, 1.55, 0.78, -0.25, -1.0, -1.78, -2.55)
# The idler at the front and the sprocket at the back, where the engine is, both high: y, z, radius.
IDLER = (3.2, -0.33, 0.26)
SPROCKET = (-3.25, -0.37, 0.27)


def glacis_z(y):
    """Height of the glacis at `y`."""
    (y0, h0), (y1, h1) = GLACIS
    return h0 + (h1 - h0) * (y - y0) / (y1 - y0)


def deck_z(y):
    """Height of the engine deck at `y`."""
    (y0, h0), (y1, h1) = DECK
    return h0 + (h1 - h0) * (y - y0) / (y1 - y0)


def tail_y(z):
    """Where the tail's louvred plate stands at the height `z`."""
    return DECK[1][0] + (DECK[1][1] - z) * TAIL_LEAN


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
    material("yellow", (0.62, 0.3, 0.03)),
    material("belt", (0.3, 0.31, 0.25)),
]
PAINT, DARK, METAL, STEEL, WHEEL, RED, YELLOW, BELT = range(8)

# --------------------------------------------------------------------------------------------------
# The hull's flat sides, for the sheets on them and the detail (`detail`): each by (across, height) or (along,
# height), or on top by (across, forward). `s` is the side, -1 the left and 1 the right.
# --------------------------------------------------------------------------------------------------
MIDDLE, UNDER = (0.0, 0.0, 0.0), (0.0, 0.0, -3.0)


def side_wall(s, x):
    return lambda y, z: (s * x, y, z)


def glacis_wall(x, y):
    return (x, y, glacis_z(y))


def deck_wall(lift=0.0):
    return lambda x, y: (x, y, deck_z(y) + lift)


def level(z):
    return lambda x, y: (x, y, z)


def tail_wall(out=0.0):
    return lambda x, z: (x, tail_y(z) - out, z)


def along(line, k):
    """The flat between two corners of a side outline `line`, from its `k`th, by (across, how far along it from 0 to 1)."""
    return lambda x, t: (x, *between(line[k], line[k + 1], t))


# --------------------------------------------------------------------------------------------------
# Hull: one solid, joined of its pieces, so that nothing of it is hidden inside.
# --------------------------------------------------------------------------------------------------
hull, on_hull = Part("hull"), []


def mirrored(points):
    """`points` given for the right side, and their mirror images."""
    return [(s * x, y, z) for s in (-1, 1) for x, y, z in points]


def across(half, outline):
    """A solid from side to side, `half` wide either way, by its side outline."""
    return mirrored([(half, y, z) for y, z in outline])


pieces = []


def both(points):
    """Adds the convex solid round `points`, given for the right side, and its mirror image."""
    for s in (-1, 1):
        pieces.append([(s * x, y, z) for x, y, z in points])


def slab(x0, x1, outline):
    """Adds a plate on either side, from `x0` out to `x1`, by its side outline."""
    both([(x, y, z) for x in (x0, x1) for y, z in outline])


body = Shell(across(TUB_HALF, [GLACIS[1], NOSE, *TUB_FRONT, *TUB_REAR[::-1], (1.9, 0.3)]), PAINT)
# The boxes over the tracks, right across under the roof, and the engine deck standing a hair proud of them.
pieces.append(across(BOX_HALF, [(3.42, BOX_FLOOR), GLACIS[1], GLACIS[0], (-3.7, ROOF), (-3.7, BOX_FLOOR)]))
pieces.append(across(BOX_HALF + 0.003, [(-1.1, 0.3), *DECK, (tail_y(0.11), 0.11), (-1.1, 0.11)]))
# The tail's louvred plate hangs a little below them.
pieces.append(across(BOX_HALF + 0.003, [(tail_y(z) + d, z) for z in (0.3, TAIL_FOOT) for d in (0.0, 0.05)]))
# The nose ahead of the tracks, swept back to its corners, and the cheeks beside the idlers.
both([(0.95, *GLACIS[1]), (0.95, *NOSE), (0.95, 3.6, -0.26), (0.95, 3.42, BOX_FLOOR), (1.72, 3.5, 0.17), (1.72, 3.77, -0.05), (1.72, 3.59, -0.26), (1.72, 3.42, BOX_FLOOR)])
both([(SKIRT_IN, y, z) for y, z in ((3.2, 0.228), (3.5, 0.17), (3.77, -0.05), (3.55, -0.345), (3.2, SKIRT_FOOT))] + [(HALF_WIDTH, y, z) for y, z in ((3.2, 0.2), (3.46, 0.15), (3.58, -0.05), (3.47, -0.33), (3.2, SKIRT_FOOT))])
# The thick armour, up over the boxes' edge, and the thin skirts behind it under the step along the boxes.
slab(SKIRT_IN, HALF_WIDTH, [(y, z) for y in (ARMOUR_Y[0], ARMOUR_Y[1] + 0.01) for z in (SKIRT_FOOT, 0.13)])
slab(1.58, HALF_WIDTH, [(ARMOUR_Y[0], 0.11), (ARMOUR_Y[0], ROOF - 0.015), (1.95, ROOF - 0.015), (ARMOUR_Y[1] + 0.01, glacis_z(ARMOUR_Y[1]) - 0.015), (ARMOUR_Y[1] + 0.01, 0.11)])
SKIRT_CUT = ((-2.68, SKIRT_FOOT), (-2.845, -0.164))  # up over the sprocket
slab(SKIRT_IN, SKIRT_OUT, [(1.4, 0.13), (1.4, SKIRT_FOOT), *SKIRT_CUT, (-2.845, 0.13)])
slab(SKIRT_IN, SKIRT_OUT, [(-2.8, 0.13), (-2.8, -0.164), (-3.72, -0.164), (-3.72, 0.13)])
RAIL = (0.1, 0.137)
slab(1.6, 1.765, [(y, z) for y in (1.4, -3.73) for z in RAIL])
tidy(body.join_all(pieces, PAINT)).even()
# The driver's periscopes under their hood, on the right.
HOOD = ((0.35, 0.8), [(2.14, 0.39), (2.14, 0.505), (2.3, 0.505), (2.36, 0.37)])
body.join_all([[(x, y, z) for x in HOOD[0] for y, z in HOOD[1]]], PAINT)
body.into(hull, Vector())
sheet(on_hull, Wall(None, along(HOOD[1], 2), MIDDLE), box_of(HOOD[0][0] + 0.03, HOOD[0][1] - 0.03, 0.12, 0.72), 0.004, DARK)
# The turret ring, whose top is seen only once the turret has been shot off.
convex(hull, [p for z in (ROOF - 0.01, 0.48) for p in ring(TURRET_PIVOT.x, TURRET_PIVOT.y, 1.0, z, 16)], METAL)

# The engine deck: the two big fans behind, and the round intakes ahead of them.
FANS, FAN_TOP, FAN = (0.52, -3.12), 0.655, 0.5
INTAKES, INTAKE_TOP, INTAKE = (0.82, -1.66), 0.56, 0.28
# The grille in the side of the boxes, and the lamps' boxes on the nose.
SIDE_GRILLE = box_of(-1.15, -0.91, 0.16, 0.415)
LAMP_BOX = [(3.6, 0.09), (3.63, 0.135), (3.82, 0.12), (3.82, -0.035)]
TAIL_PANELS, TAIL_UP = 5, (0.03, 0.57)
FLAP = (1.05, 1.66)
for s in (-1, 1):
    for (x, y), top, radius, sides in ((FANS, FAN_TOP, FAN, 16), (INTAKES, INTAKE_TOP, INTAKE, 10)):
        convex(hull, [p for z, r in ((deck_z(y) - 0.05, radius), (top, radius - 0.01)) for p in ring(s * x, y, r, z, sides)], PAINT)
        sheet(on_hull, Wall(None, level(top), UNDER), disc(s * x, y, radius - 0.05, sides), 0.004, DARK)
    sheet(on_hull, Wall(None, side_wall(s, BOX_HALF + 0.003), MIDDLE), SIDE_GRILLE, 0.004, DARK)
    # The headlamp and the blackout lamp behind one frame, the indicator on the corner, and the towing shackles.
    hull.prism(LAMP_BOX, *sorted((s * 0.47, s * 0.92)), PAINT)
    lamps = Wall(None, lambda x, z: (x, 3.82, z), MIDDLE)
    sheet(on_hull, lamps, box_of(*sorted((s * 0.5, s * 0.66)), -0.02, 0.105), 0.004, DARK)
    sheet(on_hull, lamps, disc(s * 0.79, 0.045, 0.066, 8), 0.004, STEEL)
    hull.cylinder((s * 1.5, 3.36, glacis_z(3.36) + 0.045), 0.05, 0.09, YELLOW, segments=6, smooth=True)
    hull.box((s * 0.72, 3.56, -0.36), (0.1, 0.14, 0.15), METAL)
    hull.box((s * 0.72, -3.7, -0.28), (0.12, 0.16, 0.14), METAL)
    # The guard behind each track, its lamp and its reflecting plate.
    hull.box((s * sum(FLAP) / 2, -3.75, -0.1), (FLAP[1] - FLAP[0], 0.03, 0.5), PAINT)
    flap = Wall(None, lambda x, z: (x, -3.765, z), MIDDLE)
    sheet(on_hull, flap, box_of(*sorted((s * 1.2, s * 1.46)), -0.11, -0.04), 0.005, RED)
    sheet(on_hull, flap, box_of(*sorted((s * 1.24, s * 1.6)), -0.31, -0.15), 0.005, STEEL)
    # The cooling air's round outlets under the louvres.
    sheet(on_hull, Wall(None, along(TUB_REAR, 0), MIDDLE), [(x, (0.2 - z) / 0.65) for x, z in disc(s * 0.8, -0.13, 0.14, 10)], 0.004, DARK)
# The louvres across the tail.
TAIL_HALF = 1.59


def tail_panel(k):
    """The outline of the tail's `k`th panel of louvres, from the left."""
    wide = 2 * TAIL_HALF / TAIL_PANELS
    return box_of(-TAIL_HALF + k * wide + 0.016, -TAIL_HALF + (k + 1) * wide - 0.016, *TAIL_UP)


for k in range(TAIL_PANELS):
    sheet(on_hull, Wall(None, tail_wall(), MIDDLE), tail_panel(k), 0.004, DARK)

track_objects = []
# The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
track_wheels, SPROCKET_TEETH, TRACK_LINKS = fit_sprocket([IDLER, *((y, TRACK_Z, WHEEL_RADIUS) for y in ROAD_WHEELS), SPROCKET], len(ROAD_WHEELS) + 1, TRACK_THICKNESS, TRACK_PITCH)
SPROCKET = track_wheels[len(ROAD_WHEELS) + 1]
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
# Turret and gun, drawn in the hull's frame and moved onto the ring: `T` turns a hull point into the turret's.
# --------------------------------------------------------------------------------------------------
turret, on_turret = Part("turret", location=TURRET_PIVOT), []
BASE = 0.49  # the turret's floor, on the hull's roof
CHANNEL = 0.25  # half the width of the slot the gun lies in between the two halves of the wedge
MANTLET = 1.45  # the slot's back, where the gun leaves the turret
BUSTLE_FLOOR = 0.68
BINS_Y, REAR_Y = -2.07, -2.95  # where the bustle's bins begin and end
CROWN = 1.32  # the roof's height, level over the bustle


def T(x, y, z):
    return Vector((x, y, z)) - TURRET_PIVOT


def roof(y):
    """The roof's height at y: level over the bustle, falling to the front, where the wedge takes over."""
    return min(CROWN, 1.17 + (2.3 - y) * 0.046)


def side(y):
    """How far out the turret's side is behind the wedge: it narrows to the rear."""
    return 1.585 - 0.128 * max(0.0, -0.5 - y)


# The wedge of add-on armour, whose top is one plane falling forward and outward from the roof, z = 2.37 - 0.35 |x| -
# 0.475 y, and whose underside another rising from the floor, z = 0.5 y + 0.34 |x| - 0.7. They meet in an edge at the
# bore's height, which runs back along the turret's side as a crease and ends in a facet.
TIP, CORNER, CREASE = (CHANNEL, 2.95, 0.873), (1.235, 2.25, 0.857), (1.576, 0.36, 0.84)
TOP_IN, TOP_OUT = (CHANNEL, 2.3, 1.17), (1.24, 1.56, 1.19)
FOOT_IN, FOOT_OUT = (CHANNEL, 2.22, BASE), (1.24, 1.54, BASE)
WALL_TOP, WALL_FOOT = (1.585, -0.02, 1.235), (1.585, -0.02, BASE)
RAMP = -0.25  # where the floor starts to rise to the bustle's


def section(y, floor, edge=1.24, crown=1.1):
    """The corners of the turret behind the wedge at y, from its `floor` to the roof's `edge` and its crown."""
    return [(s * x, y, z) for s in (-1, 1) for x, z in ((side(y), floor), (side(y), edge), (crown, roof(y)))]


wedge = [TIP, CORNER, CREASE, TOP_IN, TOP_OUT, FOOT_IN, FOOT_OUT, WALL_TOP, WALL_FOOT, (CHANNEL, RAMP, BASE), (CHANNEL, RAMP, roof(RAMP)), (1.1, RAMP, roof(RAMP)), (1.585, RAMP, 1.24), (1.585, RAMP, BASE)]
armour = Shell([(x, y, z) for x in (-CHANNEL - 0.02, CHANNEL + 0.02) for y in (RAMP, MANTLET) for z in (BASE, roof(y))], PAINT)
pieces = []
both(wedge)
pieces.append(section(RAMP, BASE) + section(-0.95, BUSTLE_FLOOR))
pieces.append(section(-0.95, BUSTLE_FLOOR) + section(BINS_Y, BUSTLE_FLOOR))
# The raised plate over the middle of the roof that the hatches stand on, sloping down to the roof at its front and
# sides, with a stowage box behind each hatch.
STAND = 1.475
pieces.append(mirrored([(0.92, 0.28, STAND), (0.92, -0.9, STAND), (0.6, 0.97, roof(0.97) - 0.01), (1.2, 0.15, 1.25), (1.2, -0.9, 1.25), (0.6, -0.9, 1.25)]))
both([(x, y, z) for x in (0.4, 1.04) for y, z in ((-0.85, 1.28), (-0.85, 1.5), (-1.32, 1.5), (-1.42, 1.44), (-1.42, 1.28))])
# The smoke dischargers' box on each flank, broader at its foot.
SMOKE_FOOT, SMOKE_TOP = 0.76, 1.12
SMOKE_OUT = (1.86, 1.74)  # its outer wall's foot and top
both([(x, y, z) for (x, z) in ((SMOKE_OUT[0], SMOKE_FOOT), (SMOKE_OUT[1], SMOKE_TOP)) for y in (-0.86, -1.28)] + [(1.45, y, z) for y in (-0.76, -1.38) for z in (SMOKE_FOOT, SMOKE_TOP)] + [(x - 0.14, y, z) for (x, z) in ((SMOKE_OUT[0], SMOKE_FOOT), (SMOKE_OUT[1], SMOKE_TOP)) for y in (-0.76, -1.38)])
tidy(armour.join_all(pieces, PAINT)).even()
# The bustle's two bins, with a gap between them left of the middle.
BINS = ((-1.0, -0.25), (-0.07, 1.0))
REAR_EDGE, REAR_FLOOR = 1.15, 0.72
pieces = []
for inner, crown, s in ((BINS[0][1], BINS[0][0], -1), (BINS[1][0], BINS[1][1], 1)):
    pieces.append([(x, y, z) for y, floor, edge, top in ((BINS_Y + 0.01, BUSTLE_FLOOR, 1.24, CROWN), (REAR_Y, REAR_FLOOR, REAR_EDGE, 1.205)) for x, z in ((inner, floor), (inner, top), (crown + s * (0.1 if y > REAR_Y else 0.0), top), (s * side(y), edge), (s * side(y), floor))])
# The gunner's sight on the right of the roof, looking out over a channel cut in the wedge.
SIGHT_X, SIGHT_Y, SIGHT_TOP = (0.47, 0.96), (1.12, 1.7), 1.405
armour.cut([(x, y, z) for x in (SIGHT_X[0] + 0.02, SIGHT_X[1] - 0.02) for y, z in ((1.6, 1.09), (2.5, 0.965), (2.5, 1.6), (1.6, 1.6))], PAINT)
pieces.append([(x, y, z) for x in SIGHT_X for y, z in ((SIGHT_Y[0], 1.15), (SIGHT_Y[0], 1.36), (SIGHT_Y[0] + 0.1, SIGHT_TOP), (SIGHT_Y[1], SIGHT_TOP), (SIGHT_Y[1], 1.06))])
# The commander's sight, which looks all round, on its drum.
PANORAMA, PANORAMA_TOP = (0.24, -0.69), 1.85
pieces.append([(PANORAMA[0] + x, PANORAMA[1] + y, z) for x in (-0.13, 0.13) for y, z in ((-0.15, 1.45), (-0.15, 1.77), (-0.08, PANORAMA_TOP), (0.13, PANORAMA_TOP), (0.13, 1.45))])
tidy(armour.join_all(pieces, PAINT)).into(turret, TURRET_PIVOT)
MID_TURRET = (0.0, 0.0, 0.85)
SIGHT_FRONT = Wall(None, lambda x, z: (x, SIGHT_Y[1], z), MID_TURRET)
SIGHT_PANES = [box_of(0.505, 0.705, 1.125, 1.37), box_of(0.735, 0.925, 1.125, 1.37)]
for pane in SIGHT_PANES:
    sheet(on_turret, SIGHT_FRONT, pane, 0.004, DARK)
PANORAMA_FRONT = Wall(None, lambda x, z: (x, PANORAMA[1] + 0.13, z), (PANORAMA[0], PANORAMA[1], 1.6))
PANORAMA_PANE = box_of(PANORAMA[0] - 0.09, PANORAMA[0] + 0.09, 1.58, 1.81)
sheet(on_turret, PANORAMA_FRONT, PANORAMA_PANE, 0.004, DARK)

# The commander's hatch on the right and the loader's on the left: a ring and a lid, the commander's higher, on the
# blocks of glass it sees out through.
COMMANDER, LOADER = (0.56, -0.2, 0.39, 1.585), (-0.6, -0.36, 0.43, 1.55)  # x, y, radius and the ring's top
for x, y, radius, top in (COMMANDER, LOADER):
    convex(turret, [T(*p) for z, r in ((STAND - 0.02, radius), (top, radius - 0.02)) for p in ring(x, y, r, z, 12)], PAINT)
    convex(turret, [T(*p) for z, r in ((top - 0.01, radius - 0.08), (top + 0.035, radius - 0.12)) for p in ring(x, y, r, z, 10)], PAINT)
for k in range(12):
    # Every other side of the commander's ring but the one behind.
    if k % 2 or k == 6:
        continue
    a = 2 * math.pi * k / 12
    reach = (COMMANDER[2] - 0.01) * math.cos(math.pi / 12)
    glass = Wall(None, lambda u, z: (COMMANDER[0] + reach * math.sin(a) + u * math.cos(a), COMMANDER[1] + reach * math.cos(a) - u * math.sin(a), z), (*COMMANDER[:2], 1.5))
    sheet(on_turret, glass, box_of(-0.075, 0.075, 1.5, 1.565), 0.008, DARK)


def smoke_wall(s, out=0.0):
    """The outer wall of the smoke dischargers' box."""
    return lambda y, z: (s * (SMOKE_OUT[0] + (SMOKE_OUT[1] - SMOKE_OUT[0]) * (z - SMOKE_FOOT) / (SMOKE_TOP - SMOKE_FOOT) + out), y, z)


def smoke_front(s):
    """Its front corner, cut off, by (how far out from 0 to 1, height)."""
    return lambda t, z: (smoke_wall(s)(0.0, z)[0] - s * 0.14 * (1.0 - t), -0.76 - 0.1 * t, z)


SMOKE_TUBES = [(-1.07, 0.855), (-1.07, 1.02)]
for s in (-1, 1):
    for y, z in SMOKE_TUBES:
        sheet(on_turret, Wall(None, smoke_wall(s), MID_TURRET), disc(y, z, 0.062), 0.004, DARK)
        sheet(on_turret, Wall(None, smoke_front(s), (s * 1.4, -1.1, z)), [(0.5 + (u - 0.5) / 0.172, h) for u, h in disc(0.5, z, 0.055)], 0.004, DARK)

# Four spare track pads on the left of the bustle, in their clips; and the racks of links on the bins' rear.
PADS_Y, PADS_Z = (-2.0, -1.78, -1.56), (0.77, 0.94, 1.11)


def flank(s, out=0.0):
    """The turret's side behind the wedge."""
    return lambda y, z: (s * (side(y) + out), y, z)


for y0, y1 in zip(PADS_Y, PADS_Y[1:]):
    for z0, z1 in zip(PADS_Z, PADS_Z[1:]):
        convex(turret, [T(*flank(-1, d)(y, z)) for d in (-0.02, 0.045) for y in (y0 + 0.012, y1 - 0.012) for z in (z0 + 0.012, z1 - 0.012)], DARK)
for y in PADS_Y:
    for z in PADS_Z:
        sheet(on_turret, Wall(None, flank(-1, 0.045), MID_TURRET), box_of(y - 0.02, y + 0.02, z - 0.04, z + 0.04), 0.006, STEEL)
RACKS = [((0.12, 0.66), (0.77, 0.92)), ((0.7, 1.16), (0.77, 0.92)), ((0.3, 0.84), (0.96, 1.1)), ((-0.8, -0.32), (0.77, 0.92))]
for wide, high in RACKS:
    convex(turret, [T(x, REAR_Y - d, z) for x in wide for z in high for d in (-0.01, 0.05)], METAL)

# The aerials: one either side of the hatches and one on the left of the bustle.
for x, y, z in ((-1.24, -0.55, 1.28), (1.24, -0.55, 1.28), (-1.0, -2.2, 1.3)):
    turret.cylinder(T(x, y, z + 0.03), 0.055, 0.14, METAL, segments=6, radius2=0.025)
    turret.cylinder(T(x, y, z + 0.9), 0.009, 1.65, METAL, segments=3)
turret_obj = finish(turret, on_turret, TURRET_PIVOT)

# The gun, its bore on the ring's middle line: the mantlet between the wedge's halves, on their planes, and the barrel
# in its sleeve, with the fume extractor round it.
gun = Part("gun", parent=turret_obj)


def bore(y, r):
    """A station of the gun at hull y, `r` round."""
    return (y - TURRET_PIVOT.y, 0.0, 0.0, r, r)


MANTLET_LINE = [(1.4, 0.51), (1.4, roof(1.4) - 0.004), (2.28, 1.165), (2.72, 0.985), (2.72, 0.7), (2.25, 0.51)]
convex(gun, [T(x, y, z) for x in (-0.235, 0.235) for y, z in MANTLET_LINE], PAINT)
FUME, LAST = (3.1, 3.62), 5.97
gun.loft([bore(2.6, 0.128), bore(3.02, 0.128), bore(FUME[0], 0.16), bore(FUME[1], 0.16), bore(3.76, 0.116), bore(LAST, 0.1)], PAINT, segments=12, smooth=True)
gun.loft([bore(LAST - 0.02, 0.082), bore(TURRET_PIVOT.y + BARREL_LENGTH, 0.082)], METAL, segments=10, smooth=True)
gun.cylinder((0.0, BARREL_LENGTH + 0.001, 0.0), 0.062, 0.004, DARK, axis="Y", segments=8)
gun_obj = finish(gun, [], TURRET_PIVOT)

# The roof machine gun on the front of the loader's ring: the post turns, the gun on it nods.
mg = Part("mg", location=MG_AT, parent=turret_obj)
MG_FOOT = LOADER[3] - TURRET_PIVOT.z - MG_AT.z  # the ring's top below it
mg.cylinder((0.0, 0.0, (MG_FOOT - 0.12) / 2), 0.045, -0.12 - MG_FOOT, METAL, segments=6, smooth=True)
mg.box((0.0, -0.02, MG_FOOT + 0.02), (0.2, 0.14, 0.05), METAL)
mg_obj = mg.build()

mg_gun = Part("mg_gun", parent=mg_obj)
# The post stands under the middle of the gun's cradle.
MG_BACK = MUZZLE - MG_LENGTH
machine_gun(mg_gun, lambda x, y, up: Vector((x, y - MG_BACK, up)), PAINT, METAL, DARK, BELT)
mg_gun_obj = mg_gun.build()

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
# Each is looked at by itself: the turret turns and can be shot off, and the guns lift.
for o in (hull_obj, turret_obj, gun_obj, mg_obj, mg_gun_obj):
    surface.drop_unseen(o, [o], set())

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: worn satin paint, rubber and grilles, bare
# fittings, polished lamps, the running gear's paint, the tail lamps, the indicators and the belt.
ROUGHNESS = [0.5, 0.75, 0.42, 0.2, 0.52, 0.3, 0.3, 0.4]


def plane(a, b, c, solve):
    """The plane through three points, by its other two coordinates in their order: `solve` is the one worked out, 0 for
    x and 2 for z."""
    a, b, c = Vector(a), Vector(b), Vector(c)
    n = (b - a).cross(c - a)
    if solve == 0:
        return lambda y, z: (a.x - (n.y * (y - a.y) + n.z * (z - a.z)) / n.x, y, z)
    return lambda x, y: (x, y, a.z - (n.x * (x - a.x) + n.y * (y - a.y)) / n.z)


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the left side of the hull, and of the turret ahead of the
    bustle, is on the right too, which shows the same place (`surface.mirror_faces`)."""

    def on(face, away=MIDDLE):
        return Wall(r, face, away)

    def eye(wall, u, h, wide=0.1):
        """A handle: a short bar on a plate."""
        wall.plate(box_of(u - wide / 2 - 0.012, u + wide / 2 + 0.012, h - 0.024, h + 0.024), high=0.006, edge=0.008)
        wall.rib((u - wide / 2, h), (u + wide / 2, h), width=0.03, high=0.022)

    def sunk(wall, u, h):
        """A bolt in the bottom of its round hole."""
        r.ringed(wall.spot(u, h), wall.facing(u, h), 0.024, width=0.03, high=-0.014)
        wall.bolt(u, h, radius=0.014, high=0.012)

    def screw(wall, u, h, radius=0.017):
        wall.bolt(u, h, radius=radius, high=0.013)

    up = Vector((0, 0, 1))
    for s in (-1, 1):
        # The thick armour: its three blocks, each of an upper and a lower half, bolted either side of the joint.
        thick = on(side_wall(s, HALF_WIDTH))
        for y in (1.99, 2.6, 3.205):
            thick.seam((y, SKIRT_FOOT), (y, 0.46), width=0.026, deep=0.012)
        thick.seam((ARMOUR_Y[0], 0.12), (3.2, 0.12), width=0.024, deep=0.011)
        for y in (3.12, 2.69, 2.51, 2.08, 1.9, 1.48):
            for z in (0.158, 0.028):
                sunk(thick, y, z)
        # The cheek ahead of it, and the hinges between them.
        for y, z in ((3.42, 0.09), (3.44, -0.24), (3.28, -0.3), (3.3, 0.13)):
            screw(thick, y, z)
        for z in (0.1, -0.33):
            thick.plate(box_of(3.21, 3.25, z - 0.04, z + 0.04), high=-0.02, edge=0.01)
        # The thin skirts: their plates' joints, and the bolts along the top and the foot of each.
        skirt = on(side_wall(s, SKIRT_OUT))
        joints = (1.385, 0.555, -0.297, -1.154, -2.0, -2.845, -3.72)
        for y in joints[1:-1]:
            skirt.seam((y, SKIRT_FOOT), (y, RAIL[0]), width=0.024, deep=0.01)
        for a, b in zip(joints, joints[1:]):
            for k in range(4):
                y = a + (b - a) * (k + 0.5) / 4
                screw(skirt, y, 0.06, 0.016)
                if b > -2.8 and y > -2.62:
                    screw(skirt, y, -0.405, 0.016)
        for z in (-0.12, -0.36):
            screw(skirt, 1.29, z)
        skirt.rib((1.38, SKIRT_FOOT + 0.012), (-2.68, SKIRT_FOOT + 0.012), width=0.026, high=0.006)
        # The step along the boxes, in lengths between its brackets.
        step = on(side_wall(s, 1.765))
        for y in (0.95, -0.3, -1.16, -1.98, -2.8, -3.66):
            step.plate(box_of(y - 0.035, y + 0.035, *RAIL), high=-0.012, edge=0.006)
        # The boxes' own sides: the straps standing on them, the grille, and the lid of the locker behind it.
        box = on(side_wall(s, BOX_HALF))
        for y in (0.88, -0.19):
            box.round("rib", box_of(y - 0.045, y + 0.045, 0.17, 0.41), width=0.026, high=0.014)
        behind = on(side_wall(s, BOX_HALF + 0.003))
        for y in (0.36, -0.62):
            box.seam((y, 0.15), (y, 0.44), width=0.022, deep=0.008)
        behind.round("rib", box_of(-1.175, -0.885, 0.145, 0.43), width=0.03, high=0.012)
        on(side_wall(s, BOX_HALF + 0.007)).louvres([(-1.15, 0.16), (-1.15, 0.415), (-0.91, 0.415), (-0.91, 0.16)], pitch=0.044, deep=0.018)
        behind.round("seam", rounded(-2.28, -1.46, 0.17, 0.44, 0.05), width=0.024, deep=0.01)
        eye(behind, -1.86, 0.39, 0.16)
        for y in (-2.16, -1.58):
            behind.plate(box_of(y - 0.035, y + 0.035, 0.15, 0.235), high=0.016, edge=0.01)
            behind.rib((y - 0.05, 0.17), (y + 0.05, 0.17), width=0.034, high=0.02)
            screw(behind, y, 0.415, 0.016)
        behind.seam((-2.62, 0.15), (-2.62, 0.53), width=0.022, deep=0.008)
        for y in (-2.75, -3.2, -3.65):
            screw(behind, y, 0.2, 0.016)
            screw(behind, y, deck_z(y) - 0.05, 0.016)
        # The nose's corner over the track, bolted on.
        glacis = on(glacis_wall, UNDER)
        glacis.seam((s * 1.01, 3.0), (s * 1.01, 3.49), width=0.022, deep=0.009)
        for x in (1.08, 1.33, 1.6):
            screw(glacis, s * x, 3.44)
            screw(glacis, s * x, 3.06)
        for y in (2.35, 2.72):
            glacis.plate(box_of(s * 1.48 - 0.07, s * 1.48 + 0.07, y - 0.05, y + 0.05), high=0.018, edge=0.01)
            glacis.rib((s * 1.48 - 0.06, y), (s * 1.48 + 0.06, y), width=0.035, high=0.02)
        r.ringed(Vector(glacis_wall(s * 1.5, 3.36)), Vector((0, 0.175, 1)).normalized(), 0.085, width=0.03, high=0.014)
        # The driver's side of the deck: a mirror's foot and the fuel's cap beside the turret.
        top = on(level(ROOF), UNDER)
        for y in (1.2, -0.75):
            r.ringed(Vector((s * 1.45, y, ROOF)), up, 0.1, width=0.03, high=0.014)
            r.bolt(Vector((s * 1.45, y, ROOF)), up, radius=0.026, high=0.02)
        top.seam((s * 1.27, 1.9), (s * 1.27, -1.05), width=0.022, deep=0.008)
        top.bolts((s * 1.6, 1.3), (s * 1.6, -1.0), pitch=0.23, radius=0.017, high=0.013)
        # The fans, in their guards: rings and the bars across them. And the intakes'.
        for (x, y), z, radius, count in ((FANS, FAN_TOP, FAN, 6), (INTAKES, INTAKE_TOP, INTAKE, 3)):
            fan = on(level(z + 0.004), UNDER)
            for k in range(1, count + 1):
                r.ringed(Vector((s * x, y, z + 0.004)), up, (radius - 0.06) * k / count, width=0.034, high=0.018)
            for k in range(4):
                a = math.pi * k / 4
                reach = radius - 0.06
                fan.rib((s * x - reach * math.cos(a), y - reach * math.sin(a)), (s * x + reach * math.cos(a), y + reach * math.sin(a)), width=0.03, high=0.016)
        # The cooling air's outlets, the shackles' brackets, and the guards' folds.
        rear = on(along(TUB_REAR, 0))
        hole = rear.spot(s * 0.8, 0.33 / 0.65)
        for radius in (0.045, 0.09, 0.15):
            r.ringed(hole, rear.facing(s * 0.8, 0.5), radius, width=0.032, high=0.018)
        rear.plate(box_of(s * 0.72 - 0.09, s * 0.72 + 0.09, 0.76, 0.98), high=0.016)
        guard = on(lambda x, z: (s * x, -3.765, z))
        guard.rib((FLAP[0] + 0.02, -0.125), (FLAP[1] - 0.02, -0.125), width=0.03, high=0.012)
        for x in (1.1, 1.62):
            screw(guard, x, 0.02)
            screw(guard, x, -0.31)

        # The turret's wedge: the joint across its side, the bolts that hold it, and the handles along its crease.
        high = on(plane(TOP_OUT, CORNER, CREASE, 0), (0.0, 0.5, 0.85)) if s > 0 else on(lambda y, z: (-plane(TOP_OUT, CORNER, CREASE, 0)(y, z)[0], y, z), (0.0, 0.5, 0.85))
        low = on(lambda y, z: (s * plane(FOOT_OUT, CORNER, CREASE, 0)(y, z)[0], y, z), (0.0, 0.5, 0.85))
        high.seam((1.5, 1.175), (1.275, 0.85), width=0.03, deep=0.014)
        low.seam((1.5, 0.5), (1.275, 0.845), width=0.03, deep=0.014)
        for y, z in ((1.83, 0.93), (1.52, 0.955), (1.24, 0.98), (0.98, 1.03), (0.75, 0.98), (1.02, 0.9), (0.7, 0.9), (1.28, 0.905), (1.75, 1.02)):
            screw(high, y, z, 0.019)
        for y, z in ((1.7, 0.6), (1.3, 0.58), (0.85, 0.58), (1.05, 0.76), (0.6, 0.76)):
            screw(low, y, z, 0.019)
        for y in (1.72, 0.92):
            high.rib((y - 0.22, 0.866), (y + 0.22, 0.866), width=0.034, high=0.02)
            for d in (-0.17, 0.0, 0.17):
                high.plate(box_of(y + d - 0.025, y + d + 0.025, 0.85, 0.9), high=0.014, edge=0.008)
        # Its top and underside, bolted along the edge.
        front = on(lambda x, y: (s * x, y, 2.37 - 0.35 * x - 0.475 * y), MID_TURRET)
        under = on(lambda x, y: (s * x, y, 0.5 * y + 0.34 * x - 0.7), MID_TURRET)
        for k in range(6):
            t = (k + 0.5) / 6
            x, y, _ = between(TIP, CORNER, t)
            screw(front, x, y - 0.09)
            screw(under, x, y - 0.09)
        for x, y in ((0.33, 2.45), (0.4, 2.3), (1.02, 1.95), (1.08, 1.75)):
            screw(front, x, y)
        # The flank behind it, and the smoke dischargers: a rim round each tube and the box's lips.
        wall = on(flank(s), MID_TURRET)
        wall.bolts((-0.1, 1.2), (-0.7, 1.2), pitch=0.2, radius=0.017, high=0.013)
        wall.bolts((-0.12, 0.54), (-0.12, 1.12), pitch=0.29, radius=0.017, high=0.013)
        tubes, corner = on(smoke_wall(s), MID_TURRET), on(smoke_front(s), (s * 1.4, -1.1, 0.95))
        for y, z in SMOKE_TUBES:
            r.ringed(tubes.spot(y, z), tubes.facing(y, z), 0.074, width=0.034, high=0.02)
            r.ringed(tubes.spot(y, z), tubes.facing(y, z), 0.03, width=0.03, high=-0.014)
            r.ringed(corner.spot(0.5, z), corner.facing(0.5, z), 0.066, width=0.032, high=0.018)
        for z in (SMOKE_FOOT + 0.02, SMOKE_TOP - 0.02):
            tubes.rib((-0.88, z), (-1.26, z), width=0.03, high=0.012)
        # The stowage box behind the hatch.
        lid, back = on(level(1.5), MID_TURRET), on(lambda x, z: (s * x, -1.42, z), (0.0, 0.0, 1.4))
        lid.round("seam", box_of(*sorted((s * 0.44, s * 1.0)), -1.29, -0.89), width=0.022, deep=0.008)
        eye(lid, s * 0.72, -1.2, 0.12)
        for x in (0.52, 0.92):
            back.plate(box_of(x - 0.03, x + 0.03, 1.34, 1.42), high=0.016, edge=0.01)

    # The glacis: its plates' joints and their bolts, the driver's hatch behind the periscopes, and the nose.
    glacis = on(glacis_wall, UNDER)
    glacis.seam((-1.6, 3.0), (1.6, 3.0), width=0.026, deep=0.011)
    for x in (-0.95, -0.32, 0.32, 0.95):
        glacis.seam((x, 2.42), (x, 3.0), width=0.022, deep=0.009)
    glacis.seam((-1.6, 2.42), (1.6, 2.42), width=0.024, deep=0.01)
    for x in (-1.2, -0.8, -0.47, -0.17, 0.17, 0.47, 0.8, 1.2):
        for y in (2.5, 2.92):
            screw(glacis, x, y)
    glacis.bolts((-0.9, 3.08), (0.9, 3.08), pitch=0.3, radius=0.017, high=0.013)
    for x in (-0.65, 0.0, 0.65):
        r.ringed(Vector(glacis_wall(x, 3.28)), Vector((0, 0.175, 1)).normalized(), 0.04, width=0.03, high=0.016)
    bevel = on(along((GLACIS[1], NOSE), 0))
    bevel.plate([(-0.2, 0.2), (0.2, 0.2), (0.08, 0.85), (-0.2, 0.85)], high=0.012)
    for x in (-0.14, 0.02):
        bevel.bolt(x, 0.4, radius=0.018, high=0.026)
    nose = on(along((NOSE, TUB_FRONT[0]), 0), (0.0, 0.0, 0.5))
    nose.bolts((-0.9, 0.1), (0.9, 0.1), pitch=0.2, radius=0.017, high=0.013)
    nose.seam((-1.0, 0.22), (1.0, 0.22), width=0.022, deep=0.009)
    hatch = on(level(ROOF), UNDER)
    hatch.round("seam", rounded(0.26, 0.92, 1.5, 1.92, 0.08), width=0.028, deep=0.011)
    hatch.round("seam", rounded(-0.95, -0.35, 1.45, 1.9, 0.05), width=0.024, deep=0.009)
    # The engine deck: its covers' joints and bolts, the bars and the tow cables lying down either side, and the tools.
    deck = on(deck_wall(), UNDER)
    deck.seam((-1.6, -2.3), (1.6, -2.3), width=0.026, deep=0.011)
    deck.seam((0.0, -1.2), (0.0, -2.3), width=0.024, deep=0.01)
    deck.round("seam", box_of(-0.42, 0.42, -2.2, -1.3), width=0.022, deep=0.008)
    for x in (-0.21, 0.21):
        eye(deck, x, -1.4, 0.13)
        eye(deck, x, -2.1, 0.13)
    for s in (-1, 1):
        deck.bolts((s * 1.18, -1.25), (s * 1.18, -3.7), pitch=0.27, radius=0.017, high=0.013)
        cable = [(1.3, -1.35), (1.42, -1.8), (1.5, -2.6), (1.48, -3.3), (1.35, -3.8)]
        for a, b in zip(cable, cable[1:]):
            deck.rib((s * a[0], a[1]), (s * b[0], b[1]), width=0.05, high=0.032)
        for y in (-1.8, -2.6, -3.3):
            x = {-1.8: 1.42, -2.6: 1.5, -3.3: 1.48}[y]
            deck.plate(box_of(s * x - 0.05, s * x + 0.05, y - 0.03, y + 0.03), high=0.02, edge=0.01)
    deck.bolts((-1.1, -3.75), (1.1, -3.75), pitch=0.2, radius=0.017, high=0.013)
    # The tail: the louvres, the frame round them, and under it the hatches and the towing eye between the guards.
    tail, slats = on(tail_wall()), on(tail_wall(0.004))
    for k in range(TAIL_PANELS):
        slats.louvres(tail_panel(k), pitch=0.052, deep=0.024)
    tail.bolts((-1.56, 0.595), (1.56, 0.595), pitch=0.31, radius=0.016, high=0.014)
    rear = on(along(TUB_REAR, 0))
    for x in (-0.33, 0.33):
        rear.round("seam", rounded(x - 0.17, x + 0.17, 0.27, 0.68, 0.06), width=0.024, deep=0.01)
        eye(rear, x, 0.47, 0.12)
    rear.bolts((-0.95, 0.96), (0.95, 0.96), pitch=0.19, radius=0.017, high=0.013)
    rear.plate([(-0.1, 0.55), (0.1, 0.55), (0.07, 0.95), (-0.07, 0.95)], high=0.018)
    rear.rib((0.0, 0.6), (0.0, 0.9), width=0.06, high=0.04)

    # The turret's roof: the plate's bolts, the joints ahead of it, the round vent between the hatches and the covers.
    stand, slope = on(level(STAND), MID_TURRET), on(plane((0.92, 0.28, STAND), (-0.92, 0.28, STAND), (0.6, 0.97, roof(0.97) - 0.01), 2), MID_TURRET)
    slope.bolts((-0.75, 0.36), (0.75, 0.36), pitch=0.25, radius=0.017, high=0.013)
    slope.bolts((-0.55, 0.88), (0.55, 0.88), pitch=0.27, radius=0.017, high=0.013)
    r.ringed(Vector((-0.02, 0.05, STAND)), up, 0.09, width=0.032, high=0.018)
    stand.seam((0.06, 0.26), (0.06, -0.5), width=0.022, deep=0.008)
    for x, y in ((-0.02, -0.55), (0.0, 0.2)):
        eye(stand, x, y, 0.1)
    fall = on(lambda x, y: (x, y, roof(y)), MID_TURRET)
    for x in (-0.27, 0.27):
        fall.seam((x, 2.28), (x, 1.02), width=0.024, deep=0.01)
        fall.bolts((x * 1.22, 2.2), (x * 1.22, 1.1), pitch=0.27, radius=0.017, high=0.013)
        eye(fall, x * 1.7, 1.35, 0.12)
    fall.seam((-1.12, 1.62), (-0.27, 2.26), width=0.024, deep=0.01)
    for a, b in (((-1.05, 1.3), (-0.62, 1.55)), ((-1.05, 1.12), (-0.62, 1.37)), ((-1.05, 0.94), (-0.72, 1.13))):
        fall.rib(a, b, width=0.05, high=0.02)
    over = on(level(CROWN), MID_TURRET)
    over.seam((-1.05, -1.5), (1.05, -1.5), width=0.022, deep=0.008)
    over.round("seam", rounded(-0.95, -0.3, -1.98, -1.58, 0.05), width=0.022, deep=0.008)
    over.round("seam", rounded(0.15, 0.95, -1.98, -1.58, 0.05), width=0.022, deep=0.008)
    for x in (-0.62, 0.55):
        eye(over, x, -1.88, 0.14)
    # The hatches: the bolts round each ring, the lid's joint, hinge and handle.
    for x, y, radius, top in (COMMANDER, LOADER):
        centre = Vector((x, y, top))
        for k in range(12):
            a = 2 * math.pi * k / 12
            r.bolt(centre + Vector(((radius - 0.05) * math.sin(a), (radius - 0.05) * math.cos(a), 0.0)), up, radius=0.016, high=0.018)
        lid = on(level(top + 0.035), MID_TURRET)
        r.ringed(centre + Vector((0, 0, 0.035)), up, radius - 0.19, width=0.03, high=0.012)
        eye(lid, x, y + 0.07, 0.14)
        for d in (-0.1, 0.1):
            lid.rib((x + d, y - 0.12), (x + d, y - 0.25), width=0.045, high=0.026)
    # The sights: frames round their panes, and the lids over the gunner's.
    pane_wall = on(SIGHT_FRONT.face, SIGHT_FRONT.away)
    for pane in SIGHT_PANES:
        pane_wall.round("rib", [(u + (0.012 if u > sum(p[0] for p in pane) / 4 else -0.012), h) for u, h in pane], width=0.026, high=0.012)
    sight_top = on(level(SIGHT_TOP), MID_TURRET)
    sight_top.seam((0.72, 1.24), (0.72, 1.69), width=0.022, deep=0.009)
    for x in (0.52, 0.91):
        sight_top.bolts((x, 1.28), (x, 1.65), pitch=0.18, radius=0.017, high=0.013)
    on(PANORAMA_FRONT.face, PANORAMA_FRONT.away).round("rib", PANORAMA_PANE, width=0.028, high=0.012)
    # The pads in their clips, the bins' joint, lids, handles and catches, and the crosses that hold the racks' links.
    pads = on(flank(-1, 0.045), MID_TURRET)
    for y0, y1 in zip(PADS_Y, PADS_Y[1:]):
        for z0, z1 in zip(PADS_Z, PADS_Z[1:]):
            pads.plate(box_of(y0 + 0.045, y1 - 0.045, z0 + 0.04, z1 - 0.04), high=-0.014, edge=0.012)
    for s in (-1, 1):
        # The bins taper a little otherwise than the wall ahead of them, by less than the relief minds.
        wall = on(flank(s), MID_TURRET)
        wall.seam((BINS_Y - 0.012, 0.69), (BINS_Y - 0.012, 1.235), width=0.028, deep=0.013)
        for y, z in ((-2.2, 1.14), (-2.55, 1.12), (-2.85, 1.08), (-2.2, 0.78), (-2.55, 0.79), (-2.85, 0.8)):
            screw(wall, y, z)
        eye(wall, -2.5, 0.96, 0.16)
    wall = on(flank(1), MID_TURRET)
    wall.round("seam", rounded(-2.0, -1.5, 0.76, 1.14, 0.05), width=0.022, deep=0.009)
    eye(wall, -1.75, 1.08, 0.13)
    bins_top = on(lambda x, y: (x, y, CROWN - (CROWN - 1.205) * (y - BINS_Y) / (REAR_Y - BINS_Y)), MID_TURRET)
    end = on(lambda x, z: (x, REAR_Y, z), MID_TURRET)
    for x0, x1 in (BINS[0], BINS[1]):
        bins_top.round("seam", box_of(x0 + 0.05, x1 - 0.05, -2.9, -2.14), width=0.022, deep=0.008)
        eye(bins_top, (x0 + x1) / 2, -2.8, 0.18)
        end.seam((x0 - 0.1, 1.135), (x1 + 0.1, 1.135), width=0.022, deep=0.009)
        for t in (0.15, 0.85):
            x = x0 + (x1 - x0) * t
            end.plate(box_of(x - 0.03, x + 0.03, 1.1, 1.18), high=0.018, edge=0.01)
    racks = on(lambda x, z: (x, REAR_Y - 0.05, z), MID_TURRET)
    for (x0, x1), (z0, z1) in RACKS:
        racks.seam(((x0 + x1) / 2, z0), ((x0 + x1) / 2, z1), width=0.03, deep=0.016)
        for a, b in ((x0, (x0 + x1) / 2), ((x0 + x1) / 2, x1)):
            racks.rib((a + 0.03, z0 + 0.025), (b - 0.03, z1 - 0.025), width=0.034, high=0.018)
            racks.rib((a + 0.03, z1 - 0.025), (b - 0.03, z0 + 0.025), width=0.034, high=0.018)

    # The gun: the mantlet's bolts, and the bands of the barrel's sleeve, the extractor's rims and the muzzle's collar.
    collar = on(along(MANTLET_LINE, 2), MID_TURRET)
    for x in (-0.18, 0.18):
        for t in (0.15, 0.5, 0.85):
            collar.bolt(x, t, radius=0.017, high=0.013)
    y, out = r.place[:, 1], np.hypot(r.place[:, 0], r.place[:, 2] - TURRET_PIVOT.z)
    for at, wide in ((2.9, 0.03), (FUME[0] + 0.03, 0.03), (FUME[1] - 0.03, 0.03), (3.8, 0.045), (4.82, 0.04), (5.4, 0.03), (LAST - 0.05, 0.04), (6.05, 0.04)):
        band = (np.abs(y - at) < wide) & (out < 0.17) & (y > 2.75)
        r.height[band] += 0.014 * (1.0 - surface.step(0.5 * wide, 0.8 * wide, np.abs(y[band] - at)))

    machine_gun_detail(r, lambda x, y, up: TURRET_PIVOT + MG_AT + Vector((x, y - MG_BACK, up)))
    surface.wheel_relief(r, KINDS, WHEEL_DEPTH, bolts=8, size=0.018)


def seldom_seen(p, normal):
    """How finely a face whose middle is at `p` is laid out: the skirts' insides, the hull behind the wheels and the
    belly are glimpsed at most, the roof is under the turret, and the decks are seen from further off than the sides."""
    if (abs(p.x) > 1.6 and normal.x * p.x < -0.5) or (abs(p.x) < 1.1 and p.z < 0.12 and abs(normal.x) > 0.8) or normal.z < -0.6:
        return 0.35
    # The walls of the slot between the wedge's halves, and of the gap between the bins.
    if abs(p.x) < CHANNEL + 0.01 and 0.5 < p.z < CROWN and p.y < 2.75 and abs(normal.x) > 0.8:
        return 0.35
    if normal.z > 0.9 and p.z < BASE and math.hypot(p.x, p.y - TURRET_PIVOT.y) < 1.25:
        return 0.3
    return 0.85 if normal.z > 0.9 else 1.0


if "--plain" not in argv:
    KINDS, copies = surface.wheel_kinds([o for o in wheel_objects if not o.name.endswith("far")])
    near_hull = [hull_obj, *track_objects, *(o for o in wheel_objects if not o.name.endswith("far"))]
    turning = [turret_obj, gun_obj, mg_obj, mg_gun_obj]
    around = {o.name: near_hull for o in [hull_obj, *KINDS]} | {o.name: [o] for o in turning}
    surface.unwrap(
        [hull_obj, *turning, *KINDS],
        around,
        set(),
        # The turret's roof, its bustle and the machine gun differ from side to side.
        apart=lambda p: p.z > 1.2 or (p.z > 0.66 and p.y < -1.4),
        coarse=seldom_seen,
    )
    surface.lay_as(copies, KINDS)
    for o in wheel_objects:
        if o.name.endswith("far"):
            surface.lay_flat(o)
    # What shades the hull in the turret's place, whichever way it points.
    disc_over = Part("over")
    disc_over.cylinder((TURRET_PIVOT.x, TURRET_PIVOT.y, 0.82), 1.4, 0.6, PAINT, segments=32)
    over = disc_over.build()
    bpy.context.view_layer.update()
    baked = surface.Bake([([hull_obj], [*near_hull, over])] + [([o], []) for o in [*turning, *KINDS]], ROUGHNESS, set(), 1024)
    bpy.data.objects.remove(over)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *track_objects, turret_obj, gun_obj, mg_obj, mg_gun_obj, *wheel_objects]
print("tris:", sum(len(p.vertices) - 2 for o in everything if not o.name.endswith("far") for p in o.data.polygons))
print("body tris:", ", ".join(f"{o.name} {sum(len(p.vertices) - 2 for p in o.data.polygons)}" for o in (hull_obj, turret_obj, gun_obj, mg_obj, mg_gun_obj)))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 9.9, RIDE)
