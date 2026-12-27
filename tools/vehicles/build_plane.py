"""
Builds the Sopwith Camel (a one-seat biplane fighter in olive over bare linen, with a bare metal cowling) and exports it
to client/public/models/plane.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_plane.py -- \
        [--out client/public/models/plane.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (the ribs under the cloth, stitching, rivets, cooling fins, rounded edges, ambient occlusion and roughness) is
baked beside it into plane.normal.ktx2 and plane.surface.ktx2 (`surface.py`), and its paint and wear into a third picture
inside the `.glb` (`skin.Coat`), which the Quest draws too. That takes a minute or two; `--plain` leaves it out, for a
quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural, about 4,000 triangles in all. Its measures were taken off a three-view drawing, scaled to its
real span of 8.53 m, as they are read there: metres aft of the propeller, and up from the line of its shaft (`point`).
It has no roundels: an army's emblems go in their places (`looks::emblems`), so the wings and the fuselage are flat there.

Conventions
  * Blender: Z up, the nose points along +Y, the right hand side is +X. The glTF exporter turns that into the game's
    vehicle frame (+X right, +Y up, -Z forward), so a game point (x, y, z) is (x, -z, y) here.
  * Origin is the centre of the hull box (PLANE_HALF_EXTENTS). It is built flying level; standing, it sits back on its
    tail skid.
  * Nodes the game looks up by name:
      `hull`               everything fixed to the airframe, with the middle of the upper wing on its four struts
      `wing_L`, `wing_R`   both wings on that side with the struts and wires between them, which can be shot off
      `aileron_L`, `aileron_R`, `aileron_L2`, `aileron_R2`   the upper wing's and the lower wing's, origins on their
                           hinges, each a child of its side's wing: the game turns them about X
      `elevator`, `rudder` origins on their hinges
      `prop`               the propeller with the engine, a rotary, whose cylinders go round with it; origin on its hub
      `gun_L`, `gun_R`     the two guns on the cowling, origins on their muzzles (PLANE_GUN_PIVOTS)
      `bomb_1..4`          on the rack under the belly: the game hides them as they drop
      `cockpit`            the pilot's stick, throttle and dials (`common.cockpit`), drawn only from the pilot's seat
      `seat_0`             the pilot's head point (PLANE_SEAT_HEADS)
  * Materials: `glass` is drawn translucent and everything else is `airframe`, painted from the model's picture. The
    cockpit keeps its own flat ones.
"""

import math
import os
import sys

import bpy
import numpy as np
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
import skin
import surface
from common import MATERIALS, Part, Skin, arg, argv, convex, export, material, rebase

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/plane.glb")))
PREVIEW = arg("--preview")
PLAIN = "--plain" in argv
SIDE = 1024  # texels along the pictures

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with PLANE_* in crates/shared/src/vehicles/plane.rs.
# --------------------------------------------------------------------------------------------------
PROP_Y, SHAFT_Z = 1.5, -0.06  # where the propeller's hub is from the hull's middle


def point(x, aft, up):
    """The point `aft` of the propeller and `up` from its shaft."""
    return Vector((x, PROP_Y - aft, SHAFT_Z + up))


PROP_RADIUS = 1.2
GUN = (0.14, 0.167, 0.59)  # a gun's muzzle
EYE_AT = (0.0, 2.13, 0.875)  # the pilot's eye
WHEEL, WHEEL_RADIUS, WHEEL_HALF = (0.79, 0.812, -1.085), 0.335, 0.06
BOMB_AT, BOMB_LONG, BOMB_RADIUS = (0.13, 1.75, -0.6), 0.5, 0.068
COCKPIT, COCKPIT_LONG, COCKPIT_WIDE = 1.86, 0.38, 0.31  # the opening's middle, and half its length and its width
FACE = 0.474  # where the cowling ends and the fuselage begins
METAL, PLY, DECK = 1.04, 1.87, 2.51  # where the metal sides, the plywood ones and the bare decking end
STERN = 4.877  # the sternpost, which the rudder hangs on
CHORD, HINGE, SLOPE = 1.34, 0.902, 0.052  # the wings' chord, how far back the ailerons' hinge is, and how they lean back
THICK = 0.115  # the wings' thickness
MIDDLE = 1.02  # half the width of the upper wing's middle, which stays on the fuselage
HOLE = (0.185, 0.246, 0.773)  # the opening over the guns: half its width, and its ends along the chord
CUT = ((0.0, 0.96), (0.2, 0.99), (0.36, 1.1), (0.5, CHORD))  # the bay cut in its back over the cockpit: (out, along the chord)
AILERON_FROM = 2.49
STRUT_X = 2.9
UPPER = dict(aft=0.55, up=1.09, rise=0.0, tip=4.262)
LOWER = dict(aft=0.93, up=-0.37, rise=0.065, tip=4.05)  # it rises towards its tips by `rise` for each metre
# The rounded tips, from where the wing is still whole: (how far in from the tip, leading edge, trailing edge, thickness).
TIP = ((0.532, 0.0, CHORD, 1.0), (0.31, 0.15, 1.335, 0.92), (0.14, 0.44, 1.29, 0.72), (0.045, 0.72, 1.2, 0.45), (0.0, 0.86, 1.08, 0.12))
TAIL_UP, TAIL_AFT, TAIL_HINGE, TAIL_END = 0.2, 4.335, 4.885, 5.285

# --------------------------------------------------------------------------------------------------
# Scene and materials (linear colours, and how rough each is)
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

FINISHES = [
    ("cloth", (0.13, 0.125, 0.065), 0.78),
    ("linen", (0.5, 0.42, 0.26), 0.8),
    ("bare", (0.25, 0.26, 0.27), 0.38),
    ("ply", (0.2, 0.095, 0.04), 0.55),
    ("wood", (0.24, 0.12, 0.06), 0.42),
    ("gunmetal", (0.03, 0.031, 0.033), 0.45),
    ("iron", (0.09, 0.09, 0.088), 0.5),
    ("tyre", (0.045, 0.043, 0.041), 0.9),
    ("leather", (0.13, 0.055, 0.025), 0.6),
    ("inside", (0.05, 0.034, 0.022), 0.85),
    ("olive", (0.075, 0.08, 0.04), 0.6),
    ("bomb", (0.2, 0.16, 0.04), 0.55),
    ("glass", (0.5, 0.62, 0.68), 0.1),
    ("dial", (0.86, 0.85, 0.8), 0.5),
    ("needle", (0.95, 0.42, 0.08), 0.5),
]
MATERIALS[:] = [material(name, colour) for name, colour, _ in FINISHES]
CLOTH, LINEN, BARE, PLYWOOD, WOOD, GUNMETAL, IRON, TYRE, LEATHER, INSIDE, OLIVE, BOMB, GLASS, DIAL, NEEDLE = range(len(FINISHES))
# What is not painted from the picture.
CLEAR = {GLASS, DIAL, NEEDLE}
SMOOTH = math.radians(48)  # edges that bend by less are shaded over
UP = Vector((0, 0, 1))


def lerp(a, b, t):
    return a + (b - a) * t


def spun(part, profile, sides, mat, at):
    """A shape turned about the propeller's shaft through `at`: `profile` its (aft, radius) points. A part of it that runs
    aft looks outward, one that runs forward looks in at the shaft, and one that runs straight out looks forward."""
    turn = [2 * math.pi * (k + 0.5) / sides for k in range(sides)]
    ring = lambda aft, r: [Vector(at) + Vector((r * math.cos(a), -aft, r * math.sin(a))) for a in turn]
    for (a0, r0), (a1, r1) in zip(profile, profile[1:]):
        fore, back = ring(a0, r0), ring(a1, r1)
        # Out of the band: square to the way along its outline.
        along, out = (a1 - a0), (r1 - r0)
        if min(r0, r1) < 1e-6 and abs(along) < 1e-6:
            part.face(back if r1 > r0 else fore, mat, (0, 1 if r1 > r0 else -1, 0))
            continue
        for k in range(sides):
            j = (k + 1) % sides
            middle = (turn[k] + math.pi / sides)
            way = Vector((along * math.cos(middle), out, along * math.sin(middle)))
            part.face([fore[k], fore[j], back[j], back[k]], mat, way)


def bar(part, a, b, chord, thick, mat):
    """A streamlined strut from `a` to `b`, `chord` deep fore and aft, open at its ends."""
    a, b = Vector(a), Vector(b)
    along = (b - a).normalized()
    fore = Vector((0, 1, 0))
    fore = (fore - along * fore.dot(along)).normalized()
    aside = along.cross(fore)
    outline = [(0.5, 0.0), (0.2, 0.5), (-0.2, 0.42), (-0.5, 0.0), (-0.2, -0.42), (0.2, -0.5)]
    ends = [[p + fore * chord * f + aside * thick * s for f, s in outline] for p in (a, b)]
    for k in range(6):
        j = (k + 1) % 6
        middle = (outline[k][0] + outline[j][0]) * chord * fore + (outline[k][1] + outline[j][1]) * thick * aside
        part.face([ends[0][k], ends[0][j], ends[1][j], ends[1][k]], mat, middle)


# --------------------------------------------------------------------------------------------------
# The fuselage: round behind the cowling, flat-sided from the metal's end aft, with a rounded decking
# --------------------------------------------------------------------------------------------------
# (aft, half the flat of its belly, half width, belly, upper longeron, top)
BODY = [
    (METAL, 0.37, 0.43, -0.455, 0.35, 0.588),
    (COCKPIT - COCKPIT_LONG, 0.375, 0.43, -0.468, 0.35, 0.588),
    (2.24, 0.36, 0.425, -0.445, 0.35, 0.585),
    (DECK, 0.34, 0.4, -0.425, 0.342, 0.512),
    (3.1, 0.285, 0.34, -0.36, 0.28, 0.425),
    (3.8, 0.215, 0.268, -0.28, 0.216, 0.328),
    (4.3, 0.15, 0.2, -0.223, 0.172, 0.262),
    (STERN, 0.012, 0.03, -0.158, 0.13, 0.19),
]
CORNER = 0.05  # how far up the sides the belly's bevelled corner reaches
DECKING = (24, 48, 70)  # where round the decking its corners are, degrees


def rowed(aft):
    """The fuselage's row at `aft`."""
    for fore, back in zip(BODY, BODY[1:]):
        if fore[0] <= aft <= back[0]:
            t = (aft - fore[0]) / (back[0] - fore[0])
            return [lerp(a, b, t) for a, b in zip(fore, back)]
    raise ValueError(f"no fuselage at {aft}")


def decked(row, x):
    """How high the decking of `row` is at `x`."""
    _, _, wide, _, longeron, top = row
    return longeron + (top - longeron) * math.sqrt(max(0.0, 1.0 - (x / wide) ** 2))


def section(row, opening=0.0):
    """Half a section, up from the belly's edge over the right side to the top. With an `opening` its last point but one is
    the cockpit's edge, that far out and a little under where the decking would be."""
    aft, foot, wide, belly, longeron, top = row
    points = [(foot, belly), (wide, belly + CORNER), (wide, longeron)]
    for degrees in DECKING:
        x = wide * math.cos(math.radians(degrees))
        points.append((x, decked(row, x)))
    if opening > 0.0:
        for k, share in ((3, 0.62), (4, 0.3), (5, 0.0)):
            x = lerp(opening, wide, share)
            points[k] = (x, decked(row, x) - 0.075 * (opening / COCKPIT_WIDE) ** 3 * (1.0 - share) ** 2)
    return [point(x, aft, up) for x, up in points] + [point(0.0, aft, top)]


def whole(half):
    """The whole section round: `half` up the right side, and its mirror image back down the left."""
    return half + [Vector((-p.x, p.y, p.z)) for p in reversed(half) if p.x > 1e-6]


body = Skin("body")
# The cockpit's edge, from its front round the right side to its back.
OPENING = []
stations = [section(row) for row in BODY[:2]]
OPENING.append(stations[-1][-1])
opened = len(stations) - 1
for degrees in (24, 52, 85, 120, 152):
    aft = COCKPIT - COCKPIT_LONG * math.cos(math.radians(degrees))
    stations.append(section(rowed(aft), COCKPIT_WIDE * math.sin(math.radians(degrees)) ** 0.5))
    OPENING.append(stations[-1][-2])
closed = len(stations)
stations += [section(row) for row in BODY[2:]]
OPENING.append(stations[closed][-1])
for k, (a, b) in enumerate(zip(stations, stations[1:])):
    within = opened <= k < closed
    middle = Vector((0, (a[0].y + b[0].y) / 2, (a[2].z + b[1].z) / 2))
    for i in range(6):
        if within and i == 5:
            # What is left of the decking ahead of the opening and behind it, on either side of its point.
            continue
        mat = CLOTH if i >= 1 else LINEN
        corners = [a[i], a[i + 1], b[i + 1], b[i]]
        body.both(corners, mat, sum(corners, Vector()) / 4 - middle)
    belly = [a[0], Vector((-a[0].x, *a[0].yz)), Vector((-b[0].x, *b[0].yz)), b[0]]
    body.face(belly, LINEN, -UP)
last = whole(stations[-1])
body.face(last, CLOTH, (0, -1, 0))

# The metal round its front, from the circle the cowling closes on to the flat sides.
ROUND = 0.485
circle = [(ROUND * math.cos(math.radians(a)), ROUND * math.sin(math.radians(a))) for a in (-68, -48, -20, 14, 44, 60, 72, 81)] + [(0.0, ROUND)]
flat = [(p.x, p.z - SHAFT_Z) for p in stations[0]]
flat = flat[:2] + [(flat[1][0], -0.15), (flat[1][0], 0.1)] + flat[2:]
rings = []
for aft, t, hump in ((FACE, 0.0, 0.0), (0.72, 0.62, 0.035), (METAL, 1.0, 0.0)):
    rings.append([point(lerp(c[0], f[0], t), aft, lerp(c[1], f[1], t) + hump * (k >= 6)) for k, (c, f) in enumerate(zip(circle, flat))])
for a, b in zip(rings, rings[1:]):
    for i in range(len(a) - 1):
        corners = [a[i], a[i + 1], b[i + 1], b[i]]
        body.both(corners, BARE, sum(corners, Vector()) / 4 - point(0, 0.7, 0))
    body.face([a[0], Vector((-a[0].x, *a[0].yz)), Vector((-b[0].x, *b[0].yz)), b[0]], BARE, -UP)

# The cowling, and the dark behind the engine.
cowl = Skin("cowl")
LIP = [(0.2, 0.345), (0.118, 0.37), (0.112, 0.42), (0.15, 0.477), (0.235, 0.5), (FACE, 0.5), (FACE, 0.44)]
spun(cowl, LIP, 20, BARE, point(0, 0, 0))
spun(cowl, [(0.4, 0.44), (0.2, 0.345)], 20, INSIDE, point(0, 0, 0))
spun(cowl, [(0.4, 0.0), (0.4, 0.44)], 20, INSIDE, point(0, 0, 0))
cowl_obj = cowl.build()

# --------------------------------------------------------------------------------------------------
# The wings: skins through sections given by where they are along the span, with the ailerons cut out of their backs
# --------------------------------------------------------------------------------------------------
# How far over and under the line from its nose to its tail a wing is, as shares of its thickness, along its chord. From a
# fifth of the chord to the hinge it is flat above and below: the army's emblem lies there.
OVER = ((0.0, 0.0), (0.02, 0.32), (0.0875, 0.68), (0.2, 0.9), (0.673, 0.62), (1.0, 0.03))
UNDER = ((0.0, 0.0), (0.02, 0.13), (0.0875, 0.17), (0.2, 0.15), (0.673, 0.1), (1.0, 0.0))
FORE = (0.0, 0.03, 0.13, 0.3, 1.0)  # where a wing's corners are from its nose to the hinge


def height(shape, t):
    for (t0, h0), (t1, h1) in zip(shape, shape[1:]):
        if t <= t1:
            return lerp(h0, h1, (t - t0) / (t1 - t0))
    return shape[-1][1]


class Wing:
    """One of the two wings: where a place on it is, by how far out it is and how far back from the straight leading edge."""

    def __init__(self, aft, up, rise, tip):
        self.aft, self.up, self.rise, self.tip = aft, up, rise, tip

    def at(self, x, along, off=0.0):
        """The point `along` the chord at `x`, `off` metres over the line from the nose to the tail."""
        return point(x, self.aft + along, self.up - SLOPE * along + self.rise * max(0.0, abs(x) - 0.43) + off)

    def ends(self, x):
        """Its leading and its trailing edge at `x`, and what share of its thickness it has there."""
        inward = self.tip - abs(x)
        if inward >= TIP[0][0]:
            return 0.0, CHORD, 1.0
        for (i0, *a), (i1, *b) in zip(TIP, TIP[1:]):
            if inward >= i1 - 1e-6:
                return [lerp(p, q, (i0 - inward) / (i0 - i1)) for p, q in zip(a, b)]
        raise ValueError(f"no wing at {x}")

    def over(self, x, along):
        fore, back, thick = self.ends(x)
        return self.at(x, along, THICK * thick * height(OVER, (along - fore) / (back - fore)))

    def under(self, x, along):
        fore, back, thick = self.ends(x)
        return self.at(x, along, -THICK * thick * height(UNDER, (along - fore) / (back - fore)))

    def section(self, x):
        """Its corners at `x`: over it from the nose to the hinge, the tail, and back under it."""
        fore, back, _ = self.ends(x)
        hinge = max(HINGE, fore + 0.02)
        places = [lerp(fore, hinge, s) for s in FORE]
        return [self.over(x, a) for a in places], self.over(x, back), [self.under(x, a) for a in places]


UPPER, LOWER = Wing(**UPPER), Wing(**LOWER)


def panel(part, wing, side, outs, flapped):
    """Lays a wing's skin through the sections at `outs`, leaving out the back of it from `flapped` metres out."""
    cuts = [wing.section(side * x) for x in outs]
    for x0, (over0, tail0, under0), (over1, tail1, under1) in zip(outs, cuts, cuts[1:]):
        for i in range(len(over0) - 1):
            part.face([over0[i], over0[i + 1], over1[i + 1], over1[i]], CLOTH, UP if i else (0, 1, 0.4))
            part.face([under0[i], under0[i + 1], under1[i + 1], under1[i]], LINEN, -UP if i else (0, 1, -0.4))
        if x0 >= flapped - 1e-6:
            part.face([over0[-1], under0[-1], under1[-1], over1[-1]], INSIDE, (0, -1, 0))
        else:
            part.face([over0[-1], tail0, tail1, over1[-1]], CLOTH, UP)
            part.face([under0[-1], tail0, tail1, under1[-1]], LINEN, -UP)
            if abs(outs[outs.index(x0) + 1] - flapped) < 1e-6:
                part.face([over1[-1], tail1, under1[-1]], INSIDE, (side, 0, 0))
    over, tail, under = cuts[-1]
    part.face(over + under[::-1], CLOTH, (side, 0, 0))
    over, tail, under = cuts[0]
    part.face(over + [tail] + under[::-1], INSIDE, (-side, 0, 0))


def flap(name, cuts, over_mat, under_mat, way):
    """A control surface through `cuts` (its upper and lower corner by the hinge, its tail and how far forward its round nose
    is), its origin midway along the hinge. `way` runs along it."""
    middles = [(over + under) / 2 for over, under, _ in cuts]
    part = Skin(name, location=(middles[0] + middles[-1]) / 2)
    gap = 0.012
    rings = []
    for k, ((over, under, tail), middle) in enumerate(zip(cuts, middles)):
        back = (tail - middle)
        back = back.normalized() if back.length > 1e-4 else Vector((0, -1, 0))
        shift = Vector(way) * (0.005 if k == 0 else 0.0)
        rings.append([p + shift for p in (middle + back * gap * 0.5, over + back * gap * 2, tail, under + back * gap * 2)])
    lift = (cuts[0][0] - cuts[0][1]).normalized()
    for a, b in zip(rings, rings[1:]):
        for i, (mat, out) in enumerate(((over_mat, lift), (over_mat, lift), (under_mat, -lift), (under_mat, -lift))):
            j = (i + 1) % 4
            part.face([a[i], a[j], b[j], b[i]], mat, out)
    part.face(rings[0], over_mat, -Vector(way))
    return part


wires = {name: Part(name) for name in ("wires", "wires_L", "wires_R")}


def wire(name, a, b, radius=0.006):
    wires[name].tube([a, b], radius, GUNMETAL, sides=3, capped=False)


wings, movers = {}, []
for side, letter in ((-1, "L"), (1, "R")):
    part = Skin(f"wing_{letter}")
    for wing, root, number in ((UPPER, MIDDLE, ""), (LOWER, 0.4, "2")):
        outs = [root, AILERON_FROM] + [wing.tip - inward for inward, *_ in TIP]
        panel(part, wing, side, outs, AILERON_FROM)
        cuts = []
        for x in outs[1:]:
            over, tail, under = wing.section(side * x)
            cuts.append((over[-1], under[-1], tail))
        movers.append((flap(f"aileron_{letter}{number}", cuts, CLOTH, LINEN, (side, 0, 0)).build(), letter))
    # The struts between the wings, and the wires that brace them: up from the fuselage, down from the middle, from
    # strut to strut, and the one that ties the two ailerons.
    for along in (0.19, 0.855):
        foot, head = LOWER.over(side * STRUT_X, along) - UP * 0.01, UPPER.under(side * STRUT_X, along) + UP * 0.01
        bar(part, foot, head, 0.1, 0.04, WOOD)
        wire(f"wires_{letter}", LOWER.over(side * 0.46, along) - UP * 0.01, head)
        wire(f"wires_{letter}", UPPER.under(side * (MIDDLE + 0.01), along) + UP * 0.01, foot)
    wire(f"wires_{letter}", LOWER.over(side * STRUT_X, 0.19), UPPER.under(side * STRUT_X, 0.855))
    wire(f"wires_{letter}", LOWER.over(side * STRUT_X, 0.855), UPPER.under(side * STRUT_X, 0.19))
    wire(f"wires_{letter}", LOWER.over(side * 3.32, 0.88), UPPER.under(side * 3.32, 0.88), radius=0.004)
    wings[letter] = part.build()

# The middle of the upper wing, with the opening over the guns and the bay over the cockpit cut out of it.
centre = Skin("centre")
OUTS = (0.0, HOLE[0], 0.36, 0.5, MIDDLE)
back_of = lambda x: float(np.interp(x, [c[0] for c in CUT], [c[1] for c in CUT]))


def middle_places(x):
    back = back_of(x)
    return [0.0, 0.03 * HINGE, 0.13 * HINGE, HOLE[1], HOLE[2], min(back, HINGE), back]


for x0, x1 in zip(OUTS, OUTS[1:]):
    a, b = middle_places(x0), middle_places(x1)
    for i in range(len(a) - 1):
        if x1 <= HOLE[0] and i == 3 or abs(a[i] - a[i + 1]) + abs(b[i] - b[i + 1]) < 1e-6:
            continue
        for lay, mat, out in ((UPPER.over, CLOTH, 1), (UPPER.under, LINEN, -1)):
            centre.both([lay(x0, a[i]), lay(x0, a[i + 1]), lay(x1, b[i + 1]), lay(x1, b[i])], mat, UP * out if i else (0, 1, 0.4 * out))
    if x1 <= 0.5 + 1e-6:
        # The wall round the bay.
        centre.both([UPPER.over(x0, a[-1]), UPPER.over(x1, b[-1]), UPPER.under(x1, b[-1]), UPPER.under(x0, a[-1])], CLOTH, (-1, -1.5, 0))
for along, out in ((HOLE[1], -1), (HOLE[2], 1)):
    centre.both([UPPER.over(0, along), UPPER.over(HOLE[0], along), UPPER.under(HOLE[0], along), UPPER.under(0, along)], PLYWOOD, (0, out, 0))
centre.both([UPPER.over(HOLE[0], HOLE[1]), UPPER.over(HOLE[0], HOLE[2]), UPPER.under(HOLE[0], HOLE[2]), UPPER.under(HOLE[0], HOLE[1])], PLYWOOD, (-1, 0, 0))
edge = [(UPPER.over(MIDDLE, a), UPPER.under(MIDDLE, a)) for a in middle_places(MIDDLE)]
centre.both([o for o, _ in edge] + [u for _, u in reversed(edge)], INSIDE, (1, 0, 0))

# --------------------------------------------------------------------------------------------------
# The tail
# --------------------------------------------------------------------------------------------------
tail = Skin("tail")
# (out, leading edge) back to the hinge, and the elevator's halves: (out, trailing edge)
TAILPLANE = ((0.02, TAIL_AFT), (0.97, TAIL_AFT), (1.12, TAIL_AFT + 0.08), (1.18, TAIL_AFT + 0.27), (1.218, TAIL_HINGE - 0.01))
ELEVATOR = ((0.09, TAIL_HINGE + 0.03), (0.27, 5.2), (0.36, TAIL_END), (1.04, TAIL_END), (1.18, 5.22), (1.245, 5.06), (1.225, TAIL_HINGE + 0.02))
HALF_TAIL = 0.032  # half its thickness
for (x0, le0), (x1, le1) in zip(TAILPLANE, TAILPLANE[1:]):
    row = lambda x, le: ((le, 0.0), (lerp(le, TAIL_HINGE, 0.22), 0.92), (TAIL_HINGE, 0.85 if x < 1.2 else 0.3))
    for (p0, h0), (p1, h1), (q0, g0), (q1, g1) in zip(row(x0, le0), row(x0, le0)[1:], row(x1, le1), row(x1, le1)[1:]):
        for out in (1, -1):
            corners = [point(x, aft, TAIL_UP + out * h * HALF_TAIL) for x, aft, h in ((x0, p0, h0), (x0, p1, h1), (x1, q1, g1), (x1, q0, g0))]
            tail.both(corners, PLYWOOD if out > 0 else LINEN, UP * out)
    ends = [(x, row(x, le)[-1][1]) for x, le in ((x0, le0), (x1, le1))]
    tail.both([point(x, TAIL_HINGE, TAIL_UP + s * h * HALF_TAIL) for x, h, s in ((*ends[0], 1), (*ends[1], 1), (*ends[1], -1), (*ends[0], -1))], INSIDE, (0, -1, 0))
halves = []
for side in (-1, 1):
    cuts = [(point(side * x, TAIL_HINGE, TAIL_UP + 0.85 * HALF_TAIL), point(side * x, TAIL_HINGE, TAIL_UP - 0.85 * HALF_TAIL), point(side * x, aft, TAIL_UP)) for x, aft in ELEVATOR]
    halves.append(flap("elevator", cuts, PLYWOOD, LINEN, (side, 0, 0)).build())
for half in halves:
    rebase(half, (0, half.location.y, half.location.z))
bpy.ops.object.select_all(action="DESELECT")
for half in halves:
    half.select_set(True)
bpy.context.view_layer.objects.active = halves[0]
bpy.ops.object.join()
halves[0].name = "elevator"
movers.append((halves[0], None))

# The fin, (up, leading edge), and the rudder, (up, leading edge, trailing edge).
FIN = ((0.19, 4.27), (0.33, 4.235), (0.51, 4.37), (0.65, 4.54), (0.745, 4.715), (0.808, STERN))
RUDDER = ((-0.155, 4.89, 4.93), (-0.12, 4.89, 5.06), (-0.04, 4.89, 5.25), (0.08, 4.89, 5.375), (0.22, 4.89, 5.448), (0.36, 4.89, 5.47), (0.5, 4.89, 5.45), (0.64, 4.89, 5.385), (0.75, 4.89, 5.28), (0.82, 4.89, 5.15), (0.848, 4.98, 5.06))
HALF_FIN = 0.03
for (h0, a0), (h1, a1) in zip(FIN, FIN[1:]):
    row = lambda h, a: ((a, 0.0), (lerp(a, STERN, 0.25), 0.85), (STERN, 1.0 if h < 0.8 else 0.4))
    for (p0, t0), (p1, t1), (q0, s0), (q1, s1) in zip(row(h0, a0), row(h0, a0)[1:], row(h1, a1), row(h1, a1)[1:]):
        tail.both([point(HALF_FIN * t0, p0, h0), point(HALF_FIN * t1, p1, h0), point(HALF_FIN * s1, q1, h1), point(HALF_FIN * s0, q0, h1)], CLOTH, (1, 0, 0))
rudder = Skin("rudder", location=point(0, 4.885, 0.3))
for (h0, a0, b0), (h1, a1, b1) in zip(RUDDER, RUDDER[1:]):
    thick = lambda h: HALF_FIN * (0.35 if h > 0.84 or h < -0.15 else 1.0)
    rudder.both([point(thick(h0), a0, h0), point(0.004, b0, h0), point(0.004, b1, h1), point(thick(h1), a1, h1)], LINEN, (1, 0, 0))
    rudder.face([point(s * thick(h), a, h) for s, a, h in ((-1, a0, h0), (1, a0, h0), (1, a1, h1), (-1, a1, h1))], LINEN, (0, 1, 0))
    rudder.face([point(s * 0.004, b, h) for s, b, h in ((-1, b0, h0), (1, b0, h0), (1, b1, h1), (-1, b1, h1))], LINEN, (0, -1, 0))
movers.append((rudder.build(), None))

body_obj, centre_obj, tail_obj = body.build(), centre.build(), tail.build()

# --------------------------------------------------------------------------------------------------
# What is fixed to it: the struts, the undercarriage, the skid and the bombs' rack
# --------------------------------------------------------------------------------------------------
struts = Skin("struts")
for side in (-1, 1):
    # The middle of the wing stands on these.
    bar(struts, point(side * 0.41, 0.56, 0.36), UPPER.under(side * 0.75, 0.13) + UP * 0.01, 0.085, 0.036, WOOD)
    bar(struts, point(side * 0.41, 1.4, 0.35), UPPER.under(side * 0.75, 0.76) + UP * 0.01, 0.085, 0.036, WOOD)
    # The undercarriage's legs, which meet at the axle.
    for top in ((0.36, 0.56, -0.4), (0.37, 1.33, -0.44)):
        bar(struts, point(side * top[0], *top[1:]), point(side * 0.645, 0.812 + (0.03 if top[1] > 1 else -0.03), -1.1), 0.08, 0.042, OLIVE)
    wire("wires", point(side * 0.4, 0.58, 0.38), UPPER.under(-side * 0.74, 0.13))
    wire("wires", point(side * 0.36, 0.6, -0.42), point(-side * 0.62, 0.8, -1.06))
    # The tail's: down from the fin and up from the sternpost, and the cables that work the elevator.
    wire("wires", point(side * 0.015, 4.42, 0.52), point(side * 0.6, 4.45, TAIL_UP + 0.02))
    wire("wires", point(side * 0.02, 4.84, 0.6), point(side * 0.62, 4.84, TAIL_UP + 0.02))
    wire("wires", point(side * 0.14, 4.4, -0.2), point(side * 0.6, 4.45, TAIL_UP - 0.02))
    wire("wires", point(side * 0.05, 4.8, -0.15), point(side * 0.62, 4.84, TAIL_UP - 0.02))
    wire("wires", point(side * 0.262, 3.87, 0.16), point(side * 0.42, 4.93, TAIL_UP + 0.12), radius=0.004)
    wire("wires", point(side * 0.255, 3.98, -0.05), point(side * 0.42, 4.93, TAIL_UP - 0.12), radius=0.004)
    # The horn on it that they pull.
    struts.both([point(0.42, 4.9, TAIL_UP + 0.02), point(0.42, 4.95, TAIL_UP + 0.02), point(0.42, 4.935, TAIL_UP + 0.125)], IRON, (side, 0, 0))
    struts.both([point(0.42, 4.9, TAIL_UP - 0.02), point(0.42, 4.95, TAIL_UP - 0.02), point(0.42, 4.935, TAIL_UP - 0.125)], IRON, (side, 0, 0))
bar(struts, point(-0.66, WHEEL[1], WHEEL[2]), point(0.66, WHEEL[1], WHEEL[2]), 0.13, 0.045, OLIVE)
struts_obj = struts.build()

fixed = Part("hull")
fixed.tube([point(0, 4.62, -0.17), point(0, 4.92, -0.3)], [0.028, 0.024], WOOD, sides=5)
fixed.tube([point(0, 4.88, -0.283), point(0, 5.02, -0.335)], [0.034, 0.016], IRON, sides=5)
for side in (-1, 1):
    fixed.box(point(side * 0.13, BOMB_AT[1], -0.495), (0.04, 0.72, 0.07), IRON)
fixed_obj = fixed.build()

# The leather round the cockpit's edge.
coaming = Skin("coaming")
loop = OPENING + [Vector((-p.x, p.y, p.z)) for p in reversed(OPENING[1:-1])]
heart = sum(loop, Vector()) / len(loop)
rings = []
for p in loop:
    out = Vector((p.x / COCKPIT_WIDE**2, (p.y - (PROP_Y - COCKPIT)) / COCKPIT_LONG**2, 0)).normalized()
    rings.append([(p + out * 0.027 * math.cos(a) + UP * 0.03 * math.sin(a), out * math.cos(a) + UP * math.sin(a)) for a in (math.radians(d) for d in (-20, 45, 110, 175, 250))])
for a, b in zip(rings, rings[1:] + rings[:1]):
    for i in range(4):
        coaming.face([a[i][0], a[i + 1][0], b[i + 1][0], b[i][0]], LEATHER, a[i][1] + a[i + 1][1] + b[i][1] + b[i + 1][1])
coaming_obj = coaming.build()

# The wheels: a tyre and the cloth cone over its spokes on either side.
wheels = Part("wheels")
x, aft, up = WHEEL
for side in (-1, 1):
    hub = point(side * x, aft, up)
    profile = [(-0.085, 0.0), (-0.04, 0.262), (-0.062, 0.295), (-0.036, WHEEL_RADIUS), (0.036, WHEEL_RADIUS), (0.062, 0.295), (0.04, 0.262), (0.125, 0.04), (0.145, 0.04), (0.145, 0.0)]
    mats = [LINEN, TYRE, TYRE, TYRE, TYRE, TYRE, LINEN, IRON, IRON, IRON]
    first = len(wheels.bm.verts)
    wheels.lathe([(side * a, r, m) for (a, r), m in zip(profile, mats)], segments=14, crease=math.radians(50))
    wheels.bm.verts.ensure_lookup_table()
    for vert in list(wheels.bm.verts)[first:]:
        vert.co += hub
wheels_obj = wheels.build()

# --------------------------------------------------------------------------------------------------
# The cockpit: the well under its opening, the seat in it and the windscreen
# --------------------------------------------------------------------------------------------------
tub = Skin("tub")
shoulder = [(0.0, 1.36), (0.33, 1.38), (0.385, 1.6), (0.385, 1.86), (0.385, 2.08), (0.35, 2.3), (0.0, 2.34)]
rims = [list(OPENING), [point(px, a, 0.33) for px, a in shoulder], [point(px * 0.9, a, -0.3) for px, a in shoulder]]
inside = point(0, COCKPIT, 0.0)
for a, b in zip(rims, rims[1:]):
    for i in range(len(a) - 1):
        corners = [a[i], a[i + 1], b[i + 1], b[i]]
        tub.both(corners, INSIDE, Vector((-1, 0, -1)) if a is rims[0] else inside - sum(corners, Vector()) / 4)
sole = rims[-1]
tub.face(sole + [Vector((-p.x, *p.yz)) for p in reversed(sole[1:-1])], INSIDE, UP)
tub_obj = tub.build()

seat = Part("seat")
pan = EYE_AT[2] - 0.765
seat.box(point(0, 2.08, pan - 0.03), (0.4, 0.38, 0.06), LEATHER)
convex(seat, [tuple(point(s * w, a, h)) for s in (-1, 1) for w, a, h in ((0.2, 2.23, pan - 0.05), (0.2, 2.28, pan - 0.05), (0.19, 2.26, pan + 0.36), (0.19, 2.305, pan + 0.36))], LEATHER)
seat_obj = seat.build()

screen, frame = Skin("glass"), Skin("frame")
panes = [(0.0, 1.475, 0.6), (0.1, 1.49, 0.595), (0.2, 1.56, 0.545)]
tops = [(0.0, 1.555, 0.76), (0.085, 1.565, 0.755), (0.165, 1.62, 0.69)]
foot, head = [point(*p) for p in panes], [point(*p) for p in tops]
flip = lambda p: Vector((-p.x, *p.yz))
screen.face([foot[1], flip(foot[1]), flip(head[1]), head[1]], GLASS, (0, 1, 0.5))
screen.both([foot[1], foot[2], head[2], head[1]], GLASS, (1, 1.5, 0.6))
frame.strap(head[1], flip(head[1]), (0, 1, 0.5), 0.011, IRON)
for a, b in ((head[1], head[2]), (head[2], foot[2]), (foot[1], head[1])):
    frame.strap(a, b, (0.6, 1, 0.5), 0.011, IRON)
    frame.strap(flip(a), flip(b), (-0.6, 1, 0.5), 0.011, IRON)
screen_obj, frame_obj = screen.build(), frame.build()

# --------------------------------------------------------------------------------------------------
# What moves: the propeller with its engine, the guns and the bombs
# --------------------------------------------------------------------------------------------------
hub = point(0, 0, 0)
prop = Part("prop", location=hub)
prop.turned([(0.075, 0.0), (0.07, 0.08), (-0.075, 0.095), (-0.08, 0.0)], IRON, sides=8)
for k in range(2):
    turn = Matrix.Rotation(math.pi * k + math.radians(35), 3, "Y")
    rows = []
    # (out along the blade, its chord, its thickness, how far its nose is turned ahead)
    for r, chord, thick, pitch in ((0.0, 0.16, 0.13, 72), (0.12, 0.13, 0.11, 66), (0.3, 0.14, 0.065, 46), (0.62, 0.185, 0.04, 30), (0.95, 0.175, 0.026, 21), (1.13, 0.115, 0.016, 18), (PROP_RADIUS, 0.03, 0.01, 17)):
        # Turning, a blade that points right goes up: its nose is its upper edge, set ahead.
        c, s = math.cos(math.radians(pitch)), math.sin(math.radians(pitch))
        nose, back = Vector((0, s, c)) * chord * 0.45, Vector((0, -s, -c)) * chord * 0.55
        middle, flat_ = nose.lerp(back, 0.38), Vector((0, c, -s)) * thick / 2
        rows.append([turn @ (Vector((r, 0, 0)) + p) for p in (nose, middle + flat_, back, middle - flat_)])
    prop.rings(rows, WOOD, caps=(False, True))
prop.turned([(-0.09, 0.06), (-0.17, 0.105), (-0.2, 0.15), (-0.37, 0.155)], IRON, sides=12)
CYLINDERS = 9
for k in range(CYLINDERS):
    a = 2 * math.pi * k / CYLINDERS + math.pi / 2
    way = Vector((math.cos(a), 0, math.sin(a)))
    prop.tube([way * 0.13 - Vector((0, 0.285, 0)), way * 0.335 - Vector((0, 0.285, 0))], [0.043, 0.05], IRON, sides=6)
prop_obj = prop.build()

guns = []
for side, letter in ((-1, "L"), (1, "R")):
    gun = Part(f"gun_{letter}", location=point(side * GUN[0], *GUN[1:]))
    gun.turned([(0.0, 0.0), (0.0, 0.024), (-0.1, 0.028)], GUNMETAL, sides=6)
    gun.turned([(-0.1, 0.0), (-0.1, 0.06), (-0.15, 0.06), (-0.16, 0.052), (-0.6, 0.052), (-0.6, 0.0)], GUNMETAL, sides=8)
    gun.box((0, -0.86, 0.0), (0.085, 0.53, 0.12), GUNMETAL)
    gun.box((side * 0.052, -0.78, 0.0), (0.03, 0.14, 0.06), IRON)
    guns.append(gun.build())

bombs = []
for k, (sx, sy) in enumerate(((-1, -1), (1, -1), (-1, 1), (1, 1))):
    at = point(sx * BOMB_AT[0], BOMB_AT[1] + sy * 0.29, BOMB_AT[2])
    if bombs:
        copy = bpy.data.objects.new(f"bomb_{k + 1}", bombs[0].data)
        copy.location = at
        scene.collection.objects.link(copy)
        bombs.append(copy)
        continue
    part = Skin("bomb_1", location=at)
    spun(part, [(-0.5 * BOMB_LONG, 0.0), (-0.42 * BOMB_LONG, 0.6 * BOMB_RADIUS), (-0.24 * BOMB_LONG, BOMB_RADIUS), (0.1 * BOMB_LONG, BOMB_RADIUS), (0.46 * BOMB_LONG, 0.2 * BOMB_RADIUS)], 7, BOMB, at)
    for turn in (0.25, 0.75):
        m = Matrix.Rotation(math.pi * turn, 3, "Y")
        plate = [m @ Vector(p) for p in ((-0.075, -0.3 * BOMB_LONG, 0), (0.075, -0.3 * BOMB_LONG, 0), (0.075, -0.5 * BOMB_LONG, 0), (-0.075, -0.5 * BOMB_LONG, 0))]
        for out in (1, -1):
            lift = m @ Vector((0, 0, 0.002 * out))
            part.face([at + p + lift for p in plate], IRON, lift)
    bombs.append(part.build())

# --------------------------------------------------------------------------------------------------
# Joining it up
# --------------------------------------------------------------------------------------------------
shells = [body_obj, cowl_obj, centre_obj, tail_obj]
bpy.context.view_layer.update()
for obj in (body_obj, cowl_obj, tail_obj, *(mover for mover, _ in movers), struts_obj, coaming_obj, prop_obj, *guns, bombs[0]):
    surface.shade_round(obj, SMOOTH)
for obj in (centre_obj, *wings.values()):
    # Each corner halfway between its faces, however large they are, so the middle's run on into the wings'.
    obj.data.polygons.foreach_set("use_smooth", [True] * len(obj.data.polygons))
    obj.data.set_sharp_from_angle(angle=SMOOTH)
for obj in bombs[1:]:
    obj.data = bombs[0].data
for obj in (fixed_obj, wheels_obj, seat_obj):
    obj.data.set_sharp_from_angle(angle=SMOOTH)
hull_parts = [*shells, fixed_obj, struts_obj, coaming_obj, wheels_obj, tub_obj, seat_obj, frame_obj]
still = [*hull_parts, *wings.values(), *(mover for mover, _ in movers)]
bpy.context.view_layer.update()
for obj in (body_obj, fixed_obj, seat_obj, centre_obj):
    surface.drop_unseen(obj, still, {GLASS})
surface.drop_unseen(prop_obj, [prop_obj, cowl_obj], {GLASS})

wires = {name: part.build() for name, part in wires.items()}
EYE = tuple(point(*EYE_AT)[k] * s for k, s in ((0, 1), (2, 1), (1, -1)))
cockpit_objs = common.cockpit(Part, fixed_obj, EYE, {"dark": GUNMETAL, "metal": BARE, "dial": DIAL, "needle": NEEDLE})
marker = bpy.data.objects.new("seat_0", None)
marker.location = point(*EYE_AT)
scene.collection.objects.link(marker)
# A wing is thrown from its own middle when it is shot off.
wing_middle = Vector(((0.5 + UPPER.tip) / 2, PROP_Y - 1.4, SHAFT_Z + 0.38))
for letter, side in (("L", -1), ("R", 1)):
    for obj in (wings[letter], wires[f"wires_{letter}"]):
        rebase(obj, wing_middle * Vector((side, 1, 1)))
bpy.context.view_layer.update()

# --------------------------------------------------------------------------------------------------
# Its surface: the fine detail, the paint and the wear, each worked out from where on the aircraft it is.
# --------------------------------------------------------------------------------------------------
# sRGB, duller than they are to look at: the game's grading makes colours stronger.
PAINT_OLIVE, PAINT_LINEN, PAINT_TAIL = (0.42, 0.405, 0.305), (0.72, 0.66, 0.51), (0.46, 0.335, 0.25)
PAINT_PLY, PAINT_DECK = (0.38, 0.265, 0.185), (0.47, 0.325, 0.225)
RUST, OIL, DUST = (0.38, 0.23, 0.12), (0.1, 0.07, 0.045), (0.6, 0.53, 0.38)
STRIPES = ((5.075, (0.17, 0.28, 0.48)), (5.275, (0.88, 0.85, 0.78)), (9.0, (0.68, 0.16, 0.15)))  # the rudder's: (back to, colour)
RIBS = 0.291  # how far apart the wings' ribs are
SEAMS = (PLY + 0.03, 2.44, 3.06, 3.55, 4.1)  # where the cloth over the fuselage is sewn together
STEP, FILLER = (2.53, -0.33), (0.256, 2.42)  # the foothold in its left side, and the filler in its decking on the right
# What `detail` leaves for `colours`, a number for each texel of the picture.
marks = {}
ramp, linear = surface.step, lambda rgb: np.array(rgb, dtype=np.float32) ** 2.2
longeron = lambda aft: np.interp(aft, [row[0] for row in BODY], [row[4] for row in BODY])
WINGS = {"wing_L": 0, "wing_R": 0, "centre": 0, "aileron_L": 0, "aileron_R": 0, "aileron_L2": 0, "aileron_R2": 0}


def fore_of(x, up):
    """How far aft the leading edge is of whichever wing each texel is on, by how high it is."""
    return np.where(up > 0.5, UPPER.aft, LOWER.aft)


def detail(r):
    """The fine detail, a `surface.Relief`."""
    n = baked.numbers
    x, y, z = r.place.T
    nx, ny, nz = r.facing.T
    out, aft, up = np.abs(x), PROP_Y - y, z - SHAFT_Z
    of = lambda *names: np.nonzero(np.isin(r.part, [n[name] for name in names if name in n]))[0]

    def ink(name, where, amount):
        layer = marks.setdefault(name, np.zeros(len(x), dtype=np.float32))
        layer[where] = np.maximum(layer[where], amount)

    def seam(where, off, width=0.022, deep=0.005):
        """A gap between sheets, `off` metres from each texel."""
        gap = 1.0 - ramp(0.25 * width, 0.75 * width, np.abs(off))
        r.height[where] -= deep * gap
        ink("seam", where, gap)

    def studs(where, off, along, pitch=0.075, radius=0.013, high=0.0035, name="rivet"):
        """A row of rivets, or of stitches, `off` metres from each texel, which is `along` metres down it."""
        away = np.hypot(off, (along / pitch % 1.0 - 0.5) * pitch) / radius
        head = np.sqrt(np.clip(1.0 - away**2, 0.0, 1.0))
        r.height[where] += high * head
        ink(name, where, head)

    def sewn(where, off, along):
        """A sewn seam: a tape over it, with its stitches down the middle."""
        tape = 1.0 - ramp(0.024, 0.034, np.abs(off))
        r.height[where] += 0.003 * tape
        ink("tape", where, tape)
        studs(where, off, along, pitch=0.045, radius=0.012, high=0.004, name="stitch")

    def cloth(where, across, pitch, sag=0.01, high=0.004):
        """Cloth over ribs `pitch` metres apart: it stands over each, taped, and sinks between them."""
        near = np.abs((across / pitch + 0.5) % 1.0 - 0.5) * pitch
        r.height[where] += sag * (near / pitch * 2.0 - 1.0) ** 2 + high * (1.0 - ramp(0.008, 0.02, near))
        ink("rib", where, 1.0 - ramp(0.006, 0.022, near))
        ink("sag", where, ramp(0.15, 0.5, near / pitch))

    # The wings: their ribs, the short ribs between them in the nose, the ailerons' gaps and the plates over the fittings.
    k = of(*WINGS)
    k = k[np.abs(nz[k]) > 0.5]
    along = aft[k] - fore_of(x[k], up[k])
    cloth(k, out[k], RIBS)
    nose = along < 0.19
    cloth(k[nose], out[k][nose] + RIBS / 2, RIBS, sag=0.003, high=0.003)
    for at in (0.19, 0.855):
        # The spars, which the cloth lies over.
        r.height[k] += 0.003 * (1.0 - ramp(0.01, 0.05, np.abs(along - at)))
    k = of("centre", "wing_L", "wing_R")
    k = k[np.abs(nz[k]) > 0.5]
    along = aft[k] - fore_of(x[k], up[k])
    seam(k, np.where(out[k] > AILERON_FROM - 0.02, along - HINGE + 0.004, 1.0), width=0.03, deep=0.008)
    seam(k, np.where(along > HINGE - 0.01, out[k] - AILERON_FROM, 1.0), width=0.03, deep=0.008)
    # The gaps ahead of what turns are dark all the way round its nose.
    for names, hinge in ((("aileron_L", "aileron_L2"), None), (("elevator",), TAIL_HINGE), (("rudder",), 4.89)):
        nose = of(*names)
        back = aft[nose] - (fore_of(x[nose], up[nose]) + HINGE if hinge is None else hinge)
        ink("seam", nose, 1.0 - ramp(0.018, 0.03, back))
    high_ = up[k] > 0.5
    sewn(k[high_], out[k][high_] - MIDDLE + 0.03, along[high_])
    for u, a, half, long in ((0.6, 0.52, 0.1, 0.27), (0.905, 0.18, 0.05, 0.035), (0.905, 0.86, 0.05, 0.035)):
        # The tank's cover, and the lids over the struts' ends.
        inside = np.where(high_, np.maximum(np.abs(out[k] - u) - half, np.abs(along - a) - long), 1.0)
        r.height[k] += 0.005 * (1.0 - ramp(-0.012, 0.0, inside)) - 0.4 * r.height[k] * (inside < 0)
        seam(k, inside - 0.004, width=0.02)
        ink("plate", k, (inside < 0).astype(np.float32))
        if half > 0.06:
            studs(k, inside + 0.022, out[k] + along, pitch=0.07, radius=0.01)

    # The fuselage: metal sheets with their rivets, then plywood, then cloth over its stringers and formers.
    k = of("body")
    k = k[np.abs(ny[k]) < 0.8]
    bx, by, bu, flat = x[k], aft[k], up[k], np.abs(nz[k]) < 0.6
    lower, over = nz[k] < -0.6, bu > longeron(by) - 0.01
    round_ = np.arctan2(bu - 0.1, bx) * 0.45
    metal, wood, sheet = by < METAL, (by > METAL) & (by < np.where(over, DECK, PLY)), by > np.where(over, DECK, PLY)
    seam(k, by - METAL, width=0.026)
    for at in (FACE + 0.05, METAL - 0.035):
        studs(k, np.where(metal, by - at, 1.0), round_)
    seam(k, np.where(metal & flat, bu - 0.35, 1.0))
    studs(k, np.where(metal & flat, bu - 0.32, 1.0), by)
    seam(k, np.where(metal & flat, bu + 0.33, 1.0))
    # The oval cover over the engine's back, leaning, with a square louvre, and the holes above it.
    turn = math.radians(24)
    u, v = (by - 0.76), (bu + 0.02)
    u, v = u * math.cos(turn) - v * math.sin(turn), u * math.sin(turn) + v * math.cos(turn)
    oval = (np.hypot(u / 0.185, v / 0.31) - 1.0) * 0.23
    side = metal & flat
    r.height[k] += 0.004 * (1.0 - ramp(-0.01, 0.0, oval)) * side
    seam(k, np.where(side, oval, 1.0), width=0.022)
    studs(k, np.where(side, oval + 0.026, 1.0), np.arctan2(v / 0.31, u / 0.185) * 0.24, pitch=0.24 * math.pi / 7)
    for a, h, half in ((0.8, 0.06, 0.045), (0.985, 0.08, 0.03), (0.86, 0.43, 0.032)):
        away = np.maximum(np.abs(by - a), np.abs(bu - h)) if half > 0.04 else np.hypot(by - a, bu - h)
        away = np.where(metal, away - half, 1.0)
        r.height[k] += 0.007 * (1.0 - ramp(0.006, 0.014, np.abs(away - 0.012))) - 0.012 * (1.0 - ramp(-0.012, 0.0, away))
        ink("hole", k, 1.0 - ramp(-0.012, 0.0, away))
    # The leather and the plywood behind it, sewn down along the longeron.
    seam(k, np.where(wood, bu - longeron(by), 1.0))
    studs(k, np.where(wood & over, bu - longeron(by) - 0.035, 1.0), by, pitch=0.045, radius=0.011, name="stitch")
    seam(k, np.where(over, by - DECK, 1.0))
    studs(k, np.where(over, by - DECK + 0.03, 1.0), round_, pitch=0.045, radius=0.011, name="stitch")
    seam(k, np.where(over, 1.0, by - PLY))
    for at in SEAMS:
        there = sheet & ~over if at < DECK else sheet
        sewn(k, np.where(there, by - at, 1.0), np.where(over, round_, bu + bx * lower))
    # The stringers under the cloth of its back.
    fan = np.degrees(np.arctan2((bu - longeron(by)) / 0.62, np.abs(bx)))
    away = np.abs((fan / 15.0 + 0.5) % 1.0 - 0.5) * np.radians(15.0) * np.interp(by, [DECK, STERN], [0.4, 0.05])
    r.height[k] += 0.008 * (1.0 - ramp(0.0, 0.035, away)) * (sheet & over)
    ink("rib", k, (1.0 - ramp(0.004, 0.02, away)) * (sheet & over))
    # The longeron, and the former the cloth sinks between.
    edge = np.abs(bu - longeron(by) + 0.02)
    r.height[k] += 0.005 * (1.0 - ramp(0.01, 0.03, edge)) * (sheet & ~over)
    between = np.interp(by, SEAMS, range(len(SEAMS))) % 1.0
    r.height[k] -= 0.009 * np.sin(np.pi * between) * np.clip(1.0 - ((bu + 0.03) / 0.33) ** 2, 0.0, 1.0) * (sheet & flat)
    # The foothold, a half circle over a flat sill with a metal lip.
    step_ = np.maximum(np.hypot(by - STEP[0], bu - STEP[1]) - 0.075, STEP[1] - bu)
    step_ = np.where(flat & (bx < 0), step_, 1.0)
    r.height[k] += 0.006 * (1.0 - ramp(0.012, 0.022, np.abs(step_ - 0.012))) - 0.014 * (1.0 - ramp(-0.012, 0.0, step_))
    ink("lip", k, 1.0 - ramp(0.02, 0.026, step_))
    ink("hole", k, 1.0 - ramp(-0.01, 0.0, step_))
    fill = np.where(nz[k] > 0.2, np.hypot((bx - FILLER[0]) / 0.75, by - FILLER[1]) - 0.045, 1.0)
    r.height[k] += 0.008 * (1.0 - ramp(0.006, 0.014, np.abs(fill - 0.008)))
    ink("lip", k, 1.0 - ramp(0.014, 0.02, fill))
    ink("hole", k, 1.0 - ramp(-0.012, 0.0, fill))

    # The cowling: a ring of rivets at its back and another round its lip.
    k = of("cowl")
    far = np.hypot(x[k], up[k])
    shell = far > 0.48
    turn = np.arctan2(up[k], x[k]) * 0.5
    studs(k, np.where(shell, aft[k] - FACE + 0.035, 1.0), turn, pitch=0.5 * 2 * math.pi / 40)
    seam(k, np.where(shell, aft[k] - 0.245, 1.0), width=0.016, deep=0.003)
    # The way out for the engine's air, at the bottom of it.
    outlet = np.maximum(np.abs(x[k]) - 0.2, 0.4 - aft[k])
    ink("hole", k, 1.0 - ramp(-0.01, 0.0, np.where(shell & (up[k] < 0), outlet, 1.0)))

    # The tail's ribs, and the rudder's.
    k = of("tail", "elevator")
    level = k[np.abs(nz[k]) > 0.6]
    cloth(level, out[level] - 0.06, 0.235, sag=0.006)
    fin = of("tail", "rudder")
    fin = fin[np.abs(nx[fin]) > 0.6]
    cloth(fin, up[fin] - 0.05, 0.19, sag=0.006)

    # The engine: the cooling fins round its cylinders, the bolts on the propeller's hub.
    k = of("prop")
    far = np.hypot(x[k], up[k])
    fins = (aft[k] > 0.2) & (far > 0.155)
    r.height[k] -= 0.007 * (0.5 + 0.5 * np.cos(2 * math.pi * far / 0.028)) * fins
    ink("fin", k, (0.5 + 0.5 * np.cos(2 * math.pi * far / 0.028)) * fins)
    boss = (ny[k] > 0.8) & (aft[k] < -0.05) & (far < 0.1)
    turn = (np.arctan2(up[k], x[k]) / (2 * math.pi / 6) % 1.0 - 0.5) * 2 * math.pi / 6
    studs(k[boss], (far - 0.052)[boss], (turn * 0.052)[boss] + 0.5, pitch=1.0, radius=0.014, high=0.008)
    ink("hole", k[boss], 1.0 - ramp(0.012, 0.018, far[boss]))

    # The guns: the fluted jacket, and the breech's plates.
    k = of("gun_L")
    gx, gy, gu = x[k] + GUN[0], aft[k] - GUN[1], up[k] - GUN[2]
    jacket = (gy > 0.16) & (gy < 0.6) & (np.hypot(gx, gu) < 0.056)
    turn = np.arctan2(gu, gx) / (2 * math.pi / 14)
    groove = (0.5 + 0.5 * np.cos(2 * math.pi * turn)) * jacket
    r.height[k] -= 0.005 * groove
    ink("fin", k, groove)
    breech = gy > 0.61
    seam(k, np.where(breech, np.abs(gy - 0.86) - 0.16, 1.0), width=0.018, deep=0.004)
    seam(k, np.where(breech & (np.abs(nx[k]) > 0.8), gu + 0.02, 1.0), width=0.016, deep=0.004)
    studs(k, np.where(breech & (np.abs(nx[k]) > 0.8), gu - 0.035, 1.0), gy, pitch=0.09, radius=0.012)

    # The wheels: the spokes under their covers, the lacing round the rim and the hole for the valve.
    k = of("wheels")
    wy, wu = aft[k] - WHEEL[1], up[k] - WHEEL[2]
    far = np.hypot(wy, wu)
    turn = np.arctan2(wu, wy)
    cover = (far < 0.262) & (far > 0.045) & (np.abs(nx[k]) > 0.5)
    spoke = np.abs((turn / (2 * math.pi / 18) + 0.5) % 1.0 - 0.5) * 2 * math.pi / 18 * far
    r.height[k] += 0.003 * (1.0 - ramp(0.0, 0.02, spoke)) * cover
    ink("spoke", k, (1.0 - ramp(0.0, 0.03, spoke)) * cover)
    studs(k, np.where(cover, far - 0.245, 1.0), turn * 0.245, pitch=0.245 * 2 * math.pi / 40, radius=0.01, name="stitch")
    valve = np.hypot(wy - 0.11, wu + 0.13) - 0.024
    r.height[k] += 0.005 * (1.0 - ramp(0.004, 0.012, np.abs(valve - 0.008))) * cover
    ink("hole", k, (1.0 - ramp(-0.008, 0.0, valve)) * cover)

    # Bombs: the bands welded round them.
    k = of("bomb_1")
    at = PROP_Y - bombs[0].location.y
    for share_ in (-0.24, 0.1):
        seam(k, aft[k] - at - share_ * BOMB_LONG, width=0.02, deep=0.004)


def colours(coat):
    """The paint, a `skin.Coat`: the cloth's dope, the wood, the metal and the leather, and then the wear."""
    n = baked.numbers
    x, y, z = coat.place.T
    nx, ny, nz = coat.facing.T
    out, aft, up, at = np.abs(x), PROP_Y - y, z - SHAFT_Z, coat.place
    is_ = lambda *names: np.isin(coat.part, [n[name] for name in names if name in n])
    layer = lambda name: marks.get(name, np.zeros(len(x), dtype=np.float32))
    lay = lambda where, amount, rgb: coat.lay(np.asarray(where) * amount, linear(rgb))
    drawn = lambda *stretch: at * np.array(stretch, dtype=np.float32)

    # The dope: olive above, bare linen below, and the brown tail.
    lay(coat.of == CLOTH, 1.0, PAINT_OLIVE)
    lay(coat.of == LINEN, 1.0, PAINT_LINEN)
    lay(coat.of == PLYWOOD, 1.0, PAINT_TAIL)
    wings_ = is_(*WINGS)
    lay(wings_ * (coat.of == CLOTH), ramp(-0.05, 0.05, -nz), PAINT_LINEN)
    lay(is_("tail", "elevator") * (coat.of == LINEN) * (np.abs(nz) > 0.5), 0.55, PAINT_TAIL)
    # The rudder's stripes, brushed on.
    rudder_ = is_("rudder")
    edge = 4.0
    for back, rgb in STRIPES:
        lay(rudder_, ramp(-0.006, 0.006, aft - edge) * ramp(-0.006, 0.006, back - aft), rgb)
        edge = back
    # The fuselage's sides of plywood and its decking of leather over ply, from the metal back.
    body_ = is_("body") & (coat.of == CLOTH)
    over = up > longeron(aft) - 0.01
    behind = ramp(-0.004, 0.004, aft - METAL + 0.002)
    ply_ = body_ * behind * ramp(-0.004, 0.004, PLY - aft) * ~over * (nz > -0.6)
    deck_ = body_ * behind * ramp(-0.004, 0.004, DECK - aft) * over
    lay(ply_, 1.0, PAINT_PLY)
    lay(deck_, 1.0, PAINT_DECK)
    cloth_ = np.isin(coat.of, (CLOTH, LINEN, PLYWOOD)) * (1.0 - ply_) * (1.0 - deck_)

    # Grain: along the plywood's sheets, and up the struts and out along the blades.
    grain = skin.lumps(drawn(20.0, 1.6, 34.0), 3)
    lay(ply_ + deck_ * 0.5, 0.75 * ramp(0.42, 0.7, grain), (0.25, 0.155, 0.1))
    lay(ply_, 0.35 * ramp(0.62, 0.8, skin.lumps(drawn(9.0, 0.9, 15.0), 8)), (0.52, 0.38, 0.27))
    wood = coat.of == WOOD
    upright = wood & is_("struts")
    lay(upright, 0.6 * ramp(0.4, 0.72, skin.lumps(drawn(55.0, 55.0, 3.0), 13)), (0.25, 0.15, 0.095))
    lay(wood & ~upright & ~is_("prop"), 0.6 * ramp(0.4, 0.72, skin.lumps(drawn(55.0, 30.0, 3.0), 13)), (0.25, 0.15, 0.095))
    blade = wood & is_("prop")
    # The propeller is glued up of leaves of two woods, which its twist cuts across.
    leaf = np.abs(((aft + 0.05 * np.hypot(x, up)) / 0.036) % 1.0 - 0.5) * 2.0
    lay(blade, 0.4 * ramp(0.35, 0.65, leaf), (0.38, 0.235, 0.14))
    lay(blade, 0.35 * ramp(0.5, 0.72, skin.lumps(at * np.array((14.0, 40.0, 14.0), dtype=np.float32), 14)), (0.3, 0.16, 0.08))

    # Cloth weathers unevenly: bleached by the sun, darker where it hangs between its ribs, and pale along their tapes.
    coat.colour *= (0.82 + 0.36 * skin.lumps(at * 1.1, 1))[:, None] * (0.94 + 0.12 * skin.noise(at * 11.0, 5))[:, None]
    lay(cloth_, 0.22 * ramp(0.45, 0.75, skin.lumps(drawn(1.6, 3.5, 3.5), 21)) * np.clip(nz, 0.0, 1.0), (0.56, 0.5, 0.33))
    coat.colour *= (1.0 - 0.13 * layer("sag"))[:, None]
    coat.lay(0.34 * layer("rib") * cloth_, np.minimum(coat.colour * 1.65 + 0.004, 0.8))
    coat.lay(0.16 * layer("tape"), np.minimum(coat.colour * 1.6, 0.8))
    coat.colour *= (1.0 - 0.45 * layer("stitch"))[:, None]
    # Dirt drawn back by the wind, and castor oil from the engine, flung down under the nose and over the wings' roots.
    streaks = ramp(0.52, 0.8, skin.lumps(drawn(9.0, 0.7, 9.0), 11))
    lay(cloth_, 0.2 * streaks, (0.24, 0.19, 0.12))
    root = np.clip(1.0 - (out - 0.35) / 0.75, 0.0, 1.0) * wings_ * (up < 0.4)
    lay(root, 0.55 * ramp(0.35, 0.75, skin.lumps(drawn(5.0, 1.3, 5.0), 71)), (0.27, 0.15, 0.09))
    belly = is_("body") * np.clip(0.1 - up, 0.0, 0.5) * 2.0 * np.clip(1.6 - (aft - METAL) / 1.6, 0.0, 1.0)
    lay(belly, 0.7 * ramp(0.42, 0.72, skin.lumps(drawn(7.0, 0.9, 7.0), 73)), OIL)

    # The bare metal: brushed, blued by the heat, with rust and oil run down it from the engine.
    metal = coat.of == BARE
    coat.colour *= np.where(metal, 0.8 + 0.4 * skin.lumps(drawn(4.0, 14.0, 4.0), 31), 1.0)[:, None]
    lay(metal, 0.3 * ramp(0.5, 0.75, skin.lumps(at * 2.4, 33)), (0.42, 0.47, 0.54))
    low = np.clip(0.75 - (up + 0.45) / 0.9, 0.08, 1.0)
    lay(metal, 0.75 * low * ramp(0.46, 0.62, skin.lumps(drawn(5.0, 6.0, 3.0), 35)), RUST)
    lay(metal, 0.6 * low * ramp(0.55, 0.72, skin.lumps(drawn(6.0, 5.0, 2.2), 37)), OIL)
    lay(metal * is_("cowl"), 0.35 * ramp(0.3, 0.2, aft) * ramp(0.45, 0.7, skin.lumps(at * 7.0, 39)), (0.2, 0.15, 0.1))
    # Leather, rubbed pale where it is leant on.
    hide = coat.of == LEATHER
    lay(hide, 0.4 * ramp(0.4, 0.7, skin.lumps(at * 16.0, 43)), (0.28, 0.16, 0.1))
    lay(hide, 0.4 * ramp(0.03, 0.15, coat.edge), (0.62, 0.42, 0.28))
    lay(deck_, 0.3 * ramp(0.45, 0.7, skin.lumps(at * 6.0, 45)), (0.4, 0.22, 0.12))

    # Rubbed down to what is under it: along the edges, by the seams and where the crew climb up.
    rubbed = ramp(0.01, 0.09, coat.edge)
    coat.lay(0.3 * rubbed * cloth_, np.minimum(coat.colour * 1.6 + 0.02, 0.7))
    flecks = ramp(0.66, 0.71, skin.lumps(at * 24.0, 47))
    lead = wings_ * (1.0 - ramp(0.0, 0.05, aft - fore_of(x, up)))
    trodden = wings_ * (up < 0.4) * (nz > 0.7) * (out < 0.75) * 0.3
    lay(np.maximum(np.maximum(0.7 * lead, trodden), 0.5 * rubbed) * (coat.of == CLOTH), 0.6 * flecks, (0.62, 0.56, 0.4))
    lay(np.isin(coat.of, (OLIVE, IRON, GUNMETAL)), 0.7 * flecks * rubbed, (0.55, 0.54, 0.5))
    lay(wood, 0.45 * flecks * rubbed, (0.75, 0.52, 0.32))

    # What the relief drew: seams, rivets, plates, cooling fins and the dark of the openings.
    lay(layer("lip"), 0.8, (0.45, 0.44, 0.4))
    coat.colour *= (1.0 - 0.6 * layer("seam"))[:, None] * (1.0 - 0.3 * layer("rivet"))[:, None] * (1.0 - 0.72 * layer("fin"))[:, None]
    grimy = 1.0 - ramp(0.0, 0.5, np.abs(layer("seam") - 0.5))
    lay(grimy, 0.3, (0.16, 0.13, 0.09))
    coat.lay(0.12 * layer("plate"), np.minimum(coat.colour * 1.4, 0.8))
    lay(layer("hole"), 0.94, (0.07, 0.06, 0.055))
    # The wheels: the covers stained between their spokes and by the ground, and the tyres grey with dust.
    cover = is_("wheels") & (coat.of == LINEN)
    lay(cover, 0.35 * layer("spoke"), (0.45, 0.36, 0.24))
    lay(cover, 0.5 * ramp(0.4, 0.75, skin.lumps(at * 7.0, 81)), (0.52, 0.42, 0.28))
    lay(coat.of == TYRE, 0.28 * ramp(0.35, 0.7, skin.lumps(at * 7.0, 83)), DUST)
    lay((coat.of == OLIVE) * np.clip(-0.75 - up, 0.0, 0.3) / 0.3, 0.5 * ramp(0.35, 0.65, skin.lumps(at * 9.0, 85)), DUST)
    lay(coat.of == BOMB, 0.3 * ramp(0.5, 0.75, skin.lumps(at * 9.0, 95)), (0.3, 0.28, 0.24))
    # The board of instruments before the pilot.
    board = surface.Wall(None, lambda u, h: point(u, 1.36, h), (0.0, 5.0, 0.3))
    coat.mark(board, 0.0, 0.17, 0.52, 0.26, skin.dials(2, 4, 5), opacity=0.95)
    # Slots and nooks are dark, and what is shut in from the light is grimy: the Quest draws no other shade there.
    coat.colour *= (1.0 - 0.35 * ramp(0.006, 0.014, -coat.height))[:, None]
    coat.colour *= (0.5 + 0.5 * np.clip(coat.sky, 0.0, 1.0) ** 0.8)[:, None]


def own_place(middle):
    """What on the right is not the left's mirror image: the sides with the foothold, and the decking with the filler."""
    aft, up = PROP_Y - middle.y, middle.z - SHAFT_Z
    return 0.2 < middle.x < 0.44 and 2.2 < aft < 3.1 and -0.4 < up < 0.55


def share(middle, normal):
    """How much of its fineness each face keeps: what is inside is seen less of."""
    aft, up = PROP_Y - middle.y, middle.z - SHAFT_Z
    if 1.3 < aft < 2.36 and abs(middle.x) < 0.39 and up < 0.36 and abs(middle.x) + 0.4 * abs(up) < 0.4:
        return 0.55
    # A car's underside is hardly seen and laid out coarse (`surface.fineness`); an aeroplane's is what the ground sees.
    return 2.2 if normal.z < -0.8 else 1.0


def drawn_as(obj, like):
    """Lays all of `obj` at one spot of the part `like`, the middle of its longest face: for wires, which are too thin to
    show more than its colour."""
    uv, mesh = like.data.uv_layers.active.data, like.data
    face = max(mesh.polygons, key=lambda polygon: polygon.area)
    middle = sum((uv[k].uv for k in face.loop_indices), Vector((0, 0))) / face.loop_total
    for loop in (obj.data.uv_layers.active or obj.data.uv_layers.new(name=mesh.uv_layers.active.name)).data:
        loop.uv = middle


left = [wings["L"], *(mover for mover, letter in movers if letter == "L"), guns[0]]
right = [wings["R"], *(mover for mover, letter in movers if letter == "R"), guns[1]]
moving = [mover for mover, _ in movers]
GROUPS = [
    # (what is baked together, what shades it besides)
    ([obj for obj in (*hull_parts, *wings.values(), *moving) if obj not in right], right[:-1]),
    ([prop_obj], [cowl_obj]),
    ([guns[0]], [body_obj]),
    ([bombs[0]], []),
]
if not PLAIN:
    drawn = [obj for parts, _ in GROUPS for obj in parts]
    surface.unwrap(drawn, {obj.name: parts + shading for parts, shading in GROUPS for obj in parts}, CLEAR, apart=own_place, coarse=share)
    surface.lay_as(right, left)
    baked = surface.Bake(GROUPS, [rough for *_, rough in FINISHES], CLEAR, SIDE)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))
    picture = baked.coat([colour for _, colour, _ in FINISHES], colours, keep=arg("--keep"))
    for obj in wires.values():
        drawn_as(obj, guns[0])
    skin.dress([*drawn, *right, *wires.values()], [m for k, m in enumerate(MATERIALS) if k not in CLEAR], picture, "airframe")


# What does not move by itself is one part, which is one draw of each material.
def join(into, others):
    bpy.ops.object.select_all(action="DESELECT")
    for obj in (into, *others):
        obj.select_set(True)
    bpy.context.view_layer.objects.active = into
    bpy.ops.object.join()


join(fixed_obj, [obj for obj in hull_parts if obj is not fixed_obj] + [screen_obj, wires["wires"]])
for letter, wing in wings.items():
    join(wing, [wires[f"wires_{letter}"]])


def under(obj, parent):
    """Hangs `obj` on `parent`, where it is."""
    at = obj.matrix_world.translation.copy()
    obj.parent = parent
    obj.location = at - parent.matrix_world.translation


bpy.context.view_layer.update()
for mover, letter in movers:
    under(mover, wings[letter] if letter else fixed_obj)
for obj in (*wings.values(), prop_obj, *guns, *bombs):
    under(obj, fixed_obj)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
objects = [fixed_obj, *wings.values(), *(mover for mover, _ in movers), prop_obj, *guns, *bombs]
export(OUT)
triangles = lambda o: sum(len(p.vertices) - 2 for p in o.data.polygons)
print("tris:", sum(map(triangles, objects + cockpit_objs)), ", ".join(f"{o.name} {triangles(o)}" for o in objects), f"cockpit {sum(map(triangles, cockpit_objs))}")
print("wrote", OUT)


def preview(directory):
    """Renders it from its sides, ends and corners, above and below, into `directory`."""
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL" if PLAIN else "TEXTURE"
    scene.display.shading.show_backface_culling = True
    MATERIALS[GLASS].diffuse_color[3] = 0.3
    scene.render.resolution_x, scene.render.resolution_y = 1400, 900
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    middle = Vector((0.0, -1.1, -0.1))
    views = {
        "side": (Vector((-20, -1.1, -0.1)), middle, 6.6),
        "front": (Vector((0, 20, 0)), middle, 9.0),
        "top": (Vector((0, -1.1, 20)), middle, 9.0),
        "under": (Vector((-4.5, 4.5, -3.5)), Vector((0, -0.6, -0.2)), 0),
        "three": (Vector((-5.2, 5.2, 1.9)), Vector((0, -0.8, 0)), 0),
        "rear": (Vector((4.8, -8.0, 3.0)), Vector((0, -1.2, 0)), 0),
        "nose": (Vector((-1.7, 3.4, 0.5)), Vector((0, 0.7, 0.1)), 0),
        "seat": (Vector((-1.5, -2.6, 2.0)), Vector((0, -0.2, 0.4)), 0),
        "eye": (point(*EYE_AT), point(0, 0, 0.5), 0),
    }
    for name, (at, target, scale) in views.items():
        cam_data.type = "ORTHO" if scale else "PERSP"
        cam_data.ortho_scale = scale or 1.0
        cam_data.lens, cam_data.clip_start = (18, 0.03) if name == "eye" else (50, 0.1)
        cam.location = at
        cam.rotation_euler = (0.0, 0.0, 0.0) if name == "top" else (target - at).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


if PREVIEW:
    preview(PREVIEW)
