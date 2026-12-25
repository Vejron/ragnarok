"""
Builds the RG-32 (the RG-32M Galten, a mine-protected patrol car) with a heavy machine gun on a ring round
its roof hatch, and exports it to client/public/models/rg32.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_rg32.py -- \
        [--out client/public/models/rg32.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (bolts, hinges, seams, rounded edges, ambient occlusion and roughness) is baked beside it into
rg32.normal.ktx2 and rg32.surface.ktx2 (`surface.py`), which takes about a minute; `--plain` leaves that
out, for a quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural and flat-shaded. Its proportions are read off pictures of the real one, scaled by its
published wheelbase of 2.9 m, with heights above the ground as `Body` (`body.py`) takes them.

Conventions (as build_bv206.py)
  * Blender: Z up, the vehicle faces +Y, its right hand side is +X. The glTF exporter turns that into
    Y up, facing -Z, which is the game's vehicle frame, so a game point (x, y, z) is Blender (x, -z, y).
  * Origin is the middle of the hull's box, `RIDE` above the ground.
  * Nodes the game looks up by name, as any car's (`render/car.ts`):
      `body`            everything fixed to it
      `pivot_FL` and so on, each with its `wheel_FL`  the wheels, turning about X on what steers them
      `spare`           the spare wheel on the back door, a wheel like the others
      `seat_0` to `seat_3`  where each rider's head is (RG32_SEAT_HEADS)
      `steering`, `needle_speed`  the steering wheel and the speedometer's needle
      `turret`          the gun's ring and its yoke, turning about RG32_MG_PIVOT over the hatch
      `gun`             the gun in its cradle, a child of `turret`, tipping about the same point. The
                        gunner stands in the hatch between the cradle's arms, with the gun ahead of them.
  * The body is hollow, with an opening cut through the wall behind each pane, so whoever is aboard is seen,
    and sees out. Its windows have their round firing ports and no mesh.
  * Only what is seen from its edge or casts a shadow is a solid; the rest is a flat sheet of another colour or
    in the baked surface alone (`detail`).
  * Materials: `paint` is given its colour per vehicle at runtime; `wheel` (the rims) is the same green;
    `lamp` (the headlamps) is unlit, and the browser's beam starts from it; the others keep their colours.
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
from body import Body, between
from common import MATERIALS, Part, Shell, arg, argv, export, material, tracked_preview
from mg import machine_gun, machine_gun_detail
from surface import box_of

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/rg32.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres), heights above the ground.
# --------------------------------------------------------------------------------------------------
RIDE = 1.135  # the ground below the origin: RG32_RIDE_HEIGHT
AXLES = (1.39, -1.51)  # RG32_AXLES_Z, forward
TRACK_HALF = 0.91
WHEEL_RADIUS, WHEEL_WIDTH = 0.54, 0.36
RIM = 0.285
DISH = 0.115  # how far out the rim's face is

BODY_HALF, EAVES_HALF, ROOF_HALF = 0.86, 0.8, 0.7
SILL, BELT, EAVES, ROOF = 0.95, 1.75, 2.24, 2.32
BACK = (-2.43, -2.37)  # the back wall at the sill and at the eaves
SCREEN = (0.8, 0.43)  # the windscreen's plane at the belt and at the eaves
WALL = 0.05
FLOOR = 0.99
CABIN_BACK = -1.27  # the bulkhead behind the rear seats
NOSE = 1.97
GUARD_OUT = 1.09
GUARD = 1.37  # the guards' flat tops

HATCH = (0.0, -0.5)
HATCH_RADIUS = 0.4
# RG32_MG_PIVOT, and RG32_SEAT_HEADS, in this frame with heights above the ground.
GUN = (*HATCH, 2.66)
HEADS = [(-0.45, 0.1, 1.95), (0.45, 0.1, 1.95), (0.0, -0.6, 2.94), (0.5, -0.85, 1.95)]

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)

GREEN = (0.091, 0.13, 0.078)
MATERIALS[:] = [
    material("paint", GREEN),
    material("dark", (0.03, 0.03, 0.03)),
    material("metal", (0.09, 0.095, 0.1)),
    material("steel", (0.6, 0.6, 0.56)),
    material("wheel", GREEN),
    material("glass", (0.22, 0.32, 0.33)),
    material("red", (0.5, 0.02, 0.02)),
    material("lining", (0.3, 0.31, 0.25)),
    material("amber", (0.6, 0.16, 0.02)),
    material("lamp", (0.95, 0.93, 0.85)),
]
PAINT, DARK, METAL, STEEL, WHEEL, GLASS, RED, LINING, AMBER, LAMP = range(10)
Body.ride, Body.rubber_mat, Body.glass_mat = RIDE, DARK, GLASS
placed = Body.placed


def both(points):
    """`points` given for the right side, and their mirror images."""
    return [(s * x, y, h) for s in (-1, 1) for x, y, h in points]


def pipe(part, points, radius, mat, sides=6):
    """A bent tube through `points` (x, y, height), its bends shaded round."""
    points = [part.at(*p) for p in points]
    rings, up = [], None
    for i, p in enumerate(points):
        before = (p - points[i - 1]).normalized() if i else None
        after = (points[i + 1] - p).normalized() if i + 1 < len(points) else None
        along = ((before or after) + (after or before)).normalized()
        wide = radius / max((before or after).dot(along), 0.5)
        up = along.orthogonal().normalized() if up is None else (up - along * up.dot(along)).normalized()
        out = along.cross(up)
        rings.append([part.bm.verts.new(p + (up * math.cos(a) + out * math.sin(a)) * wide) for a in (2 * math.pi * k / sides for k in range(sides))])
    faces = [part.bm.faces.new(rings[0][::-1]), part.bm.faces.new(rings[-1])]
    for a, b in zip(rings, rings[1:]):
        for k in range(sides):
            face = part.bm.faces.new((a[k], a[(k + 1) % sides], b[(k + 1) % sides], b[k]))
            face.smooth = True
            faces.append(face)
    for face in faces:
        face.material_index = mat


def disc(u, h, radius, sides=8):
    """A round outline."""
    return [(u + radius * math.cos(2 * math.pi * (k + 0.5) / sides), h + radius * math.sin(2 * math.pi * (k + 0.5) / sides)) for k in range(sides)]


def inset(outline, by):
    """A convex outline drawn `by` metres inside another, corner for corner."""
    points = [Vector(p) for p in outline]
    middle = sum(points, Vector((0, 0))) / len(points)
    made = []
    for i, p in enumerate(points):
        lines = []
        for a, b in ((points[i - 1], p), (p, points[(i + 1) % len(points)])):
            n = Vector((-(b - a).y, (b - a).x)).normalized()
            n = n if n.dot(middle - a) > 0 else -n
            lines.append((n, n.dot(a) + by))
        (n, c), (m, d) = lines
        across = n.x * m.y - n.y * m.x
        made.append(((c * m.y - d * n.y) / across, (n.x * d - m.x * c) / across))
    return made


# --------------------------------------------------------------------------------------------------
# The walls
# --------------------------------------------------------------------------------------------------
def side(s):
    return lambda y, h: (s * (BODY_HALF if h <= BELT else between(BODY_HALF, EAVES_HALF, BELT, EAVES, h)), y, h)


def screen(x, h):
    return (x, between(*SCREEN, BELT, EAVES, h), h)


def back(x, h):
    return (x, between(*BACK, SILL, EAVES, h), h)


BONNET = ((0.8, 1.74), (NOSE, 1.63))  # the flat middle of the bonnet, (forward, height) at its back and its front


def bonnet(x, y):
    return (x, y, between(BONNET[0][1], BONNET[1][1], BONNET[0][0], BONNET[1][0], y))


def nose(x, h):
    return (x, between(NOSE + 0.03, NOSE, 1.3, 1.63, h), h)


# The bumper: a flat plate across the front with a wing swept back either side.
PLATE_HALF, PLATE_Y, WING = 0.54, 2.4, (1.04, 2.02)
BUMPER = (0.84, 1.27)


def plate(x, h):
    return (x, PLATE_Y, h)


def wing(s):
    """The swept wing of the bumper on side `s`, by how far out."""
    return lambda x, h: (s * x, between(PLATE_Y, WING[1], PLATE_HALF, WING[0], x), h)


# --------------------------------------------------------------------------------------------------
# The body
# --------------------------------------------------------------------------------------------------
body = Body("body", 0.0)
# What is on one side alone, drawn apart so that both sides of the body share their place in the picture, and
# joined to the body before it is written.
fittings = Body("fittings", 0.0)

# Up to the belt one box, over it the cabin, whose sides lean in to the eaves and whose windscreen leans back;
# and ahead of it the bonnet, whose sides fall away.
shell = Shell(placed(both([(BODY_HALF, BACK[0], SILL), (BODY_HALF, back(0, BELT)[1], BELT), (BODY_HALF, 0.8, BELT), (BODY_HALF, 0.8, 1.3), (BODY_HALF, 0.7, SILL)])), PAINT)
shell.join(placed(both([(BODY_HALF, back(0, BELT)[1], BELT), (BODY_HALF, 0.8, BELT), (EAVES_HALF, SCREEN[1], EAVES), (EAVES_HALF, BACK[1], EAVES), (ROOF_HALF, screen(0, ROOF)[1], ROOF), (ROOF_HALF, BACK[1] + 0.06, ROOF)])), PAINT)
shell.join(placed(both([(0.5, *BONNET[0]), (0.5, *BONNET[1]), (0.82, 0.79, 1.66), (0.78, NOSE, 1.53), (0.82, 0.79, 1.3), (0.78, NOSE + 0.03, 1.3), (0.5, 0.79, 1.3)])), PAINT)
shell.cut(placed(both([(BODY_HALF - WALL, y, h) for y, h in ((CABIN_BACK, FLOOR), (0.66, FLOOR), (0.74, 1.3), (0.74, BELT), (CABIN_BACK, BELT))] + [(EAVES_HALF - WALL, y, EAVES - 0.04) for y in (CABIN_BACK, screen(0, EAVES)[1] - WALL)] + [(ROOF_HALF - WALL, y, ROOF - WALL) for y in (CABIN_BACK, screen(0, ROOF)[1] - WALL)])), LINING)
# The rear wheels' arches, whose housing comes into the cabin.
ARCH = ((-2.24, 0.9), (-1.87, 1.31), (-1.26, 1.31), (-0.92, 0.9))
for s in (-1, 1):
    shell.join(placed([(s * x, y, h) for x in (0.55, BODY_HALF - 0.02) for y in (-1.4, -0.9) for h in (SILL + 0.01, GUARD - 0.02)]), LINING)
    shell.cut(placed([(s * x, y, h) for x in (0.6, 1.0) for y, h in ARCH]), DARK)
# The hatch.
shell.cut(placed([(HATCH[0] + x, HATCH[1] + y, h) for x, y in disc(0, 0, HATCH_RADIUS) for h in (ROOF - 0.2, ROOF + 0.1)]), DARK)


def pane(face, outline, frame=0.035):
    """A window in `face`: its dark frame, the glass, and the opening behind it."""
    inner = inset(outline, frame)
    body.band(face, outline, inner, out=0.012)
    body.sheet(face, inner, 0.004, GLASS)
    shell.cut(body.slab(face, inner, -0.15, 0.1), DARK)


# The windscreen, and the side windows from the back one forward, each with its round port.
WINDSCREEN = box_of(-0.72, 0.72, 1.8, 2.2)
pane(screen, WINDSCREEN)
WINDOWS = ([(-1.1, 1.78), (-0.5, 1.78), (-0.5, 2.18), (-1.1, 2.18)], [(-0.21, 1.78), (0.46, 1.78), (0.46, 1.96), (0.33, 2.18), (-0.21, 2.18)])
PORTS = ((-0.7, 1.92), (-0.03, 1.92))
# The doors' outlines, below the belt and above it: the lower corner behind the front door, and the one over the wheel, cut off.
DOORS = (
    ([(-1.2, BELT), (-1.2, 1.42), (-0.93, 1.07), (-0.35, 1.07), (-0.35, BELT)], [(-1.2, BELT + 1e-4), (-1.2, 2.215), (-0.35, 2.215), (-0.35, BELT + 1e-4)]),
    ([(-0.31, BELT), (-0.31, 1.36), (-0.09, 1.07), (0.7, 1.07), (0.7, BELT)], [(-0.31, BELT + 1e-4), (-0.31, 2.215), (0.38, 2.215), (0.7, BELT + 1e-4)]),
)
HANDLES = ((-0.98, 1.66), (0.0, 1.66))
for s in (-1, 1):
    wall = side(s)
    for outline, port in zip(WINDOWS, PORTS):
        pane(wall, outline)
        body.sheet(wall, disc(*port, 0.095, 10), 0.014, LINING)
    for lower, upper in DOORS:
        for line in (lower, upper):
            middle = (sum(p[0] for p in lower) / len(lower), BELT)
            closer = [(u + math.copysign(0.016, middle[0] - u), h + (0.016 if h < 1.1 else -0.016 if h > 2.2 else 0.0)) for u, h in line]
            body.band(wall, line, closer, closed=False)
    for u, h in HANDLES:
        body.panel(wall, box_of(u - 0.08, u + 0.08, h - 0.02, h + 0.02), 0.035, DARK)

# --------------------------------------------------------------------------------------------------
# What is round it, the same on both sides
# --------------------------------------------------------------------------------------------------
# The guards over the wheels, bent from one plate: each as its outline from the back foot forward.
GUARDS = ([(-2.26, 0.9), (-1.87, GUARD - 0.03), (-1.26, GUARD - 0.03), (-0.88, 0.92)], [(0.74, 0.92), (1.0, GUARD), (1.93, GUARD), (2.05, 1.2)])
for s in (-1, 1):
    x = sorted((s * 0.77, s * GUARD_OUT))
    for line in GUARDS:
        # The plate's underside, 4 cm in from the top all along.
        low = [Vector(p) for p in line]
        ways = [(b - a).normalized() for a, b in zip(low, low[1:])]
        ways = [ways[0], *ways, ways[-1]]
        under = []
        for p, a, b in zip(low, ways, ways[1:]):
            n, m = Vector((a.y, -a.x)), Vector((b.y, -b.x))
            under.append(p + (n + m) * 0.04 / (1 + n.dot(m)))
        body.prism([(y, h - RIDE) for y, h in line] + [(p.x, p.y - RIDE) for p in reversed(under)], *x, PAINT)
    # The step along the sill between them.
    body.solid([(s * a, y, h) for a, y, h in ((0.8, -0.9, 1.04), (0.8, 0.75, 1.04), (1.07, -0.9, 1.0), (1.07, 0.75, 1.0), (0.8, -0.9, 0.93), (0.8, 0.75, 0.93), (1.07, -0.9, 0.94), (1.07, 0.75, 0.94))], PAINT)
    # The lower step on its hangers.
    body.block(sorted((s * 0.93, s * 1.1)), (-0.74, 0.6), (0.7, 0.735), PAINT)
    for y in (-0.68, -0.07, 0.54):
        body.rod((s * 0.95, y, 0.72), (s * 0.9, y, 0.95), 0.032, PAINT)
    # The mud flaps behind each wheel.
    for y, h, foot in ((-2.2, 0.93, -2.3), (0.78, 0.93, 0.74)):
        body.solid([(s * a, b, c) for a in (0.76, 1.07) for b, c in ((y, h), (y - 0.02, h), (foot, 0.55), (foot - 0.02, 0.55))], DARK)
    # The basket on the rear guard, and the jerrycan in its holder behind it.
    x = sorted((s * 0.84, s * 1.11))
    body.block(x, (-1.94, -1.24), (GUARD - 0.05, 1.64), PAINT)
    out, ahead, behind = (lambda y, h, s=s: (s * 1.11, y, h)), (lambda x, h, s=s: (s * x, -1.24, h)), (lambda x, h, s=s: (s * x, -1.94, h))
    body.sheet(out, box_of(-1.91, -1.27, GUARD, 1.61), 0.003, DARK)
    for face in (ahead, behind):
        body.sheet(face, box_of(0.88, 1.08, GUARD, 1.61), 0.003, DARK)
    body.sheet(lambda x, y, s=s: (s * x, y, 1.64), box_of(0.88, 1.08, -1.91, -1.27), 0.003, DARK)
    body.block(sorted((s * 0.84, s * 0.9)), (-2.44, -2.06), (1.05, 1.52), PAINT)
    body.solid([(s * a, y, h) for a in (0.89, 1.06) for y, h in ((-2.41, 1.08), (-2.09, 1.08), (-2.09, 1.44), (-2.15, 1.5), (-2.41, 1.5))], PAINT)
    body.block(sorted((s * 0.94, s * 1.01)), (-2.36, -2.19), (1.49, 1.54), DARK)
    # The mirrors.
    body.rod((s * 0.84, 0.6, 1.86), (s * 1.08, 0.62, 1.9), 0.03, DARK)
    body.block(sorted((s * 1.0, s * 1.2)), (0.58, 0.65), (1.78, 2.1), DARK)
    body.sheet(lambda x, h, s=s: (s * x, 0.58, h), box_of(1.02, 1.18, 1.8, 2.08), 0.003, STEEL)
    # The lamps in the nose: a square headlamp with the indicator outside it, in one dark surround.
    body.sheet(lambda x, h, s=s: nose(s * x, h), box_of(0.5, 0.77, 1.33, 1.52), 0.006, DARK)
    body.sheet(lambda x, h, s=s: nose(s * x, h), box_of(0.52, 0.68, 1.35, 1.5), 0.012, LAMP)
    body.sheet(lambda x, h, s=s: nose(s * x, h), box_of(0.695, 0.755, 1.35, 1.5), 0.012, AMBER)
    # A round lamp in each wing of the bumper.
    body.sheet(wing(s), disc(0.72, 1.06, 0.115), 0.006, DARK)
    body.sheet(wing(s), disc(0.72, 1.06, 0.092), 0.012, STEEL)
    # The steps hung under it, and a shackle each side.
    body.block(sorted((s * 0.18, s * 0.5)), (2.36, 2.5), (0.62, 0.65), PAINT)
    for a in (0.22, 0.46):
        body.rod((s * a, 2.41, 0.64), (s * a, 2.37, 0.87), 0.02, DARK)
    body.block(sorted((s * 0.42, s * 0.48)), (2.39, 2.48), (0.9, 1.0), METAL)
    # The same behind, under the tail lamps.
    body.block(sorted((s * 0.38, s * 0.68)), (-2.62, -2.48), (0.7, 0.73), PAINT)
    for a in (0.42, 0.64):
        body.rod((s * a, -2.52, 0.72), (s * a, -2.4, 0.96), 0.02, DARK)
    body.sheet(back, box_of(*sorted((s * 0.62, s * 0.82)), 1.15, 1.27), 0.012, RED)
    body.sheet(back, box_of(*sorted((s * 0.7, s * 0.8)), 1.3, 1.37), 0.012, STEEL)
    # The lifting eyes at the ends of the roof's edges.
    for y in (0.22, -1.42):
        body.solid([(s * a, y + b, h) for a in (0.7, 0.735) for b, h in ((-0.09, 2.27), (0.09, 2.27), (0.05, 2.45), (-0.05, 2.45))], PAINT)
    # The stub aerials, on the front guards and the back of the roof.
    for x, y, h, tall in ((0.98, 1.85, GUARD, 0.24), (0.6, -2.15, ROOF, 0.28)):
        body.cylinder(body.at(s * x, y, h + 0.04), 0.065, 0.1, PAINT, segments=6, radius2=0.03)
        body.cylinder(body.at(s * x, y, h + 0.08 + tall / 2), 0.024, tall, DARK, segments=5, radius2=0.015, smooth=True)

# --------------------------------------------------------------------------------------------------
# The front, the back and the underside
# --------------------------------------------------------------------------------------------------
# The radiator's housing between the headlamps, its grille, the bumper, and the bar with three lamps before it.
body.solid(both([(0.46, NOSE - 0.02, 1.2), (0.46, NOSE - 0.02, 1.62), (0.46, 2.1, 1.2), (0.44, 2.07, 1.58)]), PAINT)
GRILLE = box_of(-0.4, 0.4, 1.27, 1.54)
body.sheet(lambda x, h: (x, between(2.1, 2.07, 1.2, 1.58, h), h), GRILLE, 0.006, DARK)
body.solid(both([(PLATE_HALF, PLATE_Y, h) for h in BUMPER] + [(WING[0], WING[1], h) for h in (0.98, BUMPER[1])] + [(0.8, 1.95, BUMPER[0] + 0.04), (WING[0], 1.94, BUMPER[1]), (0.5, 1.95, BUMPER[1])]), PAINT)
pipe(body, [(-0.46, 2.3, 1.25), (-0.46, 2.3, 1.62), (-0.4, 2.28, 1.68), (0.4, 2.28, 1.68), (0.46, 2.3, 1.62), (0.46, 2.3, 1.25)], 0.024, PAINT, 5)
for x in (-0.27, 0.0, 0.27):
    body.disc((x, 2.24, 1.45), 0.125, 0.12, PAINT, segments=10)
    body.sheet(lambda u, h, x=x: (x + u, 2.3, 1.45 + h), disc(0, 0, 0.108, 10), 0.004, STEEL)
# The winch in the plate.
body.block((-0.13, 0.13), (PLATE_Y - 0.02, PLATE_Y + 0.08), (0.9, 1.04), METAL)
body.sheet(lambda x, h: (x, PLATE_Y + 0.08, h), box_of(-0.09, 0.09, 0.93, 1.01), 0.003, DARK)
# The back door, hinged on the left, with the spare wheel on it and the towing hook under it.
BACK_DOOR = box_of(-0.56, 0.56, 1.06, 2.16)
body.band(back, BACK_DOOR, inset(BACK_DOOR, 0.016))
SPARE = (-0.06, -2.69, 1.63)
body.block((SPARE[0] - 0.13, SPARE[0] + 0.13), (-2.6, -2.38), (SPARE[2] - 0.13, SPARE[2] + 0.13), METAL)
body.block((-0.09, 0.09), (-2.56, -2.38), (0.84, 0.97), METAL)
# The hull's V, which throws a mine's blast out to the sides, and the axles under it.
body.solid(both([(0.82, -2.38, 0.96), (0.82, 0.68, 0.96), (0.24, -2.2, 0.66), (0.24, 0.6, 0.66)]), DARK)
body.solid(both([(0.4, 0.5, 1.31), (0.4, NOSE, 1.31), (0.4, NOSE, 0.86), (0.24, 0.5, 0.66), (0.24, 1.8, 0.7)]), DARK)
for y in AXLES:
    body.rod((-0.8, y, WHEEL_RADIUS), (0.8, y, WHEEL_RADIUS), 0.13, METAL)
    body.block((-0.17, 0.17), (y - 0.18, y + 0.18), (0.4, 0.72), METAL)
# The hatch's lid, thrown open on the roof behind it.
LID = (HATCH[0], -1.4)
body.cylinder(body.at(*LID, ROOF + 0.035), 0.44, 0.07, PAINT, segments=10)

# --------------------------------------------------------------------------------------------------
# What is on one side alone
# --------------------------------------------------------------------------------------------------
# On the right: the snorkel up the windscreen's post, and the axe, the shovel and the bar strapped behind the doors.
pipe(fittings, [(0.8, 1.32, 1.56), (0.93, 1.24, 1.56), (0.94, 0.9, 1.58), (0.93, 0.79, 1.68), (0.9, 0.44, 2.3)], 0.06, PAINT)
fittings.disc((0.9, 0.42, 2.32), 0.095, 0.08, PAINT, axis="Z", segments=8)
right = side(1)
TOOLS = box_of(-2.31, -1.34, 1.69, 2.2)
fittings.sheet(right, [(-2.24, 1.92), (-2.12, 1.92), (-2.15, 2.12), (-2.22, 2.12)], 0.02, METAL)
fittings.panel(right, box_of(-2.22, -1.6, 2.09, 2.12), 0.035, LINING)
fittings.panel(right, box_of(-2.18, -1.74, 1.885, 1.91), 0.035, LINING)
fittings.sheet(right, [(-1.76, 1.78), (-1.52, 1.78), (-1.44, 1.84), (-1.44, 1.95), (-1.52, 2.01), (-1.76, 2.01)], 0.03, METAL)
fittings.panel(right, box_of(-2.28, -1.38, 1.715, 1.735), 0.03, METAL)
# On the left: the locker under the front window, and the spare wheel's crane folded along the eaves.
fittings.block((-1.13, -0.84), (0.08, 0.66), (1.04, 1.62), PAINT)
left = side(-1)
fittings.panel(left, box_of(-2.3, -1.42, 2.09, 2.17), 0.08, PAINT)
fittings.panel(left, box_of(-2.36, -2.26, 1.78, 2.19), 0.12, PAINT)

# --------------------------------------------------------------------------------------------------
# Inside
# --------------------------------------------------------------------------------------------------
def chair(head, width=0.46):
    """A seat under a rider's `head`: its base, the cushion, and a back a little laid back with the headrest in one."""
    x, y, h = head
    across = (x - width / 2, x + width / 2)
    body.block((x - 0.17, x + 0.17), (y - 0.15, y + 0.2), (FLOOR - 0.01, h - 0.76), METAL)
    body.block(across, (y - 0.19, y + 0.29), (h - 0.76, h - 0.64), DARK)
    body.solid([(a, b, c) for a in across for b, c in ((y - 0.17, h - 0.66), (y - 0.27, h - 0.66), (y - 0.33, h - 0.02), (y - 0.25, h - 0.02))], DARK)


for x, y, h in (HEADS[0], HEADS[1], HEADS[3], (-HEADS[3][0], *HEADS[3][1:])):
    chair((x, y, h))
# What the gunner stands on, their feet 1.64 m under their head.
body.block((-0.2, 0.2), (HATCH[1] - 0.3, HATCH[1] + 0.3), (FLOOR - 0.01, HEADS[2][2] - 1.64), METAL)
# The dash, the steering column and the speedometer in its binnacle.
body.solid(both([(0.79, 0.73, 1.35), (0.79, 0.62, 1.4), (0.79, 0.58, 1.62), (0.79, 0.61, 1.69), (0.79, 0.73, 1.72)]), DARK)
WHEEL_AT = (HEADS[0][0], HEADS[0][1] + 0.37, HEADS[0][2] - 0.31)
body.rod(WHEEL_AT, (WHEEL_AT[0], 0.62, 1.56), 0.05, DARK)
DIAL = (WHEEL_AT[0], 0.6, 1.735)
body.block((DIAL[0] - 0.1, DIAL[0] + 0.1), (DIAL[1], 0.7), (1.67, 1.785), DARK)
body.disc(DIAL, 0.038, 0.004, STEEL, segments=8, smooth=False)
shell.even().into(body, body.origin)
body_obj = body.build()
fittings_obj = fittings.build()

steering = Body("steering", 0.0, placed([WHEEL_AT])[0], body)
rim = [(WHEEL_AT[0] + 0.19 * math.cos(math.radians(k * 45)), WHEEL_AT[1], WHEEL_AT[2] + 0.19 * math.sin(math.radians(k * 45))) for k in range(8)]
for k in range(8):
    steering.rod(rim[k - 1], rim[k], 0.03, DARK)
steering.rod(rim[0], rim[4], 0.028, DARK)
steering.rod(WHEEL_AT, (WHEEL_AT[0], WHEEL_AT[1], WHEEL_AT[2] - 0.19), 0.028, DARK)
needle = Body("needle_speed", 0.0, placed([(DIAL[0], DIAL[1] - 0.006, DIAL[2])])[0], body)
needle.block((DIAL[0] - 0.0025, DIAL[0] + 0.0025), (DIAL[1] - 0.0075, DIAL[1] - 0.0045), (DIAL[2] - 0.003, DIAL[2] + 0.027), DARK)
steering_obj, needle_obj = steering.build(), needle.build()

# --------------------------------------------------------------------------------------------------
# The gun: its ring round the hatch with a yoke either side, and the gun ahead of the gunner on the yoke's arms
# --------------------------------------------------------------------------------------------------
turret = Body("turret", HATCH[1], placed([GUN])[0], body)
RING_SIDES = 12
rings = []
for radius, h in ((0.5, ROOF + 0.012), (0.5, ROOF + 0.075), (0.405, ROOF + 0.075), (0.405, ROOF + 0.012)):
    rings.append([turret.bm.verts.new(turret.at(HATCH[0] + radius * math.cos(a), HATCH[1] + radius * math.sin(a), h)) for a in (2 * math.pi * (k + 0.5) / RING_SIDES for k in range(RING_SIDES))])
for a, b in zip(rings, rings[1:]):
    for k in range(RING_SIDES):
        turret.bm.faces.new((a[k], a[(k + 1) % RING_SIDES], b[(k + 1) % RING_SIDES], b[k])).material_index = PAINT
for s in (-1, 1):
    turret.solid([(s * x, HATCH[1] + y, h) for x in (0.43, 0.47) for y, h in ((-0.13, ROOF + 0.06), (0.13, ROOF + 0.06), (0.05, GUN[2] + 0.05), (-0.05, GUN[2] + 0.05))], PAINT)
turret_obj = turret.build()

gun = Body("gun", HATCH[1], turret.origin, turret)


def ahead(x, y, up):
    """A point on the gun: right of its line, `y` metres out along it, and over it."""
    return (GUN[0] + x, GUN[1] + y, GUN[2] + up)


# The arms from the yoke round to the cradle.
for s in (-1, 1):
    gun.rod(ahead(s * 0.41, -0.05, 0.0), ahead(s * 0.41, 0.3, -0.03), 0.045, PAINT)
    gun.rod(ahead(s * 0.41, 0.28, -0.03), ahead(s * 0.05, 0.56, -0.08), 0.045, PAINT)
# The gun itself is the one the Strv 104 has too.
machine_gun(gun, lambda x, y, up: gun.at(*ahead(x, y, up)), PAINT, METAL, DARK, LINING)
gun_obj = gun.build()

# --------------------------------------------------------------------------------------------------
# The wheels: a tyre round a dished rim, its other face hollow over the hub
# --------------------------------------------------------------------------------------------------
def empty(name, at):
    made = bpy.data.objects.new(name, None)
    made.location = placed([at])[0]
    bpy.context.scene.collection.objects.link(made)
    return made


def wheel_mesh(name, out):
    part = Part(name)
    half = WHEEL_WIDTH / 2
    line = [(DISH, 0.0, WHEEL), (DISH, 0.255, WHEEL), (0.155, RIM, DARK), (half, 0.43, DARK), (0.135, WHEEL_RADIUS, DARK), (-0.135, WHEEL_RADIUS, DARK), (-half, 0.43, DARK), (-0.155, RIM, WHEEL), (0.02, 0.24, WHEEL), (0.02, 0.0, WHEEL)]
    part.lathe([(out * x, r, mat) for x, r, mat in line], segments=18, crease=math.radians(30))
    return part.build()


wheels = []
meshes = {}
for fore, y in zip("FR", AXLES):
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
# The spare is the right hand wheel with its hollow side to the back.
spare = bpy.data.objects.new("spare", meshes["R"])
spare.location, spare.rotation_euler = placed([SPARE])[0], (0.0, 0.0, math.pi / 2)
spare.parent = body_obj
bpy.context.scene.collection.objects.link(spare)
for index, head in enumerate(HEADS):
    empty(f"seat_{index}", head)

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
moving = [steering_obj, needle_obj, turret_obj, gun_obj]
for o in (body_obj, fittings_obj, turret_obj, gun_obj):
    surface.drop_unseen(o, [o] if o is not fittings_obj else [o, body_obj], {GLASS})

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: satin paint, rubber, bare fittings, polished
# lamps, the rims' paint, panes (not baked), tail lamps, the lining, indicators and headlamps.
ROUGHNESS = [0.5, 0.85, 0.5, 0.2, 0.5, 0.1, 0.35, 0.85, 0.35, 0.2]


class Wall(surface.Wall):
    """A flat side of the body, given by its (across, height above the ground)."""

    def __init__(self, r, face, away=(0.0, 0.0, 0.3)):
        super().__init__(r, lambda u, h: placed([face(u, h)])[0], away)

    def lattice(self, u0, u1, h0, h1, pitch=0.09, **shape):
        """Wires crossing on the slant over a box."""
        wide, tall = u1 - u0, h1 - h0
        for k in range(1, int((wide + tall) / pitch)):
            along = k * pitch
            a, b = (min(along, wide), max(along - wide, 0.0)), (max(along - tall, 0.0), min(along, tall))
            self.rib((u0 + a[0], h0 + a[1]), (u0 + b[0], h0 + b[1]), **shape)
            self.rib((u1 - a[0], h0 + a[1]), (u1 - b[0], h0 + b[1]), **shape)


def wheel_detail(r, at, out):
    """A wheel's detail, its middle at `at` and its outer face along `out`: the rim's bolts and rings, the tyre's
    ribs and its chunky tread."""
    face = at + out * DISH
    r.ringed(face, out, 0.225, width=0.03, high=0.014)
    r.ringed(face, out, 0.165, width=0.03, high=-0.01)
    r.ringed(face, out, 0.075, width=0.03, high=0.016)
    around = lambda radius, count, turn=0.0: (Vector((0, radius * math.cos(a), radius * math.sin(a))) for a in (2 * math.pi * (k + turn) / count for k in range(count)))
    for spot in around(0.195, 16):
        r.bolt(face + spot, out, radius=0.011, high=0.016)
    for spot in around(0.125, 8):
        r.bolt(face + spot, out, radius=0.017, high=0.03)
    for spot in around(0.045, 6):
        r.bolt(face + spot, out, radius=0.01, high=0.014)
    # The tyre by how far round it and across it each texel is.
    from_axle = r.place - np.array(tuple(at), dtype=np.float32)
    across, radius = from_axle[:, 0], np.hypot(from_axle[:, 1], from_axle[:, 2])
    on = np.nonzero((np.abs(across) < WHEEL_WIDTH / 2 + 0.01) & (radius > RIM - 0.01) & (radius < WHEEL_RADIUS + 0.01))[0]
    round_it = np.arctan2(from_axle[on, 2], from_axle[on, 1]) / (2 * math.pi)
    across, radius = across[on], radius[on]
    lugs = 26
    # Blocks either side of a zigzag groove down the middle, those on one side half a pitch on from the other's.
    turn = round_it * lugs + np.where(across > 0, 0.5, 0.0) + np.abs(across) * 2.2
    off = np.abs(turn % 1.0 - 0.5) * 2.0
    zigzag = np.abs(across - 0.03 * np.where(np.floor(round_it * lugs * 2) % 2 == 0, 1.0, -1.0))
    groove = np.maximum(surface.step(0.62, 0.8, off), 1.0 - surface.step(0.008, 0.022, zigzag))
    r.height[on] -= 0.016 * groove * surface.step(0.475, 0.49, radius)
    for ring in (0.33, 0.41):
        r.height[on] += 0.005 * (1.0 - surface.step(0.006, 0.014, np.abs(radius - ring)))


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the left side of the body is on its right too, which
    shows the same place (`surface.mirror_faces`)."""
    up, front = Vector((0, 0, 1)), Vector((0, 1, 0))
    for s in (-1, 1):
        wall = Wall(r, side(s))
        # The windows' frames, bolted on all round, and the ports' rims.
        for outline, port in zip(WINDOWS, PORTS):
            frame = inset(outline, -0.045)
            wall.plate(frame, high=0.01)
            line = inset(outline, -0.026)
            for a, b in zip(line, line[1:] + line[:1]):
                wall.bolts(a, b, pitch=0.16, radius=0.012, high=0.02)
            r.ringed(placed([side(s)(*port)])[0], wall.facing(*port), 0.08, width=0.028, high=0.01)
        # The doors: a seam all round, two hinges at the front edge, a pocket behind the handle.
        for lower, upper in DOORS:
            for line in (lower, upper):
                for a, b in zip(line, line[1:]):
                    wall.seam(a, b, width=0.024, deep=0.008)
            for h in (1.17, 1.58):
                wall.hinge(lower[-1][0] - 0.01, h, -1)
        for u, h in HANDLES:
            wall.plate(box_of(u - 0.11, u + 0.11, h - 0.045, h + 0.045), high=-0.012)
        # The armour bolted on the back door's lower half, and what the tools are strapped to.
        armour = [(-1.13, 1.42), (-0.89, 1.13), (-0.42, 1.13), (-0.42, 1.55), (-1.13, 1.55)]
        wall.plate(armour, high=0.012)
        for spot in inset(armour, 0.04):
            wall.bolt(*spot, radius=0.015, high=0.022)
        for h0, h1 in ((1.56, BELT - 0.01), (BELT + 0.01, 2.2)):
            wall.plate(box_of(-2.33, -1.33, h0, h1), high=0.008)
        for a, b in zip(inset(TOOLS, 0.035), inset(TOOLS, 0.035)[1:]):
            wall.bolts(a, b, pitch=0.24, radius=0.013, high=0.02)
        # Along the sill.
        wall.bolts((-0.8, 1.0), (0.6, 1.0), pitch=0.2, radius=0.014, high=0.014)

        # The basket's mesh, and the jerrycan's pressed cross with its strap.
        out = Wall(r, lambda y, h: (s * 1.113, y, h))
        out.lattice(-1.91, -1.27, GUARD, 1.61, width=0.026, high=0.012)
        for y in (-1.24, -1.94):
            end = Wall(r, lambda x, h, y=y: (s * x, y + math.copysign(0.003, y + 1.6), h), (0.0, -1.6, 0.3))
            end.lattice(0.88, 1.08, GUARD, 1.61, width=0.026, high=0.012)
        can = Wall(r, lambda y, h: (s * 1.06, y, h))
        can.plate(box_of(-2.38, -2.12, 1.12, 1.44), high=0.008, edge=0.02)
        can.rib((-2.36, 1.14), (-2.14, 1.42), width=0.04, high=-0.012)
        can.rib((-2.36, 1.42), (-2.14, 1.14), width=0.04, high=-0.012)
        can.rib((-2.42, 1.26), (-2.08, 1.32), width=0.034, high=0.016)
        # The guards: bolts along their outer edges and across their feet.
        for line in GUARDS:
            for (y0, h0), (y1, h1) in zip(line, line[1:]):
                slope = Wall(r, lambda x, t, a=(y0, h0), b=(y1, h1): (s * x, a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t), (0.0, (y0 + y1) / 2, -1.0))
                slope.bolts((1.055, 0.12), (1.055, 0.88), pitch=0.16, radius=0.012, high=0.014)
        # The bumper's wings, and the lamps in them.
        swept = Wall(r, wing(s))
        r.ringed(placed([wing(s)(0.72, 1.06)])[0], swept.facing(0.72, 1.06), 0.103, width=0.026, high=0.012)
        for spot in ((0.58, 1.22), (0.99, 1.22), (0.58, 0.9)):
            swept.bolt(*spot, radius=0.016, high=0.018)
        # Tread on both steps.
        for x0, x1, h in ((0.86, 1.07, 1.02), (0.94, 1.09, 0.735)):
            xs = sorted((s * x0, s * x1))
            r.tread(*placed([(xs[0], -0.9, h - 0.03), (xs[1], 0.75, h + 0.03)]), up)
        # The mud flaps' clamps.
        for y, h, foot in ((-2.22, 0.93, -2.32), (0.76, 0.93, 0.72)):
            rubber = Wall(r, lambda x, h1, y=y, h=h, foot=foot: (s * x, between(foot, y, 0.55, h, h1), h1), (0.0, y + 1.0, 0.0))
            rubber.plate(box_of(0.78, 1.05, 0.84, 0.92), high=0.014)
            rubber.bolts((0.82, 0.88), (1.01, 0.88), pitch=0.07, radius=0.014, high=0.024)
        # The yoke's feet, and the pins the gun tips on.
        cheek = Wall(r, lambda y, h: (s * 0.47, y, h), (0.0, HATCH[1], 1.5))
        for y in (-0.07, 0.07):
            cheek.bolt(HATCH[1] + y, ROOF + 0.12, radius=0.016, high=0.02)
        cheek.bolt(HATCH[1], GUN[2], radius=0.03, high=0.03)

    # The front: the grille's slats, the bumper's plate bolted at its corners with the winch's guide in it.
    grille = Wall(r, lambda x, h: (x, between(2.1, 2.07, 1.2, 1.58, h) + 0.006, h))
    grille.louvres(GRILLE, pitch=0.054, deep=0.02)
    grille.round("rib", GRILLE, width=0.024, high=0.01)
    flat = Wall(r, plate)
    edge = box_of(-PLATE_HALF, PLATE_HALF, *BUMPER, 0.045)
    for a, b in zip(edge, edge[1:] + edge[:1]):
        flat.bolts(a, b, pitch=0.24, radius=0.016, high=0.018)
    flat.round("seam", box_of(-0.17, 0.17, 0.87, 1.07), width=0.02, deep=0.006)
    for s in (-1, 1):
        lamp = Wall(r, lambda x, h, s=s: nose(s * x, h))
        lamp.round("rib", box_of(0.51, 0.69, 1.34, 1.51), width=0.02, high=0.01)
        lamp.round("rib", box_of(0.69, 0.76, 1.34, 1.51), width=0.02, high=0.01)
    for x in (-0.27, 0.0, 0.27):
        r.ringed(placed([(x, 2.302, 1.45)])[0], front, 0.112, width=0.022, high=0.01)
    # The bonnet: the vent in its middle, its seams and its latches.
    top = Wall(r, bonnet, (0.0, 0.0, -1.0))
    vent = box_of(-0.24, 0.24, 1.14, 1.5)
    top.round("rib", vent, width=0.03, high=0.008)
    top.plate(vent, high=-0.01)
    top.lattice(-0.23, 0.23, 1.15, 1.49, pitch=0.07, width=0.026, high=0.012)
    top.seam((-0.5, 0.85), (0.5, 0.85), width=0.02)
    for s in (-1, 1):
        top.seam((s * 0.47, 0.85), (s * 0.47, NOSE - 0.02), width=0.02)
        top.plate(box_of(*sorted((s * 0.3, s * 0.42)), 1.84, 1.93), high=0.014)
        top.rib((s * 0.36, 1.85), (s * 0.36, 1.92), width=0.035, high=0.016)
    glass = Wall(r, screen)
    frame = inset(WINDSCREEN, -0.03)
    glass.plate(inset(WINDSCREEN, -0.05), high=0.01)
    for a, b in zip(frame, frame[1:] + frame[:1]):
        glass.bolts(a, b, pitch=0.2, radius=0.012, high=0.02)

    # The back door: its seam, three hinges on the left and a long handle on the right.
    rear = Wall(r, back)
    rear.round("seam", BACK_DOOR, width=0.026, deep=0.009)
    for h in (1.16, 1.62, 2.06):
        rear.hinge(-0.55, h, 1)
    rear.latch(0.5, 1.75, tall=0.26)
    rear.latch(0.5, 1.2, tall=0.12)
    for s in (-1, 1):
        rear.bolts((s * 0.75, 1.5), (s * 0.75, 2.1), pitch=0.2, radius=0.014, high=0.016)
        rear.round("rib", box_of(*sorted((s * 0.61, s * 0.83)), 1.14, 1.28), width=0.02, high=0.012)

    # The roof: the joints between its plates, and the lid's rim and handle.
    roof = Wall(r, lambda x, y: (x, y, ROOF), (0.0, 0.0, -1.0))
    for y in (0.16, -2.0):
        roof.seam((-0.68, y), (0.68, y), width=0.02)
    for s in (-1, 1):
        roof.bolts((s * 0.65, -2.2), (s * 0.65, 0.25), pitch=0.22, radius=0.014, high=0.014)
        roof.plate(box_of(*sorted((s * 0.12, s * 0.62)), 0.06, 0.1), high=0.012)
    lid = placed([(*LID, ROOF + 0.07)])[0]
    r.ringed(lid, up, 0.36, width=0.04, high=0.014)
    r.rib(lid - Vector((0.12, 0, 0)), lid + Vector((0.12, 0, 0)), up, width=0.045, high=0.024)
    # The ring's bolts.
    for k in range(RING_SIDES):
        a = 2 * math.pi * k / RING_SIDES
        r.bolt(placed([(HATCH[0] + 0.447 * math.cos(a), HATCH[1] + 0.447 * math.sin(a), ROOF + 0.075)])[0], up, radius=0.015, high=0.018)

    # The locker's door and lock, and the crane's bolts.
    locker = Wall(r, lambda y, h: (-1.13, y, h))
    locker.plate(box_of(0.11, 0.63, 1.08, 1.58), high=0.014)
    locker.plate(disc(0.37, 1.5, 0.045, 10), high=0.016)
    for h in (1.16, 1.42):
        locker.hinge(0.1, h, 1)
    arm = Wall(r, lambda y, h: (left(y, h)[0] - 0.08, y, h))
    for y in (-2.2, -1.5):
        arm.bolt(y, 2.13, radius=0.02, high=0.026)
    arm.rib((-2.15, 2.13), (-1.55, 2.13), width=0.04, high=-0.012)
    # The shovel's and the axe's straps are bolted through.
    tools = Wall(r, lambda y, h: (right(y, h)[0] + 0.035, y, h))
    for y, h in ((-2.0, 2.105), (-1.7, 2.105), (-2.05, 1.897), (-1.85, 1.897)):
        tools.rib((y, h - 0.02), (y, h + 0.02), width=0.03, high=0.02)

    machine_gun_detail(r, lambda x, y, up: placed([ahead(x, y, up)])[0])

    for wheel in KINDS:
        at = wheel.matrix_world.translation
        wheel_detail(r, at, Vector((math.copysign(1.0, at.x), 0, 0)))


if "--plain" not in argv:
    KINDS, copies = surface.wheel_kinds(wheels[:2])
    still = [body_obj, fittings_obj, spare, *wheels]
    drawn = [body_obj, fittings_obj, *moving]
    surface.unwrap(
        drawn + KINDS,
        {body_obj.name: [body_obj], fittings_obj.name: [body_obj, fittings_obj], turret_obj.name: [turret_obj], gun_obj.name: [gun_obj]} | {o.name: [o] for o in (steering_obj, needle_obj, *KINDS)},
        {GLASS},
        # Hinges on its left edge, a handle on its right.
        apart=lambda p: p.y < BACK[1] + 0.03 and p.z > SILL - RIDE and abs(p.x) < 0.95,
        # Nobody on foot sees the roof, but whoever mans the gun does.
        coarse=lambda p, normal: 0.7 if normal.z > 0.8 and p.z > 2.0 - RIDE else 1.0,
    )
    surface.lay_as(copies, KINDS)
    # The wheels shade the arches and the spare the back door.
    groups = [([body_obj], [o for o in still if o is not fittings_obj]), ([fittings_obj], [body_obj, fittings_obj]), ([steering_obj, needle_obj], [steering_obj, needle_obj, body_obj])]
    groups += [([o], [o]) for o in (turret_obj, gun_obj, *KINDS)]
    baked = surface.Bake(groups, ROUGHNESS, {GLASS}, 1024)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
bpy.ops.object.select_all(action="DESELECT")
for o in (fittings_obj, body_obj):
    o.select_set(True)
bpy.context.view_layer.objects.active = body_obj
bpy.ops.object.join()
export(OUT)
count = lambda objects: sum(len(p.vertices) - 2 for o in objects for p in o.data.polygons)
print("tris:", count([body_obj, *moving, *wheels, spare]), "body", count([body_obj]), "gun", count([turret_obj, gun_obj]), "a wheel", count([spare]))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 4.9, RIDE)
