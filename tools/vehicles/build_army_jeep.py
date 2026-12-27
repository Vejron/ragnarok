"""
Builds the army jeep (a short, open four-by-four in olive drab, with a roll cage, a winch and a spare wheel on its
tail) and exports it to client/public/models/army_jeep.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_army_jeep.py -- \
        [--out client/public/models/army_jeep.glb] [--preview DIR] [--plain] [--keep DIR]

Everything finer than its few solids is in its pictures: its surface (the grille's slots, seams, bolts, tread and
rounded edges, ambient occlusion and roughness) is baked beside it into army_jeep.normal.ktx2 and
army_jeep.surface.ktx2 (`surface.py`), and its paint, lettering and wear into a third inside the `.glb` (`skin.Coat`),
which the Quest draws too. That takes a minute or two; `--plain` leaves it out, for a quick look at the shape, and
`--keep` leaves the pictures as PNGs in a directory.

Its proportions are read off a picture of it from the front and the side, at 258 pixels a metre, with heights above
the ground as `Body` (`body.py`) takes them. Its bonnet has no star: an army's emblem goes there (`looks::emblems`),
so its middle is one flat plane.

Conventions (as build_rg32.py)
  * Blender: Z up, the vehicle faces +Y, its right hand side is +X. The glTF exporter turns that into
    Y up, facing -Z, which is the game's vehicle frame, so a game point (x, y, z) is Blender (x, -z, y).
  * Origin is the middle of the hull's box, `RIDE` above the ground.
  * Nodes the game looks up by name, as any car's (`render/car.ts`):
      `body`            everything fixed to it, the spare wheel too
      `pivot_FL` and so on, each with its `wheel_FL`  the wheels, turning about X on what steers them
      `seat_0` to `seat_3`  where each rider's head is (ARMY_JEEP_SEAT_HEADS)
      `steering`, `needle_speed`  the steering wheel and the speedometer's needle
  * Materials: `paint` is the whole of it, drawn from the picture, which the game tints as it burns; `glass` is drawn
    translucent, `lamp` (the headlamps) is unlit, and `red` (the tail lamps) lights as it brakes.
"""

import math
import os
import sys

import bpy
import numpy as np
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import skin
import surface
from body import Body, between
from common import MATERIALS, Part, Shell, arg, argv, disc, export, material, tidy, tracked_preview
from surface import box_of, rounded

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/army_jeep.glb")))
PREVIEW = arg("--preview")
PLAIN = "--plain" in argv
SIDE = 1024  # texels along the pictures

# --------------------------------------------------------------------------------------------------
# Dimensions (metres), heights above the ground. Keep in step with ARMY_JEEP_* in
# crates/shared/src/vehicles/army_jeep.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 0.907  # the ground below the origin: ARMY_JEEP_RIDE_HEIGHT
AXLE, TRACK_HALF = 1.211, 0.843
WHEEL_RADIUS, WHEEL_WIDTH = 0.43, 0.29
RIM, DISH = 0.25, 0.055  # the rim's radius, and how far out its disc is
HEADS = [(-0.38, -0.42, 1.657), (0.38, -0.42, 1.657), (-0.32, -1.28, 1.697), (0.32, -1.28, 1.697)]

HALF, WALL = 0.79, 0.06  # the tub, and how thick its sides are
SILL, FLOOR, WAIST, RAIL = 0.55, 0.7, 1.17, 1.27  # its bottom, its floor, the line under the bonnet and the top of its back half
TAIL, COWL, BONNET, NOSE = -1.866, 0.27, 0.6, 1.5  # how far forward its tail, the back and the front of its cowl, and the bonnet's front edge are
SCREEN = (0.335, 0.035, 1.4, 1.97)  # how far forward the windscreen's foot and its top are, and how high
SPARE = (0.0, -2.01, 1.159)

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)

linear = lambda rgb: np.array(rgb, dtype=np.float32) ** 2.2
# (name, sRGB, how rough: 0 a mirror and 1 chalk). Greyer than they are to look at: the game's grading makes colours stronger.
FINISHES = [
    ("paint", (0.4, 0.408, 0.33), 0.52),
    ("rubber", (0.17, 0.17, 0.175), 0.9),
    ("iron", (0.2, 0.2, 0.2), 0.62),
    ("steel", (0.46, 0.46, 0.44), 0.42),
    ("inside", (0.27, 0.272, 0.24), 0.85),
    ("cloth", (0.345, 0.345, 0.275), 0.95),
    ("wood", (0.44, 0.34, 0.235), 0.75),
    ("glass", (0.62, 0.7, 0.7), 0.1),
    ("red", (0.55, 0.05, 0.05), 0.35),
    ("lamp", (0.98, 0.97, 0.92), 0.2),
]
MATERIALS[:] = [material(name, tuple(float(c) for c in linear(rgb))) for name, rgb, _ in FINISHES]
PAINT, RUBBER, IRON, STEEL, INSIDE, CLOTH, WOOD, GLASS, RED, LAMP = range(len(FINISHES))
# Drawn by themselves, not from the picture.
CLEAR = {GLASS, RED, LAMP}
Body.ride, Body.rubber_mat, Body.glass_mat = RIDE, RUBBER, GLASS
placed = Body.placed


def both(points):
    """`points` given for the right side, and their mirror images."""
    return [(s * x, y, h) for s in (-1, 1) for x, y, h in points]


def across(line, *xs):
    """The corners of a solid with the (forward, height) outline `line` on each of the planes `xs`."""
    return [(x, y, h) for x in xs for y, h in line]


def pipe(part, points, radius, mat, sides=6):
    """A bent tube through `points` (x, y, height), open at its ends, its bends shaded round."""
    points = [part.at(*p) for p in points]
    rings, up = [], None
    for i, p in enumerate(points):
        before = (p - points[i - 1]).normalized() if i else None
        after = (points[i + 1] - p).normalized() if i + 1 < len(points) else None
        along = ((before or after) + (after or before)).normalized()
        wide = radius / max((before or after).dot(along), 0.5)
        up = along.orthogonal().normalized() if up is None else (up - along * up.dot(along)).normalized()
        out = along.cross(up)
        rings.append([part.bm.verts.new(p + (up * math.cos(a) + out * math.sin(a)) * wide) for a in (2 * math.pi * (k + 0.5) / sides for k in range(sides))])
    for a, b in zip(rings, rings[1:]):
        for k in range(sides):
            face = part.bm.faces.new((a[k], a[(k + 1) % sides], b[(k + 1) % sides], b[k]))
            face.smooth, face.material_index = True, mat


# --------------------------------------------------------------------------------------------------
# The flat sides of it, each a point by how far along and how high
# --------------------------------------------------------------------------------------------------
def side(s):
    return lambda y, h: (s * HALF, y, h)


def tail(x, h):
    return (x, TAIL, h)


def screen(x, h):
    return (x, between(*SCREEN, h), h)


def grille(x, h):
    return (x, 1.64 - (h - 0.75) * 0.08, h)


# The bonnet's right half in section, from its flat middle out to its foot, at its back; at its front the same, less wide.
SECTION = ((0.5, 1.41), (0.67, 1.362), (HALF, WAIST))
FRONT = ((0.42, 1.29), 0.8)


def section(y):
    """The bonnet's section `y` metres forward of the axles' middle, as (x, height)."""
    t = (y - BONNET) / (NOSE - BONNET)
    (x, h), least = FRONT
    shrink = 1.0 + (least - 1.0) * t
    edge = (SECTION[0][0] + (x - SECTION[0][0]) * t, SECTION[0][1] + (h - SECTION[0][1]) * t)
    return [(edge[0] + shrink * (u - SECTION[0][0]), edge[1] + shrink * (v - SECTION[0][1])) for u, v in SECTION]


def bonnet(x, y):
    return (x, y, section(y)[0][1])


def flat(at, along, over, off=0.0):
    """A face through `at` whose way across is `along` and whose way up is the nearest there is to `over`."""
    at, along = Vector(at), Vector(along).normalized()
    up = (Vector(over) - along * along.dot(Vector(over))).normalized()
    return lambda u, h: tuple(at + along * u + up * h + along.cross(up) * off)


def bonnet_side(s, y=1.0):
    """The leaning side of the bonnet on side `s`, read from its left end to its right by who stands beside it, its middle `y` forward."""
    foot = lambda y: Vector((s * section(y)[2][0], y, section(y)[2][1]))
    top = lambda y: Vector((s * section(y)[1][0], y, section(y)[1][1]))
    return flat((foot(y) + top(y)) / 2, (foot(1.4) - foot(0.7)) * s, top(y) - foot(y))


# --------------------------------------------------------------------------------------------------
# The body
# --------------------------------------------------------------------------------------------------
body = Body("body", 0.0)
# What is on one side alone, drawn apart so that both sides of the body share their place in the picture, and
# joined to the body before it is written.
fittings = Body("fittings", 0.0)

# The tub, higher behind the doors than before them, with the cowl and the bonnet ahead of it.
shell = Shell(placed(across([(TAIL, SILL), (BONNET, SILL), (BONNET, WAIST), (TAIL, WAIST)], -HALF, HALF)), PAINT)
shell.join(placed(across([(TAIL, 1.0), (-0.6, 1.0), (-0.6, RAIL), (TAIL, RAIL)], -HALF, HALF)), PAINT)
shell.join(placed(both([(x, y, h) for y in (COWL, BONNET) for x, h in (*SECTION, (HALF, 1.0))])), PAINT)
LIP = [(0.39 + 0.76 * (x - SECTION[0][0]), 1.245 + 0.76 * (h - SECTION[0][1])) for x, h in SECTION]  # its section where it ends over the grille
shell.join(placed(both([(x, y, h) for y, line in ((BONNET, section(BONNET)), (NOSE, section(NOSE)), (1.585, LIP)) for x, h in (*line, (line[2][0], 1.03))] + [(0.4, 0.5, 1.3), (0.7, 0.5, 1.05)])), PAINT)
# The wall between the front wheels and the feet of those who sit in front.
shell.join(placed(both([(HALF, 0.5, SILL), (HALF, 0.62, SILL), (HALF, 0.5, 1.1), (section(0.9)[2][0], 0.9, 0.98), (section(0.9)[2][0], 0.9, 1.1)])), PAINT)
# The room in it, and the ways in: no doors, their lower corners cut off.
shell.cut(placed(across([(TAIL + WALL, FLOOR), (COWL, FLOOR), (COWL, 1.6), (TAIL + WALL, 1.6)], -HALF + WALL, HALF - WALL)), INSIDE)
DOORWAY = [(-0.65, RAIL + 0.03), (-0.63, 1.2), (-0.5, 0.76), (-0.42, FLOOR), (0.18, FLOOR), (0.27, 0.8), (0.27, RAIL + 0.03)]
for s in (-1, 1):
    shell.cut(placed(across([*DOORWAY, (-0.65, 1.6), (0.27, 1.6)], s * (HALF - 2 * WALL), s * (HALF + 0.1))), PAINT)
# The rear wheels' arches, whose housings come into the back.
ARCH = [(-1.68, 0.5), (-1.45, 0.965), (-0.98, 0.965), (-0.72, 0.5)]
for s in (-1, 1):
    shell.join(placed(across([(-1.6, FLOOR - 0.01), (-1.5, 1.0), (-0.93, 1.0), (-0.8, FLOOR - 0.01)], s * 0.54, s * (HALF - WALL + 0.01))), INSIDE)
    shell.cut(placed(across(ARCH, s * 0.6, s * 1.0)), IRON)
shell.even()

# --------------------------------------------------------------------------------------------------
# The guards over the wheels: a flat top, its outer edge taken down, and a deep lip
# --------------------------------------------------------------------------------------------------
GUARD = 1.0
GUARDS = (
    (0.655, [(1.719, 0.884), (1.665, 1.039), (1.583, 1.097), (0.994, 1.124), (0.878, 1.089), (0.548, 0.593)], [(1.614, 0.884), (1.575, 0.935), (1.525, 0.981), (1.014, 1.0), (0.917, 0.961), (0.684, 0.593)]),
    (HALF - 0.01, [(-0.595, 0.593), (-0.847, 1.019), (-0.963, 1.097), (-1.467, 1.105), (-1.564, 1.039), (-1.738, 0.74)], [(-0.711, 0.593), (-0.924, 0.942), (-1.002, 0.992), (-1.409, 0.992), (-1.467, 0.942), (-1.641, 0.74)]),
)
for s in (-1, 1):
    for inner, over, under in GUARDS:
        edge = [(a + 0.28 * (c - a), b + 0.28 * (d - b)) for (a, b), (c, d) in zip(over, under)]
        loops = [[body.bm.verts.new(body.at(s * x, y, h)) for y, h in line] for x, line in ((inner, over), (GUARD - 0.05, over), (GUARD, edge), (GUARD, under), (inner, under))]
        for a, b, mat in zip(loops, loops[1:], (PAINT, PAINT, PAINT, IRON)):
            for i in range(len(a) - 1):
                body.bm.faces.new((a[i], a[i + 1], b[i + 1], b[i])).material_index = mat
        for end in (0, -1):
            body.bm.faces.new([loop[end] for loop in loops]).material_index = PAINT

# --------------------------------------------------------------------------------------------------
# The front
# --------------------------------------------------------------------------------------------------
# The panel round the lamps and the grille, whose seven slots are in the pictures.
PANEL = [(0.52, 0.75), (0.605, 0.83), (0.662, 1.0), (0.652, 1.12), (0.58, 1.205), (0.44, 1.24)]
body.solid(both([(x, grille(x, h)[1] - back, h) for x, h in PANEL for back in (0.0, 0.12)]), PAINT)
SLOTS = [(k * 0.0985, 0.815, 1.155) for k in range(-3, 4)]
LAMPS, BLINKERS = (0.504, 1.066), (0.543, 0.841)
for s in (-1, 1):
    body.sheet(grille, disc(s * LAMPS[0], LAMPS[1], 0.092, 12), 0.008, LAMP)
    # The rubber latches that hold the bonnet down.
    body.panel(bonnet_side(s, 1.46), box_of(-0.022, 0.022, -0.1, 0.045), 0.035, RUBBER)
# The bumper, the winch on it with its motor and its gears either side of the drum, and the rope's guide and the shackles before it.
body.block((-0.87, 0.87), (1.7, 1.88), (0.57, 0.72), PAINT)
for a, b, r, mat in ((-0.33, -0.15, 0.066, IRON), (-0.15, 0.17, 0.05, STEEL), (0.17, 0.27, 0.066, IRON)):
    body.cylinder(body.at((a + b) / 2, 1.78, 0.782), r, b - a, mat, axis="X", segments=8, smooth=True)
body.block((-0.32, -0.16), (1.73, 1.83), (0.84, 0.875), IRON)
body.block((-0.16, 0.16), (1.87, 1.935), (0.585, 0.7), STEEL)
for s in (-1, 1):
    body.block(sorted((s * 0.395, s * 0.465)), (1.87, 1.91), (0.6, 0.76), IRON)
    body.disc((s * 0.43, 1.925, 0.585), 0.048, 0.03, IRON, axis="X", segments=6)

# --------------------------------------------------------------------------------------------------
# The windscreen, the mirrors and the roll cage
# --------------------------------------------------------------------------------------------------
FRAME = [(-0.8, 1.4), (0.8, 1.4), (0.765, 1.89), (0.715, 1.97), (-0.715, 1.97), (-0.765, 1.89)]
PANE = [(-0.722, 1.503), (0.722, 1.503), (0.692, 1.9), (-0.692, 1.9)]
frame = Shell(body.slab(screen, FRAME, -0.03, 0.03), PAINT)
frame.cut(body.slab(screen, PANE, -0.1, 0.1), RUBBER)
frame.even()
body.sheet(screen, PANE, 0.012, GLASS)
# The wipers, lying on the glass from under it.
for x in (-0.12, 0.5):
    body.sheet(screen, [(x + 0.03, 1.45), (x + 0.05, 1.465), (x - 0.2, 1.565), (x - 0.21, 1.55)], 0.04, RUBBER)
    body.sheet(screen, [(x - 0.42, 1.565), (x - 0.02, 1.52), (x - 0.02, 1.535), (x - 0.42, 1.582)], 0.042, RUBBER)
for s in (-1, 1):
    body.rod((s * 0.77, 0.24, 1.36), (s * 0.93, 0.24, 1.42), 0.045, RUBBER)
    body.solid([(s * x, y, h) for x, y, h in ((0.85, 0.2, 1.4), (1.03, 0.2, 1.4), (0.85, 0.2, 1.59), (1.03, 0.2, 1.59), (0.87, 0.28, 1.42), (1.01, 0.28, 1.42), (0.87, 0.28, 1.57), (1.01, 0.28, 1.57))], RUBBER)
body.block((-0.12, 0.12), (0.0, 0.03), (1.82, 1.89), RUBBER)
CAGE = 0.05  # its tubes' radius
HOOP = -0.72
for s in (-1, 1):
    pipe(body, [(s * 0.66, 0.05, 1.935), (s * 0.69, HOOP, 1.92), (s * 0.69, -1.34, 1.915), (s * 0.69, -1.49, 1.88), (s * 0.69, -1.61, 1.77), (s * 0.69, -1.67, 1.58), (s * 0.69, -1.72, 1.1)], CAGE, PAINT)
    # The pads over the shoulders of those behind, and the rail along the tub's side.
    body.solid([(s * x, y, h) for x, y, h in ((0.56, -0.8, 1.93), (0.755, -0.8, 1.93), (0.56, -1.14, 1.93), (0.755, -1.14, 1.93), (0.58, -0.83, 2.0), (0.735, -0.83, 2.0), (0.58, -1.11, 2.0), (0.735, -1.11, 2.0))], RUBBER)
    pipe(body, [(s * 0.72, HOOP, 1.51), (s * 0.755, -0.93, 1.34), (s * 0.755, -1.74, 1.34)], 0.019, IRON, 4)
pipe(body, [(-0.7, HOOP, 1.05), (-0.7, HOOP, 1.83), (-0.62, HOOP, 1.92), (0.62, HOOP, 1.92), (0.7, HOOP, 1.83), (0.7, HOOP, 1.05)], CAGE, PAINT)
pipe(body, [(-0.69, -1.45, 1.89), (0.69, -1.45, 1.89)], CAGE - 0.01, PAINT)

# --------------------------------------------------------------------------------------------------
# The tail and the underside
# --------------------------------------------------------------------------------------------------
body.block((-0.78, 0.78), (-2.05, TAIL + 0.03), (0.59, 0.73), PAINT)
for s in (-1, 1):
    body.block(sorted((s * 0.69, s * 0.8)), (-1.935, TAIL + 0.01), (0.98, 1.22), RUBBER)
    body.sheet(lambda x, h, s=s: (s * x, -1.935, h), box_of(0.7, 0.79, 1.02, 1.205), 0.004, RED)
    body.sheet(lambda y, h, s=s: (s * 0.8, y, h), box_of(-1.93, -1.875, 1.02, 1.205), 0.004, RED)
body.block((-0.12, 0.12), (SPARE[1] + 0.08, TAIL + 0.01), (SPARE[2] - 0.12, SPARE[2] + 0.12), IRON)
# The frame, the engine and the axles.
body.solid(both([(0.45, y, h) for y, h in ((-1.8, 0.6), (-1.8, 0.47), (1.72, 0.47), (1.72, 0.6))]), IRON)
body.solid(both([(0.47, y, h) for y in (0.55, 1.56) for h in (0.5, 1.06)]), IRON)
for y in (-AXLE, AXLE):
    body.rod((-0.75, y, WHEEL_RADIUS), (0.75, y, WHEEL_RADIUS), 0.09, IRON)
    body.cylinder(body.at(0.18, y, WHEEL_RADIUS), 0.135, 0.2, IRON, axis="Y", segments=8)

# --------------------------------------------------------------------------------------------------
# What is on one side alone
# --------------------------------------------------------------------------------------------------
left = side(-1)
# The shovel strapped along the back of the left front guard, blade down.
TOP, DOWN = Vector((0.71, 1.19)), Vector((-0.34, -0.52)).normalized()
ACROSS = Vector((-DOWN.y, DOWN.x))
shovel = lambda along, wide: tuple(TOP + DOWN * along + ACROSS * wide)
fittings.rod((-0.825, *shovel(0.02, 0)), (-0.825, *shovel(0.4, 0)), 0.032, WOOD)
fittings.rod((-0.825, *shovel(0.0, -0.06)), (-0.825, *shovel(0.0, 0.06)), 0.034, WOOD)
fittings.panel(left, [shovel(0.36, -0.03), shovel(0.38, -0.075), shovel(0.54, -0.08), shovel(0.63, 0.0), shovel(0.54, 0.08), shovel(0.38, 0.075), shovel(0.36, 0.03)], 0.04, IRON)
# The fuel's cap behind the left rear guard, and the plate with its number by the left door.
CAP = (-1.72, 1.115)
fittings.sheet(left, disc(*CAP, 0.092, 10), 0.004, RUBBER)
NUMBER = box_of(0.31, 0.545, 0.95, 1.15)
fittings.sheet(left, NUMBER, 0.003, PAINT)
# The jerrycan in its holder on the tail.
CAN = [(-0.71, 0.9), (-0.45, 0.9), (-0.45, 1.29), (-0.52, 1.36), (-0.71, 1.36)]
fittings.solid([(x, y, h) for x, h in CAN for y in (TAIL + 0.01, -2.06)], PAINT)
fittings.block((-0.68, -0.6), (-2.0, -1.93), (1.35, 1.395), IRON)

# --------------------------------------------------------------------------------------------------
# Inside
# --------------------------------------------------------------------------------------------------
for x, y, h in HEADS[:2]:
    body.block((x - 0.19, x + 0.19), (y - 0.18, y + 0.26), (FLOOR - 0.01, h - 0.78), IRON)
    body.solid(across([(y - 0.2, h - 0.8), (y + 0.32, h - 0.78), (y + 0.35, h - 0.67), (y + 0.29, h - 0.62), (y - 0.2, h - 0.65)], x - 0.24, x + 0.24), CLOTH)
    body.solid([(x + a, y + b, h + c) for a in (-0.23, 0.23) for b, c in ((-0.16, -0.68), (-0.28, -0.68), (-0.26, -0.3), (-0.37, -0.3))] + [(x + a, y + b, h + c) for a in (-0.16, 0.16) for b, c in ((-0.27, -0.1), (-0.37, -0.1))], CLOTH)
    body.solid([(x + a, y + b, h + c) for a, b, c in ((-0.13, -0.26, -0.11), (0.13, -0.26, -0.11), (-0.13, -0.35, -0.11), (0.13, -0.35, -0.11), (-0.11, -0.27, 0.08), (0.11, -0.27, 0.08), (-0.11, -0.34, 0.08), (0.11, -0.34, 0.08))], CLOTH)
y, h = HEADS[2][1:]
body.solid(across([(y - 0.22, FLOOR - 0.01), (y + 0.24, FLOOR - 0.01), (y + 0.29, h - 0.7), (y + 0.24, h - 0.64), (y - 0.22, h - 0.66)], -0.53, 0.53), CLOTH)
body.solid(across([(y - 0.18, h - 0.68), (y - 0.3, h - 0.68), (y - 0.39, h - 0.14), (y - 0.36, h - 0.08), (y - 0.28, h - 0.1)], -0.53, 0.53), CLOTH)
# The dash, the tunnel with the gears' lever, the steering column and the dials before the driver.
body.solid(across([(COWL + 0.01, 1.08), (0.16, 1.12), (0.09, 1.28), (0.12, 1.4), (COWL + 0.03, 1.415)], -HALF + WALL + 0.005, HALF - WALL - 0.005), RUBBER)
body.block((-0.13, 0.13), (-0.62, COWL + 0.01), (FLOOR - 0.01, 0.85), IRON)
body.rod((0.02, 0.0, 0.84), (0.02, -0.06, 1.08), 0.03, RUBBER)
WHEEL_AT = (HEADS[0][0], HEADS[0][1] + 0.37, HEADS[0][2] - 0.31)
body.rod(WHEEL_AT, (WHEEL_AT[0], 0.13, 1.28), 0.05, RUBBER)
DIAL = (WHEEL_AT[0], 0.06, 1.405)
body.block((DIAL[0] - 0.13, DIAL[0] + 0.13), (DIAL[1], 0.16), (1.34, 1.465), RUBBER)
body.disc(DIAL, 0.04, 0.004, STEEL, segments=8, smooth=False)
shell.into(body, body.origin)
frame.into(body, body.origin)
body_obj = body.build()
fittings_obj = fittings.build()

steering = Body("steering", 0.0, placed([WHEEL_AT])[0], body)
RING = 12
loops = [[steering.bm.verts.new(steering.at(WHEEL_AT[0] + r * math.cos(a), WHEEL_AT[1] + b, WHEEL_AT[2] + r * math.sin(a))) for a in (2 * math.pi * k / RING for k in range(RING))] for r, b in ((0.202, 0.0), (0.18, -0.016), (0.176, 0.014))]
for a, b in zip(loops, loops[1:] + loops[:1]):
    for k in range(RING):
        face = steering.bm.faces.new((a[k], a[(k + 1) % RING], b[(k + 1) % RING], b[k]))
        face.material_index, face.smooth = RUBBER, True
steering.block((WHEEL_AT[0] - 0.18, WHEEL_AT[0] + 0.18), (WHEEL_AT[1] - 0.008, WHEEL_AT[1] + 0.008), (WHEEL_AT[2] - 0.02, WHEEL_AT[2] + 0.02), RUBBER)
steering.block((WHEEL_AT[0] - 0.03, WHEEL_AT[0] + 0.03), (WHEEL_AT[1] - 0.012, WHEEL_AT[1] + 0.008), (WHEEL_AT[2] - 0.18, WHEEL_AT[2] + 0.03), RUBBER)
needle = Body("needle_speed", 0.0, placed([(DIAL[0], DIAL[1] - 0.006, DIAL[2])])[0], body)
needle.block((DIAL[0] - 0.0025, DIAL[0] + 0.0025), (DIAL[1] - 0.0075, DIAL[1] - 0.0045), (DIAL[2] - 0.003, DIAL[2] + 0.028), RUBBER)
steering_obj, needle_obj = steering.build(), needle.build()


# --------------------------------------------------------------------------------------------------
# The wheels: a tyre round a dished rim, flat behind
# --------------------------------------------------------------------------------------------------
def empty(name, at):
    made = bpy.data.objects.new(name, None)
    made.location = placed([at])[0]
    bpy.context.scene.collection.objects.link(made)
    return made


def wheel_mesh(name, out):
    part = Part(name)
    half = WHEEL_WIDTH / 2
    line = [(DISH, 0.0, PAINT), (DISH, 0.2, PAINT), (0.115, RIM, RUBBER), (half, 0.39, RUBBER), (half - 0.02, WHEEL_RADIUS, RUBBER), (0.02 - half, WHEEL_RADIUS, RUBBER), (-half, RIM, IRON), (-half, 0.0, IRON)]
    part.lathe([(out * x, r, mat) for x, r, mat in line], segments=20, crease=math.radians(35))
    return part.build()


wheels, meshes = [], {}
for fore, y in zip("FR", (AXLE, -AXLE)):
    for label, s in (("L", -1), ("R", 1)):
        pivot = empty(f"pivot_{fore}{label}", (s * TRACK_HALF, y, WHEEL_RADIUS))
        if label in meshes:
            made = bpy.data.objects.new(f"wheel_{fore}{label}", meshes[label])
            bpy.context.scene.collection.objects.link(made)
        else:
            made = wheel_mesh(f"wheel_{fore}{label}", s)
            meshes[label] = made.data
        made.parent = pivot
        wheels.append(made)
# The spare, its good side to the back.
spare = wheel_mesh("spare", 1)
spare.location, spare.rotation_euler = placed([SPARE])[0], (0.0, 0.0, -math.pi / 2)
for index, head in enumerate(HEADS):
    empty(f"seat_{index}", head)

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
surface.drop_unseen(body_obj, [body_obj, fittings_obj, spare], CLEAR)
surface.drop_unseen(fittings_obj, [body_obj, fittings_obj], CLEAR)

# --------------------------------------------------------------------------------------------------
# Its surface: the fine detail, the paint and the wear, each worked out from where on it it is
# --------------------------------------------------------------------------------------------------
AMBER, STRAP, RUST, DUST, STENCIL = (0.72, 0.36, 0.1), (0.38, 0.33, 0.23), (0.33, 0.23, 0.165), (0.47, 0.445, 0.385), (0.85, 0.85, 0.8)
ramp = surface.step
# What `detail` leaves for `colours`, a number for each texel of the picture.
marks = {}
LETTERS = [(side_, y, h) for side_ in (-1, 1) for y, h in ((1.24, 1.045), (-1.2, 1.045))]


class Wall(surface.Wall):
    """A flat side of the body, given by its (across, height above the ground)."""

    def __init__(self, r, face, away=(0.0, 0.0, 0.2)):
        super().__init__(r, lambda u, h: placed([face(u, h)])[0], away)


def wheel_detail(r, ink, at, out):
    """A wheel's detail, its middle at `at` and its outer face along `out`: the pressed rings and the bolts of its rim,
    the bead and the ribs of its tyre, and its chunky tread, which comes a way down the side."""
    face = at + out * DISH
    r.ringed(face, out, 0.185, width=0.03, high=0.012)
    r.ringed(face, out, 0.135, width=0.03, high=-0.012)
    r.ringed(face, out, 0.042, width=0.02, high=0.018)
    for k in range(5):
        a = 2 * math.pi * k / 5 + 0.3
        r.bolt(face + Vector((0, 0.085 * math.cos(a), 0.085 * math.sin(a))), out, radius=0.0125, high=0.024)
        ink("bolt", *r.within([face + Vector((0, 0.085 * math.cos(a) + b, 0.085 * math.sin(a) + c)) for b, c in disc(0, 0, 0.014, 8)], out))
    from_axle = r.place - np.array(tuple(at), dtype=np.float32)
    across_, radius = from_axle[:, 0], np.hypot(from_axle[:, 1], from_axle[:, 2])
    on = np.nonzero((np.abs(across_) < WHEEL_WIDTH / 2 + 0.01) & (radius > RIM - 0.01) & (radius < WHEEL_RADIUS + 0.01))[0]
    round_it = np.arctan2(from_axle[on, 2], from_axle[on, 1]) / (2 * math.pi)
    across_, radius = across_[on], radius[on]
    # Staggered blocks either side of a zigzag down the middle, slanting, and lugs over the shoulder.
    lugs = 24
    turn = round_it * lugs + np.where(across_ > 0, 0.5, 0.0) + np.abs(across_) * 3.0
    off = np.abs(turn % 1.0 - 0.5) * 2.0
    zigzag = np.abs(across_ - 0.022 * np.where(np.floor(round_it * lugs * 2) % 2 == 0, 1.0, -1.0))
    middle = np.abs(np.abs(across_) - 0.075)
    groove = np.maximum(np.maximum(ramp(0.6, 0.78, off), 1.0 - ramp(0.006, 0.016, zigzag)), 1.0 - ramp(0.005, 0.013, middle))
    groove = groove * ramp(0.368, 0.384, radius)
    r.height[on] -= 0.014 * groove
    ink("tread", on, groove)
    for ring in (0.268, 0.355):
        r.height[on] += 0.005 * (1.0 - ramp(0.004, 0.01, np.abs(radius - ring)))
    # Raised lettering all but too small to read.
    r.height[on] += 0.003 * (np.abs(radius - 0.315) < 0.013) * (np.sin(round_it * 2 * math.pi * 44) > 0) * (np.sin(round_it * 2 * math.pi * 3) > 0)


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the left side of the body is on its right too, which
    shows the same place (`surface.mirror_faces`)."""
    up = Vector((0, 0, 1))
    x, y, h = r.place[:, 0], r.place[:, 1], r.place[:, 2] + RIDE

    def ink(name, where, amount=None, soft=0.006):
        """Marks the texels `where` for `colours`: all the way where `amount`, how far inside an edge each is, passes `soft`."""
        layer = marks.setdefault(name, np.zeros(len(r.place), dtype=np.float32))
        layer[where] = np.maximum(layer[where], ramp(0.0, soft, amount) if name not in ("tread", "seam", "fold") else amount)

    def line(wall, a, b, width=0.02, deep=0.006):
        """A seam between two panels, drawn in the paint as well."""
        wall.seam(a, b, width=width, deep=deep)
        k, off = r.along(wall.spot(*a), wall.spot(*b), wall.facing(*a), width)
        ink("seam", k, 1.0 - ramp(0.2 * width, 0.7 * width, off))

    def within(wall, outline):
        return r.within([wall.spot(*p) for p in outline], wall.facing(*outline[0]))

    # The front: seven slots with the radiator behind them, the lamps' rings and the indicators.
    front = Wall(r, grille)
    for u, low, high in SLOTS:
        slot = rounded(u - 0.034, u + 0.034, low, high, 0.033)
        front.plate([(u + 1.28 * (a - u), b + math.copysign(0.009, b - 0.98)) for a, b in slot], high=0.006, edge=0.01)
        front.plate(slot, high=-0.03, edge=0.012)
        ink("hole", *within(front, slot), soft=0.012)
    for s in (-1, 1):
        lamp, blinker = (placed([grille(s * u, v)])[0] for u, v in (LAMPS, BLINKERS))
        r.ringed(lamp, front.facing(0, 1), 0.106, width=0.024, high=0.016)
        ink("seam", *(lambda k, d: (k, 1.0 - ramp(0.092, 0.1, np.linalg.norm(r.place[k] - np.array(tuple(lamp)), axis=1))))(*within(front, disc(s * LAMPS[0], LAMPS[1], 0.12, 12))))
        r.ringed(blinker, front.facing(0, 1), 0.052, width=0.02, high=0.012)
        ink("amber", *within(front, disc(s * BLINKERS[0], BLINKERS[1], 0.047, 14)))
        for u, v in ((0.62, 0.95), (0.4, 1.2), (0.4, 0.79)):
            front.bolt(s * u, v, radius=0.012, high=0.012)

    # The bonnet: the vent at its back, two rubber stops, its hinges and the seam to the cowl.
    top = Wall(r, bonnet, (0.0, 0.0, -1.0))
    vent = box_of(-0.17, 0.17, 0.645, 0.735)
    for k in range(9):
        u = -0.16 + k * 0.04
        slat = [(u - 0.012, 0.65), (u + 0.012, 0.65), (u + 0.012, 0.73), (u - 0.012, 0.73)]
        top.plate(slat, high=-0.012, edge=0.006)
        ink("hole", *within(top, slat))
    top.round("rib", surface.box_of(-0.19, 0.19, 0.63, 0.75), width=0.02, high=0.005)
    line(top, (-0.5, BONNET + 0.005), (0.5, BONNET + 0.005), width=0.024)
    for s in (-1, 1):
        for v in (0.86,):
            top.bolt(s * 0.33, v, radius=0.022, high=0.03)
            ink("rubber", *within(top, disc(s * 0.33, v, 0.022, 10)))
        top.plate(box_of(*sorted((s * 0.34, s * 0.44)), 0.625, 0.67), high=0.01)
        for u in (0.365, 0.415):
            top.bolt(s * u, 0.65, radius=0.01, high=0.012)
        # Two shallow creases pressed along it.
        top.rib((s * 0.36, 0.8), (s * 0.335, 1.46), width=0.05, high=0.006)
        lean = Wall(r, bonnet_side(s, 1.0))
        line(lean, (-s * 0.4, -0.1), (-s * 0.4, 0.13), width=0.02)
        clip = Wall(r, bonnet_side(s, 1.46))
        clip.plate(box_of(-0.032, 0.032, 0.03, 0.065), high=0.01)

    for s in (-1, 1):
        wall = Wall(r, side(s))
        # The line under the bonnet and the cowl, the sill's joint and the panels' ends.
        line(wall, (COWL, WAIST), (BONNET + 0.35, WAIST - 0.004), width=0.024, deep=0.008)
        line(wall, (-0.44, 0.665), (0.24, 0.665), width=0.02)
        line(wall, (-0.1, SILL), (-0.1, 0.665), width=0.018)
        line(wall, (-0.76, RAIL - 0.055), (TAIL + 0.01, RAIL - 0.055), width=0.022)
        wall.rib((-0.72, RAIL - 0.02), (TAIL + 0.02, RAIL - 0.02), width=0.04, high=0.007)
        for a, b in (((0.295, 0.8), (0.295, 1.15)), ((-0.69, 0.85), (-0.69, 1.2))):
            wall.bolts(a, b, pitch=0.16, radius=0.011, high=0.01)
        wall.hinge(0.3, 1.24, 1)
        for u in (-1.0, -1.4, -1.8):
            wall.bolt(u, RAIL - 0.02, radius=0.013, high=0.016)
        # The guards: a ledge above the lip, and the bolts under it.
        lip = Wall(r, lambda u, v, s=s: (s * GUARD, u, v))
        for _, over, under in GUARDS:
            low = [(a + 0.84 * (c - a), b + 0.84 * (d - b)) for (a, b), (c, d) in zip(over, under)]
            for a, b in zip(low, low[1:]):
                lip.seam(a, b, width=0.014, deep=0.004)
        r.ringed(placed([(s * GUARD, 1.6, 0.985)])[0], lip.facing(1.6, 0.99), 0.03, width=0.014, high=0.01)
        ink("amber", *within(lip, disc(1.6, 0.985, 0.028, 12)))
        # The tail's lamps have a screw at each end.
        pad = Wall(r, lambda u, v, s=s: (s * u, -1.935, v), (0.0, 0.0, 0.2))
        pad.bolt(0.745, 0.998, radius=0.009, high=0.01)

    # The bumpers, the winch's rope, the guide's rollers and the shackles' brackets.
    bar = Wall(r, lambda u, v: (u, 1.88, v))
    for s in (-1, 1):
        for u in (0.33, 0.53, 0.74, 0.82):
            for v in (0.605, 0.685):
                bar.bolt(s * u, v, radius=0.012, high=0.012)
        eye = Wall(r, lambda u, v, s=s: (s * u, 1.91, v))
        for v in (0.64, 0.73):
            eye.bolt(0.43, v, radius=0.013, high=0.016)
    drum = np.nonzero((np.abs(x - 0.01) < 0.155) & (np.hypot(y - 1.78, h - 0.782) < 0.056) & (np.abs(r.facing[:, 0]) < 0.5))[0]
    wound = 0.5 + 0.5 * np.cos(2 * math.pi * x[drum] / 0.02)
    r.height[drum] -= 0.004 * wound
    ink("fold", drum, wound)
    guide = Wall(r, lambda u, v: (u, 1.935, v))
    for low, high in ((0.6, 0.632), (0.653, 0.685)):
        guide.plate(box_of(-0.13, 0.13, low, high), high=0.014, edge=0.014)
    slit = box_of(-0.12, 0.12, 0.634, 0.651)
    ink("hole", *within(guide, slit), soft=0.004)

    # The windscreen's frame: its rubber, its bolts and its hinges at the foot.
    glass = Wall(r, screen)
    k, inside = within(glass, FRAME)
    glazed = np.maximum(np.abs(x[k]) - between(0.745, 0.715, 1.503, 1.9, h[k]), np.maximum(1.478 - h[k], h[k] - 1.922))
    ink("rubber", k, 0.006 - glazed)
    for s in (-1, 1):
        for v in (1.55, 1.7, 1.85):
            glass.bolt(s * between(0.775, 0.745, 1.5, 1.9, v), v, radius=0.009, high=0.01)
        glass.plate(box_of(*sorted((s * 0.6, s * 0.72)), 1.41, 1.455), high=0.01)
        glass.bolts((s * 0.63, 1.432), (s * 0.69, 1.432), pitch=0.06, radius=0.01, high=0.012)

    # The tail: its gate with the hinges on the right, and the rails that stiffen it.
    rear = Wall(r, tail)
    gate = box_of(-0.6, 0.6, 0.78, RAIL - 0.02)
    for a, b in zip(gate, gate[1:] + gate[:1]):
        line(rear, a, b, width=0.024, deep=0.008)
    for v in (0.9, 1.16):
        rear.hinge(0.59, v, -1)
    rear.bolts((-0.7, 0.64), (0.7, 0.64), pitch=0.2, radius=0.012, high=0.012)

    # The floor's ribs, and the mats' edge.
    floor = np.nonzero((np.abs(h - FLOOR) < 0.01) & (r.facing[:, 2] > 0.9))[0]
    r.height[floor] += 0.006 * (0.5 + 0.5 * np.cos(2 * math.pi * x[floor] / 0.09))

    # The seats: sewn across their cushions and their backs, and piped along their edges.
    with r.on(NUMBERS["body"]) as own:
        sx, sy, sh = own.place[:, 0], own.place[:, 1], own.place[:, 2] + RIDE
        front_, bench = np.abs(np.abs(sx) - 0.38) < 0.25, (np.abs(sx) < 0.54) & (sy < -0.98)
        seat = (front_ & (sy < 0.0) & (sy > -0.83) & (sh > 0.84) & (sh < 1.56)) | (bench & (sy > -1.7) & (sh > 0.98) & (sh < 1.62))
        u = np.where(bench, np.abs(sx) - 0.27, np.abs(sx) - 0.38)
        upright = np.abs(own.facing[:, 1]) > 0.6
        fold = np.where(upright, sh / 0.115, sy / 0.115)
        pleat = np.maximum((1.0 - ramp(0.03, 0.1, np.abs(fold % 1.0 - 0.5))) * (np.abs(u) < 0.13), 1.0 - ramp(0.003, 0.01, np.abs(np.abs(u) - 0.135)))
        pleat = pleat * seat * (np.abs(own.facing[:, 0]) < 0.6)
        own.height -= 0.007 * pleat
    ink("fold", np.arange(len(r.place)), whole(r, NUMBERS["body"], pleat))

    # The cage's padding: the seam it is laced up by, underneath, and the ends of the sleeves.
    cage = (h > 1.3) & (h < 1.985) & (np.abs(np.hypot(np.abs(x) - 0.69, h - 1.918) - CAGE) < 0.012) & (y < 0.0) & (y > -1.4)
    for at in (-0.05, HOOP + 0.075, HOOP - 0.06, -1.2):
        near = np.where(cage, np.abs(y - at), 1.0)
        r.height -= 0.004 * (1.0 - ramp(0.004, 0.012, near))
        ink("seam", np.nonzero(near < 0.02)[0], (1.0 - ramp(0.004, 0.012, near))[near < 0.02])
    for at, wide in ((-0.17, 0.02), (-0.44, 0.02), (-0.6, 0.016), (-1.27, 0.018)):
        band = np.where(cage, wide - np.abs(y - at), -1.0)
        r.height += 0.004 * ramp(0.0, 0.004, band)
        ink("strap", np.nonzero(band > 0)[0], band[band > 0], soft=0.003)
    # The pads: a grille pressed in the top of each.
    pads = np.nonzero((h > 1.985) & (np.abs(np.abs(x) - 0.657) < 0.06) & (np.abs(y + 0.97) < 0.11))[0]
    r.height[pads] -= 0.004 * (0.5 + 0.5 * np.cos(2 * math.pi * y[pads] / 0.024))

    # The fuel's cap in its round pocket, the jerrycan's pressed cross and strap, and the shovel's clamp.
    flank = Wall(r, left)
    r.ringed(placed([left(*CAP)])[0], flank.facing(*CAP), 0.08, width=0.02, high=0.012)
    flank.plate(disc(*CAP, 0.066, 14), high=-0.012)
    flank.plate(disc(*CAP, 0.05, 14), high=0.022)
    flank.rib((CAP[0] - 0.032, CAP[1] - 0.012), (CAP[0] + 0.032, CAP[1] + 0.012), width=0.022, high=0.014)
    r.ringed(placed([left(0.43, 1.105)])[0], flank.facing(0.4, 1.1), 0.024, width=0.01, high=0.006)
    can = Wall(r, lambda u, v: (u, -2.06, v))
    can.plate(box_of(-0.685, -0.475, 0.94, 1.27), high=0.008, edge=0.016)
    for a, b in (((-0.665, 0.965), (-0.495, 1.245)), ((-0.665, 1.245), (-0.495, 0.965))):
        can.rib(a, b, width=0.034, high=-0.01)
    can.rib((-0.72, 1.06), (-0.44, 1.06), width=0.03, high=0.012)
    ink("strap", *within(can, box_of(-0.715, -0.445, 1.045, 1.075)), soft=0.004)
    handle = Wall(r, lambda u, v: (-0.841, u, v))
    clamp = [shovel(a, b) for a, b in ((0.17, -0.02), (0.2, -0.02), (0.2, 0.02), (0.17, 0.02))]
    ink("strap", *within(handle, clamp), soft=0.003)
    blade = Wall(r, lambda u, v: (-HALF - 0.04, u, v))
    blade.rib(shovel(0.37, 0), shovel(0.5, 0), width=0.04, high=0.014)

    # The dash: its middle panel and the vents.
    panel = Wall(r, flat((0.0, 0.105, 1.34), (1, 0, 0), (0, 0.03, 0.12)), (0.0, 2.0, 0.3))
    for u in (-0.6, -0.14, 0.14, 0.6):
        panel.plate(box_of(u - 0.06, u + 0.06, -0.03, 0.03), high=-0.01)
        panel.louvres(box_of(u - 0.05, u + 0.05, -0.024, 0.024), pitch=0.016, deep=0.008)

    for wheel in KINDS:
        at = wheel.matrix_world.translation
        wheel_detail(r, ink, at, Vector((math.copysign(1.0, at.x), 0, 0)))


def whole(r, part, values):
    """`values`, one for each texel of the object numbered `part`, among all the texels."""
    out = np.zeros(len(r.place), dtype=np.float32)
    out[r.part == part] = values
    return out


def colours(coat):
    """The paint, a `skin.Coat`: olive drab, its lettering, and then the wear."""
    x, y, h = coat.place[:, 0], coat.place[:, 1], coat.place[:, 2] + RIDE
    nz, at = coat.facing[:, 2], coat.place
    layer = lambda name: marks.get(name, np.zeros(len(x), dtype=np.float32))
    lay = lambda where, amount, rgb: coat.lay(np.asarray(where) * amount, linear(rgb))
    is_ = lambda *mats: np.isin(coat.of, mats)
    lumps = lambda scale, seed: skin.lumps(at * np.array(scale if isinstance(scale, tuple) else (scale,) * 3, dtype=np.float32), seed)

    # Paint that has stood out: bleached in clouds, and darker where the rain has run down the sides.
    coat.colour *= (0.86 + 0.28 * lumps(1.7, 1))[:, None] * (0.95 + 0.1 * skin.noise(at * 13.0, 5))[:, None]
    painted, steep = is_(PAINT), np.abs(nz) < 0.6
    lay(painted * np.clip(nz, 0.0, 1.0), 0.3 * ramp(0.4, 0.75, lumps(2.6, 21)), (0.52, 0.52, 0.43))
    lay(painted * steep, 0.3 * ramp(0.55, 0.8, lumps((11.0, 11.0, 1.2), 11)), (0.27, 0.27, 0.215))
    # The gate, the walls inside and the seats' cloth, rubbed pale on its seams.
    lay(is_(CLOTH), 0.5 * ramp(0.4, 0.7, lumps(6.0, 31)), (0.41, 0.4, 0.32))
    lay(is_(CLOTH), 0.45 * ramp(0.02, 0.12, coat.edge), (0.47, 0.46, 0.38))
    lay(is_(WOOD), 0.6 * ramp(0.42, 0.7, lumps((50.0, 9.0, 9.0), 13)), (0.33, 0.2, 0.1))

    # What the relief drew.
    lay(layer("strap"), 0.95, STRAP)
    lay(layer("rubber"), 0.95, (0.1, 0.1, 0.1))
    lay(layer("amber"), 0.97, AMBER)
    lay(layer("hole"), 0.95, (0.055, 0.055, 0.05))
    lay(layer("bolt") * painted, 0.7, (0.5, 0.48, 0.42))
    coat.colour *= (1.0 - 0.62 * layer("seam"))[:, None] * (1.0 - 0.45 * layer("fold"))[:, None] * (1.0 - 0.6 * layer("tread"))[:, None]

    # The lettering, sprayed through stencils and worn since.
    worn = 0.95 - 0.35 * ramp(0.6, 0.75, lumps(12.0, 61))
    before = coat.colour.copy()
    for s in (-1, 1):
        coat.mark(Wall(None, bonnet_side(s, 1.04)), 0.0, 0.0, 0.48, 0.105, STAMPS["U.S. ARMY"])
    for s, u, v in LETTERS:
        coat.mark(Wall(None, lambda a, b, s=s, u=u, v=v: (s * GUARD, u + s * a, v + b)), 0.0, 0.0, 0.18, 0.048, STAMPS["TP 25"], deep=0.05)
    plate = Wall(None, lambda a, b: (-HALF, 0.427 - a, b))
    coat.mark(plate, 0.0, 1.037, 0.19, 0.042, STAMPS["US ARMY"], deep=0.05)
    coat.mark(plate, 0.0, 0.982, 0.19, 0.042, STAMPS["TP 25-16"], deep=0.05)
    coat.colour = before + (coat.colour - before) * worn[:, None]
    # The badge over it.
    badge = np.hypot(y - 0.43, h - 1.105)
    lay((x < 0) * (np.abs(x + HALF) < 0.01) * (badge < 0.024), 0.8, (0.6, 0.6, 0.55))
    # The dials: a small one either side of the speedometer, which is pale under its dark needle, with a mark every 20 km/h.
    board = Wall(None, flat((DIAL[0], DIAL[1], DIAL[2]), (1, 0, 0), (0, 0, 1)), (0.0, 2.0, 0.3))
    for n, u in enumerate((-0.086, 0.086)):
        coat.mark(board, u, 0.0, 0.075, 0.075, skin.dials(1, 1, 4 + n), opacity=0.95, deep=0.02)
    far, turn = np.hypot(x - DIAL[0], h - DIAL[2]), np.arctan2(x - DIAL[0], h - DIAL[2]) / math.radians(30.0)
    face = (np.abs(y - DIAL[1]) < 0.01) * (coat.facing[:, 1] < -0.9)
    lay(face * (far < 0.039), 0.95, (0.74, 0.73, 0.66))
    lay(face * (far > 0.027) * (far < 0.036) * (np.abs(turn - np.rint(turn)) < 0.14) * (np.abs(turn) < 4.5), 0.9, (0.1, 0.1, 0.1))
    # The stamped plate on the winch's box.
    lay((np.abs(x + 0.24) < 0.06) * (y > 1.8) * (np.abs(h - 0.858) < 0.01) * (coat.facing[:, 1] > 0.9), 0.7, (0.6, 0.6, 0.55))

    # Rubbed down along its edges, and chipped to the metal where hands, feet and stones find it.
    rubbed = ramp(0.01, 0.09, coat.edge)
    coat.lay(0.32 * rubbed * painted, np.minimum(coat.colour * 1.6 + 0.02, 0.7))
    flecks = ramp(0.63, 0.68, lumps(26.0, 47))
    trodden = painted * (np.clip(1.0 - np.abs(h - FLOOR) / 0.08, 0.0, 1.0) * (np.abs(x) > 0.7) + 0.7 * (y > 1.68) * (h < 0.75))
    lay(np.maximum(0.8 * rubbed * painted, trodden), 0.75 * flecks, (0.42, 0.38, 0.33))
    lay(is_(IRON, STEEL), (0.15 + 0.2 * (y > 1.68)) * ramp(0.5, 0.68, lumps(9.0, 71)), RUST)
    lay(is_(IRON, STEEL) * rubbed, 0.5 * flecks, (0.6, 0.59, 0.56))
    lay(painted * (y > 1.68) * (h < 0.75), 0.3 * ramp(0.45, 0.65, lumps(7.0, 73)), RUST)
    lay(painted * (y < TAIL + 0.02) * (h < 0.75), 0.35 * ramp(0.45, 0.65, lumps(7.0, 75)), RUST)
    lay(painted * layer("seam"), 0.3 * ramp(0.5, 0.7, lumps(6.0, 77)), RUST)

    # The road: dust thrown up from the wheels, thickest low down, and caked in the tread.
    low = np.clip((1.0 - h) / 0.55, 0.0, 1.0)
    lay(low * ~is_(RUBBER), 0.5 * ramp(0.32, 0.7, lumps(5.0, 81)), DUST)
    lay(is_(RUBBER) * (h < 0.87), 0.03 + 0.1 * lumps(9.0, 83), DUST)
    lay((np.abs(h - FLOOR) < 0.02) * (nz > 0.8), 0.45 * ramp(0.35, 0.65, lumps(6.0, 85)), DUST)
    # Slots and nooks are dark, and what is shut in from the light is grimy: the Quest draws no other shade there.
    coat.colour *= (1.0 - 0.35 * ramp(0.004, 0.014, -coat.height))[:, None]
    coat.colour *= (0.5 + 0.5 * np.clip(coat.sky, 0.0, 1.0) ** 0.8)[:, None]


def stamp(text):
    """`text` as a decal of rounded bold letters."""
    letters = skin.smoothed(skin.words(text, STENCIL))
    ink = letters[..., 3]
    for axis in (0, 1):
        ink = np.maximum.reduce([np.roll(ink, k, axis) for k in range(-3, 4)])
    return skin.paint(ink, STENCIL)


def own_place(middle):
    """What on the right is not the left's mirror image: the lettered faces, the tub's side, which has no shovel, number or
    fuel cap to shade it, and the gate with its hinges."""
    height = middle.z + RIDE
    lettered = middle.x > 0.55 and 0.6 < middle.y < 1.5 and 1.1 < height < 1.34
    return lettered or HALF - 0.05 < middle.x < HALF + 0.001 and height < RAIL or (middle.x > GUARD - 0.01 and height > 1.0) or middle.y < TAIL + 0.01


def share(middle, normal):
    """How much of its fineness each face keeps: the lettering is laid out finer, and what is under the seats less."""
    height, out = middle.z + RIDE, abs(middle.x)
    if out > 0.55 and 0.6 < middle.y < 1.5 and 1.1 < height < 1.34:
        return 2.3
    if out > GUARD - 0.01 and height > 1.0:
        return 1.7
    if out > HALF and 0.3 < middle.y < 0.55 and middle.x < 0 or abs(middle.y - DIAL[1]) < 0.01 and abs(height - DIAL[2]) < 0.05:
        return 2.0
    if out > 0.93 and height < 0.9 or (abs(middle.y) > 1.6 and height < 0.8):
        return 1.0
    return 0.7 if out < HALF - 0.02 and -1.8 < middle.y < COWL + 0.02 and height < 1.3 else 1.0


if not PLAIN:
    STAMPS = {text: stamp(text) for text in ("U.S. ARMY", "TP 25", "US ARMY", "TP 25-16")}
    KINDS, copies = surface.wheel_kinds(wheels[:2])
    spare_like = [spare]
    moving = [steering_obj, needle_obj]
    drawn = [body_obj, fittings_obj, *moving, *KINDS]
    still = [body_obj, fittings_obj, spare]
    surface.unwrap(drawn, {body_obj.name: still, fittings_obj.name: still} | {o.name: [o] for o in (*moving, *KINDS)}, CLEAR, apart=own_place, coarse=share)
    surface.lay_as([*copies, *spare_like], KINDS)
    # The wheels shade the arches and the spare the tail.
    groups = [([body_obj, fittings_obj], [spare, *wheels]), (moving, [body_obj])] + [([o], []) for o in KINDS]
    baked = surface.Bake(groups, [rough for *_, rough in FINISHES], CLEAR, SIDE)
    NUMBERS = baked.numbers
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))
    picture = baked.coat([linear(rgb) for _, rgb, _ in FINISHES], colours, keep=arg("--keep"))
    dressed = [m for k, m in enumerate(MATERIALS) if k not in CLEAR]
    MATERIALS[PAINT].name = "flat paint"
    skin.dress([*drawn, *copies, spare], dressed, picture, "paint")

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
surface.drop_unseen(spare, [body_obj, spare], CLEAR)
bpy.ops.object.select_all(action="DESELECT")
for o in (fittings_obj, spare, body_obj):
    o.select_set(True)
bpy.context.view_layer.objects.active = body_obj
bpy.ops.object.join()
export(OUT)
count = lambda objects: sum(len(p.vertices) - 2 for o in objects for p in o.data.polygons)
print("tris:", count([body_obj, steering_obj, needle_obj, *wheels]), "body", count([body_obj]), "steering", count([steering_obj, needle_obj]), "a wheel", count(wheels[:1]))
print("wrote", OUT)

if PREVIEW:
    if not PLAIN:
        bpy.context.scene.display.shading.color_type = "TEXTURE"
    tracked_preview(PREVIEW, 3.0, RIDE)
