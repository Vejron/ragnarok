"""
Builds the transport plane (a high-winged twin turboprop in one coat of olive grey-green, with a ramp in its tail and
a hold that takes a Strf 90 and a PBV 302) and exports it to client/public/models/cargo_plane.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_cargo_plane.py -- \
        [--out client/public/models/cargo_plane.glb] [--preview DIR] [--plain] [--draft] [--keep DIR]

Its surface (panel seams, rivets, the hold's frames, rounded edges, ambient occlusion and roughness) is baked beside
it into cargo_plane.normal.ktx2 and cargo_plane.surface.ktx2 (`surface.py`), and its paint and wear into a third
picture inside the `.glb` (`skin.Coat`), which the Quest draws too. That takes some minutes; `--plain` leaves it out,
for a quick look at the shape, `--draft` bakes it at half the size, for a look at the paint, and `--keep` leaves the
pictures as PNGs in a directory.

Everything is procedural, about 8,000 triangles in all. Its measures were taken off a sheet of three views, side,
front and top, at 44 dots to the metre; where the views disagree on its span, the front one is followed.

Conventions
  * Measures are given in the game's frame: +X right, +Y up, -Z ahead. `at` turns such a point into Blender's, where
    the nose points along +Y and Z is up, and the glTF exporter turns it back.
  * Origin is the centre of the hull box (CARGO_PLANE_HALF_EXTENTS). It is built with its wheels down and its ramp shut.
  * The wings start outside the engines, which are the hull's: a wing shot off takes no engine with it.
  * Nodes the game looks up by name:
      `hull`               everything fixed to the airframe, with the inside of the hold and the flight deck
      `wing_L`, `wing_R`   the outer wings, which can be shot off, each with its `aileron_L`, `aileron_R`
      `elevator`, `rudder` origins on their hinges
      `prop_L`, `prop_R`   origins on the propellers' hubs: the game spins them about Z
      `gear_*`             the wheels with their arms, front and rear (`gear_L`, `gear_L2`) on either side, and the
                           doors over them, origins on their hinges: the game folds them away (`looks::gear`, whose
                           axes and angles this prints)
      `ramp`, `ramp_upper` the ramp, hinged at the end of the hold's floor, and the door behind it, hinged at its aft
                           end, which swings up inside the tail (`looks::gear` too)
      `cockpit`            the pilot's stick, throttle and dials (`common.cockpit`), drawn only from the pilot's seat
      `seat_0..6`          each seat's head point (CARGO_PLANE_SEAT_HEADS)
  * Materials: `glass` is drawn translucent and everything else is `airframe`, painted from the model's picture. The
    cockpit keeps its own flat ones.
"""

import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
import skin
import surface
from common import MATERIALS, Part, Skin, arg, argv, convex, export, material

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/cargo_plane.glb")))
PREVIEW = arg("--preview")
PLAIN = "--plain" in argv
SIDE = 1024 if "--draft" in argv else 2048  # texels along the pictures


def at(x, y, z):
    """The game's point (right, up, back) in Blender's frame."""
    return Vector((x, -z, y))


# --------------------------------------------------------------------------------------------------
# Dimensions (metres, the game's frame). Keep in step with CARGO_PLANE_* in crates/shared/src/vehicles/cargo_plane.rs.
# --------------------------------------------------------------------------------------------------
PROP_HUB = (5.25, 1.284, -3.4)
PROP_RADIUS = 2.39
SPAN = 12.07
WING_ROOT = 6.0  # where the outer wings come off
WHEEL_RADIUS, WHEEL_X = 0.65, 2.43
MAIN_FOOT, NOSE_FOOT = 2.81, 2.95
MAIN_Z = (-0.11, 1.35)  # the front and the rear main wheels
MAIN_HINGE_Y, MAIN_ARM = -1.65, 0.64  # their arms' hinges: how high, and how far ahead of or behind the wheel
NOSE_WHEEL_RADIUS, NOSE_WHEEL_X, NOSE_Z = 0.45, 0.32, -8.64
NOSE_HINGE = (0.0, -1.42, -8.5)
NOSE_AWAY = -1.25  # how high the nose wheels' hub is folded
FLOOR, HOLD = -1.75, (-7.5, 5.0)
CEILING = 1.42  # the hold's, under the wing
DECK, BULKHEAD = -0.1, -6.85  # the flight deck's floor, and the wall behind it
RAMP_END, DOOR_END = 8.35, 11.5  # where the ramp meets the door behind it, and where that is hinged
NOSE_WELL, NOSE_WELL_HALF, NOSE_WELL_ROOF = (-10.06, -8.4), 0.5, -0.6
MAIN_WELL, MAIN_WELL_ROOF = (-0.95, 2.18), -0.4
SEAT_HEADS = [(-0.62, 1.15, -9.0), (0.62, 1.15, -9.0), (0.0, 1.15, -8.2), (-1.35, 1.1, -7.35), (-0.45, 1.1, -7.35), (0.45, 1.1, -7.35), (1.35, 1.1, -7.35)]
WALL = 0.07  # how thick the body's side is, from its skin to the lining inside

# --------------------------------------------------------------------------------------------------
# Scene and materials (linear colours, and how rough each is)
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

FINISHES = [
    ("paint", (0.262, 0.27, 0.185), 0.62),
    ("radome", (0.075, 0.08, 0.085), 0.55),
    ("dark", (0.04, 0.042, 0.045), 0.5),
    ("steel", (0.3, 0.31, 0.32), 0.42),
    ("tyre", (0.03, 0.029, 0.028), 0.9),
    ("hub", (0.42, 0.43, 0.4), 0.5),
    ("hold", (0.4, 0.43, 0.37), 0.7),
    ("floor", (0.14, 0.145, 0.14), 0.65),
    ("deck", (0.1, 0.115, 0.1), 0.8),
    ("seat", (0.05, 0.06, 0.045), 0.9),
    ("glass", (0.2, 0.26, 0.3), 0.1),
    ("dial", (0.86, 0.85, 0.8), 0.5),
    ("needle", (0.95, 0.42, 0.08), 0.5),
]
MATERIALS[:] = [material(name, colour) for name, colour, _ in FINISHES]
PAINT, RADOME, DARK, STEEL, TYRE, HUB, LINING, PLANKS, DECK_GREY, SEAT, GLASS, DIAL, NEEDLE = range(len(FINISHES))
# What is not painted from the picture.
CLEAR = {GLASS, DIAL, NEEDLE}
SMOOTH = math.radians(60)  # edges that bend by less are shaded over
UP, DOWN, AHEAD, BACK = at(0, 1, 0), at(0, -1, 0), at(0, 0, -1), at(0, 0, 1)


def lerp(a, b, t):
    return a + (b - a) * t


def table(rows, x):
    """The row of `rows`, by their first number, which rises, worked out at `x`."""
    x = min(max(x, rows[0][0]), rows[-1][0])
    for a, b in zip(rows, rows[1:]):
        if a[0] <= x <= b[0]:
            t = (x - a[0]) / (b[0] - a[0])
            return [lerp(p, q, t) for p, q in zip(a, b)]


# --------------------------------------------------------------------------------------------------
# The body: sections across it, each a round top on a squarer foot, wide enough at the hold's floor for the Strf
# --------------------------------------------------------------------------------------------------
# (how far back, half width, belly, back, where it is widest, how square it is below that and above)
BODY = [
    (-11.98, 0.1, -0.68, -0.48, -0.58, 2.1, 2.1),
    (-11.86, 0.37, -0.95, -0.24, -0.58, 2.1, 2.1),
    (-11.5, 0.69, -1.27, 0.02, -0.6, 2.1, 2.1),
    (-11.0, 0.96, -1.49, 0.21, -0.6, 2.1, 2.1),
    (-10.45, 1.18, -1.65, 0.37, -0.56, 2.15, 2.1),
    (-10.28, 1.26, -1.69, 0.62, -0.5, 2.2, 2.1),
    (-10.06, 1.36, -1.74, 1.0, -0.4, 2.25, 2.1),
    (-9.8, 1.5, -1.79, 1.35, -0.3, 2.3, 2.1),
    (-9.35, 1.69, -1.87, 1.7, -0.22, 2.4, 2.1),
    (-8.75, 1.88, -1.95, 1.9, -0.18, 2.6, 2.1),
    (-8.4, 1.97, -1.98, 1.95, -0.17, 2.7, 2.1),
    (-7.5, 2.15, -2.03, 2.01, -0.17, 3.1, 2.1),
    (-6.4, 2.27, -2.06, 2.06, -0.18, 3.5, 2.1),
    (-3.0, 2.29, -2.06, 2.06, -0.2, 3.6, 2.1),
    (1.0, 2.29, -2.06, 2.06, -0.2, 3.6, 2.1),
    (5.0, 2.28, -2.06, 2.06, -0.2, 3.6, 2.1),
    (5.9, 2.23, -1.66, 2.05, 0.02, 4.3, 2.15),
    (7.1, 2.09, -1.12, 2.04, 0.45, 5.2, 2.7),
    (RAMP_END, 1.9, -0.54, 2.03, 0.98, 6.0, 3.2),
    (9.4, 1.74, 0.0, 2.02, 1.2, 6.0, 3.3),
    (10.4, 1.57, 0.52, 2.0, 1.35, 5.5, 3.1),
    (DOOR_END, 1.32, 1.09, 1.99, 1.53, 4.5, 2.6),
    (12.7, 0.98, 1.28, 1.98, 1.6, 2.6, 2.1),
    (14.0, 0.6, 1.5, 1.96, 1.74, 2.2, 2.1),
    (14.8, 0.34, 1.63, 1.94, 1.79, 2.1, 2.1),
    (15.07, 0.14, 1.72, 1.88, 1.8, 2.1, 2.1),
]
# How far over the belly the sides of the opening in the tail are cut, from the ramp's hinge back to the door's.
CUT_OVER = [(HOLD[1], 0.31), (5.9, 0.36), (7.1, 0.34), (RAMP_END, 0.35), (9.4, 0.42), (10.4, 0.34), (DOOR_END, 0.13)]
cut_height = lambda z: table(BODY, z)[2] + table(CUT_OVER, z)[1]
# The points of a half section from its foot up: where the ramp is cut out, the sill of the flight deck's windows, the brow
# over them, and the middle of the back.
CUT, SILL, PANE, BROW, TOP = 3, 7, 8, 9, 12


def angle_of(row, y):
    """How far round a section, degrees up from its widest, the height `y` is."""
    _, _, low, high, mid, square, round_ = row
    share, power = ((y - mid) / (high - mid), round_) if y > mid else ((y - mid) / (mid - low), square)
    share = max(-1.0, min(1.0, share))
    return math.degrees(math.copysign(math.asin(abs(share) ** (power / 2)), share))


def spot(row, degrees):
    """The point of a section on its right, `degrees` up from its widest."""
    z, wide, low, high, mid, square, round_ = row
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    power, tall = (round_, high - mid) if s > 0 else (square, mid - low)
    return at(0.0 if degrees >= 90 else wide * abs(c) ** (2 / power), mid + tall * math.copysign(abs(s) ** (2 / power), s), z)


def half(z, cut=None, sill=None, inside=0.0):
    """The right half of the section at `z`, from the foot of its belly up to the middle of its back, `inside` metres in
    from the skin. A point of it is at the height `cut` and one at `sill`, where those are given."""
    row = table(BODY, z)
    if inside:
        z_, wide, low, high, mid, square, round_ = row
        row = [z_, wide - inside, low + inside, high - inside, mid, square, round_]
    if cut is None and HOLD[1] <= z <= DOOR_END:
        cut = cut_height(z)
    first = -45.0 if cut is None else angle_of(row, cut)
    second = 26.0 if sill is None else angle_of(row, sill)
    angles = [lerp(-90, first, 0.32), lerp(-90, first, 0.66), first]
    angles += [lerp(first, second, t) for t in (0.34, 0.6, 0.8)] + [second]
    angles += [lerp(second, 90, t) for t in (0.22, 0.44, 0.63, 0.81, 1.0)]
    foot = NOSE_WELL_HALF if NOSE_WELL[0] <= z <= NOSE_WELL[1] else 0.25 * row[1]
    points = [at(foot, row[2], z)] + [spot(row, a) for a in angles]
    for k in (1, 2):
        points[k].x = max(points[k].x, foot + 0.05 * k * min(1.0, row[1]))
    return points


# Which of its sections the flight deck's windows are cut out of, and how high their sill is there.
# Ahead of them the same point of each section leads up to it.
SILLS = {-10.45: 0.16, -10.28: 0.45, -10.06: 0.86, -9.8: 0.8, -9.35: 0.76, -8.75: 0.74}
body, tail_part = Skin("body"), Skin("tail")
sections = {row[0]: half(row[0], sill=SILLS.get(row[0])) for row in BODY}
middle_of = lambda z: at(0.0, table(BODY, z)[4], z)
for (z0, *_), (z1, *_) in zip(BODY, BODY[1:]):
    a, b = sections[z0], sections[z1]
    centre = (middle_of(z0) + middle_of(z1)) / 2
    mat = RADOME if z1 <= -10.45 else PAINT
    well = NOSE_WELL[0] <= z0 and z1 <= NOSE_WELL[1]
    opening = HOLD[1] <= z0 and z1 <= DOOR_END
    for i in range(TOP):
        if opening and i < CUT or -10.28 <= z0 and z1 <= -8.75 and i >= SILL:
            continue
        corners = [a[i], a[i + 1], b[i + 1], b[i]]
        body.both(corners, mat, sum(corners, Vector()) / 4 - centre)
    if not (well or opening):
        flip = lambda p: Vector((-p.x, p.y, p.z))
        body.face([a[0], flip(a[0]), flip(b[0]), b[0]], mat, DOWN)
flip = lambda p: Vector((-p.x, p.y, p.z))
around = lambda points: points + [flip(p) for p in reversed(points) if abs(p.x) > 1e-6]
body.face(around(sections[-11.98]), RADOME, AHEAD)
body.face(around(sections[15.07]), PAINT, BACK)

# The flight deck's windows: their sill, the bar across them and their brow, from the middle of the windscreen back.
S = [at(0, 0.88, -10.14)] + [sections[z][SILL] for z in (-10.06, -9.8, -9.35, -8.75)]
M = [at(0, 1.18, -9.93), at(0.54, 1.17, -9.87), at(1.0, 1.15, -9.58), at(1.29, 1.14, -9.18), sections[-8.75][PANE]]
B = [at(0, 1.48, -9.72), at(0.48, 1.47, -9.66), at(0.79, 1.48, -9.4), at(0.99, 1.5, -9.1), sections[-8.75][BROW]]
# The skin round them: up to the sill from the nose, and from the brow back over the crown.
fore, aft = sections[-10.28], sections[-8.75]
S_HALF = (S[0] + S[1]) / 2
for corners in ([fore[7], fore[8], S[1]], [fore[8], fore[9], S[1]], [fore[9], fore[10], S[1]], [fore[10], fore[11], S_HALF, S[1]], [fore[11], fore[12], S[0], S_HALF]):
    body.both(corners, PAINT, UP * 0.6 + AHEAD)
CROWN = [at(0, 1.77, -9.2), at(0.5, 1.72, -9.13)]
for corners in ([B[0], B[1], CROWN[1], CROWN[0]], [B[1], B[2], CROWN[1]], [B[2], B[3], CROWN[1]], [B[3], aft[9], aft[10], CROWN[1]], [CROWN[1], aft[10], aft[11]], [CROWN[1], aft[11], aft[12], CROWN[0]]):
    body.both(corners, PAINT, UP)

# The bay over the nose wheels.
ends = [z for z, *_ in BODY if NOSE_WELL[0] <= z <= NOSE_WELL[1]]
belly = lambda z: table(BODY, z)[2]
for a, b in zip(ends, ends[1:]):
    body.both([at(NOSE_WELL_HALF, belly(a), a), at(NOSE_WELL_HALF, belly(b), b), at(NOSE_WELL_HALF, NOSE_WELL_ROOF, b), at(NOSE_WELL_HALF, NOSE_WELL_ROOF, a)], LINING, (-1, 0, 0))
for z, out in ((ends[0], BACK), (ends[-1], AHEAD)):
    body.face([at(-NOSE_WELL_HALF, belly(z), z), at(NOSE_WELL_HALF, belly(z), z), at(NOSE_WELL_HALF, NOSE_WELL_ROOF, z), at(-NOSE_WELL_HALF, NOSE_WELL_ROOF, z)], LINING, out)
body.face([at(x, NOSE_WELL_ROOF, z) for x, z in ((-NOSE_WELL_HALF, ends[0]), (NOSE_WELL_HALF, ends[0]), (NOSE_WELL_HALF, ends[-1]), (-NOSE_WELL_HALF, ends[-1]))], LINING, DOWN)


# --------------------------------------------------------------------------------------------------
# Inside it: the hold, the tail behind it and the flight deck over its front
# --------------------------------------------------------------------------------------------------
lining = Skin("lining")


def room(stations, mat, lid):
    """Lays a room's walls and ceiling through sections at `stations`, seen from inside, each from the height `cut` up;
    `lid` gives the most a section reaches up at each."""
    rings = []
    for z, cut in stations:
        ring = half(z, cut=cut, inside=WALL)[CUT:]
        for p in ring:
            p.z = min(p.z, lid(z))
        rings.append(ring)
    for (z0, _), (z1, _), a, b in zip(stations, stations[1:], rings, rings[1:]):
        centre = at(0, 0.3, (z0 + z1) / 2)
        for i in range(len(a) - 1):
            corners = [a[i], a[i + 1], b[i + 1], b[i]]
            flat = all(abs(p.z - lid(-p.y)) < 1e-6 for p in corners)
            lining.both(corners, mat, DOWN if flat else centre - sum(corners, Vector()) / 4)
    return rings


# The hold: under the flight deck, then under the wing, and on up into the tail.
low_room = room([(HOLD[0], FLOOR), (BULKHEAD, FLOOR)], LINING, lambda z: DECK - 0.12)
lid = lambda z: table([(-20, CEILING), (4.0, CEILING), (5.9, 1.95), (20, 1.95)], z)[1]
main_room = room([(BULKHEAD, FLOOR), (-3.0, FLOOR), (1.0, FLOOR), (4.0, FLOOR), (HOLD[1], FLOOR), *((z, cut_height(z)) for z, *_ in BODY if HOLD[1] < z <= DOOR_END)], LINING, lid)
lining.face(around(low_room[0]), LINING, BACK)
bulk = [p for p in around(main_room[0]) if p.z > DECK - 0.12]
side = table([(p.z, p.x) for p in main_room[0][:6]], DECK - 0.12)[1]
lining.face([at(side, DECK - 0.12, BULKHEAD), *bulk, at(-side, DECK - 0.12, BULKHEAD)], LINING, BACK)
floors = [low_room[0][0], main_room[0][0], main_room[1][0], main_room[2][0], main_room[3][0], main_room[4][0]]
for a, b in zip(floors, floors[1:]):
    lining.face([a, flip(a), flip(b), b], PLANKS, UP)
# The end of its floor over the ramp's hinge, the edges of the opening in the tail, and the wall that ends it.
hinge_line = sections[HOLD[1]]
lining.face([floors[-1], flip(floors[-1]), *(flip(p) for p in reversed(hinge_line[: CUT + 1])), *hinge_line[: CUT + 1]], PLANKS, BACK)
tail_rings = main_room[4:]
tail_cuts = [sections[z][CUT] for z, *_ in BODY if HOLD[1] <= z <= DOOR_END]
for a, b, c, d in zip(tail_cuts, tail_cuts[1:], tail_rings, tail_rings[1:]):
    lining.both([a, b, d[0], c[0]], PAINT, DOWN)
lining.face(around(sections[DOOR_END]), LINING, AHEAD)

# The flight deck: its floor, its walls up to the windows and over behind them, and the bulkhead at its back.
front = [half(z, cut=DECK, sill=SILLS[z] - 0.01, inside=WALL)[CUT : SILL + 1] for z in (-10.06, -9.8, -9.35, -8.75)]
for a, b in zip(front, front[1:]):
    for i in range(SILL - CUT):
        corners = [a[i], a[i + 1], b[i + 1], b[i]]
        lining.both(corners, DECK_GREY, at(0, 0.6, -9.0) - sum(corners, Vector()) / 4)
# The ledge under the windows, from the lining out to their sill.
inner_sill = [at(0, 0.86, -10.08)] + [ring[-1] for ring in front]
for a, b, c, d in zip(S, S[1:], inner_sill, inner_sill[1:]):
    lining.both([a, b, d, c], DECK_GREY, UP)
cabin = room([(-8.75, DECK), (-7.8, DECK), (BULKHEAD, DECK)], DECK_GREY, lambda z: 1.9)
nose_wall = [at(0, DECK, -10.06), *front[0], at(0, 0.86, -10.08)]
lining.both(nose_wall, DECK_GREY, BACK)
deck_edge = [ring[0] for ring in front] + [cabin[1][0], cabin[2][0]]
lining.face([at(0, DECK, -10.06)] + deck_edge + [at(0, DECK, BULKHEAD)], DECK_GREY, UP)
lining.face([flip(p) for p in [at(0, DECK, -10.06)] + deck_edge + [at(0, DECK, BULKHEAD)]], DECK_GREY, UP)
lining.face(around(cabin[2]), DECK_GREY, AHEAD)
# The crown over the windows, from inside.
sink = DOWN * 0.03
for corners in ([B[0], B[1], CROWN[1], CROWN[0]], [B[1], B[2], CROWN[1]], [B[2], B[3], CROWN[1]], [B[3], aft[9], aft[10], CROWN[1]], [CROWN[1], aft[10], aft[11]], [CROWN[1], aft[11], aft[12], CROWN[0]]):
    lining.both([p + sink for p in corners], DECK_GREY, DOWN)

# --------------------------------------------------------------------------------------------------
# The fairings over the main wheels, the one over the wing's middle, and the ridge that runs up into the fin
# --------------------------------------------------------------------------------------------------
FAIRING_IN = 2.24
# (how far back, how far out, its underside, its top)
FAIRING = [
    (-3.57, 2.2, -1.5, -1.05),
    (-3.35, 2.42, -1.74, -0.76),
    (-2.75, 2.61, -1.95, -0.42),
    (-1.9, 2.74, -2.04, -0.2),
    (MAIN_WELL[0], 2.78, -2.06, -0.13),
    (MAIN_WELL[1], 2.78, -2.06, -0.13),
    (3.2, 2.73, -2.04, -0.15),
    (3.75, 2.52, -1.95, -0.3),
    (3.98, 2.2, -1.75, -0.6),
]
HINGE = 4  # the point the wheels' door is hinged at
KEEL = 7  # and the one it shuts against


def body_out(z, y):
    """How far out the body's skin is at the height `y`."""
    row = table(BODY, z)
    return spot(row, angle_of(row, y)).x


def bulge(row):
    """The section of a fairing at one of its rows: from its top, just in the body's skin, out, down and in under it."""
    z, out, low, high = row
    mid, tall = (low + high) / 2, (high - low) / 2
    points = []
    for degrees in (90, 60, 36, 14, -5, -32, -58):
        c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
        y = mid + tall * math.copysign(abs(s) ** (2 / 2.9), s)
        x = FAIRING_IN + max(out - FAIRING_IN, 0.0) * max(c, 0.0) ** (2 / 2.9)
        # At its ends, and along its top, it runs into the body.
        if degrees == 90 or out < FAIRING_IN:
            x = body_out(z, y) - 0.035
        points.append(at(x, y, z))
    if out < FAIRING_IN:
        return points + [at(body_out(z, low) - 0.035, low, z), at(1.35, -1.94, z)]
    return points + [at(1.98, low, z), at(1.35, -1.94, z)]


fairings = Skin("fairings")
bulges = [bulge(row) for row in FAIRING]
for (z0, *_), (z1, *_), a, b in zip(FAIRING, FAIRING[1:], bulges, bulges[1:]):
    for i in range(len(a) - 1):
        if (z0, z1) == MAIN_WELL and HINGE <= i < KEEL:
            continue
        corners = [a[i], a[i + 1], b[i + 1], b[i]]
        fairings.both(corners, PAINT, sum(corners, Vector()) / 4 - at(1.9, -1.1, (z0 + z1) / 2))
# The bay over the wheels: its outer wall, its roof and its ends; its inner wall is the body.
WELL_OUT, WELL_TOP = 2.73, 2.5  # how far out it reaches, at its foot and at its roof
rim = bulges[4]
y_hinge = rim[HINGE].z
z0, z1 = MAIN_WELL
fairings.both([at(WELL_OUT, y_hinge, z0), at(WELL_OUT, y_hinge, z1), at(WELL_TOP, MAIN_WELL_ROOF, z1), at(WELL_TOP, MAIN_WELL_ROOF, z0)], LINING, (-1, 0, 0))
fairings.both([at(WELL_TOP, MAIN_WELL_ROOF, z0), at(WELL_TOP, MAIN_WELL_ROOF, z1), at(2.24, MAIN_WELL_ROOF, z1), at(2.24, MAIN_WELL_ROOF, z0)], LINING, DOWN)
fairings.both([at(WELL_OUT, y_hinge, z0), at(WELL_OUT, y_hinge, z1), at(rim[HINGE].x, y_hinge, z1), at(rim[HINGE].x, y_hinge, z0)], PAINT, DOWN)
for z, out in ((z0, BACK), (z1, AHEAD)):
    inner = [at(body_out(z, y) - 0.035, y, z) for y in (-1.9, -1.7, -1.4, -1.0, MAIN_WELL_ROOF)]
    shape = inner + [at(WELL_TOP, MAIN_WELL_ROOF, z), at(WELL_OUT, y_hinge, z)] + [at(p.x, p.z, z) for p in rim[HINGE : KEEL + 1]]
    fairings.both(shape, LINING, out)

# The one over the wing's middle stands out from the body's own round, by (how far back, how far there), and runs into it down its sides.
SADDLE = [(-2.75, -0.04), (-2.2, 0.06), (-1.5, 0.19), (-0.6, 0.27), (0.6, 0.29), (1.8, 0.27), (2.8, 0.19), (3.7, 0.06), (4.3, -0.04)]
SPREAD = ((11.8, 0.0), (26, 0.6), (40.08, 1.0), (54.16, 1.0), (66.32, 0.95), (77.84, 0.95), (90, 0.95))  # at the body's own points
saddle = []
for z, over in SADDLE:
    row = table(BODY, z)
    points = []
    for degrees, share_ in SPREAD:
        p = spot(row, degrees)
        away = Vector((p.x, 0, p.z - 0.2)).normalized()
        points.append(p + away * (min(over, 0.0) if share_ == 0 or over < 0 else over * share_) - away * (0.04 if share_ == 0 and over >= 0 else 0.0))
    saddle.append(points)
for a, b in zip(saddle, saddle[1:]):
    for i in range(len(SPREAD) - 1):
        corners = [a[i], a[i + 1], b[i + 1], b[i]]
        body.both(corners, PAINT, sum(corners, Vector()) / 4 - at(0, 0.3, -sum(p.y for p in corners) / 4))

# (how far back, how high it stands, half its foot's width)
RIDGE = [(5.0, 2.05, 0.02), (7.2, 2.4, 0.2), (9.43, 2.86, 0.3), (10.9, 2.75, 0.12)]
for (z0, high0, wide0), (z1, high1, wide1) in zip(RIDGE, RIDGE[1:]):
    a, b = ([at(wide + 0.04, 1.97, z), at(wide * 0.72, lerp(2.0, high, 0.55), z), at(wide * 0.2, high - 0.03, z), at(0, high, z)] for z, high, wide in ((z0, high0, wide0), (z1, high1, wide1)))
    for i in range(3):
        tail_part.both([a[i], a[i + 1], b[i + 1], b[i]], PAINT, (1, 0, 0.4))


# --------------------------------------------------------------------------------------------------
# The wings, the tailplane and the fin: each a skin through sections given by their leading edge, their trailing
# edge and how thick they are, with a flap cut out of its back.
# --------------------------------------------------------------------------------------------------
# An aerofoil: how far along the chord, and how far over and under it as a share of its thickness.
FOIL = ((0.0, 0.0, 0.0), (0.015, 0.22, 0.17), (0.07, 0.44, 0.3), (0.2, 0.585, 0.39), (0.36, 0.59, 0.41), (0.6, 0.42, 0.3))
EVEN = ((0.0, 0.0, 0.0), (0.03, 0.25, 0.25), (0.25, 0.5, 0.5), (0.52, 0.42, 0.42))


def foil(nose, tail, up, thick, hinge, shape):
    """A section's points: over it from the nose to the hinge, the tail, and back under it."""
    nose, tail, up = Vector(nose), Vector(tail), Vector(up) * thick
    along = lambda t: nose.lerp(tail, t)
    left_ = (1.0 - hinge) / (1.0 - shape[-1][0])
    over = [along(t) + up * a for t, a, _ in shape] + [along(hinge) + up * shape[-1][1] * left_]
    under = [along(t) - up * b for t, _, b in shape] + [along(hinge) - up * shape[-1][2] * left_]
    return over, tail, under


def aerofoil(skin_, rows, flaps, mat, shape=FOIL, up=(0, 0, 1)):
    """Lays the skin through `rows` (nose, tail, thickness, where along it the hinge is), leaving out the back of the
    spans `flaps`, and gives those spans' sections."""
    up = Vector(up)
    cuts = [foil(nose, tail, up, thick, hinge, shape) for nose, tail, thick, hinge in rows]
    for k, (a, b) in enumerate(zip(cuts, cuts[1:])):
        (over0, tail0, under0), (over1, tail1, under1) = a, b
        for i in range(len(over0) - 1):
            skin_.face([over0[i], over0[i + 1], over1[i + 1], over1[i]], mat, up)
            skin_.face([under0[i], under0[i + 1], under1[i + 1], under1[i]], mat, -up)
        if k in flaps:
            skin_.face([over0[-1], under0[-1], under1[-1], over1[-1]], mat, over0[-1] - over0[0])
        else:
            skin_.face([over0[-1], tail0, tail1, over1[-1]], mat, up)
            skin_.face([under0[-1], tail0, tail1, under1[-1]], mat, -up)
        for end, there, out in ((a, k - 1, 1), (b, k + 1, -1)):
            # The ends of the gap a flap swings in.
            if k in flaps and there not in flaps and 0 <= there < len(cuts) - 1:
                over, tail, under = end
                skin_.face([over[-1], tail, under[-1]], mat, (b[1] - a[1]) * out)
    return [(cuts[k], cuts[k + 1]) for k in flaps]


def flap(name, spans, mat, gap=0.022, short=0.014):
    """A control surface filling `spans`, its nose let in a little ahead of the gap, so that nothing is seen through it, its origin midway along its hinge."""
    first, last = spans[0][0], spans[-1][1]
    hinge = [(cut[0][-1] + cut[2][-1]) / 2 for cut in (first, last)]
    part = Skin(name, location=(hinge[0] + hinge[1]) / 2)
    cuts = [spans[0][0]] + [span[1] for span in spans]
    way = (hinge[1] - hinge[0]).normalized() * short
    rings = []
    for k, (over, tail, under) in enumerate(cuts):
        middle = (over[-1] + under[-1]) / 2
        back = (tail - middle).normalized()
        shift = way if k == 0 else -way if k == len(cuts) - 1 else Vector()
        rings.append([p + shift for p in (middle - back * 0.3 * gap, over[-1] + back * 2 * gap, tail, under[-1] + back * 2 * gap)])
    up = rings[0][1] - rings[0][3]
    for a, b in zip(rings, rings[1:]):
        for i in range(4):
            j = (i + 1) % 4
            part.face([a[i], a[j], b[j], b[i]], mat, up if i < 2 else -up)
    part.face(rings[0], mat, -way)
    part.face(rings[-1], mat, way)
    return part


# How far back the wings' edges are, how high their middle is and how thick they are, by how far out.
lead_z = lambda x: -0.95 + 0.27 * (x - 2.0) / 9.7
trail_z = lambda x: 2.95 if x < 4.55 else 2.95 - 1.09 * (x - 4.55) / 7.15
wing_y = lambda x: 1.92 + 0.27 * (max(x, 2.0) - 2.0) / 9.7
wing_thick = lambda x: 0.88 - 0.46 * (max(x, 2.0) - 2.0) / 9.7
HINGE_SHARE = 0.71
plain_row = lambda x: (x, lead_z(x), trail_z(x), wing_thick(x), HINGE_SHARE)
WING = [plain_row(x) for x in (0.0, 2.0, 4.55, WING_ROOT)]
# (how far out, leading edge, trailing edge, thickness, where the hinge is)
OUTER = [plain_row(x) for x in (WING_ROOT, 7.8, 11.3, 11.7)] + [(11.93, -0.55, 1.86, 0.3, 0.7), (12.04, -0.25, 1.8, 0.15, 0.68), (SPAN, 0.1, 1.7, 0.04, 0.64)]
AILERON = (1,)  # the span the ailerons fill


def wing_rows(rows, side):
    out = []
    for x, fore_, aft_, thick, hinge in rows:
        y = wing_y(x) - 0.1 * wing_thick(x)
        out.append((at(side * x, y, fore_), at(side * x, y - 0.012 * (aft_ - fore_), aft_), thick, hinge))
    return out


movers = []
wings = []
centre_part, nacelles = Skin("centre"), Skin("nacelles")
for side, letter in ((-1, "L"), (1, "R")):
    aerofoil(centre_part, wing_rows(WING, side), (), PAINT)
    part = Skin(f"wing_{letter}")
    spans = aerofoil(part, wing_rows(OUTER, side), AILERON, PAINT)
    # Its root, seen once the wing is off, and the same end left on the hull.
    over, tail, under = foil(*wing_rows(OUTER, side)[0][:2], (0, 0, 1), OUTER[0][3], OUTER[0][4], FOIL)
    root = over + [tail] + under[::-1]
    part.face(root, LINING, (-side, 0, 0))
    centre_part.face([p - Vector((side * 0.006, 0, 0)) for p in root], LINING, (side, 0, 0))
    wings.append(part.build())
    movers.append((flap(f"aileron_{letter}", spans, PAINT).build(), wings[-1]))

TAIL_Y, ELEVATOR_Z = 1.78, 12.9
# (how far out, leading edge, trailing edge, thickness)
TAILPLANE = [(0.3, 10.62, 14.2, 0.36), (0.95, 10.88, 14.0, 0.34), (5.0, 11.88, 13.62, 0.21), (5.25, 11.98, 13.57, 0.17), (5.38, 12.15, 13.5, 0.09), (5.43, 12.4, 13.35, 0.03)]
elevators = []
for side in (-1, 1):
    rows = [(at(side * x, TAIL_Y, fore_), at(side * x, TAIL_Y, aft_), thick, (ELEVATOR_Z - fore_) / (aft_ - fore_)) for x, fore_, aft_, thick in TAILPLANE]
    # Its root follows the side of the tail, which it stays out of: the end of the hold is there.
    for k, (nose_x, nose_z, tail_x) in enumerate(((1.4, 10.98, 0.3), (1.5, 11.02, 0.95))):
        nose, tail = at(side * nose_x, TAIL_Y, nose_z), at(side * tail_x, TAIL_Y, TAILPLANE[k][2])
        rows[k] = (nose, tail, rows[k][2], (ELEVATOR_Z - nose_z) / (TAILPLANE[k][2] - nose_z))
    elevators.append(aerofoil(tail_part, rows, (1,), PAINT, shape=EVEN))
halves = [flap("elevator", spans, PAINT) for spans in elevators]
# Both halves are one part, which turns about the middle of the hinges.
elevator_at = Vector((0, halves[0].location.y, halves[0].location.z))
objs = [part.build() for part in halves]
for obj in objs:
    obj.data.transform(Matrix.Translation(obj.location - elevator_at))
    obj.location = elevator_at
bpy.ops.object.select_all(action="DESELECT")
for obj in objs:
    obj.select_set(True)
bpy.context.view_layer.objects.active = objs[0]
bpy.ops.object.join()
objs[0].name = "elevator"
movers.append((objs[0], None))

RUDDER_Z = 13.3
# (how high, leading edge, trailing edge, thickness)
FIN = [
    (1.97, 8.91, 14.7, 0.65),
    (2.12, 9.0, 14.66, 0.64),
    (2.86, 9.43, 14.53, 0.6),
    (4.4, 10.38, 14.28, 0.52),
    (5.9, 11.25, 14.02, 0.42),
    (7.1, 11.9, 13.83, 0.33),
    (7.45, 12.12, 13.77, 0.28),
    (7.64, 12.36, 13.68, 0.18),
    (7.72, 12.7, 13.52, 0.05),
]
rows = [(at(0, y, fore_), at(0, y, aft_), thick, (RUDDER_Z - fore_) / (aft_ - fore_)) for y, fore_, aft_, thick in FIN]
# Its foot follows the back down, and stays out of the hold's end under it.
rows[0][1].z -= 0.17
spans = aerofoil(tail_part, rows, (1, 2, 3, 4), PAINT, shape=EVEN, up=(1, 0, 0))
movers.append((flap("rudder", spans, PAINT).build(), None))

# --------------------------------------------------------------------------------------------------
# The engines' nacelles
# --------------------------------------------------------------------------------------------------
# (how far back, half width, underside, top)
NACELLE = [
    (-3.08, 0.5, 0.76, 1.8),
    (-2.95, 0.58, 0.62, 1.93),
    (-2.5, 0.665, 0.44, 2.06),
    (-1.7, 0.7, 0.36, 2.14),
    (-0.7, 0.7, 0.36, 2.16),
    (0.2, 0.66, 0.5, 2.14),
    (1.1, 0.52, 0.82, 2.05),
    (1.9, 0.33, 1.2, 1.95),
    (2.5, 0.12, 1.55, 1.85),
]
for side in (-1, 1):
    cuts = []
    for z, wide, low, high in NACELLE:
        mid, ring = lerp(low, high, 0.5), []
        for k in range(14):
            c, s = math.cos(2 * math.pi * (k + 0.5) / 14), math.sin(2 * math.pi * (k + 0.5) / 14)
            ring.append(at(side * (PROP_HUB[0] + wide * math.copysign(abs(c) ** (2 / 2.3), c)), mid + (high - low) / 2 * math.copysign(abs(s) ** (2 / 2.3), s), z))
        cuts.append(ring)
    for (z0, _, low0, high0), (z1, *_), a, b in zip(NACELLE, NACELLE[1:], cuts, cuts[1:]):
        for i in range(14):
            corners = [a[i], a[(i + 1) % 14], b[(i + 1) % 14], b[i]]
            nacelles.face(corners, PAINT, sum(corners, Vector()) / 4 - at(side * PROP_HUB[0], (low0 + high0) / 2, (z0 + z1) / 2))
    nacelles.face(cuts[0], DARK, AHEAD)
    nacelles.face(cuts[-1], PAINT, BACK)

shells = [part.build() for part in (body, lining, fairings, centre_part, nacelles, tail_part)]
body_obj, lining_obj, fairing_obj, centre_obj, nacelle_obj, tail_obj = shells

# --------------------------------------------------------------------------------------------------
# The flight deck's windows and what is on it, and the aerials
# --------------------------------------------------------------------------------------------------
glass, bars = Skin("glass"), Skin("bars")
OUT_OF = at(0, 0.6, -8.9)
for low, high in ((S, M), (M, B)):
    for k in range(4):
        corners = [low[k], low[k + 1], high[k + 1], high[k]]
        glass.both(corners, GLASS, sum(corners, Vector()) / 4 - OUT_OF)
glass_obj = glass.build()


def pane(k, tier):
    """Which way a pane looks: the `k`-th from the middle, of the lower tier or the upper."""
    low, high = ((S, M), (M, B))[tier]
    k = min(max(k, 0), 3)
    out = (low[k + 1] - low[k]).cross(high[k] - low[k])
    out = out.normalized()
    return out if out.dot((low[k] + high[k + 1]) / 2 - OUT_OF) > 0 else -out


def bar(a, b, out, width=0.06):
    """One of the windows' bars, on the right and the left."""
    bars.strap(a, b, out, width, PAINT, off=0.008)
    bars.strap(flip(a), flip(b), flip(out), width, PAINT, off=0.008)


for k in range(4):
    bar(S[k], S[k + 1], pane(k, 0) + UP * 0.25, 0.08)
    bar(B[k], B[k + 1], pane(k, 1) + UP * 0.35, 0.08)
    if k:
        # The windscreen's three panes run from sill to brow.
        bar(M[k], M[k + 1], pane(k, 0) + pane(k, 1), 0.045)
for k, width in ((1, 0.07), (2, 0.055), (3, 0.05), (4, 0.075)):
    bar(S[k], M[k], pane(k - 1, 0) + pane(k, 0), width)
    bar(M[k], B[k], pane(k - 1, 1) + pane(k, 1), width)
bars_obj = bars.build()

fixed = Part("hull")


def seat(x, y, z):
    """A crew seat under the head at (x, y, z)."""
    pan = y - 0.765
    fixed.box(at(x, pan - 0.05, z - 0.02), (0.48, 0.46, 0.1), SEAT)
    convex(fixed, [at(x + dx, h, z + dz) for dx in (-0.24, 0.24) for h, dz in ((pan - 0.1, 0.19), (pan - 0.1, 0.27), (pan + 0.74, 0.27), (pan + 0.74, 0.35))], SEAT)
    fixed.box(at(x, (pan - 0.1 + DECK) / 2, z), (0.22, 0.3, pan - 0.1 - DECK), DARK)


for head in SEAT_HEADS[:3]:
    seat(*head)
# The four riflemen's bench, with its back of canvas.
fixed.box(at(0, 0.29, -7.36), (3.5, 0.44, 0.07), SEAT)
fixed.box(at(0, 0.72, -7.06), (3.5, 0.05, 0.72), SEAT)
for x in (-1.6, -0.55, 0.55, 1.6):
    fixed.box(at(x, (DECK + 0.255) / 2, -7.36), (0.05, 0.38, 0.255 - DECK), STEEL)
# The panel under the windscreen, with the coaming over it, and the levers' console between the two pilots.
PANEL_Z = -9.7
convex(fixed, [at(s * x, y, z) for s in (-1, 1) for x, y, z in ((0.78, 0.83, PANEL_Z - 0.2), (1.0, 0.83, PANEL_Z + 0.06), (1.0, 0.77, PANEL_Z + 0.06), (0.78, 0.77, PANEL_Z - 0.2))], DARK)
convex(fixed, [at(s * 1.0, y, z) for s in (-1, 1) for y, z in ((0.768, PANEL_Z), (0.25, PANEL_Z + 0.06), (0.768, PANEL_Z - 0.1), (0.25, PANEL_Z - 0.1))], DARK)
convex(fixed, [at(s * 0.2, y, z) for s in (-1, 1) for y, z in ((DECK, -9.62), (0.42, -9.62), (0.3, -8.98), (DECK, -8.98))], DARK)


def blade(z, y, tall, long, back, up=1):
    """An aerial standing on the middle line: a thin swept plate."""
    convex(fixed, [at(x, y + up * h, z + dz) for x in (-0.018, 0.018) for h, dz in ((-0.05, 0.0), (-0.05, long), (tall, back + 0.6 * long), (tall, back))], PAINT)


blade(4.55, 2.06, 0.38, 0.3, 0.16)
blade(3.45, 2.12, 0.2, 0.22, 0.02)
blade(-3.75, -2.06, 0.3, 0.26, 0.08, up=-1)
fixed_obj = fixed.build()

# --------------------------------------------------------------------------------------------------
# What moves: the propellers, the wheels with their doors, and the ramp
# --------------------------------------------------------------------------------------------------
prop = Part("prop_L", location=at(-PROP_HUB[0], PROP_HUB[1], PROP_HUB[2]))
prop.turned([(0.76, 0.0), (0.7, 0.12), (0.5, 0.28), (0.24, 0.4), (-0.06, 0.46), (-0.34, 0.47), (-0.34, 0.0)], DARK, sides=14)
# (out along the blade, its chord, its thickness, how far its nose is turned ahead, how far it is swept back)
BLADE = ((0.36, 0.24, 0.13, 58, 0.0), (0.75, 0.38, 0.085, 48, -0.04), (1.2, 0.52, 0.06, 40, -0.07), (1.65, 0.56, 0.045, 34, -0.06), (2.05, 0.5, 0.03, 30, 0.0), (2.27, 0.42, 0.022, 28, 0.06), (PROP_RADIUS, 0.26, 0.012, 27, 0.11))
for k in range(8):
    turn = Matrix.Rotation(2 * math.pi * k / 8, 3, "Y")
    rows = []
    for r, chord_, thick, pitch, swept in BLADE:
        # Turning, a blade that points right goes up: its nose is its upper edge, set ahead.
        c, s = math.cos(math.radians(pitch)), math.sin(math.radians(pitch))
        nose, back_ = Vector((0, s, c)) * chord_ * 0.42, Vector((0, -s, -c)) * chord_ * 0.58
        flat = Vector((0, c, -s)) * thick / 2
        middle = nose.lerp(back_, 0.35)
        # Its swept tip stays as far out as it is long.
        out = Vector((math.sqrt(r * r - swept * swept), 0, -swept))
        rows.append([turn @ (out + p) for p in (nose, middle + flat, back_, middle - flat)])
    prop.rings(rows, DARK, caps=(False, True))
prop_obj = prop.build()


def folding(name, hinge, turn, angle, of="gear"):
    """Prints how a part folds away, for `looks::gear`: the game's own axes, about its origin at the game's `hinge`."""
    x, y, z = Vector(turn).normalized()
    FOLDS.append((name, Vector(turn).normalized(), angle, of))
    print(f"{of}: {name} folds {angle:.4f} rad about game ({x:.4f}, {z:.4f}, {-y:.4f}) at ({hinge[0]:.3f}, {hinge[1]:.3f}, {hinge[2]:.3f})")


FOLDS = []


def wheel(part, hub, radius, half_, sides, rim):
    """A wheel on its axle, in the frame of `part`: the tyre, and a dished disc either side."""
    part.lathe(
        [(-half_ * 0.45, 0.0, HUB), (-half_ * 0.6, rim, HUB), (-half_, rim + 0.03, TYRE), (-half_ * 0.95, radius * 0.84, TYRE), (-half_ * 0.55, radius, TYRE), (half_ * 0.55, radius, TYRE), (half_ * 0.95, radius * 0.84, TYRE), (half_, rim + 0.03, TYRE), (half_ * 0.6, rim, HUB), (half_ * 0.45, 0.0, HUB)],
        segments=sides,
        crease=math.radians(50),
    )
    for vert in part.bm.verts:
        if not vert.tag:
            vert.co += hub
            vert.tag = True


legs, doors = [], []
hub_y = -MAIN_FOOT + WHEEL_RADIUS
down = MAIN_HINGE_Y - hub_y
swing = 2 * math.atan2(down, MAIN_ARM)
print(f"gear: the main wheels fold to y {MAIN_HINGE_Y + down:.3f}, where they stand")
for side, letter in ((-1, "L"), (1, "R")):
    for wheel_z, ahead, name in ((MAIN_Z[0], -1, f"gear_{letter}"), (MAIN_Z[1], 1, f"gear_{letter}2")):
        hinge = (side * WHEEL_X, MAIN_HINGE_Y, wheel_z + ahead * MAIN_ARM)
        leg = Part(name, location=at(*hinge))
        hub = at(0, -down, -ahead * MAIN_ARM)
        wheel(leg, hub, WHEEL_RADIUS, 0.2, 16, 0.32)
        # An arm outboard of the wheel from its hinge to its axle, and the strut that springs it.
        beside = Vector((side * 0.25, 0, 0))
        leg.bar(beside, beside + hub, 0.07, 0.15, STEEL)
        leg.tube([hub, hub + beside * 0.98], 0.075, STEEL, sides=8)
        leg.tube([hub + beside + Vector((0, 0, 0.04)), at(side * 0.25, 0.36, -ahead * 0.34)], 0.035, STEEL, sides=6)
        legs.append(leg.build())
        folding(name, hinge, (1, 0, 0), ahead * swing)

leg = Part("gear_nose", location=at(*NOSE_HINGE))
hub = at(0, -NOSE_FOOT + NOSE_WHEEL_RADIUS, NOSE_Z) - at(*NOSE_HINGE)
for side in (-1, 1):
    wheel(leg, hub + Vector((side * NOSE_WHEEL_X * 0.72, 0, 0)), NOSE_WHEEL_RADIUS, 0.12, 14, 0.2)
leg.tube([hub * -0.05, hub * 0.55], 0.085, STEEL, sides=8)
leg.tube([hub * 0.55, hub], 0.055, STEEL, sides=8)
leg.tube([hub - Vector((0.17, 0, 0)), hub + Vector((0.17, 0, 0))], 0.05, STEEL, sides=6)
leg.bar(hub * 0.5 + Vector((0, -0.08, 0)), hub * 0.5 + Vector((0, -0.42, 0.36)), 0.12, 0.06, STEEL)
legs.append(leg.build())
long = hub.length
folded = Vector((0, math.sqrt(long * long - (NOSE_AWAY - NOSE_HINGE[1]) ** 2), NOSE_AWAY - NOSE_HINGE[1]))
nose_swing = (math.atan2(folded.z, folded.y) - math.atan2(hub.z, hub.y)) % (2 * math.pi)
print(f"gear: the nose wheels fold to y {NOSE_AWAY:.3f}, z {NOSE_HINGE[2] - folded.y:.3f}")
folding("gear_nose", NOSE_HINGE, (1, 0, 0), nose_swing)


def door_of(name, hinge, open_, shut, thick, ends_):
    """A door along the hull hanging open: `shut` its section when shut from the hinge to its free edge, at each of the
    places `ends_` along it, all about `hinge` in Blender's frame, and `open_` the turn that opens it, radians about
    straight ahead."""
    door = Skin(name, location=hinge)
    turned = Matrix.Rotation(open_, 3, "Y")
    skins = []
    for z in ends_:
        line = [p - hinge for p in shut(z)]
        inner = []
        for k, p in enumerate(line):
            along = line[min(k + 1, len(line) - 1)] - line[max(k - 1, 0)]
            normal = Vector((-along.z, 0, along.x)).normalized()
            # Inwards is up.
            inner.append(p + (normal if normal.z > 0 else -normal) * thick)
        skins.append(([hinge + turned @ p for p in line], [hinge + turned @ p for p in inner]))
    for (a, c), (b, d) in zip(skins, skins[1:]):
        for i in range(len(a) - 1):
            outward = (a[i] + a[i + 1]) / 2 - (c[i] + c[i + 1]) / 2
            door.face([a[i], a[i + 1], b[i + 1], b[i]], PAINT, outward)
            door.face([c[i], c[i + 1], d[i + 1], d[i]], LINING, -outward)
        door.face([a[-1], b[-1], d[-1], c[-1]], LINING, a[-1] - a[-2])
        door.face([a[0], b[0], d[0], c[0]], LINING, a[0] - a[1])
    for (a, c), out in ((skins[0], AHEAD), (skins[-1], BACK)):
        for i in range(len(a) - 1):
            door.face([a[i], a[i + 1], c[i + 1], c[i]], LINING, out)
    doors.append(door.build())
    folding(name, (hinge.x, hinge.z, -hinge.y), (0, 1, 0), -open_)


for side, letter in ((-1, "L"), (1, "R")):
    # Over the main wheels: the fairing's lower outer side, hinged at its widest and swung out until it hangs.
    line = [Vector((side * p.x, 0, p.z)) for p in rim[HINGE : KEEL + 1]]
    hinge = Vector((line[0].x + side * 0.004, -sum(MAIN_WELL) / 2, line[0].z - 0.012))
    shut = lambda z: [Vector((p.x, -z, p.z - (0.012 if k == 0 else 0.0))) for k, p in enumerate(line)]
    door_of(f"gear_{letter}_door", hinge, -side * math.radians(46), shut, 0.03, (MAIN_WELL[0] + 0.012, MAIN_WELL[1] - 0.012))
    # And over the nose wheels, two that hang from the edges of their bay.
    middle = sum(NOSE_WELL) / 2
    hinge = at(side * NOSE_WELL_HALF, belly(middle), middle)
    shut = lambda z: [at(side * x, belly(z), z) for x in (NOSE_WELL_HALF - 0.008, 0.006)]
    door_of(f"gear_nose_{letter}", hinge, -side * math.radians(-98), shut, 0.025, (NOSE_WELL[0] + 0.012, -9.8, -9.35, -8.75, NOSE_WELL[1] - 0.012))

GAP = 0.009


def lid_of(name, hinge, stations, inner_of, mat):
    """The ramp or the door behind it: what is cut out of the belly between the first and the last of `stations`, its
    outer skin the body's, and inside it a flat floor at the height `inner_of` gives between two low edges, which stand
    up inside the lining so that no light shows past them."""
    part = Skin(name, location=hinge)
    first, last = stations[0], stations[-1]
    outs, ins = [], []
    for z in stations:
        there = min(max(z, first + GAP), last - GAP)
        row = table(BODY, z)
        ring_ = [Vector((p.x, -there, p.z)) for p in half(z)[: CUT + 1]]
        ring_[CUT].x -= GAP * (4 if z == DOOR_END else 0.7)
        ring_[CUT].z -= GAP
        y = min(inner_of(z), ring_[CUT].z - 0.002)
        floor = spot(row, angle_of(row, y)).x - WALL - GAP
        outs.append(ring_)
        ins.append([at(floor, y, there), Vector((ring_[CUT].x - WALL - 0.012, -there, ring_[CUT].z + 0.03))])
    for a, b, c, d in zip(outs, outs[1:], ins, ins[1:]):
        part.face([a[0], flip(a[0]), flip(b[0]), b[0]], PAINT, DOWN)
        for i in range(CUT):
            corners = [a[i], a[i + 1], b[i + 1], b[i]]
            part.both(corners, PAINT, (max(0.0, sum(p.x for p in corners) / 4 - 1.2), 0, -1))
        part.both([a[CUT], b[CUT], d[1], c[1]], PAINT, UP)
        part.both([c[1], d[1], d[0], c[0]], mat, (-1, 0, 0.6))
        part.face([c[0], flip(c[0]), flip(d[0]), d[0]], mat, UP)
    for ring_, inner, out in ((outs[0], ins[0], AHEAD), (outs[-1], ins[-1], BACK)):
        part.face(around(ring_ + [inner[1], inner[0]]), mat, out)
    return part.build()


# The ramp's floor runs straight from the hold's, down to nearly the skin at its end.
ramp_floor = lambda z: lerp(FLOOR, belly(RAMP_END) + 0.13, (z - HOLD[1]) / (RAMP_END - HOLD[1]))
RAMP_HINGE = (0.0, FLOOR, HOLD[1])
UPPER_HINGE = (0.0, belly(DOOR_END) + 0.11, DOOR_END - 0.02)
ramp_obj = lid_of("ramp", at(*RAMP_HINGE), [z for z, *_ in BODY if HOLD[1] <= z <= RAMP_END], ramp_floor, PLANKS)
upper_obj = lid_of("ramp_upper", at(*UPPER_HINGE), [z for z, *_ in BODY if RAMP_END <= z <= DOOR_END], lambda z: belly(z) + 0.08, LINING)
rise = math.atan2(ramp_floor(RAMP_END) - FLOOR, RAMP_END - HOLD[1])
print(f"ramp: its floor is {math.hypot(ramp_floor(RAMP_END) - FLOOR, RAMP_END - HOLD[1]):.2f} m long and rises {rise:.4f} rad")
folding("ramp", RAMP_HINGE, (1, 0, 0), round(rise + math.radians(6), 3), of="ramp")
upper_rise = math.atan2(belly(DOOR_END) - belly(RAMP_END), DOOR_END - RAMP_END)
folding("ramp_upper", UPPER_HINGE, (1, 0, 0), round(upper_rise + math.radians(1.6), 3), of="ramp")
hatches = [ramp_obj, upper_obj]


def again(obj, name, place_):
    """`obj` once more, the same mesh, at another place."""
    copy = bpy.data.objects.new(name, obj.data)
    copy.location = place_
    scene.collection.objects.link(copy)
    return copy


prop_other = again(prop_obj, "prop_R", at(*PROP_HUB))

# --------------------------------------------------------------------------------------------------
# Joining it up
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
for obj in (*shells, *wings, *(mover for mover, _ in movers), glass_obj, *doors, *hatches):
    surface.shade_round(obj, SMOOTH)
still = [*shells, *wings, *(mover for mover, _ in movers), fixed_obj, bars_obj, glass_obj]
bpy.context.view_layer.update()
for obj in (*shells, fixed_obj):
    surface.drop_unseen(obj, still, {GLASS})
for obj in (fixed_obj, *legs):
    # Boxes stay crisp and what is round stays round.
    obj.data.set_sharp_from_angle(angle=math.radians(50))

# The pilot's cockpit (`common.cockpit`), seen only from the seat: the pilot's eye is CARGO_PLANE_SEAT_HEADS[0].
cockpit_objs = common.cockpit(Part, body_obj, SEAT_HEADS[0], {"dark": DARK, "metal": STEEL, "dial": DIAL, "needle": NEEDLE})
for index, head in enumerate(SEAT_HEADS):
    marker = bpy.data.objects.new(f"seat_{index}", None)
    marker.location = at(*head)
    scene.collection.objects.link(marker)
bpy.context.view_layer.update()


def turned_fold(obj):
    """Where `obj` is once it has folded: its place in the vehicle's frame, turned about its hinge."""
    for name, axis, angle, _ in FOLDS:
        if name == obj.name:
            return Matrix.Translation(obj.location) @ Matrix.Rotation(angle, 4, axis)
    return obj.matrix_world.copy()


def clearance():
    """Prints how much room the open ramp leaves a load that runs out level: by its height over the hold's floor, half
    the width that is clear all the way from the hinge back."""
    loads = [("a Strf's tracks", 0.03, 0.5, 1.67), ("its sides", 0.5, 1.75, 1.71), ("its turret", 1.75, 2.42, 1.63), ("the turret's roof", 2.42, 2.6, 1.06), ("its sight", 2.6, 2.8, 0.55)]
    clear = {name: (9.0, 0.0) for name, *_ in loads}
    for obj in (*shells, *hatches):
        where = turned_fold(obj)
        for polygon in obj.data.polygons:
            corners = [where @ obj.data.vertices[v].co for v in polygon.vertices]
            for a, b, c in ((corners[0], corners[k], corners[k + 1]) for k in range(1, len(corners) - 1)):
                for i in range(13):
                    for j in range(13 - i):
                        p = a + (b - a) * (i / 12) + (c - a) * (j / 12)
                        if -p.y > HOLD[1] + 0.02:
                            for name, low, high, _ in loads:
                                if low < p.z - FLOOR < high:
                                    clear[name] = min(clear[name], (abs(p.x), -p.y))
    for name, low, high, wide in loads:
        print(f"ramp: {low:.2f} to {high:.2f} m over the floor there is {clear[name][0]:.2f} m either side of the middle clear, least at z {clear[name][1]:.1f}; {name} take {wide:.2f}")


clearance()


def emblems():
    """Prints where a disc lies just clear of the skin, for `looks::emblems`."""
    z = 6.35
    a, b = body_out(z - 0.3, 0.45), body_out(z + 0.3, 0.45)
    lean = math.atan2(a - b, 0.6)
    print(f"emblem: on the hull at ({max(body_out(z + d, 0.45 + e) + d * math.sin(lean) for d in (-0.4, 0, 0.4) for e in (-0.4, 0, 0.4)) + 0.006:.3f}, 0.45, {z}) looking along ({math.cos(lean):.4f}, 0, {math.sin(lean):.4f})")
    for name, sign in (("over", 1), ("under", -1)):
        points = []
        for vert_x in (7.3, 7.9, 8.5):
            thick, y = wing_thick(vert_x), wing_y(vert_x) - 0.1 * wing_thick(vert_x)
            long_ = trail_z(vert_x) - lead_z(vert_x)
            for z in (0.1, 0.5, 0.9):
                t = (z - lead_z(vert_x)) / long_
                share_ = np.interp(t, [p[0] for p in FOIL], [p[1 if sign > 0 else 2] for p in FOIL])
                points.append((vert_x, y + sign * share_ * thick - 0.012 * t * long_, z))
        fit = np.linalg.lstsq(np.array([(px, pz, 1.0) for px, _, pz in points]), np.array([py for _, py, _ in points]), rcond=None)[0]
        off = max(sign * (py - fit @ (px, pz, 1.0)) for px, py, pz in points)
        out = Vector((-fit[0], 1.0, -fit[1])).normalized() * sign
        print(f"emblem: {name} the wing at (7.9, {fit @ (7.9, 0.5, 1.0) + sign * (off + 0.006):.3f}, 0.5) looking along ({out.x:.4f}, {out.y:.4f}, {out.z:.4f})")


emblems()


def poking():
    """Prints how far the door behind the ramp keeps inside the tail's lining once it has swung up."""
    where, worst = turned_fold(upper_obj), 9.0
    for vert in upper_obj.data.vertices:
        p = where @ vert.co
        row = table(BODY, -p.y)
        if p.z < row[3] and p.z > row[2]:
            room_ = spot(row, angle_of(row, p.z)).x - abs(p.x)
        else:
            room_ = row[3] - p.z
        worst = min(worst, room_)
    print(f"ramp: the upper door swung up keeps {worst:.3f} m inside the tail's skin")


poking()

# --------------------------------------------------------------------------------------------------
# Its surface: the fine detail, the paint and the wear, each worked out from where on the aircraft it is. All of it is
# the same on the right as on the left, whose place in the picture the right shows.
# --------------------------------------------------------------------------------------------------
FRAMES = (-8.45, -6.55, -5.0, -3.5, -1.8, 3.2, 5.02, 6.5, 7.75, 9.0, 10.1, 11.52, 12.7, 13.6)  # the seams round the body
LONG_SEAMS = ((1.32, -8.45, 11.5), (0.42, -10.4, 11.5), (-0.85, -10.4, 6.5))  # and along it: (how high, from, to)
PORTS = ((-6.07, -0.55), (-5.02, -0.55), (-2.3, 0.03), (2.43, 0.12), (3.36, 0.12))  # the round windows in its sides
PORT = 0.17
CREW_DOOR, HATCH, REAR_DOOR = (-7.57, -6.77, -1.64, -0.36), (-5.33, -4.72, -1.04, 0.14), (4.1, 4.95, -1.5, 0.3)  # (from, to, foot, top)
CHEEK = (-9.98, -9.72, -0.26, 0.28)  # the narrow window ahead of the pilot's knees
RIBS = (2.75, 4.5, 6.02, 7.05, 7.82, 9.0, 10.2, 11.3)  # the seams along the wings' chord
SPARS = (0.13, 0.33, 0.56)  # and across it, as shares of it
FLAPS = ((2.35, 4.5), (4.56, 7.78))  # the flaps, which are drawn alone: how far out from and to
NACELLE_FRAMES = (-2.6, -1.75, -0.95, 0.4)
STEP = 0.62  # how far apart the hold's frames are
ramp, linear = surface.step, lambda rgb: np.array(rgb, dtype=np.float32) ** 2.2
# What `detail` leaves for `colours`, a number for each texel of the picture.
marks = {}


def chord(rows, out, z):
    """How far along its chord each texel of a wing or tailplane is, `out` metres from the middle."""
    edge = lambda k: np.interp(out, [row[0] for row in rows], [row[k] for row in rows])
    return (z - edge(1)) / np.maximum(edge(2) - edge(1), 0.05)


def rounded_box(z, y, box_, radius):
    """How far outside a box with round corners each texel is, metres; under nought inside it."""
    z0, z1, y0, y1 = box_
    a, b = np.abs(z - (z0 + z1) / 2) - (z1 - z0) / 2 + radius, np.abs(y - (y0 + y1) / 2) - (y1 - y0) / 2 + radius
    return np.hypot(np.maximum(a, 0), np.maximum(b, 0)) + np.minimum(np.maximum(a, b), 0) - radius


def detail(r):
    """The fine detail, a `surface.Relief`."""
    n = baked.numbers
    x, y, z = r.place[:, 0], r.place[:, 2], -r.place[:, 1]
    nx, ny, nz = r.facing[:, 0], r.facing[:, 2], -r.facing[:, 1]
    out = np.abs(x)
    is_ = lambda *names: np.isin(r.part, [n[name] for name in names])

    def ink(name, where, amount):
        layer = marks.setdefault(name, np.zeros(len(x), dtype=np.float32))
        layer[where] = np.maximum(layer[where], amount)

    def seam(where, off, width=0.036, deep=0.006):
        """A gap between panels, `off` metres from each texel."""
        gap = 1.0 - ramp(0.2 * width, 0.75 * width, np.abs(off))
        r.height[where] -= deep * gap
        ink("seam", where, gap)

    def rivets(where, off, along, pitch=0.13, radius=0.021):
        """A row of rivets `off` metres from each texel, which is `along` metres down it."""
        away = np.hypot(off, (along / pitch % 1.0 - 0.5) * pitch) / radius
        head = np.sqrt(np.clip(1.0 - away**2, 0.0, 1.0))
        r.height[where] += 0.0035 * head
        ink("rivet", where, head)

    def raised(where, off, width, high):
        """A round-shouldered ridge `off` metres from each texel."""
        r.height[where] += high * (1.0 - ramp(0.3 * width, 0.6 * width, np.abs(off)))

    def port(where, inside):
        """A window's pane, let in a little: `inside` is how far in from its edge each texel is, metres."""
        r.height[where] -= 0.012 * ramp(0.0, 0.03, inside)
        r.rough[where] -= 0.42 * (inside > 0.01)
        raised(where, inside + 0.03, 0.05, 0.007)
        ink("pane", where, ramp(-0.006, 0.012, inside))

    # The body: its frames and long seams, the windows, the doors and the hatches.
    k = np.nonzero(is_("body") & (np.abs(nz) < 0.85) & (z > -10.44))[0]
    k = k[~((z[k] > NOSE_WELL[0]) & (z[k] < NOSE_WELL[1]) & (out[k] < NOSE_WELL_HALF + 0.004))]
    bz, by, bx = z[k], y[k], out[k]
    round_ = np.arctan2(by, bx) * 2.1
    for frame in FRAMES:
        seam(k, bz - frame)
        for side in (-0.06, 0.06):
            rivets(k, bz - frame - side, round_)
    for height, start, stop in LONG_SEAMS:
        there = (bz > start) & (bz < stop) & (np.abs(ny[k]) < 0.9)
        seam(k[there], by[there] - height)
        rivets(k[there], by[there] - height - 0.055, bz[there])
    top = np.abs(ny[k]) > 0.8
    seam(k[top], bx[top] - 0.72)
    rivets(k[top], bx[top] - 0.78, bz[top])
    # Rows of rivets alone, where a frame or a stringer runs under the skin.
    for stiff in np.arange(5.6, 11.4, 0.52):
        rivets(k, bz - stiff, round_)
    for height in (0.9, -0.05, -0.45, -1.3):
        there = (np.abs(ny[k]) < 0.85) & (bz > -8.4) & (bz < 7.0)
        rivets(k[there], by[there] - height, bz[there], pitch=0.16)
    side_ = np.abs(nx[k]) > 0.5
    ks, sz, sy = k[side_], bz[side_], by[side_]
    for door, radius in ((CREW_DOOR, 0.05), (HATCH, 0.14), (REAR_DOOR, 0.1)):
        off = rounded_box(sz, sy, door, radius)
        seam(ks, off, width=0.045, deep=0.011)
        rivets(ks, off - 0.06, sz + sy)
        r.height[ks] += 0.003 * (off < -0.02)
    for at_z, at_y in PORTS:
        port(ks, PORT - np.hypot(sz - at_z, sy - at_y))
    port(ks, -rounded_box(sz, sy, (4.33, 4.72, -0.32, 0.02), 0.06))
    port(ks, -rounded_box(sz, sy, CHEEK, 0.05))
    # Handles let into the doors, and small plates over what is filled and serviced from the ground.
    for box_ in ((-6.96, -6.86, -1.02, -0.94), (4.42, 4.62, -0.68, -0.6)):
        inside = -rounded_box(sz, sy, box_, 0.02)
        r.height[ks] -= 0.012 * ramp(0.0, 0.012, inside)
        ink("slot", ks, 0.8 * ramp(0.0, 0.02, inside))
    for box_ in ((-9.15, -8.75, -1.2, -0.75), (-8.2, -7.95, -1.35, -1.0), (-8.25, -7.85, -0.35, -0.1), (-4.1, -3.75, -1.6, -1.25), (12.0, 12.5, 1.55, 1.75)):
        seam(ks, rounded_box(sz, sy, box_, 0.03), width=0.03)
    for at_z, at_y in ((-9.5, -0.72), (-9.5, -0.95)):
        # The probes ahead of the crew's door.
        raised(ks, np.maximum(np.abs(sy - at_y), np.abs(sz - at_z) - 0.12), 0.05, 0.02)
        ink("slot", ks, 0.7 * (np.maximum(np.abs(sy - at_y) - 0.012, np.abs(sz - at_z) - 0.1) < 0))
    lids = k[ny[k] > 0.7]
    for box_ in ((-2.35, -1.65, -0.24, 0.24), (3.95, 4.35, -0.2, 0.2), (-7.4, -6.85, -0.3, 0.3)):
        seam(lids, rounded_box(z[lids], x[lids], box_, 0.08), width=0.04, deep=0.009)
    # The joint round the radome.
    rim_ = np.nonzero(is_("body") & (np.abs(z + 10.45) < 0.1))[0]
    seam(rim_, z[rim_] + 10.44, width=0.045, deep=0.008)

    # The fairings over the wheels: their seams, the vents and the plates on them.
    k = np.nonzero(is_("fairings", "gear_L_door") & (np.abs(nz) < 0.9))[0]
    fixed_ = k[is_("fairings")[k]]
    for frame in (-2.65, -1.02, 2.27, 3.05):
        seam(fixed_, z[fixed_] - frame)
        rivets(fixed_, z[fixed_] - frame - 0.06, y[fixed_])
    flank = fixed_[nx[fixed_] ** 2 > 0.4]
    seam(flank, y[flank] + 0.72)
    rivets(flank, y[flank] + 0.66, z[flank])
    for box_ in ((-1.72, -1.42, -0.92, -0.6), (0.25, 1.05, -1.02, -0.3), (3.18, 3.62, -1.55, -0.45), (2.55, 2.85, -1.2, -0.8)):
        seam(flank, rounded_box(z[flank], y[flank], box_, 0.04), width=0.032)
    vent = -rounded_box(z[flank], y[flank], (-1.32, -1.1, -0.72, -0.46), 0.03)
    r.height[flank] -= 0.03 * ramp(0.0, 0.03, vent)
    ink("mouth", flank, ramp(0.0, 0.03, vent))
    # A flush intake: a wedge that widens and deepens towards its lip.
    down = (z[flank] + 1.95) / 0.42
    scoop = np.minimum(0.13 * np.clip(down, 0, 1) ** 0.7 - np.abs(y[flank] + 1.5), np.minimum(down, 1.0 - down) * 0.42)
    r.height[flank] -= 0.03 * ramp(0.0, 0.03, scoop) * np.clip(down, 0, 1)
    ink("mouth", flank, ramp(0.0, 0.03, scoop) * np.clip(down * 1.2, 0, 1))
    leaf = k[is_("gear_L_door")[k]]
    for frame in (-0.2, 0.61, 1.42):
        rivets(leaf, z[leaf] - frame, y[leaf])

    # The wings: seams along the chord and across it, each with its rivets; the flaps; the lids along the tanks.
    both = [(row[0], row[1], row[2]) for row in WING] + [(row[0], row[1], row[2]) for row in OUTER[1:]]
    k = np.nonzero(is_("centre", "wing_L") & (np.abs(ny) > 0.5))[0]
    t, wide = chord(both, out[k], z[k]), out[k]
    long = np.interp(wide, [row[0] for row in both], [row[2] - row[1] for row in both])
    for rib in RIBS:
        seam(k, wide - rib)
        for side in (-0.055, 0.055):
            rivets(k, wide - rib - side, z[k])
    ahead = t < HINGE_SHARE - 0.02
    # The seams along it step from one bay to the next, as sheets are laid.
    step_ = 0.05 * (np.searchsorted(np.array(RIBS), wide) % 2)
    for share_ in SPARS:
        seam(k[ahead], ((t - share_ - step_) * long)[ahead])
        rivets(k[ahead], ((t - share_ - step_) * long - 0.055)[ahead], wide[ahead])
    for share_ in (0.23, 0.45, 0.64):
        rivets(k[ahead], ((t - share_) * long)[ahead], wide[ahead])
    for from_, to in FLAPS:
        there = (wide > from_) & (wide < to)
        # Its front edge steps down off the wing, and its ends are open gaps.
        seam(k[there], ((t - HINGE_SHARE + 0.02) * long)[there], width=0.06, deep=0.012)
        rivets(k[there], ((t - 0.85) * long)[there], wide[there])
        for end in (from_, to):
            back_ = t > HINGE_SHARE - 0.02
            seam(k[back_], (wide - end)[back_], width=0.05, deep=0.01)
    upper = ny[k] > 0.5
    for middle in (3.4, 6.6, 7.5, 8.6, 9.7):
        lid_ = np.hypot((wide - middle) / 1.7, (t - 0.42) * long) - 0.09
        seam(k[upper], lid_[upper], width=0.03)

    # The tailplane, the fin and what moves on them, with the ribs under its skin and the trim tabs.
    level = np.nonzero(is_("tail") & (np.abs(ny) > 0.6) & (out > 0.3))[0]
    t = chord([row[:3] for row in TAILPLANE], out[level], z[level])
    for rib in (1.3, 2.5, 3.8, 5.02):
        seam(level, out[level] - rib)
        rivets(level, out[level] - rib - 0.055, z[level])
    long = np.interp(out[level], [row[0] for row in TAILPLANE], [row[2] - row[1] for row in TAILPLANE])
    for share_ in (0.12, 0.36):
        seam(level, (t - share_) * long)
        rivets(level, (t - share_) * long - 0.055, out[level])
    fin = np.nonzero(is_("tail") & (np.abs(nx) > 0.6) & (y > 2.0))[0]
    lead = np.interp(y[fin], [row[0] for row in FIN], [row[1] for row in FIN])
    for rib in (2.95, 3.95, 5.0, 6.05, 7.12):
        # The fin's ribs lie square to its leading edge, not level.
        off = y[fin] - rib - 0.18 * (z[fin] - 12.0)
        seam(fin, off)
        rivets(fin, off - 0.055, z[fin])
    for back_ in (0.32, 1.5):
        there = z[fin] < 13.2
        seam(fin[there], (z[fin] - lead - back_)[there] * 0.86)
        rivets(fin[there], (z[fin] - lead - back_)[there] * 0.86 - 0.055, y[fin][there])
    for name, along, pitch in (("aileron_L", out, 0.36), ("elevator", out, 0.36), ("rudder", y, 0.34)):
        k = np.nonzero(is_(name))[0]
        rivets(k, (along[k] / pitch % 1.0 - 0.5) * pitch, z[k])
    for name, box_, along in (("aileron_L", (1.95, 2.6, 8.3, 9.5), out), ("elevator", (13.4, 14.3, 1.7, 3.3), out), ("rudder", (13.98, 14.8, 3.3, 5.2), y)):
        k = np.nonzero(is_(name))[0]
        seam(k, rounded_box(z[k], along[k], box_, 0.01), width=0.04, deep=0.008)

    # The engines' cowlings: their frames and long seams, the intake under the spinner, and the exhaust low on the outer side.
    k = np.nonzero(is_("nacelles") & (np.abs(nz) < 0.85))[0]
    aside, cz, cy = out[k] - PROP_HUB[0], z[k], y[k]
    round_ = np.arctan2(cy - 1.28, aside) * 0.75
    for frame in NACELLE_FRAMES:
        seam(k, cz - frame)
        rivets(k, cz - frame - 0.05, round_, pitch=0.11)
    for height in (1.7, 1.02):
        there = np.abs(ny[k]) < 0.9
        seam(k[there], (cy - height)[there])
        rivets(k[there], (cy - height)[there] + 0.05, cz[there])
    flank = np.abs(nx[k]) > 0.5
    for box_ in ((-1.5, -1.15, 0.72, 0.95), (-2.35, -1.95, 1.2, 1.5)):
        inside = -rounded_box(cz[flank], cy[flank], box_, 0.03)
        r.height[k[flank]] -= 0.02 * ramp(0.0, 0.02, inside) * ((cy[flank] * 22.0) % 1.0 > 0.35)
        ink("slot", k[flank], ramp(0.0, 0.02, inside) * ((cy[flank] * 22.0) % 1.0 > 0.35))
    pipe = 1.0 - np.hypot((cz - 0.95) / 0.3, (cy - 0.98) / 0.15)
    ink("mouth", k, ramp(0.0, 0.2, np.where(flank, pipe, -1.0)))
    ink("scorch", k, ramp(-1.1, 0.1, np.where(flank, pipe, -9.0)))
    r.height[k] -= 0.03 * ramp(0.0, 0.3, np.where(flank, pipe, -1.0))
    lip = np.nonzero(is_("nacelles") & (z < -2.4))[0]
    chin = 1.0 - np.hypot((out[lip] - PROP_HUB[0]) / 0.3, (y[lip] - 0.71) / 0.1)
    chin = np.where(z[lip] < -2.8, chin, -1.0)
    r.height[lip] -= 0.03 * ramp(0.0, 0.3, chin)
    ink("mouth", lip, ramp(0.0, 0.15, chin))

    # Inside the hold: its frames and stringers, the windows, the doors, the floor's planks, rails and lashing points.
    k = np.nonzero(is_("lining") & (r.facing[:, 1] ** 2 < 0.8))[0]
    k = k[~((z[k] < BULKHEAD) & (y[k] > DECK - 0.14))]
    walls = k[ny[k] < 0.9]
    raised(walls, (z[walls] / STEP % 1.0 - 0.5) * STEP, 0.09, 0.03)
    ink("rib", walls, 1.0 - ramp(0.03, 0.05, np.abs((z[walls] / STEP % 1.0 - 0.5) * STEP)))
    for height in (-1.05, -0.35, 0.45, 1.0):
        there = np.abs(ny[walls]) < 0.8
        raised(walls[there], y[walls][there] - height, 0.05, 0.014)
    for at_z, at_y in PORTS:
        port(walls, PORT + 0.02 - np.hypot(z[walls] - at_z, y[walls] - at_y))
    off = rounded_box(z[walls], y[walls], REAR_DOOR, 0.1)
    raised(walls, off, 0.08, 0.03)
    seam(walls, off - 0.05, width=0.04)
    planks = np.nonzero(is_("lining") & (ny > 0.9) & (y < -1.0) | is_("ramp") & (ny > 0.8))[0]
    seam(planks, (out[planks] / 0.42 % 1.0 - 0.5) * 0.42, width=0.03, deep=0.008)
    for rail in (0.55, 1.4):
        raised(planks, out[planks] - rail, 0.1, 0.018)
        ink("rail", planks, 1.0 - ramp(0.03, 0.055, np.abs(out[planks] - rail)))
    ring_ = np.hypot(out[planks] - 0.98, (z[planks] / 0.9 % 1.0 - 0.5) * 0.9)
    raised(planks, ring_ - 0.06, 0.04, 0.012)
    ink("slot", planks, 0.9 * (ring_ < 0.045))
    slope = planks[is_("ramp")[planks]]
    raised(slope, (z[slope] / 0.28 % 1.0 - 0.5) * 0.28, 0.06, 0.012)
    door_in = np.nonzero(is_("ramp_upper") & (ny > 0.6))[0]
    raised(door_in, (z[door_in] / 0.5 % 1.0 - 0.5) * 0.5, 0.08, 0.02)
    raised(door_in, (out[door_in] / 0.7 % 1.0 - 0.5) * 0.7, 0.08, 0.02)
    # Its outer skin, and the ramp's.
    skins = np.nonzero(is_("ramp", "ramp_upper") & (ny < -0.3))[0]
    for frame in FRAMES:
        rivets(skins, z[skins] - frame, x[skins])
    for line_ in (0.0, 0.8):
        seam(skins, out[skins] - line_)
        rivets(skins, out[skins] - line_ - 0.055, z[skins])
    # The walls across it: the one under the flight deck, and the bulkhead over it with its door and its ladder.
    front_ = np.nonzero(is_("lining") & (nz > 0.9) & (z < -5))[0]
    seam(front_, rounded_box(x[front_], y[front_], (-0.42, 0.42, -0.1, 1.38), 0.08), width=0.05, deep=0.012)
    for line_ in (0.75, 1.4):
        raised(front_, out[front_] - line_, 0.07, 0.02)
    back = np.nonzero(is_("lining") & (nz < -0.9) & (z < -5) & (y > DECK))[0]
    seam(back, rounded_box(x[back], y[back], (-0.42, 0.42, -0.06, 1.62), 0.08), width=0.05, deep=0.012)
    # The flight deck's walls: padded, in panels.
    cabin_ = np.nonzero(is_("lining") & (z < BULKHEAD - 0.01) & (y > DECK + 0.01) & (np.abs(nz) < 0.8))[0]
    seam(cabin_, ((z[cabin_] + 0.1) / 0.7 % 1.0 - 0.5) * 0.7, width=0.03)
    seam(cabin_, (y[cabin_] / 0.55 % 1.0 - 0.5) * 0.55, width=0.03)

    # The wheels: the grooves round the tread, and the hubs' bolts.
    for name, at_z, foot, radius, middle in (("gear_L", MAIN_Z[0], MAIN_FOOT, WHEEL_RADIUS, WHEEL_X), ("gear_L2", MAIN_Z[1], MAIN_FOOT, WHEEL_RADIUS, WHEEL_X), ("gear_nose", NOSE_Z, NOSE_FOOT, NOSE_WHEEL_RADIUS, NOSE_WHEEL_X * 0.72)):
        k = np.nonzero(is_(name))[0]
        up, along = y[k] + foot - radius, z[k] - at_z
        away = np.hypot(up, along)
        aside = out[k] - middle
        tread = k[(away > 0.9 * radius) & (away < 1.1 * radius)]
        rows_ = np.abs((out[tread] - middle) / 0.075 % 1.0 - 0.5) > 0.38
        r.height[tread] -= 0.008 * rows_
        ink("tread", tread, 0.7 * rows_)
        turn = np.arctan2(up, along)
        bolts = np.hypot(away - 0.27 * radius, (turn / (math.pi / 4) % 1.0 - 0.5) * (math.pi / 4) * 0.27 * radius) / 0.024
        hubs = (away < 0.5 * radius) & (np.abs(nx[k]) > 0.5)
        r.height[k[hubs]] += 0.012 * np.sqrt(np.clip(1.0 - bolts[hubs] ** 2, 0.0, 1.0))
        ink("rivet", k[hubs], np.sqrt(np.clip(1.0 - bolts[hubs] ** 2, 0.0, 1.0)))


def colours(coat):
    """The paint, a `skin.Coat`: one coat all over, what is glass or bare or painted another colour, and then the wear."""
    n = baked.numbers
    place_ = coat.place
    x, y, z = place_[:, 0], place_[:, 2], -place_[:, 1]
    nx, ny, nz = coat.facing[:, 0], coat.facing[:, 2], -coat.facing[:, 1]
    out = np.abs(x)
    is_ = lambda *names: np.isin(coat.part, [n[name] for name in names])
    layer = lambda name: marks.get(name, np.zeros(len(x), dtype=np.float32))
    painted = coat.of == PAINT
    flow = lambda across, along: place_ * np.array((across, along, across), dtype=np.float32)

    # The dark patch at the foot of the fin's leading edge, where the ice is kept off.
    lead = np.interp(y, [row[0] for row in FIN], [row[1] for row in FIN])
    coat.lay(is_("tail") * painted * (np.abs(nx) > 0.3) * ramp(-0.01, 0.01, 0.72 - (z - lead)) * ramp(-0.01, 0.01, y - 2.9) * ramp(-0.01, 0.01, 3.8 - y), linear((0.36, 0.38, 0.38)))
    # The propellers: dark blades with pale tips.
    hub_ = np.hypot(out - PROP_HUB[0], y - PROP_HUB[1])
    blades = is_("prop_L") & (coat.of == DARK)
    coat.lay(blades * ramp(0.5, 0.56, hub_), linear((0.29, 0.3, 0.31)))
    coat.lay(blades * ramp(2.16, 2.18, hub_), linear((0.78, 0.79, 0.77)))

    # Paint that has weathered unevenly, bleached where the sun has it and grimier under the belly.
    coat.colour *= (0.9 + 0.2 * skin.lumps(place_ * 0.45, 1))[:, None] * (0.965 + 0.07 * skin.noise(place_ * 6.0, 5))[:, None]
    # Each sheet of the skin has faded a little by itself.
    panels = np.floor(z / 1.55) * 7.0 + np.floor((y + 0.4 * out) / 0.85) * 3.0 + np.floor(out / 1.9)
    tone = np.modf(np.abs(np.sin(panels * 12.9898) * 43758.5453))[0].astype(np.float32)
    coat.colour *= (1.0 + (0.07 * tone - 0.035) * painted)[:, None]
    coat.colour *= (1.0 + 0.08 * np.clip(ny, 0.0, 1.0) * painted)[:, None]
    # Dirt drawn back by the wind, off the seams and over the belly.
    streaks = ramp(0.55, 0.8, skin.lumps(flow(5.0, 0.35), 11))
    coat.lay(0.13 * streaks * painted, (0.06, 0.055, 0.04))
    coat.lay(0.2 * ramp(0.4, 0.75, skin.lumps(flow(2.2, 0.7), 17)) * painted * (ny < -0.4), (0.07, 0.065, 0.05))
    # Soot from the exhausts, back along the cowlings and under the wings behind them.
    behind = np.clip((z - 0.6) / 0.6, 0.0, 1.0) * np.clip((3.6 - z) / 2.4, 0.0, 1.0)
    trail = np.where(is_("nacelles"), np.exp(-(((y - 0.98 - 0.35 * np.clip(z - 0.9, 0, 3)) / 0.32) ** 2)) * (np.abs(nx) > 0.2), np.exp(-(((np.abs(out - PROP_HUB[0]) - 0.42) / 0.3) ** 2)) * (ny < -0.3))
    soot = behind * trail * is_("nacelles", "centre", "wing_L")
    coat.lay(0.6 * soot * (0.55 + 0.7 * skin.lumps(flow(4.0, 0.9), 61)) * painted, (0.05, 0.042, 0.032))
    coat.lay(0.5 * layer("scorch") * painted, (0.045, 0.038, 0.03))
    # Oil and brake dust round the wheels.
    dusty = is_("fairings", "gear_L_door") * ramp(-1.35, -2.05, y) * ramp(0.35, 0.65, skin.lumps(flow(3.0, 1.2), 71))
    coat.lay(0.3 * dusty * painted, (0.06, 0.05, 0.035))
    # Rubbed lighter along its edges and leading edges, chipped here and there round the doors and the ramp.
    rubbed = ramp(0.015, 0.1, coat.edge)
    coat.lay(0.2 * rubbed * painted, np.minimum(coat.colour * 1.6 + 0.02, 0.6))
    flecks = ramp(0.7, 0.73, skin.lumps(place_ * 14.0, 41))
    coat.lay(0.45 * flecks * np.maximum(0.6 * rubbed, 0.35 * layer("seam")) * painted, (0.36, 0.36, 0.34))

    # What the relief drew: seams and rivets, and the dark of the openings.
    coat.colour *= (1.0 - layer("seam") * (0.24 + 0.24 * skin.lumps(place_ * 0.9, 23)))[:, None] * (1.0 - 0.1 * layer("rivet"))[:, None]
    coat.lay(0.93 * np.maximum(layer("slot"), layer("mouth")), (0.012, 0.013, 0.014))
    glint = 0.6 + 0.4 * skin.lumps(place_ * np.array((2.0, 2.0, 3.0), dtype=np.float32), 53)
    outside = is_("body")
    coat.lay(layer("pane") * outside, np.array((0.045, 0.062, 0.075), dtype=np.float32) * glint[:, None])
    # From inside the daylight shows in them.
    coat.lay(layer("pane") * ~outside, linear((0.8, 0.86, 0.9)))

    # Inside: the frames a shade lighter, the floor scuffed by tracks, its rails bare, and a yellow line down its sides.
    hold_ = is_("lining") & (coat.of == LINING)
    coat.colour *= (1.0 + 0.1 * layer("rib") * hold_)[:, None]
    coat.lay(0.25 * ramp(0.45, 0.75, skin.lumps(place_ * 1.3, 27)) * hold_ * ramp(0.4, -1.7, y), (0.13, 0.125, 0.1))
    boards = coat.of == PLANKS
    coat.lay(0.8 * layer("rail") * boards, (0.3, 0.31, 0.31))
    tracks = np.exp(-(((out - 1.3) / 0.28) ** 2)) * ramp(0.4, 0.7, skin.lumps(flow(7.0, 0.5), 31))
    coat.lay(0.5 * tracks * boards, (0.3, 0.29, 0.26))
    stripe = (np.abs(out - 1.7) < 0.03) * is_("lining") * (ny > 0.9)
    stripe = np.maximum(stripe, (np.abs(z - 4.93) < 0.045) * (((x + 50.0) / 0.3) % 1.0 < 0.5) * is_("lining") * (ny > 0.9))
    coat.lay(0.75 * stripe * boards * (0.6 + 0.4 * ramp(0.35, 0.5, skin.lumps(place_ * 5.0, 37))), linear((0.82, 0.66, 0.14)))
    # The instruments.
    panel = surface.Wall(None, lambda u, h: at(u, 0.52 + h, PANEL_Z + 0.03), at(0.0, 0.5, -12.0))
    coat.mark(panel, 0.0, 0.0, 1.9, 0.44, skin.dials(2, 9, 5), opacity=0.95)

    # Tyres grey with dust, and the blades worn at their leading edges.
    tyre = coat.of == TYRE
    coat.lay(0.45 * ramp(0.35, 0.7, skin.lumps(place_ * 5.0, 81)) * tyre, (0.085, 0.075, 0.06))
    coat.lay(0.6 * layer("tread"), (0.012, 0.011, 0.01))
    coat.lay(0.35 * ramp(0.02, 0.1, coat.edge) * blades, (0.2, 0.2, 0.2))
    coat.lay(0.3 * ramp(0.4, 0.7, skin.lumps(place_ * 6.0, 85)) * (coat.of == HUB), (0.12, 0.11, 0.09))
    # Seams and slots are dark, and what is shut in from the light is grimy: the Quest draws no other shade there.
    coat.colour *= (1.0 - 0.35 * ramp(0.004, 0.014, -coat.height))[:, None]
    low = np.where(is_("lining", "ramp", "ramp_upper"), 0.62, 0.5)
    coat.colour *= (low + (1.0 - low) * np.clip(coat.sky, 0.0, 1.0) ** 0.8)[:, None]


def share(middle, normal):
    """How much of its fineness each face keeps: more for the instruments and for the hold, which is seen from inside,
    and less for the wells and what looks down."""
    x, y, z = abs(middle.x), middle.z, -middle.y
    if normal.y < -0.95 and abs(z - PANEL_Z) < 0.08 and 0.3 < y < 0.75:
        return 5.0
    if z < BULKHEAD and x < 1.95 and DECK - 0.01 < y < 1.9 and z > -10.1 and normal.dot(Vector((middle.x, 0, y - 0.6))) < 0:
        return 1.5
    if z > HOLD[0] - 0.01 and z < DOOR_END + 0.01 and x < body_out(z, y) - 0.03 and y > FLOOR - 0.01 and y < 1.97:
        return 1.9
    return 0.75 if normal.z < -0.6 else 1.0


moving = [mover for mover, _ in movers]
left = [obj for obj in (*legs, *doors) if "_R" not in obj.name]
right = [obj for obj in (*legs, *doors) if "_R" in obj.name] + [obj for obj in (*wings, *moving) if obj.name.endswith("_R")]
kept = [obj for obj in (*wings, *moving) if not obj.name.endswith("_R")]
GROUPS = [
    # What stays with the airframe shades it; the glass, and what turns or folds, does not.
    [*shells, fixed_obj, *kept, bars_obj],
    [prop_obj],
    *([obj] for obj in (*left, *hatches)),
]
if not PLAIN:
    drawn = [obj for group in GROUPS for obj in group]
    # No piece is longer than a few metres, so that the longest does not hold the rest to its scale.
    pieces = lambda middle: (int((middle.y + 40.0) // 6.8) + int(abs(middle.x) // 6.0)) % 2 == 1
    surface.unwrap(drawn, {obj.name: group for group in GROUPS for obj in group}, CLEAR, coarse=share, cut=pieces, quarters=True)
    surface.lay_as(right, [*left, *kept])
    baked = surface.Bake([(group, []) for group in GROUPS], [rough for *_, rough in FINISHES], CLEAR, SIDE, size=1.6)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))
    picture = baked.coat([colour for _, colour, _ in FINISHES], colours, keep=arg("--keep"))
    skin.dress([*drawn, *right], [m for k, m in enumerate(MATERIALS) if k not in CLEAR], picture, "airframe")

# What does not move by itself is one part, which is one draw of each material.
bpy.ops.object.select_all(action="DESELECT")
for obj in (fixed_obj, *shells, bars_obj, glass_obj):
    obj.select_set(True)
for obj in cockpit_objs:
    if obj.parent is body_obj:
        obj.parent = fixed_obj
bpy.context.view_layer.objects.active = fixed_obj
bpy.ops.object.join()


def under(obj, parent):
    """Hangs `obj` on `parent`, where it is."""
    place_ = obj.matrix_world.translation.copy()
    obj.parent = parent
    obj.location = place_ - parent.matrix_world.translation


bpy.context.view_layer.update()
for mover, wing in movers:
    under(mover, wing or fixed_obj)
for obj in (*wings, prop_obj, prop_other, *legs, *doors, *hatches):
    under(obj, fixed_obj)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
objects = [fixed_obj, *wings, *(mover for mover, _ in movers), prop_obj, prop_other, *legs, *doors, *hatches]
export(OUT)
triangles = lambda o: sum(len(p.vertices) - 2 for p in o.data.polygons)
print("tris:", sum(map(triangles, objects + cockpit_objs)), ", ".join(f"{o.name} {triangles(o)}" for o in objects), f"cockpit {sum(map(triangles, cockpit_objs))}")
print("wrote", OUT)


def load(kind, z):
    """A vehicle of the game's in the hold, for the pictures: its middle at `z`, standing on the floor."""
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=os.path.join(HERE, "../../client/public/models", f"{kind}.glb"))
    new = [obj for obj in bpy.data.objects if obj not in before]
    for obj in new:
        if obj.parent is None or obj.parent in before:
            obj.location = obj.location + at(0, FLOOR + 1.1, z)
    return new


def preview(directory):
    """Renders it from its sides, ends and corners, in flight, and with its ramp open and its load in, into `directory`."""
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL" if PLAIN else "TEXTURE"
    scene.display.shading.show_backface_culling = True
    scene.display.shading.background_type, scene.display.shading.background_color = "VIEWPORT", (0.55, 0.6, 0.65)
    scene.view_settings.exposure = 0.9
    MATERIALS[GLASS].diffuse_color[3] = 0.35
    scene.render.resolution_x, scene.render.resolution_y = 1600, 900
    cam_data = bpy.data.cameras.new("cam")
    cam_data.clip_start = 0.05
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam

    def shot(name, eye, target, scale=0, lens=40):
        cam_data.type, cam_data.lens = "ORTHO" if scale else "PERSP", lens
        cam_data.ortho_scale = scale or 1.0
        cam.location = eye
        cam.rotation_euler = (0.0, 0.0, math.pi / 2) if name == "top" else (target - eye).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)

    def fold(of):
        for name, axis, angle, kind in FOLDS:
            if kind == of:
                bpy.data.objects[name].rotation_mode = "QUATERNION"
                bpy.data.objects[name].rotation_quaternion = Matrix.Rotation(angle, 3, axis).to_quaternion()

    middle = at(0, 1.5, 1.5)
    shot("side", at(-40, 1.5, 1.5), middle, 29.0)
    shot("front", at(0, 1.5, -40), middle, 26.0)
    shot("top", at(0, 40, 1.5), middle, 46.0)
    shot("three", at(-17, 6, -22), at(0, 0.6, -0.5))
    shot("under", at(-14, -6, -16), at(0, 0.2, 0))
    shot("rear", at(14, 5, 25), at(0, 1.2, 3))
    shot("windows", at(-4.5, 2.8, -14.0), at(0, 0.6, -9.6))
    shot("gear", at(-8.5, -1.9, -3.2), at(-1.5, -1.4, 0.4))
    shot("tail", at(6, -1.5, 19), at(0.5, 1.5, 12.0))
    shot("engine", at(-9.5, 2.6, -7.5), at(-5.25, 1.3, -1.5))
    shot("pilot", at(-0.62, 1.15, -9.0), at(-0.4, 0.85, -10.0), lens=16)
    shot("rider", at(-0.45, 1.1, -7.35), at(0.1, 0.9, -10.0), lens=16)
    fold("gear")
    shot("flight", at(-15, -4, -15), at(0, 0.6, 0.0))
    shot("folded", at(-9, -7, -4), at(0, -1.5, -2.0))
    fold("ramp")
    shot("tail_open", at(1.2, -0.6, 7.6), at(0.0, 1.5, 11.0), lens=18)
    shot("ramp", at(5, 0.5, 19), at(0, 0.2, 7.5))
    shot("hold", at(0.2, 0.0, 10.5), at(0, -0.4, 0.0), lens=20)
    shot("inside", at(1.0, 0.2, -6.0), at(0, 0.0, 6.0), lens=18)
    load("strf", 1.65)
    load("pbv", -4.45)
    shot("loaded", at(4, 1.5, 17), at(0, 0.0, 6.0))
    shot("aft", at(0, -0.3, 30), at(0, -0.3, 0), 6.5)


if PREVIEW:
    preview(PREVIEW)
