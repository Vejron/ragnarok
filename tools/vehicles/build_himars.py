"""
Builds the M142 HIMARS (a six-wheeled truck with a pack of six guided rockets) and exports it to
client/public/models/himars.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_himars.py -- \
        [--out client/public/models/himars.glb] [--preview DIR] [--plain] [--keep DIR] [--raise RADIANS]

Its surface (panel joints, bolts, rivets, door seams, hinges, louvres, tread, rounded edges, ambient occlusion and
roughness) is baked beside it into himars.normal.ktx2 and himars.surface.ktx2 (`surface.py`), which takes about a
minute; `--plain` leaves that out, for a quick look at the shape, `--keep` leaves the pictures as PNGs in a directory,
and `--raise` lifts the pack in the preview alone.

Everything is procedural, under 6,000 triangles with its six wheels. Its sizes were read off pictures from the side and
the front, by the size of its tyres.

Conventions (as build_amv.py)
  * Blender: Z up, the vehicle faces +Y, its right hand side is +X. The glTF exporter turns that into Y up,
    facing -Z, which is the game's vehicle frame, so a game point (x, y, z) is Blender (x, -z, y).
  * Origin is the centre of the chassis' box (HIMARS_HALF_EXTENTS), HIMARS_RIDE_HEIGHT above the ground. Heights
    here are above the ground, as they were read, and `at` puts them in that frame.
  * Nodes the game looks up by name, as any car's (`render/car.ts`):
      `body`            everything fixed to the chassis
      `pivot_*`/`wheel_*`  a wheel and what it steers and bounces on: `FL`, `RL2`, `RL` and the same on the right
      `seat_0`, `seat_1`   where each of the crew's head is
      `turret`          origin on the ring it turns on (HIMARS_RING): the base frame under the pack
      `ram`             child of `turret`, origin on its foot (RAM_FOOT): the two rams' cylinders, lying along +Y
      `gun`             child of `turret`, origin on the hinge at the back (HIMARS_HINGE): the whole pack, front rising
      `rod`             child of `gun`, origin on its eye (RAM_EYE): the two rams' rods, lying along -Y to the foot
      `cell_1` to `cell_6`  children of `gun`: the lid over each tube's mouth, in the order they fire (HIMARS_CELLS),
                        which goes with its rocket and leaves the dark bore behind it
  * Only what is seen from its edge or casts a shadow is a solid. A change of colour on a flat wall (a pane, a grille, a
    lamp) is a `sheet` just off it; joints, bolts, hinges and rivets are in the baked surface alone (`detail`).
  * Materials: `paint` is given its colour per vehicle at runtime; `wheel` (the rims) is its green too, for good; `lamp` (the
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
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/himars.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with HIMARS_* in crates/shared/src/vehicles/himars.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.05  # the ground below the origin
AXLES = (("F", 2.48), ("R2", -1.35), ("R", -2.77))  # HIMARS_AXLES_Z, forward
TRACK_HALF = 1.0
WHEEL_RADIUS, WHEEL_WIDTH, RIM = 0.58, 0.42, 0.385
RING = Vector((0.0, -2.4, 0.43))  # HIMARS_RING
HINGE = RING + Vector((0.0, -1.35, 0.0))  # HIMARS_HINGE, in the hull's frame
CELLS = [(x, 3.865, z) for z in (0.715, 0.375) for x in (-0.35, 0.0, 0.35)]  # HIMARS_CELLS, from the hinge
TUBE = 0.155  # each tube's radius
# The rams that lift the pack: their foot from the ring and their eye on the pack from the hinge (`RAM` in render/himars.ts).
RAM_FOOT, RAM_EYE = Vector((0.0, 0.93, 0.05)), Vector((0.0, 1.39, 0.11))
RAM_X = 0.5
SEATS = ((-0.5, 2.75, 1.3), (0.5, 2.75, 1.3))

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)

# The AMV's, but for rims in the green of the truck.
MATERIALS[:] = [
    material("paint", (0.1, 0.115, 0.094)),
    material("dark", (0.05, 0.05, 0.048)),
    material("metal", (0.12, 0.128, 0.113)),
    material("steel", (0.6, 0.6, 0.56)),
    material("wheel", (0.1, 0.117, 0.083)),
    material("red", (0.55, 0.05, 0.02)),
    material("glass", (0.05, 0.065, 0.13)),
    material("amber", (0.6, 0.2, 0.02)),
    material("lamp", (0.95, 0.93, 0.85)),
]
PAINT, DARK, METAL, STEEL, WHEEL, RED, GLASS, AMBER, LAMP = range(9)
SIDES = (-1, 1)


def at(x, y, h):
    """The point `h` above the ground, in the hull's frame."""
    return (x, y, h - RIDE)


def both(points):
    """`points` given for the right side, and their mirror images."""
    return [(s * x, y, z) for s in SIDES for x, y, z in points]


def bar_of(x, outline):
    """The corners of a side `outline`, (forward, height above the ground), at each x of `x`."""
    return [at(u, y, h) for u in x for y, h in outline]


def block(part, x, y, h, mat, origin=(0.0, 0.0, 0.0)):
    """An upright box from its bounds, each a pair."""
    convex(part, [Vector(at(u, v, w)) - Vector(origin) for u in x for v in y for w in h], mat)


def span(s, near, far):
    """The bounds across of what lies from `near` to `far` out on side `s`."""
    return tuple(sorted((s * near, s * far)))


def bent(part, points, width, mat):
    """A bent square bar through `points`."""
    for a, b in zip(points, points[1:]):
        part.bar(a, b, width, width, mat)


# --------------------------------------------------------------------------------------------------
# The cab: one faceted solid, wide at its waist, leaning in to the roof and to its foot, cut away behind the front wheels
# --------------------------------------------------------------------------------------------------
ROOF, WAIST, CHIN, FOOT = 2.88, 2.14, 1.48, 1.33
ROOF_HALF, WAIST_HALF = 0.84, 1.07
BACK = 1.89
SCREEN_LEAN = (3.80 - 3.36) / (ROOF - WAIST)  # how far the windscreen leans back for each metre up


def cab_x(h):
    """How far out the cab's side is."""
    return WAIST_HALF - (0.311 * (h - WAIST) if h > WAIST else 0.185 * (WAIST - h))


def cab_front(h):
    return 3.80 - SCREEN_LEAN * (h - WAIST) if h > WAIST else 3.80 + 0.075 * (WAIST - h)


def cab_side(s):
    """By (forward, height above the ground)."""
    return lambda y, h: at(s * cab_x(h), y, h)


def cab_face(x, h):
    """By (across, height above the ground)."""
    return at(x, cab_front(h), h)


SOFT = 0.07  # the waist is drawn as a narrow band this far either side of it
hull, on_hull = Part("body"), []
IN_CAB = at(0.0, 2.8, 2.1)
cab = Shell(both([
    *(at(cab_x(h), y, h) for h in (ROOF, WAIST + SOFT, WAIST - SOFT, CHIN) for y in ((cab_front(h),) if h == CHIN else (cab_front(h), BACK))),
    at(cab_x(FOOT), 3.64, FOOT), at(cab_x(FOOT), 3.05, FOOT), at(cab_x(1.5), 2.4, 1.5),
]), PAINT)
cab.cut(bar_of((-2, 2), [(1.5, 2.13), (BACK, 2.13), (2.25, 1.95), (2.4, 1.5), (2.3, 1.2), (1.5, 1.2)]), PAINT)
tidy(cab).even().into(hull, Vector())
face = Wall(None, cab_face, IN_CAB)
for s in SIDES:
    sheet(on_hull, face, [(s * x, h) for x, h in ((0.15, 2.385), (0.70, 2.385), (0.665, 2.70), (0.15, 2.70))], 0.006, GLASS)
    flank = Wall(None, cab_side(s), IN_CAB)
    sheet(on_hull, flank, [(3.18, 2.5), (2.91, 2.5), (2.91, 2.64), (3.12, 2.64)], 0.006, GLASS)
# The radiator's mesh, in four panes.
GRILLE = [(x, h) for x in ((-0.33, -0.015), (0.015, 0.33)) for h in ((1.515, 1.645), (1.675, 1.825))]
for x, h in GRILLE:
    sheet(on_hull, face, box_of(*x, *h), 0.004, DARK)
# The lip over the windscreen with its five markers, the hatch and its hinge, and a lifting eye in each corner.
convex(hull, bar_of((-0.74, 0.74), [(3.33, ROOF - 0.02), (3.42, ROOF - 0.03), (3.40, ROOF + 0.045), (3.33, ROOF + 0.045)]), PAINT)
lip = Wall(None, lambda x, h: at(x, 3.42 - 0.27 * (h - ROOF + 0.03), h), IN_CAB)
for x in (-0.6, -0.23, 0.0, 0.23, 0.6):
    sheet(on_hull, lip, box_of(x - 0.062, x + 0.062, ROOF - 0.018, ROOF + 0.032), 0.012, AMBER)
HATCH = [(0.1 + 0.4 * math.cos(a), 2.62 + 0.4 * math.sin(a)) for a in (2 * math.pi * (k + 0.5) / 10 for k in range(10))]
convex(hull, [at(0.1 + (x - 0.1) * k, 2.62 + (y - 2.62) * k, h) for x, y in HATCH for k, h in ((1.0, ROOF - 0.02), (0.93, ROOF + 0.05))], PAINT)
hull.cylinder(at(0.1, 2.16, ROOF + 0.06), 0.045, 0.62, PAINT, axis="X", segments=6)
for x in (-0.16, 0.36):
    convex(hull, bar_of((x - 0.045, x + 0.045), [(2.08, ROOF - 0.02), (2.09, ROOF + 0.1), (2.2, ROOF + 0.12), (2.34, ROOF + 0.03), (2.34, ROOF - 0.02)]), PAINT)
for s in SIDES:
    for y in (3.26, 1.96):
        block(hull, span(s, 0.76, 0.81), (y - 0.025, y + 0.025), (ROOF - 0.02, ROOF + 0.09), PAINT)
    # The mirrors on their arms.
    bent(hull, [at(s * 0.9, 3.3, 2.72), at(s * 1.22, 3.42, 2.66), at(s * 1.25, 3.42, 2.5)], 0.028, PAINT)
    block(hull, span(s, 1.17, 1.33), (3.40, 3.46), (2.12, 2.54), DARK)
    # A grab rail behind each door.
    bent(hull, [at(s * cab_x(2.40), 2.5, 2.40), at(s * (cab_x(2.36) + 0.07), 2.5, 2.36), at(s * (cab_x(1.8) + 0.07), 2.62, 1.8), at(s * cab_x(1.74), 2.64, 1.74)], 0.026, PAINT)

# --------------------------------------------------------------------------------------------------
# The chassis: rails, bumper, wings and steps, and what hangs either side between the wheels
# --------------------------------------------------------------------------------------------------
RAIL_HALF, RAIL_FOOT, DECK = 0.47, 0.98, 1.37
convex(hull, bar_of((-RAIL_HALF, RAIL_HALF), [(-3.25, DECK), (-3.5, DECK - 0.12), (-3.5, RAIL_FOOT), (3.3, RAIL_FOOT), (3.3, DECK - 0.06), (2.0, DECK)]), PAINT)
# The engine under the cab, the axles and the shaft between them.
block(hull, (-0.62, 0.62), (1.75, 3.5), (0.72, 1.36), DARK)
block(hull, (-0.09, 0.09), (-2.8, 1.8), (0.52, 0.7), DARK)
for _, y in AXLES:
    hull.cylinder(at(0.0, y, WHEEL_RADIUS), 0.11, 1.7, DARK, axis="X", segments=6)
    convex(hull, [at(x, y + v, WHEEL_RADIUS + w) for x, v, w in ((0.0, 0.26, 0.0), (0.0, -0.26, 0.0), (0.0, 0.0, 0.26), (0.0, 0.0, -0.24), (-0.3, 0.0, 0.0), (0.3, 0.0, 0.0))], DARK)
for s in SIDES:
    # The springs between the rear wheels.
    convex(hull, bar_of(span(s, 0.5, 0.68), [(-1.62, 0.84), (-2.5, 0.84), (-2.3, 1.06), (-1.82, 1.06)]), DARK)

# The bumper: a flat front whose corners sweep back, notched in the middle for the winch.
BUMPER, BUMPER_FOOT = 4.01, 0.82
bumper = Shell(both([
    at(1.0, BUMPER, 1.2), at(1.0, BUMPER, 0.93), at(0.93, 3.88, BUMPER_FOOT), at(1.17, 3.82, 1.2), at(1.17, 3.82, 0.94), at(1.12, 3.76, 0.85),
    at(1.17, 3.6, 1.2), at(1.17, 3.6, 0.94), at(1.0, 3.6, BUMPER_FOOT),
]), PAINT)
bumper.cut([at(x, y, h) for y in (3.4, 4.2) for x, h in ((-0.13, 1.04), (0.13, 1.04), (0.26, 1.25), (-0.26, 1.25))], DARK)
for s in SIDES:
    # The pockets the towing shackles hang in.
    bumper.cut([at(s * x, y, h) for x in (0.31, 0.47) for y in (3.93, 4.2) for h in (0.86, 1.14)], PAINT)
tidy(bumper, 0.006).even().into(hull, Vector())
nose = Wall(None, lambda x, h: at(x, BUMPER, h), at(0, 0, 1))
for s in SIDES:
    sheet(on_hull, nose, disc(s * 0.66, 1.05, 0.092, 10), 0.008, LAMP)
    sheet(on_hull, nose, disc(s * 0.875, 1.05, 0.082, 10), 0.008, AMBER)
    corner = Wall(None, lambda x, h, s=s: at(s * 1.17, x, h), at(0, 0, 1))
    sheet(on_hull, corner, disc(3.72, 1.07, 0.052, 8), 0.006, AMBER)
    # A shackle: its lug and the bow that hangs from it.
    block(hull, span(s, 0.36, 0.42), (3.92, 4.07), (1.0, 1.11), PAINT)
    bent(hull, [at(s * 0.34, 4.05, 1.06), at(s * 0.34, 4.07, 0.92), at(s * 0.44, 4.07, 0.92), at(s * 0.44, 4.05, 1.06)], 0.028, METAL)
# The guard sloping back under it, with its slots.
GUARD = lambda y: 0.80 - 0.38 * (3.82 - y)
convex(hull, both([at(x, y, GUARD(y) + by) for x, y in ((0.74, 3.82), (0.5, 3.1)) for by in (0.0, 0.045)]), PAINT)
under = Wall(None, lambda x, y: at(x, y, GUARD(y)), at(0, 3.4, 3.0))
for s in SIDES:
    for a, b in ((3.72, 3.5), (3.46, 3.24)):
        sheet(on_hull, under, [(s * x, y) for x, y in ((0.03, a), (0.55, a), (0.5, b), (0.03, b))], 0.004, DARK)

for s in SIDES:
    # The wing over the front wheel: a deck, and a broad strut down to the steps.
    out, near = 1.17, 0.84
    convex(hull, bar_of(span(s, 0.7, out), [(2.96, 1.46), (2.94, 1.50), (1.93, 1.50), (1.93, 1.46)]), PAINT)
    convex(hull, bar_of(span(s, near, out), [(2.96, 1.50), (2.90, 1.48), (3.22, 0.90), (3.28, 0.92)]), PAINT)
    block(hull, span(s, near, out), (3.18, 3.66), (1.17, 1.205), PAINT)
    block(hull, span(s, near, out), (3.2, 3.66), (0.86, 0.895), PAINT)
    block(hull, span(s, 0.86, 0.98), (3.3, 3.62), (0.895, 1.17), DARK)
    bent(hull, [at(s * 1.13, 3.6, 0.87), at(s * 1.13, 3.6, 0.57), at(s * 1.13, 3.3, 0.57), at(s * 1.13, 3.3, 0.87)], 0.035, PAINT)
    # Brackets that hold up the boxes behind the cab.
    block(hull, span(s, 0.47, 0.6), (1.52, 1.68), (1.1, 1.56), PAINT)

# Behind the cab: a tall locker on the right, the generator's box across the truck, the air filter and its stack on the left.
LOCKER = ((-0.34, 1.15), (1.31, 1.83), (1.56, 2.42))
block(hull, *LOCKER, PAINT)
block(hull, (-0.2, 1.02), (1.36, 1.78), (2.40, 2.52), PAINT)
POWER = ((-1.16, 1.16), (0.47, 1.28), (1.49, 2.17))
block(hull, *POWER, PAINT)
for x in (-0.95, 0.95):
    for y in (0.52, 1.14):
        block(hull, (x - 0.05, x + 0.05), (y, y + 0.08), (1.33, 1.5), PAINT)
    block(hull, (x - 0.05, x + 0.05), (0.5, 1.26), (1.3, 1.36), PAINT)
block(hull, (-1.0, 1.0), (0.56, 0.68), (1.3, 1.36), PAINT)
tail_power = Wall(None, lambda x, h: at(x, POWER[1][0], h), at(0, 1, 1.8))
sheet(on_hull, tail_power, box_of(-0.62, 0.2, 1.56, 2.1), 0.005, DARK)
hull.cylinder(at(-0.83, 1.53, 1.78), 0.195, 0.62, PAINT, axis="X", segments=12, smooth=True)
hull.cylinder(at(-0.86, 1.86, 1.7), 0.08, 0.3, PAINT, axis="X", segments=8, smooth=True)
hull.cylinder(at(-0.78, 1.56, 2.28), 0.1, 0.8, DARK, segments=10, smooth=True)
convex(hull, bar_of((-0.89, -0.67), [(1.66, 2.62), (1.46, 2.62), (1.42, 2.74), (1.42, 2.9), (1.66, 2.9)]), DARK)

# On the right the fuel tank, its long edges rounded, and a tool box under a sloping lid.
TANK = [(x, h) for x, h in ((0.5, 0.92), (0.54, 0.88), (1.09, 0.88), (1.17, 0.96), (1.17, 1.24), (1.09, 1.32), (0.54, 1.32), (0.5, 1.28))]
convex(hull, [at(x, y, h) for x, h in TANK for y in (0.42, 1.52)], PAINT)
hull.cylinder(at(0.98, 1.38, 1.34), 0.055, 0.05, METAL, segments=8)
convex(hull, [at(x, y, h) for x, h in ((0.47, 0.72), (1.14, 0.72), (1.14, 0.98), (0.47, 1.2)) for y in (-0.72, 0.32)], PAINT)
convex(hull, [at(x, y, h) for x, h in ((0.8, 0.98), (1.18, 0.965), (1.18, 1.0), (0.8, 1.12)) for y in (-0.74, 0.34)], PAINT)
# On the left the batteries under a black cover, with three air tanks in the tray below, and a locker.
block(hull, (-1.14, -0.47), (0.47, 1.27), (0.9, 1.24), DARK)
block(hull, (-1.1, -0.47), (0.45, 1.3), (0.55, 0.9), PAINT)
for y in (0.6, 0.875, 1.15):
    # A tank's round end, standing out of the tray.
    ring = [at(-1.1, y + 0.115 * math.cos(a), 0.74 + 0.115 * math.sin(a)) for a in (2 * math.pi * k / 8 for k in range(8))]
    convex(hull, ring + [at(-1.16, y + 0.07 * math.cos(a), 0.74 + 0.07 * math.sin(a)) for a in (2 * math.pi * k / 8 for k in range(8))], PAINT)
block(hull, (-1.15, -0.47), (-0.75, 0.34), (0.72, 1.22), PAINT)

# The tail: a deck across it with a lamp box on each side, the hook and the bar under them.
convex(hull, bar_of((-0.62, 0.62), [(-3.42, 1.1), (-3.42, 1.25), (-3.95, 1.25), (-3.95, 1.1)]), PAINT)
for s in SIDES:
    block(hull, span(s, 0.6, 1.17), (-4.01, -3.6), (0.98, 1.25), PAINT)
    back = Wall(None, lambda x, h: at(x, -4.01, h), at(0, 0, 1))
    sheet(on_hull, back, disc(s * 0.8, 1.13, 0.06, 8), 0.006, RED)
    sheet(on_hull, back, disc(s * 1.07, 1.06, 0.05, 8), 0.006, RED)
    sheet(on_hull, back, box_of(*span(s, 1.0, 1.12), 1.15, 1.2), 0.006, AMBER)
    end = Wall(None, lambda y, h, s=s: at(s * 1.17, y, h), at(0, 0, 1))
    sheet(on_hull, end, disc(-3.8, 1.08, 0.052, 8), 0.006, RED)
    bent(hull, [at(s * 0.46, -3.93, 1.12), at(s * 0.46, -4.03, 0.98), at(s * 0.56, -4.03, 0.98), at(s * 0.56, -3.93, 1.12)], 0.03, METAL)
    block(hull, span(s, 0.42, 0.5), (-3.62, -3.52), (0.7, 1.0), DARK)
block(hull, (-0.76, 0.76), (-3.66, -3.56), (0.66, 0.76), PAINT)
bent(hull, [at(0, -3.5, 0.93), at(0, -3.8, 0.93), at(0, -3.88, 0.84), at(0, -3.78, 0.78)], 0.07, METAL)
hull_obj = finish(hull, on_hull)


# --------------------------------------------------------------------------------------------------
# The base the pack turns on: a ring, a beam along either side to the hinge at the back, and the rams' feet in front
# --------------------------------------------------------------------------------------------------
turret = Part("turret", location=RING)
T = lambda x, y, h: Vector(at(x, y, h)) - RING
turret.cylinder(T(0, RING.y, 1.405), 0.8, 0.06, METAL, segments=16)
BEAM = (0.6, 0.8)
for s in SIDES:
    convex(turret, [T(x, y, h) for x in span(s, *BEAM) for y, h in ((-1.4, 1.435), (-1.4, 1.60), (-3.70, 1.55), (-3.84, 1.50), (-3.84, 1.44), (-3.76, 1.435))], PAINT)
    convex(turret, [T(x, y, h) for x in span(s, 0.4, 0.86) for y in (-1.24, -1.47) for h in (1.42, 1.61)], PAINT)
    turret.cylinder(T(s * 0.87, -1.36, 1.52), 0.075, 0.03, METAL, axis="X", segments=6)
convex(turret, [T(x, y, h) for x in (-0.61, 0.61) for y in (-3.55, -3.72) for h in (1.44, 1.54)], PAINT)
block(turret, (-0.4, 0.4), (-1.42, -1.28), (1.44, 1.58), DARK, RING)
turret_obj = turret.build()

ram = Part("ram", location=RAM_FOOT, parent=turret_obj)
for s in SIDES:
    ram.cylinder((s * RAM_X, 0.40, 0.0), 0.06, 0.84, PAINT, axis="Y", segments=8, smooth=True)
ram_obj = ram.build()

# --------------------------------------------------------------------------------------------------
# The pack, drawn lying flat: a long box either side, the pod of six tubes between them, and over it the hoist that
# lifts a new pod aboard, whose two booms reach out ahead to a frame
# --------------------------------------------------------------------------------------------------
gun, on_gun = Part("gun", location=HINGE - RING, parent=turret_obj), []
G = lambda x, y, h: Vector(at(x, y, h)) - HINGE
REAR, SOLE, TOP, STEP = -4.12, 1.645, 2.55, 2.31
INNER, INNER_TOP, OUTER = 0.60, 0.74, 1.2
SOLE_IN = 1.70  # the sole rises a little to its outer edge
NEAR, UPPER = -0.13, -0.41  # where the lower part and the upper part of a box begin
# The left box, and its mirror image: they share their place in the baked picture.
lower = [(INNER, NEAR, SOLE), (OUTER, NEAR, SOLE_IN), (OUTER, NEAR - 0.05, STEP), (INNER + 0.1, NEAR - 0.05, STEP)]
upper = ((OUTER, STEP - 0.1), (INNER + 0.0775, STEP - 0.1), (INNER_TOP, TOP), (OUTER - 0.02, TOP), (OUTER, TOP - 0.02))
box = Shell([G(-x, y, h) for x, y, h in [*lower, (INNER, -4.0, SOLE), (OUTER, -4.0, SOLE_IN), (OUTER, REAR, SOLE_IN + 0.08), (INNER, REAR, SOLE + 0.1), (OUTER, REAR, STEP), (INNER + 0.1, REAR, STEP)]], PAINT)
box.join([G(-x, y, h) for x, h in upper for y in (UPPER, REAR)], PAINT)
tidy(box, 0.006).even().into(gun, Vector())
for s in SIDES:
    # The boom along the top of it, and the screw that runs it out.
    block(gun, span(s, 0.585, 0.725), (-4.0, 0.80), (2.41, 2.55), PAINT, HINGE)
    gun.cylinder(G(s * 0.79, 0.12, 2.43), 0.048, 1.28, PAINT, axis="Y", segments=6, smooth=True)
    gun.cylinder(G(s * 0.79, 0.78, 2.43), 0.07, 0.07, PAINT, axis="Y", segments=8)
    # The hinge's knuckles.
    gun.cylinder(G(s * 0.84, HINGE.y, 1.50), 0.09, 0.07, METAL, axis="X", segments=8)
    convex(gun, [G(s * x, y, h) for x in (0.81, 0.87) for y, h in ((-3.85, 1.50), (-3.65, 1.50), (-3.6, 1.72), (-3.95, 1.72))], PAINT)
# The frame the booms carry: an arch with its upper corners cut off.
FRAME = ((0.80, 2.33), (0.80, 2.68), (0.72, 2.83))
arch = Shell([G(s * x, y, h) for s in SIDES for x, h in FRAME for y in (0.74, 0.94)], PAINT)
arch.cut([G(x, y, h) for x in (-0.58, 0.58) for y in (0.5, 1.2) for h in (2.2, 2.69)], PAINT)
tidy(arch, 0.006).into(gun, Vector())
# The pod: a frame at each end and one in the middle, and the tubes through them.
for y0, y1 in ((0.01, 0.085), (-2.2, -2.12), (-4.06, -3.98)):
    block(gun, (-0.555, 0.555), (y0, y1), (1.67, 2.385), PAINT, HINGE)
SEG = 12
for x, y, z in CELLS:
    rings = [[gun.bm.verts.new((x + r * math.cos(a), v, z + r * math.sin(a))) for a in (2 * math.pi * (k + 0.5) / SEG for k in range(SEG))] for r, v in ((TUBE, 0.0 - 0.345), (TUBE, y), (TUBE - 0.02, y), (TUBE - 0.02, y - 0.024))]
    for n, (a, b) in enumerate(zip(rings, rings[1:])):
        for k in range(SEG):
            made = gun.bm.faces.new((a[k], a[(k + 1) % SEG], b[(k + 1) % SEG], b[k]))
            made.smooth, made.material_index = n != 1, DARK if n == 2 else PAINT
    gun.bm.faces.new(rings[-1]).material_index = DARK
    gun.bm.faces.new(rings[0]).material_index = PAINT
    for r in rings[:3]:
        for k in range(SEG):
            gun.bm.edges.get((r[k], r[(k + 1) % SEG])).smooth = False
# Under it, the beams it rests on, with the rams' eyes on the first.
for y, wide in ((HINGE.y + RAM_EYE.y, 0.13), (-0.9, 0.1), (-3.4, 0.12)):
    block(gun, (-0.62, 0.62), (y - wide / 2, y + wide / 2), (1.61, 1.68), PAINT, HINGE)
# Over it the hoist: a plate on two rails, its hump and the box across its back.
convex(gun, [G(s * x, y, h) for s in SIDES for x, y, h in ((0.52, -1.72, 2.52), (0.30, -1.05, 2.66), (0.30, -1.05, 2.70), (0.46, -1.35, 2.74), (0.46, -1.72, 2.74), (0.52, -1.72, 2.56))], PAINT)
for s in SIDES:
    block(gun, span(s, 0.42, 0.5), (-2.8, -1.7), (2.5, 2.64), PAINT, HINGE)
convex(gun, [G(x, y, h) for x, h in ((-0.5, 2.5), (0.5, 2.5), (0.5, 2.62), (0.22, 2.75), (-0.22, 2.75), (-0.5, 2.62)) for y in (-2.36, -2.46)], PAINT)
block(gun, (-0.6, 0.6), (-2.95, -2.77), (2.48, 2.66), PAINT, HINGE)
gun.cylinder(G(0, -2.06, 2.57), 0.075, 0.86, METAL, axis="X", segments=8, smooth=True)
gun_obj = finish(gun, on_gun)

rod = Part("rod", location=RAM_EYE, parent=gun_obj)
for s in SIDES:
    rod.cylinder((s * RAM_X, -0.0, 0.0), 0.05, 0.1, METAL, axis="X", segments=6)
    rod.cylinder((s * RAM_X, 0.52, 0.0), 0.038, 1.04, STEEL, axis="Y", segments=6, smooth=True)
rod_obj = rod.build()

lids = []
for index, (x, y, z) in enumerate(CELLS):
    lid = Part(f"cell_{index + 1}", location=(x, y, z), parent=gun_obj)
    lid.bm.faces.new([lid.bm.verts.new((r * math.cos(a), 0.006, r * math.sin(a))) for r in (TUBE - 0.012,) for a in (-2 * math.pi * (k + 0.5) / SEG for k in range(SEG))]).material_index = PAINT
    made = lid.build()
    # Flat and open, so it is turned to look ahead by hand.
    if made.data.polygons[0].normal.y < 0:
        made.data.flip_normals()
    lids.append(made)


# --------------------------------------------------------------------------------------------------
# Wheels: a tall tyre round a dished rim, with the hub standing out of it. The three on a side are one mesh.
# --------------------------------------------------------------------------------------------------
def empty(name, where):
    made = bpy.data.objects.new(name, None)
    made.location = where
    bpy.context.scene.collection.objects.link(made)
    return made


DISH, FLANGE, CAP = 0.06, 0.12, 0.2  # how far out the dish's floor, the hub's flange and its cap are


def wheel_mesh(name, out):
    part = Part(name)
    half = WHEEL_WIDTH / 2
    line = [(CAP, 0.0, WHEEL), (CAP, 0.075, WHEEL), (CAP - 0.02, 0.105, WHEEL), (FLANGE, 0.12, WHEEL), (FLANGE - 0.01, 0.225, WHEEL), (DISH, 0.255, WHEEL), (0.15, 0.345, WHEEL), (0.165, RIM, DARK), (half, 0.49, DARK), (0.17, WHEEL_RADIUS, DARK), (-0.17, WHEEL_RADIUS, DARK), (-0.17, 0.0, DARK)]
    part.lathe([(out * x, r, mat) for x, r, mat in line], segments=18, crease=math.radians(30))
    return part.build()


wheels, meshes = [], {}
for axle, y in AXLES:
    for label, s in (("L", -1), ("R", 1)):
        tag = axle[0] + label + axle[1:]
        pivot = empty(f"pivot_{tag}", at(s * TRACK_HALF, y, WHEEL_RADIUS))
        if label in meshes:
            made = bpy.data.objects.new(f"wheel_{tag}", meshes[label])
            bpy.context.scene.collection.objects.link(made)
        else:
            made = wheel_mesh(f"wheel_{tag}", s)
            meshes[label] = made.data
        made.parent = pivot
        wheels.append(made)
for index, head in enumerate(SEATS):
    empty(f"seat_{index}", head)

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
turret_obj.parent = hull_obj


def aim_rams(pitch):
    """Lays the rams along the line between their feet and their eyes with the pack raised by `pitch`, as the game does."""
    foot, eye = RAM_FOOT - (HINGE - RING), RAM_EYE
    raised = Vector((0.0, eye.y * math.cos(pitch) - eye.z * math.sin(pitch), eye.y * math.sin(pitch) + eye.z * math.cos(pitch)))
    along = foot - raised
    slope = math.atan2(along.z, along.y)
    ram_obj.rotation_euler = (slope + math.pi, 0.0, 0.0)
    rod_obj.rotation_euler = (slope - pitch, 0.0, 0.0)


aim_rams(0.0)
bpy.context.view_layer.update()
PACK = [gun_obj, *lids]
surface.drop_unseen(hull_obj, [hull_obj], {GLASS})
surface.drop_unseen(turret_obj, [turret_obj], {GLASS})
surface.drop_unseen(gun_obj, [gun_obj], {GLASS})

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: matt paint, rubber, bare fittings, polished rods,
# the rims' paint, tail lamps, panes (not baked), markers and headlamps.
ROUGHNESS = [0.68, 0.8, 0.5, 0.25, 0.62, 0.3, 0.1, 0.35, 0.2]


def wheel_detail(r, middle, out):
    """A wheel's detail, its middle at `middle` and its outer face along `out`: the hub's bolts, the ring of bolts that
    holds the rim, the tyre's bead and its deep blocks."""
    around = lambda radius, count, turn=0.0: (Vector((0, radius * math.cos(a), radius * math.sin(a))) for a in (2 * math.pi * (k + turn) / count for k in range(count)))
    r.ringed(middle + out * CAP, out, 0.045, width=0.03, high=0.02)
    for spot in around(0.175, 10):
        r.bolt(middle + out * (FLANGE - 0.005) + spot, out, radius=0.02, high=0.034)
    for spot in around(0.366, 20, 0.5):
        r.bolt(middle + out * 0.158 + spot, out, radius=0.013, high=0.02)
    # The tyre by how far round it and across it each texel is.
    from_axle = r.place - np.array(tuple(middle), dtype=np.float32)
    across, radius = from_axle[:, 0], np.hypot(from_axle[:, 1], from_axle[:, 2])
    on = np.nonzero((np.abs(across) < WHEEL_WIDTH / 2 + 0.01) & (radius > RIM - 0.005) & (radius < WHEEL_RADIUS + 0.01))[0]
    round_it = np.arctan2(from_axle[on, 2], from_axle[on, 1]) / (2 * math.pi)
    across, radius = across[on], radius[on]
    lugs = 22
    # Three rows of blocks: one down the middle, and one either side half a block on, whose ends reach over the shoulder.
    row = np.abs(across) < 0.06
    turn = round_it * lugs + np.where(row, 0.0, 0.5) + np.where(row, across * 3.0, np.abs(across) * 1.2)
    off = np.abs(turn % 1.0 - 0.5) * 2.0
    between_rows = np.abs(np.abs(across) - 0.06 - 0.012 * np.where(np.floor(round_it * lugs * 2) % 2 == 0, 1.0, -1.0))
    groove = np.maximum(surface.step(0.66, 0.84, off), 1.0 - surface.step(0.008, 0.02, between_rows))
    r.height[on] -= 0.022 * groove * surface.step(0.505, 0.525, radius)
    for ring in (0.41, 0.46):
        r.height[on] += 0.006 * (1.0 - surface.step(0.006, 0.014, np.abs(radius - ring)))


def rivets(wall, a, b, pitch=0.085):
    """A row of small rivets, from `a` to `b` on `wall`."""
    count = max(1, round(math.dist(a, b) / pitch))
    for k in range(count + 1):
        wall.bolt(a[0] + (b[0] - a[0]) * k / count, a[1] + (b[1] - a[1]) * k / count, radius=0.011, high=0.012)


def mesh_of(r, wall, outline, wire=0.034):
    """Wire laid crosswise over `outline` on `wall`."""
    k, inside = r.within([wall.spot(*p) for p in outline], wall.facing(*outline[0]))
    a, b = r.place[k, 0], r.place[k, 1] + r.place[k, 2]
    crossed = np.maximum(np.abs(((a + b) / wire) % 1.0 - 0.5), np.abs(((a - b) / wire) % 1.0 - 0.5)) * 2.0
    r.height[k] += 0.012 * surface.step(0.45, 0.85, crossed) - 0.012


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the left side is on the right too where the two have the
    same shape, and shows the same place (`surface.mirror_faces`)."""

    def on(face, away):
        return Wall(r, face, away)

    def lid_on(wall, outline, gap=0.024, high=0.006):
        """A cover lying on `wall`: a gap round it, and it standing a little proud."""
        wall.round("seam", outline, width=gap, deep=0.009)
        wall.plate(outline, high=high, edge=0.014)

    def big_bolt(wall, u, h, radius=0.03):
        """One of the armour's round bolts, on its own washer."""
        r.ringed(wall.spot(u, h), wall.facing(u, h), radius, width=0.018, high=-0.008)
        wall.bolt(u, h, radius=0.021, high=0.026)

    def door(wall, u0, u1, h0, h1, latch):
        """A locker's door: its gap, its hinges down one edge and its latch by the other (`latch`, how far along)."""
        lid_on(wall, box_of(u0, u1, h0, h1), gap=0.026)
        hinged = u0 if abs(latch - u0) > abs(latch - u1) else u1
        for h in (h0 + 0.12 * (h1 - h0), h1 - 0.12 * (h1 - h0)):
            wall.rib((hinged, h - 0.045), (hinged, h + 0.045), width=0.034, high=0.022)
        middle = (h0 + h1) / 2
        wall.plate(box_of(latch - 0.035, latch + 0.035, middle - 0.09, middle + 0.09), high=-0.01, edge=0.01)
        wall.rib((latch, middle - 0.06), (latch, middle + 0.06), width=0.03, high=0.022)

    # The cab's sides: the door's outline, the window's bolted frame, the port behind it, the handle and the big bolts.
    for s in SIDES:
        side = on(cab_side(s), IN_CAB)
        side.round("seam", [(3.22, 2.79), (2.70, 2.79), (2.62, 2.70), (2.62, 2.0), (2.98, 1.44), (3.58, 1.40), (3.58, 2.22)], width=0.03, deep=0.012)
        frame = [(3.255, 2.435), (2.845, 2.435), (2.845, 2.705), (3.15, 2.705)]
        side.plate(frame, high=0.02, edge=0.012)
        for u, h in ((3.2, 2.465), (3.02, 2.465), (2.875, 2.465), (2.875, 2.675), (3.0, 2.675), (3.13, 2.675)):
            side.bolt(u, h, radius=0.012, high=0.016)
        side.plate(box_of(2.18, 2.39, 2.46, 2.71), high=-0.022, edge=0.014)
        r.ringed(side.spot(2.285, 2.585), side.facing(2.285, 2.585), 0.06, width=0.03, high=0.02)
        side.bolt(2.285, 2.585, radius=0.04, high=0.02)
        side.plate(box_of(2.93, 3.03, 1.73, 1.97), high=-0.014, edge=0.02)
        side.rib((2.98, 1.77), (2.98, 1.93), width=0.045, high=0.026)
        for u, h in ((3.66, 1.95), (3.66, 1.47), (3.3, 1.58), (3.07, 1.58), (2.86, 1.62), (2.72, 1.99), (2.36, 1.98), (2.62, 2.79 + 0.03), (2.38, 2.8), (2.0, 2.76), (2.02, 2.36), (3.42, 2.6)):
            big_bolt(side, u, h)
        for h in (2.31, 1.66):
            side.plate(box_of(3.53, 3.66, h - 0.05, h + 0.05), high=0.03, edge=0.012)
            side.rib((3.58, h - 0.055), (3.58, h + 0.055), width=0.036, high=0.02)
    # Its face: the windscreens' bolted frames, the mesh of the grille, the round cover and the bolts.
    front = on(cab_face, IN_CAB)
    for s in SIDES:
        pane = [(s * x, h) for x, h in ((0.05, 2.30), (0.80, 2.30), (0.745, 2.785), (0.05, 2.785))]
        front.plate(pane, high=0.022, edge=0.012)
        front.round("seam", [(s * x, h) for x, h in ((0.14, 2.375), (0.71, 2.375), (0.675, 2.71), (0.14, 2.71))], width=0.02, deep=0.008)
        for x, h in ((0.095, 2.34), (0.42, 2.34), (0.75, 2.34), (0.735, 2.545), (0.71, 2.745), (0.4, 2.745), (0.095, 2.745), (0.095, 2.545)):
            front.bolt(s * x, h, radius=0.014, high=0.018)
        for x, h in ((0.86, 2.68), (0.94, 2.32), (0.95, 1.98), (0.41, 1.98)):
            big_bolt(front, s * x, h)
    big_bolt(front, 0.58, 1.62)
    front.round("rib", box_of(-0.35, 0.35, 1.5, 1.845), width=0.026, high=0.012)
    pane = on(lambda x, h: at(x, cab_front(h) + 0.004, h), IN_CAB)
    for x, h in GRILLE:
        mesh_of(r, pane, box_of(*x, *h))
    front.plate(disc(-0.58, 1.71, 0.115, 16), high=0.014, edge=0.014)
    for a in range(6):
        front.bolt(-0.58 + 0.085 * math.cos(a * math.pi / 3), 1.71 + 0.085 * math.sin(a * math.pi / 3), radius=0.012, high=0.014)
    roof = on(lambda x, y: at(x, y, ROOF), IN_CAB)
    roof.seam((-0.8, 3.2), (0.8, 3.2), width=0.022, deep=0.007)
    cover = on(lambda x, y: at(x, y, ROOF + 0.05), IN_CAB)
    r.ringed(cover.spot(0.1, 2.62), Vector((0, 0, 1)), 0.27, width=0.03, high=0.01)
    behind = on(lambda x, h: at(x, BACK, h), IN_CAB)
    behind.seam((-0.98, 2.42), (0.98, 2.42), width=0.024, deep=0.008)

    # The rails: rows of the big bolts that hold the cross members.
    for s in SIDES:
        rail = on(lambda y, h, s=s: at(s * RAIL_HALF, y, h), at(0, 0, 1.1))
        for k in range(15):
            y = -0.3 - 0.2 * k
            for h in (1.31, 1.22) if k % 3 else (1.31, 1.24, 1.17):
                rail.bolt(y + 0.04 * (k % 2), h, radius=0.018, high=0.02)
        rail.rib((-3.45, 1.0), (1.7, 1.0), width=0.034, high=0.01)
        # The wing's deck and strut, bolted on.
        strut = on(lambda x, h: at(x, 3.28 - 0.32 * (h - 0.92) / 0.58, h), at(0, 2.5, 1.2))
        for h in (1.0, 1.4):
            for x in (0.9, 1.11):
                strut.bolt(s * x, h, radius=0.016, high=0.018)
        top = on(lambda x, y: at(x, y, 1.50), at(0, 2.4, 0))
        r.tread(at(min(s * 0.86, s * 1.15), 1.97, 1.49), at(max(s * 0.86, s * 1.15), 2.9, 1.51), Vector((0, 0, 1)))
        for h in (1.205, 0.895):
            r.tread(at(min(s * 0.86, s * 1.15), 3.28, h - 0.01), at(max(s * 0.86, s * 1.15), 3.64, h + 0.01), Vector((0, 0, 1)))
        slats = on(lambda y, h, s=s: at(s * 0.98, y, h), at(0, 3.4, 1.0))
        for y in (3.34, 3.4, 3.46, 3.52, 3.58):
            slats.rib((y, 0.91), (y, 1.16), width=0.034, high=0.02)

    # The bumper's lamps in their rings, and its bolts.
    nose_wall = on(lambda x, h: at(x, BUMPER, h), at(0, 0, 1))
    for s in SIDES:
        for x, radius in ((0.66, 0.104), (0.875, 0.094)):
            r.ringed(nose_wall.spot(s * x, 1.05), nose_wall.facing(s * x, 1.05), radius, width=0.024, high=0.012)
        for x in (0.53, 0.97):
            nose_wall.bolt(s * x, 1.16, radius=0.014, high=0.016)

    # The generator's box: a door in each end, the mesh behind, and the seam of its lid.
    for s in SIDES:
        end = on(lambda y, h, s=s: at(s * POWER[0][1], y, h), at(0, 0.9, 1.8))
        door(end, 0.52, 1.23, 1.54, 2.10, 0.6 if s < 0 else 1.14)
        lid_side = on(lambda x, h: at(x, POWER[1][0], h), at(0, 1, 1.8))
        lid_side.seam((s * 1.14, 2.125), (s * 0.0, 2.125), width=0.02, deep=0.008)
    back = on(lambda x, h: at(x, POWER[1][0], h), at(0, 1, 1.8))
    back.round("rib", box_of(-0.65, 0.23, 1.535, 2.125), width=0.032, high=0.014)
    mesh_of(r, on(lambda x, h: at(x, POWER[1][0] - 0.005, h), at(0, 1, 1.8)), box_of(-0.62, 0.2, 1.56, 2.1))
    door(back, 0.34, 1.1, 1.54, 2.1, 0.42)
    crown = on(lambda x, y: at(x, y, POWER[2][1]), at(0, 0.9, 1.0))
    crown.round("seam", box_of(-1.1, 1.1, 0.53, 1.22), width=0.024, deep=0.008)
    crown.seam((0.28, 0.53), (0.28, 1.22), width=0.024, deep=0.008)
    # The tall locker's door, and its back.
    tall = on(lambda y, h: at(LOCKER[0][1], y, h), at(0, 1.5, 2.0))
    door(tall, 1.35, 1.79, 1.61, 2.37, 1.71)
    # The air filter's end cap.
    r.ringed(at(-1.14, 1.53, 1.78), Vector((-1, 0, 0)), 0.15, width=0.03, high=0.012)
    drum = r.place - np.array(at(-0.83, 1.53, 1.78), dtype=np.float32)
    near = np.nonzero((np.abs(np.hypot(drum[:, 1], drum[:, 2]) - 0.195) < 0.012) & (np.abs(drum[:, 0]) < 0.32))[0]
    for x in (-0.24, 0.1):
        r.height[near] += 0.012 * (1.0 - surface.step(0.012, 0.022, np.abs(drum[near, 0] - x)))
    stack = r.place - np.array(at(-0.78, 1.56, 0.0), dtype=np.float32)
    near = np.nonzero((np.hypot(stack[:, 0], stack[:, 1]) < 0.105) & (stack[:, 2] > 1.95) & (stack[:, 2] < 2.6))[0]
    for h in (2.12, 2.5):
        r.height[near] += 0.01 * (1.0 - surface.step(0.012, 0.022, np.abs(stack[near, 2] - h)))

    # The fuel tank's two straps, over its rounded edges.
    tank = np.nonzero((r.place[:, 0] > 0.49) & (r.place[:, 1] > 0.43) & (r.place[:, 1] < 1.51) & (r.place[:, 2] > 0.87 - RIDE) & (r.place[:, 2] < 1.325 - RIDE))[0]
    for y in (0.72, 1.22):
        for by in (-0.035, 0.035):
            r.height[tank] += 0.012 * (1.0 - surface.step(0.012, 0.022, np.abs(r.place[tank, 1] - y - by)))
    tools = on(lambda y, h: at(1.14, y, h), at(0, 0, 0.9))
    for y in (-0.55, -0.2, 0.15):
        tools.plate(box_of(y - 0.04, y + 0.04, 0.89, 0.955), high=0.016, edge=0.01)
    r.ringed(at(1.14, -0.56, 0.8), Vector((1, 0, 0)), 0.035, width=0.02, high=0.01)
    lid_top = on(lambda x, y: at(x, y, 1.0 + (1.18 - x) * 0.12 / 0.38), at(0.9, 0, 0))
    lid_top.round("seam", box_of(0.83, 1.15, -0.7, 0.3), width=0.022, deep=0.007)
    # The left: the seams of the battery's cover and the locker's door, and the straps of the air tanks.
    cover = on(lambda y, h: at(-1.14, y, h), at(0, 0.8, 1.0))
    cover.seam((0.5, 1.17), (1.24, 1.17), width=0.022, deep=0.008)
    tray = on(lambda y, h: at(-1.1, y, h), at(0, 0.8, 0.8))
    for y in (0.6, 0.875, 1.15):
        r.ringed(tray.spot(y, 0.74), tray.facing(y, 0.74), 0.13, width=0.024, high=-0.012)
        tray.rib((y, 0.56), (y, 0.615), width=0.034, high=0.016)
    for y in (0.49, 1.26):
        for h in (0.6, 0.85):
            tray.bolt(y, h, radius=0.016, high=0.018)
    chest = on(lambda y, h: at(-1.15, y, h), at(0, 0, 1.0))
    lid_on(chest, box_of(-0.71, 0.3, 0.76, 1.13), gap=0.026)
    chest.seam((-0.73, 1.165), (0.32, 1.165), width=0.02, deep=0.008)
    for y in (-0.5, 0.1):
        chest.plate(box_of(y - 0.035, y + 0.035, 1.09, 1.18), high=0.018, edge=0.01)
    # The lamps behind.
    tail = on(lambda x, h: at(x, -4.01, h), at(0, 0, 1))
    for s in SIDES:
        for x, h, radius in ((0.8, 1.13, 0.07), (1.07, 1.06, 0.06)):
            r.ringed(tail.spot(s * x, h), tail.facing(s * x, h), radius, width=0.022, high=0.012)
        for x in (0.66, 1.13):
            tail.bolt(s * x, 1.02, radius=0.013, high=0.014)

    # The base: the bolts along its beams and round its ring.
    for s in SIDES:
        beam = on(lambda y, h, s=s: at(s * BEAM[1], y, h), at(0, -2.4, 1.5))
        for k in range(9):
            beam.bolt(-1.62 - 0.24 * k, 1.5, radius=0.015, high=0.016)

    # The pack's side boxes: plates riveted together in rows, and the three doors in the raised panel amidships.
    for s in SIDES:
        side = on(lambda y, h, s=s: at(s * OUTER, y, h), at(0, -2.0, 2.1))
        panel = (-2.55, -0.98)
        side.plate(box_of(*panel, 1.76, 2.5), high=0.008, edge=0.012)
        for y in panel:
            for by in (-0.03, 0.03):
                rivets(side, (y + by, 1.76), (y + by, 2.5))
        for h in (1.765, 2.495):
            rivets(side, (panel[0], h), (panel[1], h))
        for y0, y1, latch in ((-1.42, -1.08, -1.38), (-2.0, -1.5, -1.92), (-2.48, -2.08, -2.42)):
            outline = surface.rounded(y0, y1, 1.83, 2.43, 0.05)
            side.round("seam", outline, width=0.024, deep=0.009)
            side.bolt(latch, 2.13, radius=0.026, high=0.03)
        for h in (1.78, 1.97, 2.16, 2.35):
            for a, b in ((-4.05, panel[0] - 0.1), (panel[1] + 0.1, -0.45 if h > STEP - 0.02 else -0.2)):
                side.seam((a, h), (b, h), width=0.016, deep=0.004)
                rivets(side, (a, h + 0.024), (b, h + 0.024))
        for y in (-3.95, -3.3):
            rivets(side, (y, 1.78), (y, 2.5))
        crown = on(lambda x, y: at(x, y, TOP), at(0, -2, 2.0))
        for x in (0.79, 1.15):
            rivets(crown, (s * x, -4.05), (s * x, -0.46))
        for y in (-3.3, -2.55, -1.7, -0.98):
            crown.seam((s * 0.76, y), (s * 1.17, y), width=0.02, deep=0.006)
        low, high = span(s, 0.8, 1.15)
        r.tread(at(low, -4.05, TOP - 0.01), at(high, -3.0, TOP + 0.01), Vector((0, 0, 1)), pitch=0.06, up=0.006)
        crown.plate(disc(s * 0.97, -2.8, 0.13, 14), high=0.022, edge=0.012)
        rear = on(lambda x, h: at(x, REAR, h), at(0, 0, 2))
        rear.plate(box_of(*span(s, 0.86, 1.14), 1.84, 1.95), high=0.016, edge=0.01)
        for x in (0.89, 1.0, 1.11):
            for h in (1.865, 1.925):
                rear.bolt(s * x, h, radius=0.014, high=0.02)
        rear.round("seam", box_of(*span(s, 0.78, 1.15), 2.05, 2.48), width=0.022, deep=0.008)
        mouth = on(lambda x, h: at(x, NEAR - 0.05 * (h - SOLE) / (STEP - SOLE), h), at(0, -2, 2))
        for x in (0.75, 1.14):
            for h in (1.76, 2.0, 2.24):
                mouth.bolt(s * x, h, radius=0.015, high=0.018)
        # The boom's end and its bolts, and the frame's.
        boom = on(lambda y, h, s=s: at(s * 0.725, y, h), at(0, 0.3, 2.48))
        for y in (0.2, 0.45, 0.68):
            boom.bolt(y, 2.5, radius=0.014, high=0.016)
    arch_wall = on(lambda x, h: at(x, 0.94, h), at(0, 0, 2.5))
    for s in SIDES:
        for x, h in ((0.69, 2.4), (0.69, 2.6), (0.5, 2.76), (0.17, 2.76)):
            arch_wall.bolt(s * x, h, radius=0.016, high=0.018)
    # The pod's lids and the tubes' other ends: a rim, a groove and four lugs.
    for x, y, z in CELLS:
        for middle, way in ((HINGE + Vector((x, y + 0.006, z)), Vector((0, 1, 0))), (HINGE + Vector((x, -0.345, z)), Vector((0, -1, 0)))):
            r.ringed(middle, way, TUBE - 0.032, width=0.026, high=0.014)
            r.ringed(middle, way, TUBE - 0.055, width=0.02, high=-0.01)
            for k in range(4):
                a = math.pi / 4 + k * math.pi / 2
                r.bolt(middle + Vector((math.cos(a), 0, math.sin(a))) * (TUBE - 0.032), way, radius=0.014, high=0.024)

    for wheel in KINDS:
        middle = wheel.matrix_world.translation
        wheel_detail(r, middle, Vector((math.copysign(1.0, middle.x), 0, 0)))


if "--plain" not in argv:
    KINDS, copies = surface.wheel_kinds(wheels[:2])
    LIDS, lid_copies = [lids[0]], [o for o in lids[1:]]
    near_hull = [hull_obj, *wheels]
    everything = [hull_obj, turret_obj, ram_obj, gun_obj, rod_obj, *LIDS, *KINDS]
    surface.unwrap(
        everything,
        {hull_obj.name: near_hull, turret_obj.name: [turret_obj], gun_obj.name: [gun_obj]} | {o.name: [o] for o in (ram_obj, rod_obj, *LIDS, *KINDS)},
        {GLASS},
        # What is behind the cab differs from side to side, and its ends carry different doors.
        apart=lambda p: 0.4 < p.y < 1.85 and p.z > 1.4 - RIDE,
        # The deck is under the pack, and what is between the rails is dark.
        coarse=lambda p, normal: 0.35 if abs(p.x) < 0.7 and p.y < 1.9 and p.z < DECK + 0.02 - RIDE else 0.3 if normal.z < -0.7 else 0.75 if normal.z > 0.95 else 1.0,
    )
    surface.lay_as(copies, KINDS)
    surface.lay_as(lid_copies, LIDS)
    # What shades the hull in the pack's place, lying flat over the rear wheels as it mostly does.
    over_part = Part("over")
    block(over_part, (-1.2, 1.2), (-4.1, -0.2), (1.66, 2.5), PAINT)
    over = over_part.build()
    bpy.context.view_layer.update()
    baked = surface.Bake([([hull_obj], [*near_hull, over]), ([turret_obj], []), ([ram_obj], []), ([gun_obj], []), ([rod_obj], [])] + [([o], []) for o in (*LIDS, *KINDS)], ROUGHNESS, {GLASS}, 1024)
    bpy.data.objects.remove(over)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
count = lambda objects: sum(len(p.vertices) - 2 for o in objects for p in o.data.polygons)
print("tris:", count([hull_obj, turret_obj, ram_obj, gun_obj, rod_obj, *lids, *wheels]), "body", count([hull_obj]), "base", count([turret_obj, ram_obj]), "pack", count([gun_obj, rod_obj, *lids]), "a wheel", count(wheels[:1]))
print("wrote", OUT)

if PREVIEW:
    raised = float(arg("--raise", "0"))
    gun_obj.rotation_euler = (raised, 0.0, 0.0)
    aim_rams(raised)
    bpy.context.view_layer.update()
    tracked_preview(PREVIEW, 8.2, RIDE)
