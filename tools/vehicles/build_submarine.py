"""
Builds the submarine (`submarine.glb`): a small diesel-electric boat in the Swedish manner, a round grey hull,
red under, with an elliptical bow and a long tapering stern, a flat casing along its back, an aerofoil sail
carrying its diving planes, four tail fins in an X and a bronze screw.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_submarine.py

Shapes are given in the game's frame (`gameframe.py`), the origin at the middle of its collider. Nodes the
game looks up by name:
  `prop`       the screw, which both clients spin
  `periscope`  the periscope, lowered, its origin on its mast's axis, which the browser raises out of the
               sail and turns with its officer's look
  `lid_0`..`lid_3`  each launch tube's round lid, its origin on its hinge at the lid's forward edge, which
               the browser swings open while the tube is empty
The materials `port_lamp` and `starboard_lamp` are the running lights, unlit.
"""

import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from mathutils import Matrix, Vector

from common import MATERIALS
from gameframe import MODELS, Node, colour, consts, export, fresh

C = consts()
PI = math.pi

_, HY, HZ = C["SUB_HALF_EXTENTS"]
BOW = C["SUB_BOW"]
SAIL_HALF = C["SUB_SAIL_HALF"]
SAIL_Z = C["SUB_SAIL_Z"]
SAIL_TOP = HY + 2 * SAIL_HALF[1]  # the sail's top
MAST_OUT = C["SUB_MAST_HEIGHT"] - SAIL_TOP  # how far the periscope stands out of the sail when raised
LID = 0.32  # a tube's round lid's radius
BLADES = 5  # of the screw
BLADE_PITCH = 0.6  # how far each blade is twisted out of the screw's disc, radians
# The pressure hull: round, `HULL_R` in radius along its middle, its axis a little under the box's so its
# keel is the box's bottom; its bow an ellipse `BOW` long, and from `STERN_FROM` drawing in to `TAIL_R` at
# the screw.
HULL_R = 1.24
HULL_Y = HULL_R - HY
STERN_FROM = 3.0
STERN_END = HZ - 0.1
TAIL_R = 0.16
ROUND = 16  # points round the hull
BELLY = (4, 11)  # the first and last strip round it, counted from the top, painted as its belly
# The casing on the hull's back, bow to stern: where each section is, half its deck's width and its deck's
# height; how far its sides go down into the hull, and how far they flare out by there.
CASING = ((-9.6, 0.1, 1.02), (-8.6, 0.55, 1.24), (-7.4, 0.9, HY), (5.5, 0.9, HY), (6.8, 0.6, 1.2), (7.9, 0.12, 0.86))
CASING_DEEP = 0.75
CASING_FLARE = 0.1
# The sail's plan, `SAIL_LENGTH` long from its rounded nose to its sharp tail, the nose `SAIL_NOSE` ahead of
# `SUB_SAIL_Z`; and its sections from its foot in the casing up to its rounded top: height and share of
# its plan.
SAIL_LENGTH = 4.4
SAIL_NOSE = 2.3
SAIL_RINGS = ((HY - 0.2, 1.0), (SAIL_TOP - 0.35, 0.93), (SAIL_TOP - 0.1, 0.86), (SAIL_TOP, 0.72))

fresh()
MATERIALS[:] = [
    colour("hull", 0x3B4046),
    colour("deck", 0x23272A),
    colour("belly", 0x6A2B27),
    colour("mark", 0xC9CDC8),
    colour("hole", 0x0D0F11),
    colour("bronze", 0x9A7436),
    colour("lens", 0x9FD4FF),
    colour("port_lamp", 0xFF3020),
    colour("starboard_lamp", 0x30FF60),
]
HULL, DECK, BELLY_RED, MARK, HOLE, BRONZE, LENS, PORT, STARBOARD = range(9)


def middle(points):
    return sum((Vector(p) for p in points), Vector()) / len(points)


def face(node, points, inside, mat):
    """A flat, convex face through `points`, turned to face away from `inside`."""
    node.polygon([Vector(p) for p in points], mat, outward=Vector(points[0]) - Vector(inside))


def prism(node, lower, upper, mat, cap=None, buried=False):
    """A solid between two loops of as many points: its sides in `mat`, its upper end in `cap`, and its lower
    one too unless it is `buried`."""
    cap = mat if cap is None else cap
    inside = middle(lower + upper)
    for i in range(len(lower)):
        j = (i + 1) % len(lower)
        face(node, [lower[i], lower[j], upper[j], upper[i]], inside, mat)
    face(node, upper, inside, cap)
    if not buried:
        face(node, lower, inside, cap)


def plate(node, at, facing, width, height, mat, proud=0.012):
    """A small flat panel `width` by `height` lying on a surface at `at` that faces along `facing`, stood
    `proud` of it."""
    n = Vector(facing).normalized()
    across = Vector((0, 1, 0)).cross(n).normalized()
    up = n.cross(across)
    at = Vector(at)

    def corner(u, v):
        return at + n * proud + across * (u * width / 2) + up * (v * height / 2)

    face(node, [corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1)], at - n, mat)


def ring(x, y, z, radius, count):
    """A flat ring of `count` points, `radius` round (x, y, z)."""
    return [Vector((x + radius * math.sin(2 * PI * i / count), y, z + radius * math.cos(2 * PI * i / count))) for i in range(count)]


def girth(z):
    """The hull's radius at `z`."""
    bow = -HZ + BOW
    if z < bow:
        return HULL_R * math.sqrt(max(0, 1 - ((bow - z) / BOW) ** 2))
    if z > STERN_FROM:
        return TAIL_R + (HULL_R - TAIL_R) * (1 - min(1, (z - STERN_FROM) / (STERN_END - STERN_FROM)) ** 1.9)
    return HULL_R


def hull_loop(z):
    """The hull's section at `z`."""
    r = girth(z)
    return [Vector((r * math.sin(2 * PI * k / ROUND), HULL_Y + r * math.cos(2 * PI * k / ROUND), z)) for k in range(ROUND)]


def sail_half(u):
    """Half the sail's width `u` of the way from its nose to its tail: an aerofoil's thickness."""
    return SAIL_HALF[0] * 10 * (0.2969 * math.sqrt(u) - 0.126 * u - 0.3516 * u**2 + 0.2843 * u**3 - 0.1036 * u**4)


def sail_plan():
    """The sail's outline at full size, in its own frame, round from the nose down the starboard side to the
    tail and back up the port side, with the way out from it at each point (x, z, nx, nz)."""
    side = 8
    points = []
    for i in range(side * 2):
        j = i if i <= side else side * 2 - i
        u = (1 - math.cos(PI * j / side)) / 2
        points.append(((1 if i <= side else -1) * max(0, sail_half(u)), -SAIL_NOSE + u * SAIL_LENGTH))
    out = []
    for i, (x, z) in enumerate(points):
        before, after = points[i - 1], points[(i + 1) % len(points)]
        nx, nz = after[1] - before[1], -(after[0] - before[0])
        if nx * x + nz * (z - (SAIL_LENGTH / 2 - SAIL_NOSE)) < 0:
            nx, nz = -nx, -nz
        length = math.hypot(nx, nz) or 1
        out.append((x, z, nx / length, nz / length))
    return out


sub = Node("submarine")

# The hull, closer sections where it curves; grey above and red under, and dark at the screw's end.
stations = [-HZ, -HZ + 0.08, -HZ + 0.3, -HZ + 0.7, -HZ + 1.3, -HZ + 2.1, -HZ + BOW, STERN_FROM, 4.2, 5.4, 6.6, 7.8, 9, 10, STERN_END]
sub.loft([hull_loop(z) for z in stations], lambda strip: BELLY_RED if BELLY[0] <= strip <= BELLY[1] else HULL)
face(sub, hull_loop(STERN_END), (0, HULL_Y, 0), HOLE)

# The casing: a flat walkway on the hull's back, its sides going down into it.
def section(z, half, top):
    return [Vector((-half, top, z)), Vector((half, top, z)), Vector((half + CASING_FLARE, top - CASING_DEEP, z)), Vector((-half - CASING_FLARE, top - CASING_DEEP, z))]


for a, b in zip(CASING, CASING[1:]):
    near, far = section(*a), section(*b)
    inside = middle(near + far)
    face(sub, [near[0], near[1], far[1], far[0]], inside, DECK)
    face(sub, [near[1], near[2], far[2], far[1]], inside, HULL)
    face(sub, [near[3], near[0], far[0], far[3]], inside, HULL)
face(sub, section(*CASING[0]), (0, 0, 0), HULL)
face(sub, section(*CASING[-1]), (0, 0, 0), HULL)
# A row of limber holes along each side of it, where the sea drains out as it comes up.
wide = CASING[2][1]
z = CASING[2][0] + 0.6
while z < CASING[3][0] - 0.3:
    for side in (-1, 1):
        down = 0.3
        plate(sub, (side * (wide + CASING_FLARE * (down / CASING_DEEP)), HY - down, z), (side * CASING_DEEP, CASING_FLARE, 0), 0.42, 0.13, HOLE)
    z += 0.8

# The sail: an aerofoil in plan, drawn in a little to a rounded top, with the bridge's windows round its nose.
PLAN = sail_plan()
centre = SAIL_Z + SAIL_LENGTH / 2 - SAIL_NOSE


def sail_loop(y, share):
    return [Vector((x * share, y, centre + (z - (SAIL_LENGTH / 2 - SAIL_NOSE)) * share)) for x, z, _, _ in PLAN]


sub.loft([sail_loop(y, share) for y, share in SAIL_RINGS], lambda _: HULL)
face(sub, sail_loop(*SAIL_RINGS[-1]), (0, 0, centre), DECK)
sill = SAIL_TOP - 0.75
for i in (len(PLAN) - 1, 0, 1):
    x, z, nx, nz = PLAN[i]
    plate(sub, (x * 0.94, sill, centre + (z - (SAIL_LENGTH / 2 - SAIL_NOSE)) * 0.94), (nx, 0, nz), 0.2, 0.15, HOLE, 0.03)

# The diving planes on the sail: swept back, thinner and shorter at their tips.
plane_y, plane_z = HY + SAIL_HALF[1] * 1.1, SAIL_Z - 0.9
for side in (-1, 1):

    def chord(x, start, end, thick):
        return [Vector((side * x, plane_y - thick, plane_z + start)), Vector((side * x, plane_y + thick, plane_z + start)), Vector((side * x, plane_y + thick, plane_z + end)), Vector((side * x, plane_y - thick, plane_z + end))]

    prism(sub, chord(0.3, -0.5, 0.6, 0.05), chord(1.75, -0.1, 0.5, 0.02), DECK)

# The tail: four fins in an X, as Swedish boats wear them, clear of the bed and the quay.
for fin in range(4):
    turn = PI / 4 + fin * PI / 2
    sin, cos = math.sin(turn), math.cos(turn)

    def fin_chord(out, start, end, thick):
        return [Vector((a * cos + out * sin, HULL_Y - a * sin + out * cos, z)) for a, z in ((-thick, start), (thick, start), (thick, end), (-thick, end))]

    prism(sub, fin_chord(0.25, 8.5, 10.1, 0.06), fin_chord(1.45, 9.3, 10, 0.025), DECK)

# Each launch tube: a coaming round a dark mouth in the deck, and its lid, hinged at its forward edge.
for k, (x, y, z) in enumerate(C["SUB_TUBE_AT"]):
    prism(sub, ring(x, y, z, LID + 0.05, 12), ring(x, y + 0.05, z, LID + 0.03, 12), HULL, buried=True)
    face(sub, ring(x, y + 0.055, z, LID - 0.05, 12), (x, y - 1, z), HOLE)
    Node(f"lid_{k}", sub, at=(x, y + 0.08, z - LID)).cylinder(LID, LID, 0.05, 12, DECK, at=(0, 0, LID))
# The hatches fore and aft, each in its white rescue ring.
for z in (-7, 4):
    face(sub, ring(0, HY + 0.006, z, 0.52, 14), (0, 0, z), MARK)
    face(sub, ring(0, HY + 0.012, z, 0.42, 14), (0, 0, z), DECK)
    prism(sub, ring(0, HY, z, 0.33, 12), ring(0, HY + 0.07, z, 0.3, 12), HULL, buried=True)

# The screw behind the tail: skewed blades round a hub.
screw = Node("prop", sub, at=(0, HULL_Y, HZ + 0.15))
screw.cylinder(0.16, 0.16, 0.36, 10, BRONZE, shape=Matrix.Rotation(PI / 2, 4, "X"))
screw.cylinder(0.16, 0.02, 0.3, 10, BRONZE, at=(0, 0, 0.33), shape=Matrix.Rotation(PI / 2, 4, "X"))
for i in range(BLADES):
    arm = Matrix.Rotation(2 * PI * i / BLADES, 3, "Z")
    screw.box((0.3, 0.6, 0.04), BRONZE, at=arm @ Vector((0, 0.42, 0)), quaternion=(arm @ Matrix.Rotation(BLADE_PITCH, 3, "Y")).to_quaternion())

# The periscope, lowered into the sail, looking along -Z.
periscope = Node("periscope", sub, at=(0, SAIL_TOP - MAST_OUT, SAIL_Z))
periscope.cylinder(0.08, 0.1, 2.6, 8, DECK, at=(0, MAST_OUT - 1.3, 0))
periscope.box((0.2, 0.28, 0.32), DECK, at=(0, MAST_OUT + 0.05, 0))
periscope.box((0.14, 0.1, 0.02), LENS, at=(0, MAST_OUT + 0.08, -0.17))

# What stands on the sail for good: the snorkel with its head valve, a whip aerial, and the running lights
# on its sides.
sub.cylinder(0.1, 0.12, 0.7, 8, DECK, at=(0, SAIL_TOP + 0.3, SAIL_Z + 0.75))
sub.box((0.26, 0.16, 0.34), DECK, at=(0, SAIL_TOP + 0.7, SAIL_Z + 0.78))
sub.cylinder(0.015, 0.03, 1.5, 5, DECK, at=(0, SAIL_TOP + 0.7, SAIL_Z + 1.3))
lamp_at = SAIL_Z - 1.2
lamp_out = sail_half((lamp_at - SAIL_Z + SAIL_NOSE) / SAIL_LENGTH) * 0.93
sub.box((0.05, 0.09, 0.14), PORT, at=(-lamp_out, SAIL_TOP - 0.55, lamp_at))
sub.box((0.05, 0.09, 0.14), STARBOARD, at=(lamp_out, SAIL_TOP - 0.55, lamp_at))

export([sub], os.path.join(MODELS, "submarine.glb"))
