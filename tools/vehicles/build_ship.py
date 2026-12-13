"""
Builds the pirate brig (`ship.glb`): a dark hull with an ochre wale and a red bottom, tapering to its stem
and rising at bow and stern, a plank deck inside its bulwarks, one mast with its yard, a bowsprit, the helm
at the stern and a black flag at the masthead. Her guns are vehicles of their own (`build_guns.py`).

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_ship.py

Shapes are given in the game's frame (`gameframe.py`), the origin at the middle of her collider. Nodes the
game looks up by name:
  `yard`        the yard, its origin on the mast, which the browser braces round to the wind, the sail
                set under it; `furled` on it is the sail furled, shown while nobody has the helm
  `flag`        the flag's pole at the masthead, which the browser turns downwind; `flag_cloth` on it is
                the flag hanging still, which the browser swaps for one that flutters
The material `lamp` is the stern lantern, unlit.
"""

import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from mathutils import Matrix, Vector

from common import MATERIALS
from gameframe import MODELS, Node, colour, consts, export, facing, fresh

C = consts()
PI = math.pi

HX, HY, HZ = C["SHIP_HALF_EXTENTS"]
BOW = C["SHIP_BOW"]
DECK_Y = C["SHIP_DECK_Y"]
THICK = C["SHIP_BULWARK_THICK"]
MAST_HEIGHT = C["SHIP_MAST_HEIGHT"]
MAST_Z = C["SHIP_MAST_Z"]
# Her depth, length and mast against the brig these shapes were first drawn for, which was 2.2 m deep,
# 18 m long and had a 12 m mast.
S = HY / 1.1
L = HZ / 9
M = MAST_HEIGHT / 12
RAIL_Y = DECK_Y + C["SHIP_BULWARK_HEIGHT"]  # the top of the bulwarks, where the sides end
STEM = 0.08  # the stem's half width, as a share of the beam's, as the sim's hull has it
STATIONS = 25
YARD_Y = DECK_Y + 0.85 * MAST_HEIGHT
YARD_LENGTH = 0.77 * MAST_HEIGHT
SAIL_WIDTH = 0.68 * MAST_HEIGHT
PORT_Y = DECK_Y + C["SHIP_GUN_HALF_EXTENTS"][1] + C["SHIP_GUN_PIVOT"][1]  # where a gun's barrel goes through its port

fresh()
MATERIALS[:] = []
SHADES = {}


def shade(hex_colour):
    """The material of a band of the hull in `hex_colour`, made the first time it is asked for."""
    if hex_colour not in SHADES:
        MATERIALS.append(colour(f"hull_{hex_colour:06x}", hex_colour))
        SHADES[hex_colour] = len(MATERIALS) - 1
    return SHADES[hex_colour]


def named(name, hex_colour):
    MATERIALS.append(colour(name, hex_colour))
    return len(MATERIALS) - 1


WOOD = named("wood", 0x5B4028)
CANVAS = named("canvas", 0xE9E0C9)
BLACK = named("black", 0x141414)
BONE = named("bone", 0xF2EFE6)
ROPE = named("rope", 0x4B3F2E)
LAMP = named("lamp", 0xFFCF6A)

# Down the side from the rail: each row's height, how far out it is as a share of the half beam there, and
# the colour of the band below it.
ROWS = (
    (RAIL_Y, 1.0, 0xC49A3C),
    (DECK_Y + 0.3, 1.0, 0x2B1D14),
    (DECK_Y - 0.1, 1.0, 0x4A3222),
    (0.2 * S, 0.97, 0x4A3222),
    (-0.4 * S, 0.9, 0x7A3626),
    (-0.85 * S, 0.68, 0x7A3626),
    (-HY, 0.0, 0x7A3626),
)
DECK, DECK_DARK, INSIDE, RAIL, TRANSOM = 0xA57C4F, 0x9A7348, 0x6E4B2E, 0x3B2A1C, 0x3E2A1C


def beam(z):
    """The half beam at `z` along the hull: tapering in over the bow to the stem, as the sim's does."""
    from_stem = (z + HZ) / BOW
    if from_stem >= 1:
        return HX * (1 - 0.06 * max(0, (z - (HZ - 3 * L)) / (3 * L)))
    return HX * (STEM + (1 - STEM) * from_stem)


def sheer(z):
    """How far the rail rises over its height amidships at `z`: a sheer up to the bow and the stern."""
    return 0.45 * S * max(0, (-z - (HZ - BOW - L)) / (BOW + L)) ** 2 + 0.3 * S * max(0, (z - (HZ - 3 * L)) / (3 * L)) ** 2


def hull(node):
    """The hull, from the rail down to the keel, its deck, the inside of its bulwarks and the rail's cap, the
    transom and the stem, flat-faced."""

    def quad(a, b, c, d, out, hex_colour):
        node.polygon([a, b, c, d], shade(hex_colour), outward=out)

    def z(i):
        return HZ - 2 * HZ * i / (STATIONS - 1)

    def side(i, s):
        return [Vector((s * beam(z(i)) * out, y + sheer(z(i)) if k == 0 else y, z(i))) for k, (y, out, _) in enumerate(ROWS)]

    def inset(p, y, s):
        return Vector((p.x - s * THICK * 2, y, p.z))

    for s in (-1, 1):
        for i in range(STATIONS - 1):
            here, after = side(i, s), side(i + 1, s)
            for k in range(len(ROWS) - 1):
                out = (s, -1 if (here[k].y + here[k + 1].y) / 2 < -0.6 else 0, 0)
                quad(here[k], after[k], after[k + 1], here[k + 1], out, ROWS[k][2])
            top, next_top = here[0], after[0]
            quad(inset(top, DECK_Y, s), inset(next_top, DECK_Y, s), inset(next_top, next_top.y, s), inset(top, top.y, s), (-s, 0, 0), INSIDE)
            quad(top, next_top, inset(next_top, next_top.y, s), inset(top, top.y, s), (0, 1, 0), RAIL)
    # The deck, plank by plank down its length.
    for i in range(STATIONS - 1):
        a, b = beam(z(i)) - THICK * 2, beam(z(i + 1)) - THICK * 2
        quad(Vector((-a, DECK_Y, z(i))), Vector((a, DECK_Y, z(i))), Vector((b, DECK_Y, z(i + 1))), Vector((-b, DECK_Y, z(i + 1))), (0, 1, 0), DECK if i % 2 else DECK_DARK)
    # The transom across the stern, and the narrow stem.
    for i, out in ((0, 1), (STATIONS - 1, -1)):
        left, right = side(i, -1), side(i, 1)
        for k in range(len(ROWS) - 1):
            quad(left[k], right[k], right[k + 1], left[k + 1], (0, 0, out), TRANSOM if out > 0 else ROWS[k][2])


def line(node, a, b, radius, mat):
    """A rope from `a` to `b`, `radius` thick."""
    a, b = Vector(a), Vector(b)
    node.cylinder(radius, radius, 1, 4, mat, at=(a + b) / 2, quaternion=facing(b - a), shape=Matrix.Diagonal((1, (b - a).length, 1, 1)))


ship = Node("ship")
hull(ship)
ship.cylinder(C["SHIP_MAST_RADIUS"] * 0.7, C["SHIP_MAST_RADIUS"], MAST_HEIGHT, 10, WOOD, at=(0, DECK_Y + MAST_HEIGHT / 2, MAST_Z))
ship.cylinder(0.7 * M, 0.6 * M, 0.18, 10, WOOD, at=(0, DECK_Y + MAST_HEIGHT * 0.8, MAST_Z))
ship.cylinder(0.08 * M, 0.12 * M, 2.4 * M, 8, WOOD, at=(0, DECK_Y + MAST_HEIGHT + 1.1 * M, MAST_Z))
ship.cylinder(0.1 * M, 0.16 * M, 6 * L, 8, WOOD, at=(0, RAIL_Y + 0.7 * S, -HZ - 2.2 * L), turned=(0.28, 0, 0), shape=Matrix.Rotation(PI / 2, 4, "X"))
# Stays from the masthead down to the bowsprit's end and to the stern.
masthead = (0, DECK_Y + MAST_HEIGHT, MAST_Z)
for end in ((0, RAIL_Y + 1.5 * S, -HZ - 5 * L), (0, RAIL_Y + 0.3, HZ - 0.3), (HX - 0.1, RAIL_Y, MAST_Z + 1.2), (0.1 - HX, RAIL_Y, MAST_Z + 1.2)):
    line(ship, masthead, end, 0.025, ROPE)

# The helm, facing aft, and the stern lantern.
_, HELM_Y, HELM_Z = C["SHIP_HELM"]
ship.box((0.3, 0.7, 0.3), WOOD, at=(0, DECK_Y + 0.35, HELM_Z - 0.1))
wheel = Node("helm", ship, at=(0, HELM_Y + 0.2, HELM_Z))
wheel.cylinder(0.35, 0.35, 0.05, 16, WOOD, shape=Matrix.Rotation(PI / 2, 4, "X"))
wheel.cylinder(0.1, 0.1, 0.2, 8, WOOD, shape=Matrix.Rotation(PI / 2, 4, "X"))
for angle in (0, PI / 4, PI / 2, 3 * PI / 4):
    wheel.box((0.9, 0.04, 0.04), WOOD, turned=(0, 0, angle))
ship.box((0.3, 0.45, 0.3), LAMP, at=(0, RAIL_Y + 0.4, HZ - 0.2))
# The gunports, outside and in, where her guns' barrels come through the bulwarks.
for z in C["SHIP_GUN_Z"]:
    for side in (-1, 1):
        for x in (beam(z) + 0.01, beam(z) - THICK * 2 - 0.01):
            ship.box((0.03, 0.34, 0.4), BLACK, at=(side * x, PORT_Y, z))

# The yard, which turns about the mast to the wind, with the sail furled on it.
yard = Node("yard", ship, at=(0, YARD_Y, MAST_Z))
yard.cylinder(0.1, 0.1, YARD_LENGTH, 8, WOOD, at=(0, 0, 0.2), shape=Matrix.Rotation(PI / 2, 4, "Z"))
Node("furled", yard, at=(0, -0.2, 0.25)).cylinder(0.28, 0.28, SAIL_WIDTH, 8, CANVAS, shape=Matrix.Rotation(PI / 2, 4, "Z"))

# The black flag at the masthead, hanging from its pole along +X, with its skull and crossed bones on both
# sides. Its cloth is both its faces, so it is seen from either side.
flag = Node("flag", ship, at=(0, DECK_Y + MAST_HEIGHT + 2.2 * M, MAST_Z), scale=0.8)
cloth = Node("flag_cloth", flag)
for j in range(3):
    for i in range(6):
        corners = [Vector((u * 1.3 / 6, -v * 0.85 / 3, 0)) for u, v in ((i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1))]
        cloth.polygon(corners, BLACK, outward=(0, 0, 1))
        cloth.polygon(corners[::-1], BLACK, outward=(0, 0, -1))
for face in (-0.04, 0.04):
    flag.sphere(0.17, 10, 8, BONE, at=(0.65, -0.32, face), shape=Matrix.Diagonal((1, 1, 0.25, 1)))
    for tilt in (0.6, -0.6):
        flag.box((0.55, 0.06, 0.03), BONE, at=(0.65, -0.6, face), turned=(0, 0, tilt))

export([ship], os.path.join(MODELS, "ship.glb"))
