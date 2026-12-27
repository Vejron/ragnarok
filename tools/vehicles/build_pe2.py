"""
Builds the Pe-2 (a twin-engined light bomber in green, tan and blue-black over light blue, with twelve bombs) and
exports it to client/public/models/pe2.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_pe2.py -- \
        [--out client/public/models/pe2.glb] [--preview DIR] [--plain] [--draft] [--keep DIR]

Its surface (panel seams, rivets, louvres, rounded edges, ambient occlusion and roughness) is baked beside it into
pe2.normal.ktx2 and pe2.surface.ktx2 (`surface.py`), and its paint and wear into a third picture inside the `.glb`
(`skin.Coat`), which the Quest draws too. That takes some minutes; `--plain` leaves it out, for a quick look at the
shape, `--draft` bakes it at half the size, for a look at the paint, and `--keep` leaves the pictures as PNGs in a
directory.

Everything is procedural, about 6,000 triangles in all. Its measures were worked out from three pictures of the
aircraft, each point from where it is seen in two of them, and scaled to its real span of 17.16 m.

Conventions
  * Blender: Z up, the nose points along +Y, the right hand side is +X. The glTF exporter turns that into
    the game's vehicle frame (+X right, +Y up, -Z forward), so a game point (x, y, z) is (x, -z, y) here.
  * Origin is the centre of the hull box (PE2_HALF_EXTENTS). It is built with its wheels down.
  * The wings start outside the engines, which are the hull's: a wing shot off takes no engine with it.
  * Nodes the game looks up by name:
      `hull`               everything fixed to the airframe
      `wing_L`, `wing_R`   the outer wings, which can be shot off, each with its `aileron_L`, `aileron_R`
      `elevator`, `rudder_L`, `rudder_R`   origins on their hinges
      `prop_L`, `prop_R`   origins on the propellers' hubs: the game spins them about Z
      `gear_*`             the wheels with their legs, and the doors over them, origins on their hinges: the game folds
                           them away (`looks::gear`, whose axes and angles this prints)
      `gun_L`, `gun_R`     the nose guns, origins on their muzzles
      `turret`, `gun`      the gunner's machine gun, origins on its pivot, built pointing at the nose: the game turns
                           it round to the tail
      `bomb_1..12`         in the order they stay on longest: the four under the wings' roots, then the bay's
      `cockpit`            the pilot's stick, throttle and dials (`common.cockpit`), drawn only from the pilot's seat
      `seat_0..1`          each seat's head point (PE2_SEAT_HEADS)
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
from common import MATERIALS, arg, argv, convex, export, material

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/pe2.glb")))
PREVIEW = arg("--preview")
PLAIN = "--plain" in argv
SIDE = 1024 if "--draft" in argv else 2048  # texels along the pictures

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with PE2_* in crates/shared/src/vehicles/pe2.rs.
# --------------------------------------------------------------------------------------------------
ENGINE_X = 2.36  # how far out the engines, their propellers and the main wheels are
PROP_HUB = Vector((ENGINE_X, 2.66, -0.42))
PROP_RADIUS = 1.5
WHEEL_HUB, WHEEL_RADIUS = Vector((ENGINE_X, 0.57, -1.93)), 0.47
LEG_HINGE = Vector((ENGINE_X, 0.86, -0.8))
WHEEL_AWAY = -0.65  # how high the wheel's hub is folded, over the engine's doors
TAIL_HUB, TAIL_RADIUS = Vector((0.0, -6.15, -0.66)), 0.22
TAIL_HINGE = Vector((0.0, -5.9, -0.2))
TAIL_AWAY = 0.05
NOSE_GUN = Vector((0.17, 4.08, 0.12))  # a nose gun's muzzle
RING = Vector((0.0, 0.72, 0.88))  # the rear gun's pivot
RING_LENGTH = 1.0
RING_HEAD = Vector((0.0, 0.36, -0.04))  # the gunner's head from the pivot, facing the tail behind it
PILOT = Vector((0.0, 1.62, 0.8))
SEAT_HEADS = [PILOT, RING + RING_HEAD]
# Where the bombs hang: the large ones under the wings' roots, the small ones four abreast in the bay.
LARGE_BOMBS = [(s * x, y, z) for x, y, z in ((0.82, -0.05, -0.83), (1.34, 0.1, -0.8)) for s in (-1, 1)]
SMALL_BOMBS = [(x, y, -0.57) for y in (-1.03, 0.03) for x in (-0.3, 0.3, -0.1, 0.1)]
BAY = (0.55, -1.55)  # the bomb bay's ends
BAY_HALF, BAY_ROOF = 0.42, -0.4
WELL = (1.0, -1.0)  # the wheel bays' ends, under the engines
WELL_HALF, WELL_ROOF = 0.28, -0.16
TAIL_WELL = (-5.7, -6.6)
TAIL_WELL_HALF, TAIL_WELL_ROOF = 0.11, 0.3
SILL = 0.51  # the canopy's foot
WINDOW = Vector((0.0, -3.55, 0.0))  # the round window in the rear fuselage's sides
HATCH = (-1.9, -2.58, 0.2)  # the hatch on its back: from, to, half its width

# --------------------------------------------------------------------------------------------------
# Scene and materials (linear colours, and how rough each is)
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

FINISHES = [
    ("green", (0.085, 0.115, 0.055), 0.6),
    ("tan", (0.33, 0.27, 0.13), 0.6),
    ("black", (0.016, 0.017, 0.018), 0.55),
    ("steel", (0.27, 0.28, 0.29), 0.42),
    ("white", (0.78, 0.78, 0.76), 0.45),
    ("tyre", (0.03, 0.026, 0.022), 0.92),
    ("hub", (0.16, 0.36, 0.07), 0.55),
    ("inside", (0.07, 0.085, 0.07), 0.8),
    ("bay", (0.17, 0.175, 0.18), 0.75),
    ("bomb", (0.03, 0.031, 0.032), 0.6),
    ("glass", (0.32, 0.38, 0.4), 0.1),
    ("dial", (0.86, 0.85, 0.8), 0.5),
    ("needle", (0.95, 0.42, 0.08), 0.5),
]
MATERIALS[:] = [material(name, colour) for name, colour, _ in FINISHES]
GREEN, TAN, BLACK, STEEL, WHITE, TYRE, HUB, INSIDE, BAY_GREY, BOMB, GLASS, DIAL, NEEDLE = range(len(FINISHES))
# What is not painted from the picture.
CLEAR = {GLASS, DIAL, NEEDLE}
SMOOTH = math.radians(75)  # edges that bend by less are shaded over


class Part(common.Part):
    def tube(self, points, radius, mat, sides=6, capped=True):
        """A round tube bent through `points`, shaded round; `radius` is one for all of them or one each."""
        points = [Vector(p) for p in points]
        radii = radius if isinstance(radius, (list, tuple)) else [radius] * len(points)
        rings, up = [], None
        for i, (p, r) in enumerate(zip(points, radii)):
            before = (p - points[i - 1]).normalized() if i else None
            after = (points[i + 1] - p).normalized() if i + 1 < len(points) else None
            along = ((before or after) + (after or before)).normalized()
            up = (Vector((0.013, 0.021, 1.0)) if abs(along.z) < 0.9 else Vector((1.0, 0.0, 0.0))) if up is None else up
            u = (up - along * up.dot(along)).normalized()
            up, v = u, along.cross(u)
            rings.append([p + (u * math.cos(a) + v * math.sin(a)) * r for a in (2 * math.pi * (k + 0.5) / sides for k in range(sides))])
        self.rings(rings, mat, caps=(capped, capped))

    def rings(self, rings, mat, caps=(True, True), smooth=True):
        """A body through `rings`, each as many points, in order round it."""
        rings = [[self.bm.verts.new(p) for p in ring] for ring in rings]
        for a, b in zip(rings, rings[1:]):
            for i in range(len(a)):
                j = (i + 1) % len(a)
                face = self.bm.faces.new((a[i], a[j], b[j], b[i]))
                face.material_index, face.smooth = mat, smooth
        for ring, cap in ((rings[0], caps[0]), (rings[-1], caps[1])):
            if cap:
                self.bm.faces.new(ring).material_index = mat

    def turned(self, profile, mat, sides=10, at=(0.0, 0.0, 0.0)):
        """A shape turned about the Y axis through `at`: `profile` its (y, radius) points, one on the axis a tip."""
        at = Vector(at)
        rings = [[at + Vector((r * math.cos(a), y, r * math.sin(a))) for a in (2 * math.pi * (k + 0.5) / sides for k in range(sides))] if r > 1e-5 else at + Vector((0, y, 0)) for y, r in profile]
        for a, b in zip(rings, rings[1:]):
            for i in range(sides):
                j = (i + 1) % sides
                points = [a] if isinstance(a, Vector) else [a[i], a[j]]
                points += [b] if isinstance(b, Vector) else [b[j], b[i]]
                face = self.bm.faces.new([self.bm.verts.new(p) for p in points])
                face.material_index, face.smooth = mat, True


class Skin(common.Part):
    """Faces wound by hand, which `build` leaves as they are: an open shell has no outside to find."""

    def face(self, points, mat, out):
        """A face looking along `out`, whichever way round its points come."""
        corners = []
        for point in map(Vector, points):
            if all((point - kept).length > 1e-5 for kept in corners):
                corners.append(point)
        if len(corners) < 3:
            return
        normal = Vector()
        for k in range(1, len(corners) - 1):
            normal += (corners[k] - corners[0]).cross(corners[k + 1] - corners[0])
        if normal.dot(Vector(out)) < 0:
            corners.reverse()
        self.bm.faces.new([self.bm.verts.new(point - self.location) for point in corners]).material_index = mat

    def both(self, points, mat, out):
        """The same on the right and, mirrored, on the left."""
        for side in (1, -1):
            flip = Vector((side, 1, 1))
            self.face([Vector(p) * flip for p in points], mat, Vector(out) * flip)

    def strap(self, a, b, out, width, mat, off=0.006):
        """A flat bar from `a` to `b` lying on a surface that looks along `out`, seen from either side of it."""
        a, b, out = Vector(a), Vector(b), Vector(out).normalized()
        aside = (b - a).cross(out).normalized() * width / 2
        for side in (1, -1):
            lift = out * off * side
            self.face([a - aside + lift, a + aside + lift, b + aside + lift, b - aside + lift], mat, out * side)

    def build(self):
        bmesh.ops.remove_doubles(self.bm, verts=self.bm.verts, dist=1e-4)
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for m in MATERIALS:
            mesh.materials.append(m)
        obj = bpy.data.objects.new(self.name, mesh)
        obj.location = self.location
        scene.collection.objects.link(obj)
        return obj


def lerp(a, b, t):
    return a + (b - a) * t


def table(rows, y):
    """The row of `rows`, by their first number, from the nose back, worked out at `y`."""
    for fore, aft in zip(rows, rows[1:]):
        if fore[0] >= y >= aft[0]:
            t = (fore[0] - y) / (fore[0] - aft[0])
            return [lerp(a, b, t) for a, b in zip(fore, aft)]
    raise ValueError(f"nothing at {y}")


def mirrored(points):
    """A section's right half from its foot up, and the left half back down."""
    return points + [Vector((-p.x, p.y, p.z)) for p in reversed(points) if abs(p.x) > 1e-6]


def oval(y, wide, foot, low, high, angles, power=2.15, waist=0.52, centre=0.0):
    """The section at `y` of a body `wide` either side of `centre`, from `low` to `high`, flat along its foot out to
    `foot` and round above: from the foot's right edge up over the top and back down, a point at each of `angles`."""
    middle = lerp(low, high, waist)
    points = [Vector((foot, y, low))]
    for degrees in angles:
        c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
        up = (high - middle) if s > 0 else (middle - low)
        points.append(Vector((0.0 if degrees == 90 else max(wide * abs(c) ** (2 / power), foot if s < 0 else 0.0), y, middle + up * math.copysign(abs(s) ** (2 / power), s))))
    return [p + Vector((centre, 0, 0)) for p in mirrored(points)]


# --------------------------------------------------------------------------------------------------
# The fuselage
# --------------------------------------------------------------------------------------------------
# (how far forward, half width, half the flat of its belly, belly, back)
BODY = [
    (4.16, 0.07, 0.02, -0.06, 0.08),
    (4.05, 0.165, 0.05, -0.16, 0.15),
    (3.8, 0.27, 0.08, -0.29, 0.23),
    (3.4, 0.37, 0.12, -0.42, 0.33),
    (3.0, 0.445, 0.15, -0.51, 0.44),
    (2.72, 0.49, 0.18, -0.56, 0.51),
    (2.21, 0.55, 0.22, -0.625, 0.64),
    (1.26, 0.61, 0.29, -0.685, 0.74),
    (1.1, 0.615, 0.31, -0.69, 0.74),
    (0.55, 0.62, BAY_HALF, -0.7, 0.735),
    (0.15, 0.62, BAY_HALF, -0.705, 0.72),
    (-0.8, 0.61, BAY_HALF, -0.7, 0.7),
    (-1.55, 0.59, BAY_HALF, -0.665, 0.69),
    (-2.6, 0.545, 0.23, -0.56, 0.69),
    (-3.9, 0.48, 0.16, -0.41, 0.67),
    (-5.2, 0.4, 0.13, -0.3, 0.6),
    (-5.7, 0.365, TAIL_WELL_HALF, -0.255, 0.565),
    (-6.6, 0.3, TAIL_WELL_HALF, -0.175, 0.49),
    (-7.6, 0.2, 0.07, -0.095, 0.34),
    (-8.42, 0.09, 0.03, -0.05, 0.16),
]
ANGLES = (-52, -28, -6, 14, 34, 53, 72, 90)
SILL_POINT = 6  # which point of a section is the canopy's sill
OPEN = (2.72, 0.55)  # where its back is open: under the canopy and the gunner's dome


def section(row):
    y, wide, foot, low, high = row
    points = oval(y, wide, foot, low, high, ANGLES)
    if 1.0 < y < 2.3:
        for k, side in ((SILL_POINT, 1), (len(points) - 1 - SILL_POINT, -1)):
            points[k] = Vector((side * 0.4, y, SILL))
    return points


body = Skin("body")
sections = [section(row) for row in BODY]
count = len(sections[0])
for (y0, *_), (y1, *_), a, b in zip(BODY, BODY[1:], sections, sections[1:]):
    for i in range(count):
        j = (i + 1) % count
        if i == count - 1 and any(fore >= y0 and y1 >= aft for fore, aft in (BAY, TAIL_WELL)):
            continue
        if OPEN[0] >= y0 and y1 >= OPEN[1] and SILL_POINT <= i < count - 1 - SILL_POINT:
            continue
        corners = [a[i], a[j], b[j], b[i]]
        middle = sum(corners, Vector()) / 4
        body.face(corners, GREEN, middle - Vector((0, middle.y, lerp(a[0].z, a[8].z, 0.5))))
body.face(sections[0], GREEN, (0, 1, 0))
body.face(sections[-1], GREEN, (0, -1, 0))

# The canopy's foot, from the middle of the windscreen back to the hoop, on the right.
FOOT = [Vector((0.09, 2.72, SILL)), Vector((0.29, 2.46, SILL - 0.01)), Vector((0.4, 2.21, SILL)), Vector((0.4, 1.73, SILL)), Vector((0.4, 1.26, SILL))]
# A hoop over the canopy, from its rail to the top.
ARCH = [(0.235, 0.885), (0.13, 0.985), (0.0, 1.025)]
hoop = lambda y: [Vector((0.4, y, SILL))] + [Vector((x, y, z)) for x, z in ARCH]
# The dome's foot, a little over its waist, and its crown, from the hoop round to its back, on the right.
DOME = [
    [Vector(p) for p in ((0.365, 1.1, 0.64), (0.365, 0.86, 0.645), (0.29, 0.64, 0.655), (0.155, 0.5, 0.665), (0.0, 0.455, 0.67))],
    [Vector(p) for p in ((0.325, 1.1, 0.84), (0.325, 0.88, 0.85), (0.26, 0.685, 0.86), (0.135, 0.565, 0.865), (0.0, 0.525, 0.87))],
    [Vector(p) for p in ((0.19, 1.1, 0.965), (0.19, 0.92, 0.98), (0.15, 0.8, 0.985), (0.08, 0.735, 0.985), (0.0, 0.715, 0.985))],
]
DOME_TOP = [Vector((0.0, 1.1, 1.02)), Vector((0.0, 0.9, 1.035))]

UP = Vector((0, 0, 1))
fore, wide_ = sections[5], sections[6]
body.both([fore[7], fore[8], FOOT[0]], GREEN, UP)
body.both([Vector((0, 2.72, SILL)), fore[8], FOOT[0]], GREEN, UP)
body.both([fore[7], FOOT[0], FOOT[1]], GREEN, UP)
body.both([fore[6], fore[7], FOOT[1], wide_[6]], GREEN, UP)
hoops = [cut for row, cut in zip(BODY, sections) if OPEN[1] <= row[0] <= 1.1]
body.both([hoops[0][6], hoops[1][6], DOME[0][1], DOME[0][0]], GREEN, UP)
body.both([hoops[1][6], hoops[1][7], DOME[0][2], DOME[0][1]], GREEN, UP)
body.both([hoops[1][7], hoops[1][8], DOME[0][4], DOME[0][3], DOME[0][2]], GREEN, UP)
# The solid hoop between the canopy and the dome, and its back round the dome's front.
for a, b in zip(hoop(1.26), hoop(1.26)[1:]):
    c, d = a - Vector((0, 0.16, 0)), b - Vector((0, 0.16, 0))
    body.both([a, b, d, c], TAN, (a.x + b.x, 0, a.z + b.z - 1.0))
    body.both([a, b, d, c], INSIDE, (-a.x - b.x, 0, 1.0 - a.z - b.z))
for k, (a, b) in enumerate(zip(hoop(1.1), hoop(1.1)[1:])):
    # The dome is a little wider than the hoop: the step between them is seen from ahead, and from inside it.
    inner = [DOME[0][0], DOME[1][0], DOME[2][0], DOME_TOP[0]]
    body.both([a, b, inner[k + 1], inner[k]], TAN, (0, 1, 0))
    body.both([a, b, inner[k + 1], inner[k]], INSIDE, (0, -1, 0))

# The bomb bay: its walls and its roof, seen from below, and its doors hanging open.
for half, (front, back), roof, rows in ((BAY_HALF, BAY, BAY_ROOF, BODY), (TAIL_WELL_HALF, TAIL_WELL, TAIL_WELL_ROOF, BODY)):
    ends = [y for y, *_ in rows if front >= y >= back]
    foot = lambda y: table(rows, y)[3]
    for a, b in zip(ends, ends[1:]):
        body.both([(half, a, foot(a)), (half, b, foot(b)), (half, b, roof), (half, a, roof)], BAY_GREY, (-1, 0, 0))
    body.face([(half, front, roof), (-half, front, roof), (-half, back, roof), (half, back, roof)], BAY_GREY, (0, 0, -1))
    for y, out in ((front, -1), (back, 1)):
        body.face([(half, y, roof), (-half, y, roof), (-half, y, foot(y)), (half, y, foot(y))], BAY_GREY, (0, out, 0))


# --------------------------------------------------------------------------------------------------
# The wings, the tailplane and the fins: each a skin through sections given by their leading edge, their trailing
# edge and how thick they are, with a flap cut out of its back.
# --------------------------------------------------------------------------------------------------
# An aerofoil: how far along the chord, and how far over and under it as a share of its thickness.
FOIL = ((0.0, 0.0, 0.0), (0.018, 0.22, 0.16), (0.09, 0.44, 0.28), (0.3, 0.6, 0.4), (0.55, 0.5, 0.33))
EVEN = ((0.0, 0.0, 0.0), (0.03, 0.25, 0.25), (0.28, 0.5, 0.5), (0.55, 0.4, 0.4))


def foil(nose, tail, up, thick, hinge, shape):
    """A section's points: over it from the nose to the hinge, the tail, and back under it."""
    nose, tail, up = Vector(nose), Vector(tail), Vector(up) * thick
    along = lambda t: nose.lerp(tail, t)
    left = (1.0 - hinge) / (1.0 - shape[-1][0])
    over = [along(t) + up * a for t, a, _ in shape] + [along(hinge) + up * shape[-1][1] * left]
    under = [along(t) - up * b for t, _, b in shape] + [along(hinge) - up * shape[-1][2] * left]
    return over, tail, under


def aerofoil(skin_, rows, flaps, mat, shape=FOIL, up=(0, 0, 1), skip=()):
    """Lays the skin through `rows` (nose, tail, thickness, where along it the hinge is), leaving out the back of the
    spans `flaps`, and gives those spans' sections. `skip` names spans whose underside is open: over a wheel's bay."""
    up = Vector(up)
    cuts = [foil(nose, tail, up, thick, hinge, shape) for nose, tail, thick, hinge in rows]
    for k, (a, b) in enumerate(zip(cuts, cuts[1:])):
        for (over0, tail0, under0), (over1, tail1, under1) in ((a, b),):
            for i in range(len(over0) - 1):
                skin_.face([over0[i], over0[i + 1], over1[i + 1], over1[i]], mat, up)
                if k not in skip or i >= len(over0) - 2:
                    skin_.face([under0[i], under0[i + 1], under1[i + 1], under1[i]], mat, -up)
            if k in flaps:
                skin_.face([over0[-1], under0[-1], under1[-1], over1[-1]], mat, over0[-1] - over0[0])
            else:
                skin_.face([over0[-1], tail0, tail1, over1[-1]], mat, up)
                skin_.face([under0[-1], tail0, tail1, under1[-1]], mat, -up)
        for at, there, out in ((a, k - 1, 1), (b, k + 1, -1)):
            # The ends of the gap a flap swings in.
            if k in flaps and there not in flaps and 0 <= there < len(cuts) - 1:
                over, tail, under = at
                skin_.face([over[-1], tail, under[-1]], mat, (b[1] - a[1]) * out)
    return [(cuts[k], cuts[k + 1]) for k in flaps]


def flap(name, spans, mat, gap=0.025, short=0.02):
    """A control surface filling `spans`, its nose rounded a little behind the gap, its origin midway along its hinge."""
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
        rings.append([p + shift for p in (middle + back * 0.35 * gap, over[-1] + back * 2 * gap, tail, under[-1] + back * 2 * gap)])
    up = rings[0][1] - rings[0][3]
    for a, b in zip(rings, rings[1:]):
        for i in range(4):
            j = (i + 1) % 4
            part.face([a[i], a[j], b[j], b[i]], mat, up if i < 2 else -up)
    part.face(rings[0], mat, -way)
    part.face(rings[-1], mat, way)
    return part


WING_FLAT = 2.92  # how far out the wings start to rise, by `RISE` for each metre
WING_Z, RISE = -0.36, 0.138
wing_z = lambda x: WING_Z + RISE * max(0.0, x - WING_FLAT)
# (how far out, leading edge, trailing edge, thickness, where the hinge is)
WING = [
    (0.48, 1.13, -2.68, 0.52, 0.82),
    (0.64, 1.08, -2.58, 0.48, 0.8),
    (0.9, 1.06, -2.47, 0.46, 0.79),
    (1.95, 1.03, -2.34, 0.44, 0.79),
    (2.77, 0.96, -2.23, 0.43, 0.79),
    (WING_FLAT, 0.93, -2.2, 0.42, 0.79),
]
OUTER = [
    (WING_FLAT, 0.93, -2.2, 0.42, 0.79),
    (4.0, 0.72, -1.97, 0.355, 0.79),
    (5.12, 0.53, -1.71, 0.29, 0.79),
    (6.7, 0.28, -1.37, 0.21, 0.775),
    (8.05, 0.05, -1.03, 0.13, 0.765),
    (8.36, -0.08, -0.89, 0.095, 0.76),
    (8.52, -0.25, -0.74, 0.05, 0.7),
    (8.58, -0.4, -0.62, 0.02, 0.6),
]
AILERON = (2, 3)  # the spans the ailerons fill


def wing_rows(rows, side):
    # The first trailing edge runs on in under the body, which is narrower there.
    return [((side * x, fore_, wing_z(x)), (side * min(x, x if x > 0.5 else 0.33), aft, wing_z(x) - 0.02 * (fore_ - aft)), thick, hinge) for x, fore_, aft, thick, hinge in rows]


movers = []
wings = []
centre_part, tail_part, nacelles = Skin("centre"), Skin("tail"), Skin("nacelles")
for side, letter in ((-1, "L"), (1, "R")):
    aerofoil(centre_part, wing_rows(WING, side), (), GREEN, skip=(3,))
    part = Skin(f"wing_{letter}")
    spans = aerofoil(part, wing_rows(OUTER, side), AILERON, GREEN)
    # Its root, seen once the wing is off, and the same end left on the hull.
    over, tail, under = foil(*wing_rows(OUTER, side)[0][:2], (0, 0, 1), OUTER[0][3], OUTER[0][4], FOIL)
    root = over + [tail] + under[::-1]
    part.face(root, BAY_GREY, (-side, 0, 0))
    centre_part.face([p - Vector((side * 0.004, 0, 0)) for p in root], BAY_GREY, (side, 0, 0))
    wings.append(part.build())
    movers.append((flap(f"aileron_{letter}", spans, GREEN).build(), wings[-1]))

TAIL_Z, TAIL_RISE = 0.15, 0.14
tail_z = lambda x: TAIL_Z + TAIL_RISE * x
TAILPLANE = [(0.12, -6.12, -8.36, 0.2, 0.62), (0.42, -6.28, -8.32, 0.18, 0.6), (2.32, -6.84, -8.22, 0.12, 0.49), (2.5, -6.9, -8.18, 0.11, 0.46)]
elevators = []
for side in (-1, 1):
    rows = [((side * x, fore_, tail_z(x)), (side * x, aft, tail_z(x)), thick, hinge) for x, fore_, aft, thick, hinge in TAILPLANE]
    elevators.append(aerofoil(tail_part, rows, (1,), GREEN, shape=EVEN))
halves = [flap("elevator", spans, GREEN) for spans in elevators]
# Both halves are one part, which turns about the middle of the hinges.
hinge_y = sum(half.location.y for half in halves) / 2
elevator_at = Vector((0, hinge_y, tail_z(1.37)))
objs = [half.build() for half in halves]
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

FIN_X = 2.52
# (how high, leading edge, trailing edge, thickness, where the hinge is)
FIN = [
    (-0.06, -7.22, -7.58, 0.02, 0.6),
    (0.05, -6.96, -7.83, 0.07, 0.56),
    (0.3, -6.72, -8.07, 0.12, 0.54),
    (0.68, -6.64, -8.19, 0.13, 0.52),
    (1.06, -6.72, -8.16, 0.12, 0.51),
    (1.38, -6.93, -8.0, 0.09, 0.49),
    (1.58, -7.15, -7.8, 0.05, 0.47),
    (1.66, -7.34, -7.6, 0.02, 0.45),
]
for side, letter in ((-1, "L"), (1, "R")):
    rows = [((side * FIN_X, fore_, z), (side * FIN_X, aft, z), thick, hinge) for z, fore_, aft, thick, hinge in FIN]
    spans = aerofoil(tail_part, rows, (1, 2, 3, 4, 5), GREEN, shape=EVEN, up=(side, 0, 0))
    movers.append((flap(f"rudder_{letter}", spans, GREEN).build(), None))

# --------------------------------------------------------------------------------------------------
# The engines' nacelles, with the wheels' bays under them
# --------------------------------------------------------------------------------------------------
NACELLE = [
    (2.47, 0.335, 0.1, -0.755, -0.085),
    (2.4, 0.38, 0.12, -0.84, -0.05),
    (2.05, 0.415, 0.15, -1.0, 0.07),
    (1.5, 0.445, 0.21, -1.1, 0.17),
    (1.0, 0.455, WELL_HALF, -1.135, 0.2),
    (0.3, 0.46, WELL_HALF, -1.14, 0.16),
    (-0.4, 0.455, WELL_HALF, -1.12, 0.06),
    (-1.0, 0.43, WELL_HALF, -1.06, -0.05),
    (-1.7, 0.35, 0.18, -0.95, -0.19),
    (-2.15, 0.24, 0.11, -0.82, -0.32),
    (-2.36, 0.13, 0.06, -0.71, -0.44),
]
NACELLE_ANGLES = (-48, -22, 4, 30, 58, 90)
for side in (-1, 1):
    centre = side * ENGINE_X
    cuts = [oval(y, wide, foot, low, high, NACELLE_ANGLES, power=2.3, centre=centre) for y, wide, foot, low, high in NACELLE]
    around_ = len(cuts[0])
    for (y0, *_), (y1, *_), a, b in zip(NACELLE, NACELLE[1:], cuts, cuts[1:]):
        for i in range(around_):
            j = (i + 1) % around_
            if i == around_ - 1 and WELL[0] >= y0 and y1 >= WELL[1]:
                continue
            corners = [a[i], a[j], b[j], b[i]]
            middle = sum(corners, Vector()) / 4
            nacelles.face(corners, GREEN, middle - Vector((centre, middle.y, lerp(a[0].z, a[6].z, 0.5))))
    nacelles.face(cuts[0], BLACK, (0, 1, 0))
    nacelles.face(cuts[-1], GREEN, (0, -1, 0))
    foot = lambda y: table(NACELLE, y)[3]
    ends = [y for y, *_ in NACELLE if WELL[0] >= y >= WELL[1]]
    for wall in (-1, 1):
        x = centre + wall * WELL_HALF
        for a, b in zip(ends, ends[1:]):
            nacelles.face([(x, a, foot(a)), (x, b, foot(b)), (x, b, WELL_ROOF), (x, a, WELL_ROOF)], BAY_GREY, (-wall, 0, 0))
    corner = lambda x, y, z: Vector((centre + x * WELL_HALF, y, z))
    nacelles.face([corner(-1, WELL[0], WELL_ROOF), corner(1, WELL[0], WELL_ROOF), corner(1, WELL[1], WELL_ROOF), corner(-1, WELL[1], WELL_ROOF)], BAY_GREY, (0, 0, -1))
    for y, out in ((WELL[0], -1), (WELL[1], 1)):
        nacelles.face([corner(-1, y, WELL_ROOF), corner(1, y, WELL_ROOF), corner(1, y, foot(y)), corner(-1, y, foot(y))], BAY_GREY, (0, out, 0))

shells = [part.build() for part in (body, centre_part, nacelles, tail_part)]
body_obj, centre_obj, nacelle_obj, tail_obj = shells

# --------------------------------------------------------------------------------------------------
# What is fixed to it: the exhausts, the canopy's bars, the bomb bay's doors and racks
# --------------------------------------------------------------------------------------------------
EXHAUSTS = (2.0, 1.68, 1.36, 1.06)
fixed = Part("hull")
for engine in (-ENGINE_X, ENGINE_X):
    for out in (-1, 1):
        for y in EXHAUSTS:
            root = Vector((engine + out * 0.415, y + 0.05, -0.27))
            tip = Vector((engine + out * 0.505, y - 0.13, -0.255))
            fixed.tube([root, tip], [0.045, 0.032], BLACK, sides=5)
for side in (-1, 1):
    # The bay's doors, a hand's breadth off the bombs in it.
    fixed.box((side * (BAY_HALF + 0.05), sum(BAY) / 2, -0.82), (0.02, BAY[0] - BAY[1] - 0.04, 0.27), BAY_GREY)
    # The racks the large bombs hang from.
    for x, y, z in LARGE_BOMBS[:4]:
        if x * side > 0:
            fixed.box((x, y, z + 0.17), (0.05, 0.7, 0.14), STEEL)
fixed_obj = fixed.build()

glass = Skin("glass")
bars = Skin("bars")
RAIL, TOP = lambda y: Vector((0.235, y, 0.885)), lambda y: Vector((0.0, y, 1.025))
SHOULDER = lambda y: Vector((0.13, y, 0.985))
SCREEN = Vector((0.075, 2.36, 0.845))  # the flat windscreen's upper corner
FRONT, MID, REAR = 2.21, 1.73, 1.26
left = lambda p: Vector((-p.x, p.y, p.z))
glass.face([FOOT[0], left(FOOT[0]), left(SCREEN), SCREEN], GLASS, (0, 1, 0.8))
glass.both([FOOT[0], SCREEN, RAIL(FRONT), FOOT[1]], GLASS, (1, 1, 0.6))
glass.both([FOOT[1], RAIL(FRONT), FOOT[2]], GLASS, (1, 0.5, 0.4))
glass.face([SCREEN, left(SCREEN), left(SHOULDER(FRONT)), TOP(FRONT), SHOULDER(FRONT)], GLASS, (0, 1, 1))
glass.both([SCREEN, SHOULDER(FRONT), RAIL(FRONT)], GLASS, (1, 1, 1))
for a, b, foot0, foot1 in ((FRONT, MID, FOOT[2], FOOT[3]), (MID, REAR, FOOT[3], FOOT[4])):
    glass.both([foot0, RAIL(a), RAIL(b), foot1], GLASS, (1, 0, 0.4))
    glass.both([RAIL(a), SHOULDER(a), SHOULDER(b), RAIL(b)], GLASS, (1, 0, 1))
    glass.both([SHOULDER(a), TOP(a), TOP(b), SHOULDER(b)], GLASS, (0.2, 0, 1))
OUT_OF = Vector((0, 0.86, 0.6))
for low, high in zip(DOME, DOME[1:]):
    for k in range(4):
        corners = [low[k], low[k + 1], high[k + 1], high[k]]
        glass.both(corners, GLASS, sum(corners, Vector()) / 4 - OUT_OF)
crown = DOME[2]
glass.both([crown[0], crown[1], DOME_TOP[1], DOME_TOP[0]], GLASS, UP)
for k in (1, 2, 3):
    glass.both([crown[k], crown[k + 1], DOME_TOP[1]], GLASS, UP)
glass_obj = glass.build()


def bar(a, b, out, width=0.034):
    """One of the canopy's bars, on the right and the left; one along the middle once."""
    a, b, out = Vector(a), Vector(b), Vector(out)
    bars.strap(a, b, out, width, TAN)
    if max(abs(a.x), abs(b.x)) > 1e-4 and abs(a.x + b.x) > 1e-4:
        bars.strap(left(a), left(b), left(out), width, TAN)


bar(FOOT[0], SCREEN, (0.4, 1, 0.7))
bar(SCREEN, left(SCREEN), (0, 1, 1), 0.03)
bar(FOOT[1], RAIL(FRONT), (1, 0.8, 0.5))
bar(SCREEN, RAIL(FRONT), (0.7, 1, 0.9), 0.03)
for y, width in ((FRONT, 0.06), (MID, 0.034)):
    points = [Vector((0.4, y, SILL)), RAIL(y), SHOULDER(y), TOP(y)]
    for a, b in zip(points, points[1:]):
        bar(a, b, (b.z - a.z, 0, a.x - b.x), width)
bar(RAIL(FRONT), RAIL(REAR), (1, 0, 0.7), 0.04)
for a, b in zip(FOOT, FOOT[1:]):
    along = b - a
    bar(a + Vector((0, 0, 0.012)), b + Vector((0, 0, 0.012)), (abs(along.y), abs(along.x), 0.35), 0.045)
for a, b in zip(DOME[0], DOME[0][1:]):
    bar(a + Vector((0, 0, 0.012)), b + Vector((0, 0, 0.012)), (a + b) / 2 - OUT_OF, 0.045)
for k in (1, 3):
    # Two ribs over the dome from either side.
    points = [ring[k] for ring in DOME] + [DOME_TOP[1]]
    for a, b in zip(points, points[1:]):
        bar(a, b, (a + b) / 2 - OUT_OF, 0.028)
bars_obj = bars.build()

# --------------------------------------------------------------------------------------------------
# Inside the canopy: a tub from its foot down to the floor, the seats and the gunner's bulkhead
# --------------------------------------------------------------------------------------------------
FLOOR = -0.22
tub = Skin("inside")
rim = FOOT + [Vector((0.4, 1.1, SILL))] + DOME[0]
sole = [Vector((p.x * 0.88, min(max(p.y, 0.6), 2.5), FLOOR)) for p in rim]
for a, b, c, d in zip(rim, rim[1:], sole, sole[1:]):
    tub.both([a, b, d, c], INSIDE, Vector((0, 1.5, 0.3)) - (a + b) / 2)
tub.face([rim[0], left(rim[0]), left(sole[0]), sole[0]], INSIDE, (0, -1, 0))
tub.face(sole + [left(p) for p in reversed(sole)], INSIDE, UP)
tub_obj = tub.build()

seats = Part("seats")
pan = PILOT.z - 0.765
seats.box((0, PILOT.y + 0.02, pan - 0.04), (0.42, 0.42, 0.08), INSIDE)
convex(seats, [(x, PILOT.y + dy, z) for x in (-0.21, 0.21) for dy, z in ((-0.16, pan - 0.08), (-0.2, pan - 0.08), (-0.26, pan + 0.78), (-0.3, pan + 0.78))], STEEL)
seats.cylinder((0, RING.y + 0.36, RING.z - 0.84), 0.17, 0.05, INSIDE, segments=8)
# The coaming over the instruments, and the gunner's radio.
convex(seats, [(x * s, y, z) for s in (-1, 1) for x, y, z in ((0.3, 2.44, 0.46), (0.3, 2.3, 0.46), (0.34, 2.3, 0.1), (0.34, 2.42, 0.1))], BLACK)
seats_obj = seats.build()

# --------------------------------------------------------------------------------------------------
# What moves: the propellers, the guns, the wheels and the bombs
# --------------------------------------------------------------------------------------------------
prop = Part("prop_L", location=Vector((-PROP_HUB.x, PROP_HUB.y, PROP_HUB.z)))
prop.turned([(0.41, 0.0), (0.4, 0.035), (0.29, 0.125), (0.16, 0.205)], WHITE)
prop.turned([(0.16, 0.205), (0.02, 0.275), (-0.17, 0.32), (-0.18, 0.0)], BLACK)
for k in range(3):
    turn = Matrix.Rotation(2 * math.pi * k / 3, 3, "Y")
    rows = []
    # (out along the blade, its chord, its thickness, how far its nose is turned ahead)
    for r, chord, thick, pitch in ((0.16, 0.09, 0.08, 60), (0.42, 0.17, 0.05, 48), (0.8, 0.25, 0.034, 33), (1.15, 0.21, 0.024, 24), (1.4, 0.115, 0.016, 19), (PROP_RADIUS, 0.03, 0.01, 18)):
        # Turning, a blade that points right goes up: its nose is its upper edge, set ahead.
        c, s = math.cos(math.radians(pitch)), math.sin(math.radians(pitch))
        nose, back = Vector((0, s, c)) * chord * 0.42, Vector((0, -s, -c)) * chord * 0.58
        flat = Vector((0, c, -s)) * thick / 2
        middle = nose.lerp(back, 0.35)
        rows.append([turn @ (Vector((r, 0, 0)) + p) for p in (nose, middle + flat, back, middle - flat)])
    prop.rings(rows, BLACK, caps=(False, True))
prop_obj = prop.build()

nose_guns = []
for side, letter in ((-1, "L"), (1, "R")):
    gun = Part(f"gun_{letter}", location=Vector((side * NOSE_GUN.x, NOSE_GUN.y, NOSE_GUN.z)))
    gun.tube([(0, -0.5, 0), (0, 0, 0)], [0.022, 0.017], BLACK, sides=6)
    nose_guns.append(gun.build())

turret = Part("turret", location=RING)
turret.cylinder((0, 0, -0.2), 0.03, 0.3, STEEL, segments=6)
turret.box((0, 0, -0.05), (0.1, 0.12, 0.05), STEEL)
turret_obj = turret.build()
rear_gun = Part("gun", location=RING)
rear_gun.box((0, -0.02, 0), (0.07, 0.44, 0.09), BLACK)
rear_gun.box((0.075, 0.0, 0.0), (0.08, 0.16, 0.13), STEEL)
rear_gun.tube([(0, 0.18, 0), (0, 0.62, 0)], 0.026, BLACK, sides=6)
rear_gun.tube([(0, 0.6, 0), (0, RING_LENGTH, 0)], 0.014, BLACK, sides=5)
rear_gun.bar((0, -0.24, -0.02), (0, -0.3, -0.12), 0.09, 0.025, BLACK)
rear_gun_obj = rear_gun.build()


def folding(name, at, turn, angle, axis="X"):
    """Prints how a part folds away, for `looks::gear`: the game's own axes, about its origin `at`."""
    x, y, z = Vector(turn).normalized()
    print(f"gear: {name} folds {angle:.4f} rad about game ({x:.4f}, {z:.4f}, {-y:.4f}) at ({at[0]:.3f}, {at[2]:.3f}, {-at[1]:.3f})")


def swing(hinge, hub, away):
    """The angle about +X that brings a wheel's `hub` round `hinge` up behind it, to the height `away`."""
    down = hub - hinge
    long = math.hypot(down.y, down.z)
    up = away - hinge.z
    folded = Vector((0, -math.sqrt(long * long - up * up), up))
    angle = math.atan2(folded.z, folded.y) - math.atan2(down.z, down.y)
    return (angle + math.pi) % (2 * math.pi) - math.pi, hinge + folded


def wheel(part, hub, radius, half, sides, rim):
    """A wheel on its axle, in the frame of `part`: the tyre, and a disc either side."""
    part.lathe(
        [(-half * 0.55, 0.0, HUB), (-half * 0.55, rim, TYRE), (-half, rim + 0.03, TYRE), (-half * 0.92, radius * 0.86, TYRE), (-half * 0.45, radius, TYRE), (half * 0.45, radius, TYRE), (half * 0.92, radius * 0.86, TYRE), (half, rim + 0.03, TYRE), (half * 0.55, rim, HUB), (half * 0.55, 0.0, HUB)],
        segments=sides,
        crease=math.radians(50),
    )
    for vert in part.bm.verts:
        if not vert.tag:
            vert.co += hub
            vert.tag = True


legs = []
angle, away = swing(LEG_HINGE, WHEEL_HUB, WHEEL_AWAY)
print(f"gear: the main wheels fold to y {away.y:.3f}, z {away.z:.3f}")
doors = []
for side, letter in ((-1, "L"), (1, "R")):
    flip = Vector((side, 1, 1))
    hinge = LEG_HINGE * flip
    leg = Part(f"gear_{letter}", location=hinge)
    hub = WHEEL_HUB * flip - hinge
    wheel(leg, hub, WHEEL_RADIUS, 0.15, 18, 0.2)
    leg.tube([hub + Vector((-0.24, 0, 0)), hub + Vector((0.24, 0, 0))], 0.035, STEEL, sides=6)
    for x in (-0.215, 0.215):
        # A leg either side of the wheel: its thick upper half, and the bright rod that slides in it.
        top, foot_ = Vector((x, 0, 0)), Vector((x, hub.y, hub.z))
        knee = top.lerp(foot_, 0.62)
        leg.tube([top, knee], 0.05, STEEL, sides=6)
        leg.tube([knee, foot_], 0.028, STEEL, sides=5, capped=False)
    for a, b in ((-1, 1), (1, -1)):
        leg.bar((a * 0.215, hub.y * 0.08, hub.z * 0.08), (b * 0.215, hub.y * 0.5, hub.z * 0.5), 0.03, 0.03, STEEL)
    legs.append(leg.build())
    folding(legs[-1].name, hinge, (1, 0, 0), angle)
    # The doors, each hinged along its edge of the bay and hanging open past upright, away from the wheel.
    for edge, which in ((-1, "in" if side > 0 else "out"), (1, "out" if side > 0 else "in")):
        at = Vector((side * ENGINE_X + edge * WELL_HALF, 0, foot(0.0)))
        hang = math.radians(100)
        door = Skin(f"gear_{letter}_{which}", location=at)
        ends = [WELL[0] - 0.01, 0.3, -0.4, WELL[1] + 0.01]
        # Shut it reaches the middle of the bay; open it is swung down round its hinge.
        shut = lambda y, t: Vector((-edge * t * (WELL_HALF - 0.004), y, foot(y) - foot(0.0)))
        opened = Matrix.Rotation(edge * hang, 3, "Y")
        for y0, y1 in zip(ends, ends[1:]):
            corners = [shut(y0, 0.02), shut(y1, 0.02), shut(y1, 1), shut(y0, 1)]
            for mat, out in ((GREEN, -1), (BAY_GREY, 1)):
                door.face([at + opened @ (p + Vector((0, 0, out * 0.007))) for p in corners], mat, opened @ Vector((0, 0, out)))
        rims = [(shut(ends[0], 0.02), shut(ends[0], 1), (0, 1, 0)), (shut(ends[-1], 0.02), shut(ends[-1], 1), (0, -1, 0))]
        rims += [(shut(y0, 1), shut(y1, 1), (-edge, 0, 0)) for y0, y1 in zip(ends, ends[1:])]
        for a, b, out in rims:
            lift = Vector((0, 0, 0.007))
            door.face([at + opened @ p for p in (a - lift, b - lift, b + lift, a + lift)], BAY_GREY, opened @ Vector(out))
        doors.append(door.build())
        folding(doors[-1].name, at, (0, 1, 0), -edge * hang)

angle, away = swing(TAIL_HINGE, TAIL_HUB, TAIL_AWAY)
print(f"gear: the tail wheel folds to y {away.y:.3f}, z {away.z:.3f}")
leg = Part("gear_tail", location=TAIL_HINGE)
hub = TAIL_HUB - TAIL_HINGE
wheel(leg, hub, TAIL_RADIUS, 0.06, 10, 0.1)
for x in (-0.08, 0.08):
    leg.bar((x, 0.0, 0.0), (x, hub.y, hub.z), 0.025, 0.05, STEEL)
leg.bar((-0.09, hub.y, hub.z), (0.09, hub.y, hub.z), 0.04, 0.04, STEEL)
legs.append(leg.build())
folding("gear_tail", TAIL_HINGE, (1, 0, 0), angle)
for edge, letter in ((-1, "L"), (1, "R")):
    foot = lambda y: table(BODY, y)[3]
    middle = sum(TAIL_WELL) / 2
    at = Vector((edge * TAIL_WELL_HALF, middle, foot(middle)))
    hang = math.radians(100)
    door = Skin(f"gear_tail_{letter}", location=at)
    opened = Matrix.Rotation(edge * hang, 3, "Y")
    corners = [Vector((-edge * t * (TAIL_WELL_HALF - 0.003), y - at.y, foot(y) - at.z)) for y, t in ((TAIL_WELL[0], 0.02), (TAIL_WELL[1], 0.02), (TAIL_WELL[1], 1), (TAIL_WELL[0], 1))]
    for mat, out in ((GREEN, -1), (BAY_GREY, 1)):
        door.face([at + opened @ (p + Vector((0, 0, out * 0.005))) for p in corners], mat, opened @ Vector((0, 0, out)))
    doors.append(door.build())
    folding(doors[-1].name, at, (0, 1, 0), -edge * hang)


def bomb(name, at, long, radius, sides):
    """A bomb hanging level by its middle: its body, its tail cone and the square box of its fins."""
    part = Part(name, location=at)
    part.turned([(0.5 * long, 0.0), (0.47 * long, 0.35 * radius), (0.33 * long, 0.88 * radius), (0.18 * long, radius), (-0.12 * long, radius), (-0.4 * long, 0.22 * radius)], BOMB, sides=sides)
    half = 0.72 * radius
    for turn in range(4):
        m = Matrix.Rotation(math.pi / 2 * turn, 3, "Y")
        plate = [m @ Vector(p) for p in ((-half, -0.32 * long, half), (half, -0.32 * long, half), (half, -0.5 * long, half), (-half, -0.5 * long, half))]
        for lift in (1, -1):
            shift = m @ Vector((0, 0, 0.002 * lift))
            corners = [part.bm.verts.new(p + shift) for p in plate]
            part.bm.faces.new(corners if lift > 0 else corners[::-1]).material_index = BOMB
    for turn in (0.25, 0.75):
        m = Matrix.Rotation(math.pi * turn, 3, "Y")
        for lift in (1, -1):
            shift = m @ Vector((0, 0, 0.002 * lift))
            corners = [part.bm.verts.new(m @ Vector(p) + shift) for p in ((-1.4 * half, -0.33 * long, 0), (1.4 * half, -0.33 * long, 0), (1.4 * half, -0.48 * long, 0), (-1.4 * half, -0.48 * long, 0))]
            part.bm.faces.new(corners if lift > 0 else corners[::-1]).material_index = BOMB
    mesh = bpy.data.meshes.new(name)
    part.bm.to_mesh(mesh)
    part.bm.free()
    for m in MATERIALS:
        mesh.materials.append(m)
    obj = bpy.data.objects.new(name, mesh)
    obj.location = at
    scene.collection.objects.link(obj)
    return obj


def again(obj, name, at):
    """`obj` once more, the same mesh, at another place."""
    copy = bpy.data.objects.new(name, obj.data)
    copy.location = at
    scene.collection.objects.link(copy)
    return copy


large, small = LARGE_BOMBS, SMALL_BOMBS
bombs = [bomb("bomb_1", large[0], 1.65, 0.17, 10), None, bomb("bomb_3", large[2], 1.2, 0.135, 8), None, bomb("bomb_5", small[0], 0.98, 0.092, 6)]
bombs[1], bombs[3] = again(bombs[0], "bomb_2", large[1]), again(bombs[2], "bomb_4", large[3])
bombs += [again(bombs[4], f"bomb_{6 + k}", at) for k, at in enumerate(small[1:])]
prop_other = again(prop_obj, "prop_R", PROP_HUB)

# --------------------------------------------------------------------------------------------------
# Joining it up
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
for obj in (*shells, *wings, *(mover for mover, _ in movers), glass_obj):
    surface.shade_round(obj, SMOOTH)
still = [*shells, *wings, *(mover for mover, _ in movers), fixed_obj, bars_obj, tub_obj, seats_obj, glass_obj]
bpy.context.view_layer.update()
for obj in (*shells, fixed_obj, seats_obj):
    surface.drop_unseen(obj, still, {GLASS})
for obj in (fixed_obj, seats_obj, turret_obj, rear_gun_obj, *legs, *nose_guns):
    # Boxes stay crisp and what is round stays round.
    obj.data.set_sharp_from_angle(angle=math.radians(50))

# The pilot's cockpit (`common.cockpit`), seen only from the seat: the pilot's eye is PE2_SEAT_HEADS[0].
EYE = (PILOT.x, PILOT.z, -PILOT.y)
cockpit_objs = common.cockpit(common.Part, body_obj, EYE, {"dark": BLACK, "metal": STEEL, "dial": DIAL, "needle": NEEDLE})
for index, at in enumerate(SEAT_HEADS):
    marker = bpy.data.objects.new(f"seat_{index}", None)
    marker.location = at
    scene.collection.objects.link(marker)
bpy.context.view_layer.update()

# --------------------------------------------------------------------------------------------------
# Its surface: the fine detail, the paint and the wear, each worked out from where on the aircraft it is.
# --------------------------------------------------------------------------------------------------
# sRGB, as the paints look in daylight.
PAINT_GREEN, PAINT_TAN, PAINT_DARK, PAINT_SKY, PAINT_WHITE = (0.36, 0.44, 0.28), (0.69, 0.63, 0.43), (0.22, 0.24, 0.31), (0.5, 0.72, 0.84), (0.9, 0.9, 0.88)
BAND = (-5.15, -5.4)  # the white band round the body
# The camouflage's patches seen from above, each an outline of (how far out, forward) that the paint runs smoothly through.
# The two sides are painted differently.
LEFT_PATCHES = (
    (PAINT_TAN, ((0.3, 0.9), (0.79, 0.63), (1.03, 0.43), (1.38, 0.36), (1.8, 0.52), (2.17, 0.84), (2.48, 1.02), (2.7, 1.25), (3.0, 1.5), (2.95, 0.9), (2.8, 0.7), (2.5, 0.3), (2.25, -0.05), (2.03, -0.4), (2.05, -0.75), (2.4, -1.15), (2.9, -1.35), (3.55, -1.47), (4.03, -1.77), (4.25, -2.2), (4.2, -3.0), (2.3, -3.0), (2.12, -2.2), (1.85, -1.75), (1.55, -1.3), (1.05, -1.0), (0.6, -0.5), (0.3, -0.3))),
    (PAINT_DARK, ((4.3, 1.3), (4.1, 0.42), (3.62, 0.28), (3.3, 0.05), (3.18, -0.3), (3.4, -0.66), (3.9, -0.78), (4.4, -0.85), (4.77, -1.05), (5.0, -1.45), (5.15, -2.4), (7.2, -2.4), (6.9, -1.5), (6.5, -1.2), (6.15, -1.0), (5.87, -0.7), (5.76, -0.3), (5.88, 0.1), (6.1, 0.6), (6.2, 1.3))),
    (PAINT_TAN, ((0.0, -5.9), (0.6, -6.3), (0.95, -6.75), (0.98, -7.05), (0.75, -7.35), (0.6, -7.7), (0.45, -8.6), (0.0, -8.6))),
)
RIGHT_PATCHES = (
    (PAINT_TAN, ((1.0, 1.5), (0.95, 0.5), (1.25, 0.05), (1.6, -0.35), (1.86, -0.75), (1.8, -1.2), (1.42, -1.65), (1.2, -2.2), (1.2, -3.0), (2.8, -3.0), (2.95, -2.0), (3.15, -1.68), (3.45, -1.4), (3.5, -1.05), (3.15, -0.78), (2.6, -0.67), (2.28, -0.35), (2.35, 0.0), (2.6, 0.3), (3.1, 0.6), (3.3, 3.0), (1.0, 3.0))),
    (PAINT_DARK, ((3.9, 1.3), (3.72, 0.5), (3.55, 0.2), (3.6, -0.16), (3.9, -0.48), (4.24, -0.89), (4.36, -1.29), (4.2, -1.65), (4.1, -2.6), (5.1, -2.6), (5.08, -1.6), (5.1, -1.3), (5.16, -1.06), (5.35, -0.7), (5.32, -0.2), (5.2, 0.25), (5.1, 1.3))),
    (PAINT_TAN, ((6.5, 1.3), (6.2, 0.4), (6.09, 0.08), (5.88, -0.21), (5.8, -0.6), (6.02, -1.06), (6.1, -2.4), (9.0, -2.4), (9.0, 1.3))),
    (PAINT_TAN, ((0.0, -5.7), (1.4, -5.7), (1.4, -8.7), (0.0, -8.7))),
    (PAINT_DARK, ((1.2, -5.6), (0.84, -6.5), (0.54, -6.8), (0.5, -7.1), (0.7, -7.5), (1.0, -7.8), (1.15, -8.2), (1.6, -8.8), (3.0, -8.8), (3.0, -5.6))),
)
# Round the body its patches of tan each run from one edge aft to another: (how far round from the top, degrees, the left
# below nought; forward).
BODY_TAN = (
    (((-109, 0.81), (-95, 0.88), (-71, 1.1), (-62, 1.43), (-54, 1.82), (-45, 2.2), (-31, 2.52), (0, 2.71), (31, 2.6), (47, 2.3), (60, 1.75), (75, 1.35), (109, 1.2)),
     ((-104, -0.65), (-72, -0.49), (-46, -0.23), (-23, -0.11), (0, 0.16), (25, 0.45), (55, 0.7), (104, 0.75))),
    (((-142, -3.34), (-82, -3.25), (-62, -3.03), (-43, -2.8), (-17, -2.6), (18, -2.62), (50, -2.4), (100, -2.15)),
     ((-90, -4.1), (-49, -4.08), (-22, -3.94), (0, -3.87), (21, -3.53), (50, -3.3), (100, -3.2))),
    (((-95, -5.8), (-70, -5.95), (-37, -5.98), (-7, -5.79), (11, -5.45), (50, -5.55), (100, -5.8)),
     ((-90, -8.05), (90, -8.05))),
)
# Where the light blue underneath begins, up the sides of the body and of the engines: (forward, height).
BODY_SKY = ((-8.4, 0.03), (-6.3, 0.01), (-5.5, -0.07), (-4.3, -0.16), (-3.3, -0.34), (-1.0, -0.42), (1.1, -0.41), (2.0, -0.37), (2.7, -0.31), (3.3, -0.24), (3.8, -0.1), (4.16, -0.03))
NACELLE_SKY = ((-2.8, -0.42), (0.6, -0.42), (0.86, -0.48), (1.05, -0.62), (1.6, -0.7), (2.1, -0.66), (2.5, -0.57))
FRAMES = (3.42, 2.74, 0.36, -0.7, -1.62, -2.72, -4.35, -5.62, -6.72, -7.55)  # the seams round the body
NACELLE_FRAMES = (2.06, 0.95, 0.12, -1.02, -1.75)
RIBS = (0.95, 1.75, 2.93, 3.55, 4.3, 5.13, 5.9, 6.6, 7.3, 8.02)  # the seams along the wings' chord
SPARS = (0.1, 0.3, 0.55)  # and across it, as shares of it
SLATS = [(2.98, 0.14, -0.17), (4.72, -0.07, -0.32)]  # the radiator's louvres under each outer wing: (out, front, back) at either end
DUCTS = ((1.42, 0.17), (3.22, 0.15))  # the radiators' intakes in the leading edge: how far out, half their width
LAMP = 4.1  # the landing light in the left wing's leading edge
GLAZED = [(3.98, 0.13), (3.6, 0.21), (3.3, 0.26), (2.93, 0.29), (2.56, 0.26), (2.27, 0.21)]  # the panes under the nose: (forward, half width)
GLAZED_BARS = (3.315, 2.945, 2.565)
# What `detail` leaves for `colours`, a number for each texel of the picture.
marks = {}
ramp, linear = surface.step, lambda rgb: np.array(rgb, dtype=np.float32) ** 2.2


def chord(rows, out, y):
    """How far along its chord each texel of a wing or tailplane is, `out` metres from the middle."""
    at = lambda k: np.interp(out, [row[0] for row in rows], [row[k] for row in rows])
    return (at(1) - y) / np.maximum(at(1) - at(2), 0.05)


ALL_WING = WING[1:-1] + OUTER


def panes(x, y, nz):
    """How far inside a pane under the nose each texel is, metres; under nought on a bar or outside."""
    half = np.interp(-y, [-row[0] for row in GLAZED], [row[1] for row in GLAZED])
    inside = np.minimum(half - np.abs(x), np.abs(x) - 0.018)
    inside = np.minimum(inside, np.minimum(GLAZED[0][0] - y, y - GLAZED[-1][0]))
    for bar_ in GLAZED_BARS:
        inside = np.minimum(inside, np.abs(y - bar_) - 0.018)
    return np.where(nz < 0.1, inside, -1.0)


def window(y, z):
    """How far inside the round window in the body's sides each texel is, as a share of its size."""
    return 1.0 - np.hypot((y - WINDOW.y) / 0.25, (z - WINDOW.z) / 0.19)


def hatch(x, y):
    """How far inside the hatch on its back each texel is, metres."""
    return np.minimum(HATCH[2] - np.abs(x), np.minimum(HATCH[0] - y, y - HATCH[1]))


def detail(r):
    """The fine detail, a `surface.Relief`."""
    n = baked.numbers
    x, y, z = r.place.T
    nx, ny, nz = r.facing.T
    out = np.abs(x)

    def ink(name, where, amount):
        layer = marks.setdefault(name, np.zeros(len(x), dtype=np.float32))
        layer[where] = np.maximum(layer[where], amount)

    def seam(where, off, width=0.02, deep=0.005):
        """A gap between panels, `off` metres from each texel."""
        gap = 1.0 - ramp(0.25 * width, 0.75 * width, np.abs(off))
        r.height[where] -= deep * gap
        ink("seam", where, gap)

    def rivets(where, off, along, pitch=0.075, radius=0.013):
        """A row of rivets `off` metres from each texel, which is `along` metres down it."""
        away = np.hypot(off, (along / pitch % 1.0 - 0.5) * pitch) / radius
        head = np.sqrt(np.clip(1.0 - away**2, 0.0, 1.0))
        r.height[where] += 0.003 * head
        ink("rivet", where, head)

    def rim(where, inside, width=0.035, high=0.006):
        """A raised rim round an opening, just outside its edge."""
        edge = 1.0 - ramp(0.3 * width, 0.62 * width, np.abs(inside + width / 2))
        r.height[where] += high * edge

    # The body: its frames, its long seams, the panes under its nose, the windows and the hatches.
    skin_ = np.nonzero((r.part == n["body"]) & (np.abs(ny) < 0.8) & (r.height == 0))[0]
    bx, by, bz = x[skin_], y[skin_], z[skin_]
    round_ = np.arctan2(bz - 0.02, bx) * 0.58
    for at in FRAMES:
        seam(skin_, by - at)
        for side in (-0.035, 0.035):
            rivets(skin_, by - at - side, round_)
    for height, ends in ((0.36, (2.3, -7.4)), (-0.22, (3.4, -5.6)), (0.1, (-1.6, -7.4))):
        level = height + np.clip(-by - 2.5, 0.0, 6.0) * (0.045 if height < 0 else -0.02)
        there = (by < ends[0]) & (by > ends[1]) & (np.abs(nz[skin_]) < 0.9)
        k = skin_[there]
        seam(k, (bz - level)[there], width=0.018)
        rivets(k, (bz - level)[there] - 0.03, by[there])
    glass_ = panes(bx, by, nz[skin_])
    r.height[skin_] -= 0.012 * ramp(0.0, 0.012, glass_)
    r.rough[skin_] -= 0.42 * (glass_ > 0.004)
    rim(skin_, glass_, high=0.004)
    pane = window(by, bz)
    r.height[skin_] -= 0.012 * ramp(0.0, 0.06, pane)
    r.rough[skin_] -= 0.42 * (pane > 0.02)
    rim(skin_, pane * 0.2, width=0.04, high=0.007)
    top = nz[skin_] > 0.5
    lid = np.where(top, hatch(bx, by), -1.0)
    r.height[skin_] -= 0.01 * ramp(0.0, 0.012, np.minimum(lid, np.abs(by + 2.16) - 0.014))
    r.rough[skin_] -= 0.42 * (lid > 0.02)
    rim(skin_, lid, high=0.005)
    # The way in under its nose, and the lower gunner's hatch behind the bay.
    for middle, half, long in ((1.25, 0.24, 0.42), (-2.15, 0.19, 0.36)):
        box_ = np.maximum(np.abs(bx) - half, np.abs(by - middle) - long)
        there = nz[skin_] < -0.5
        seam(skin_[there], box_[there], width=0.026, deep=0.008)
        rivets(skin_[there], box_[there] + 0.04, (bx + by)[there])

    # The wings and the tailplane: seams along the chord and across it, each with its rivets.
    for names, rows, ribs, spars in ((("centre", "wing_L", "wing_R"), ALL_WING, RIBS, SPARS), (("tail",), TAILPLANE, (0.95, 1.65), (0.12,))):
        k = np.nonzero(np.isin(r.part, [n[name] for name in names]) & (np.abs(nz) > 0.6))[0]
        t, wide = chord(rows, out[k], y[k]), out[k]
        long = np.interp(wide, [row[0] for row in rows], [row[1] - row[2] for row in rows])
        for at in ribs:
            seam(k, wide - at, width=0.018)
            for side in (-0.032, 0.032):
                rivets(k, wide - at - side, y[k])
        # The seams along it step from one bay to the next, as sheets are laid.
        step_ = 0.07 * (np.searchsorted(np.array(ribs), wide) % 2)
        for share_ in spars:
            seam(k, (t - share_ - step_) * long, width=0.018)
            rivets(k, (t - share_ - step_) * long - 0.034, wide)
        # Rows of rivets alone, where a stringer runs under the skin.
        for share_ in (0.2, 0.42, 0.66):
            rivets(k, (t - share_) * long, wide)
    low = np.nonzero(np.isin(r.part, [n["wing_L"], n["wing_R"]]) & (nz < -0.6))[0]
    front, back = (np.interp(out[low], [row[0] for row in SLATS], [row[k] for row in SLATS]) for k in (1, 2))
    down = (front - y[low]) / (front - back)
    inside = np.minimum(np.minimum(front - y[low], y[low] - back), np.minimum(out[low] - SLATS[0][0], SLATS[1][0] - out[low]))
    slat = (down * 4.0) % 1.0
    brace = np.abs((out[low] - SLATS[0][0]) / 0.435 % 1.0 - 0.5) < 0.04
    open_ = ramp(0.0, 0.01, inside) * (slat > 0.4) * ~brace
    r.height[low] -= 0.02 * open_
    ink("slot", low, open_)
    # The radiators' intakes in the leading edge, and the landing light.
    edge = np.nonzero(np.isin(r.part, [n["centre"], n["wing_L"], n["wing_R"]]))[0]
    t = chord(ALL_WING, out[edge], y[edge])
    up = z[edge] - WING_Z - RISE * np.maximum(out[edge] - WING_FLAT, 0.0)
    for at, half in DUCTS:
        mouth = 1.0 - np.hypot((out[edge] - at) / half, (up + 0.01) / 0.085)
        there = np.where(t < 0.06, mouth, -1.0)
        r.height[edge] -= 0.03 * ramp(0.0, 0.2, there)
        rim(edge, there * 0.1, width=0.04, high=0.008)
        ink("mouth", edge, ramp(0.0, 0.08, there))
    lens = np.where((t < 0.075) & (x[edge] < 0), 1.0 - np.hypot((out[edge] - LAMP) / 0.17, up / 0.12), -1.0)
    r.height[edge] -= 0.006 * ramp(0.0, 0.05, lens)
    r.rough[edge] -= 0.45 * (lens > 0.0)
    ink("lens", edge, np.clip(lens, 0.0, 1.0))

    # The engines' cowlings: their frames, the panels' long seams, the rings round the exhausts, and the fillers.
    k = np.nonzero((r.part == n["nacelles"]) & (np.abs(ny) < 0.8) & (r.height == 0))[0]
    aside, cy, cz = out[k] - ENGINE_X, y[k], z[k]
    round_ = np.arctan2(cz + 0.5, aside) * 0.5
    for at in NACELLE_FRAMES:
        seam(k, cy - at)
        rivets(k, cy - at - 0.035, round_)
        rivets(k, cy - at + 0.035, round_)
    for level in (-0.12, -0.42, -0.78):
        there = np.abs(nz[k]) < 0.95
        seam(k[there], (cz - level)[there], width=0.018)
        rivets(k[there], (cz - level)[there] + 0.032, cy[there])
    for at in EXHAUSTS:
        mouth = np.maximum(np.abs(cy - at - 0.02) - 0.07, np.abs(cz + 0.27) - 0.02)
        r.height[k] += 0.006 * (1.0 - ramp(0.01, 0.025, np.abs(mouth - 0.035)))
        ink("scorch", k, 1.0 - ramp(0.0, 0.09, mouth))
    for at in (1.45, 0.45):
        lid = np.hypot(aside, cy - at)
        there = nz[k] > 0.5
        seam(k[there], lid[there] - 0.11, width=0.016)
    # The intake under each cowling's chin.
    chin = 1.0 - np.hypot(aside / 0.2, (cz + 0.8) / 0.06)
    front_ = np.nonzero(r.part == n["nacelles"])[0]
    chin = np.where(y[front_] > 2.2, 1.0 - np.hypot((out[front_] - ENGINE_X) / 0.19, (z[front_] + 0.83) / 0.07), -1.0)
    ink("mouth", front_, ramp(0.0, 0.15, chin))
    r.height[front_] -= 0.02 * ramp(0.0, 0.2, chin)

    # The fins, and the ribs under the control surfaces' cloth.
    fin = np.nonzero((r.part == n["tail"]) & (np.abs(nx) > 0.6))[0]
    for at in (0.35, 0.85, 1.3):
        seam(fin, z[fin] - at, width=0.018)
        rivets(fin, z[fin] - at - 0.03, y[fin])
    rivets(fin, y[fin] + 7.3, z[fin])
    for name, along, pitch in (("aileron_L", out, 0.21), ("aileron_R", out, 0.21), ("elevator", out, 0.17), ("rudder_L", z, 0.15), ("rudder_R", z, 0.15)):
        k = np.nonzero(r.part == n[name])[0]
        across = np.abs(along[k] / pitch % 1.0 - 0.5) * pitch
        r.height[k] += 0.006 * (1.0 - ramp(0.008, 0.045, across))
        r.rough[k] += 0.12
        ink("rib", k, 1.0 - ramp(0.006, 0.03, across))
    # The trim tabs.
    k = np.nonzero(r.part == n["elevator"])[0]
    tab = np.maximum(np.abs(out[k] - 1.4) - 0.3, np.abs(y[k] + 8.2) - 0.09)
    seam(k, tab, width=0.02)

    # Wheels and bombs: the tread, the rims' bolts and the bombs' welded bands.
    k = np.nonzero((r.part == n["gear_L"]) & (np.hypot(y - WHEEL_HUB.y, z - WHEEL_HUB.z) > 0.8 * WHEEL_RADIUS) & (np.hypot(y - WHEEL_HUB.y, z - WHEEL_HUB.z) < 1.1 * WHEEL_RADIUS) & (np.abs(out - ENGINE_X) < 0.16))[0]
    turn = np.arctan2(z[k] - WHEEL_HUB.z, y[k] - WHEEL_HUB.y) * WHEEL_RADIUS
    aside = (out[k] - ENGINE_X)
    block = np.abs((turn + 0.6 * np.abs(aside)) / 0.055 % 1.0 - 0.5) < 0.16
    r.height[k] -= 0.008 * block * (np.abs(aside) > 0.02)
    r.height[k] -= 0.008 * (np.abs(np.abs(aside) - 0.03) < 0.006)
    ink("tread", k, 0.7 * block * (np.abs(aside) > 0.02))
    for name, at, long in (("bomb_1", LARGE_BOMBS[0], 1.65), ("bomb_3", LARGE_BOMBS[2], 1.2), ("bomb_5", SMALL_BOMBS[0], 0.98)):
        k = np.nonzero(r.part == n[name])[0]
        for share_ in (0.2, -0.1):
            seam(k, y[k] - at[1] - share_ * long, width=0.025, deep=0.004)


def dials(rows, columns, seed, dots=28):
    """A panel of round instruments, each a dark face with its marks and hand in a grey ring."""
    rng = np.random.default_rng(seed)
    v, u = np.mgrid[0 : rows * dots, 0 : columns * dots]
    a, b = (u % dots + 0.5) / dots * 2 - 1, (v % dots + 0.5) / dots * 2 - 1
    far, turn = np.hypot(a, b), np.arctan2(b, a)
    hand = rng.uniform(-math.pi, math.pi, (rows, columns))[v // dots, u // dots]
    picture = skin.paint((far < 0.86).astype(np.float32), (0.3, 0.31, 0.31))
    picture[far < 0.74, :3] = (0.03, 0.03, 0.035)
    ticks = (far > 0.5) & (far < 0.68) & (np.abs((turn / (math.pi / 4) + 0.5) % 1.0 - 0.5) < 0.16)
    needle = (far < 0.55) & (np.abs(np.angle(np.exp(1j * (turn - hand)))) * far < 0.1)
    picture[ticks | needle, :3] = (0.8, 0.8, 0.74)
    return picture


def inside_of(outline, x, y):
    """How far inside the smooth closed curve through `outline` each point is, metres; under nought outside it."""
    p = np.array(outline, dtype=np.float32)
    before, after, beyond = np.roll(p, 1, 0), np.roll(p, -1, 0), np.roll(p, -2, 0)
    t = np.linspace(0.0, 1.0, 5, dtype=np.float32)[:-1, None, None]
    curve = 0.5 * (2 * p + (after - before) * t + (2 * before - 5 * p + 4 * after - beyond) * t**2 + (3 * p - before - 3 * after + beyond) * t**3)
    curve = curve.transpose(1, 0, 2).reshape(-1, 2)
    away, odd = np.full(len(x), 1e9, dtype=np.float32), np.zeros(len(x), dtype=bool)
    for (ax, ay), (bx, by) in zip(curve, np.roll(curve, -1, 0)):
        dx, dy = bx - ax, by - ay
        along = np.clip(((x - ax) * dx + (y - ay) * dy) / max(dx * dx + dy * dy, 1e-9), 0.0, 1.0)
        away = np.minimum(away, (x - ax - along * dx) ** 2 + (y - ay - along * dy) ** 2)
        odd ^= ((ay > y) != (by > y)) & (x < ax + (y - ay) * dx / (dy if dy else 1.0))
    return np.where(odd, 1.0, -1.0) * np.sqrt(away)


def camouflage(coat):
    """The three colours over it, in waves that run into each other over a hand's breadth, and light blue under it."""
    n = baked.numbers
    x, y, z = coat.place.T
    nx, _, nz = coat.facing.T
    out = np.abs(x)
    painted = coat.of == GREEN
    is_ = lambda *names: np.isin(coat.part, [n[name] for name in names])
    # The sprayed edges waver a little.
    waver = 0.05 * (skin.lumps(coat.place * 1.7, 3) - 0.5) + 0.025 * (skin.noise(coat.place * 11.0, 9) - 0.5)
    lay = lambda where, amount, rgb: coat.lay(where * amount, linear(rgb))

    def through(points, along):
        """The smooth line through `points`, at `along`."""
        at, to = np.array(points, dtype=np.float32).T
        k = np.clip(np.searchsorted(at, along) - 1, 0, len(at) - 2)
        t = np.clip((along - at[k]) / (at[k + 1] - at[k]), 0.0, 1.0)
        lean = np.gradient(to, at)
        gap = at[k + 1] - at[k]
        return (1 + 2 * t) * (1 - t) ** 2 * to[k] + t * (1 - t) ** 2 * gap * lean[k] + t**2 * (3 - 2 * t) * to[k + 1] + t**2 * (t - 1) * gap * lean[k + 1]

    past = lambda depth, soft=0.06: ramp(-soft, soft, depth + waver)
    lay(painted, 1.0, PAINT_GREEN)
    lay(coat.of == TAN, 1.0, PAINT_TAN)
    body_ = painted & is_("body")
    turn = np.degrees(np.arctan2(x, z - 0.05))
    for front, back in BODY_TAN:
        lay(body_, past(through(front, turn) - y) * past(y - through(back, turn)), PAINT_TAN)
    fins = painted & (is_("rudder_L", "rudder_R") | is_("tail") & (np.abs(nx) >= 0.7) & (out > 2.3))
    over = painted & ~is_("body") & ~fins
    for side, patches in ((x < 0, LEFT_PATCHES), (x >= 0, RIGHT_PATCHES)):
        for rgb, outline in patches:
            near = [min(p[k] for p in outline) - 0.3 for k in (0, 1)], [max(p[k] for p in outline) + 0.3 for k in (0, 1)]
            k = np.nonzero(over & side & (out > near[0][0]) & (out < near[1][0]) & (y > near[0][1]) & (y < near[1][1]))[0]
            amount = np.zeros(len(x), dtype=np.float32)
            amount[k] = ramp(-0.06, 0.06, inside_of(outline, out[k], y[k]) + waver[k])
            coat.lay(amount, linear(rgb))
    # The fins are dark at the backs of their tops, outside.
    outer = fins & (nx * x > 0)
    lay(outer, past(z - through(((-8.6, 0.45), (-8.1, 0.56), (-7.55, 0.88), (-7.12, 1.25), (-6.6, 1.9)), y)), PAINT_DARK)

    # Light blue below: under a line along the body's and the engines' sides, and on what of the wings looks down.
    line = np.where(is_("nacelles"), through(NACELLE_SKY, y), through(BODY_SKY, y))
    lay(painted & is_("body", "nacelles"), ramp(-0.02, 0.02, line - z + 0.3 * waver), PAINT_SKY)
    flat = is_("centre", "wing_L", "wing_R", "aileron_L", "aileron_R", "tail", "elevator") & ~fins
    lay(painted & flat, ramp(-0.05, 0.05, -nz), PAINT_SKY)
    lay(painted & is_(*(name for name in n if name.startswith("gear_"))), 1.0, PAINT_SKY)
    # The white band round the body, over the blue too, and the stripe across the fins' outsides, brushed on.
    brushed = 0.95 - 0.2 * ramp(0.6, 0.78, skin.lumps(coat.place * 6.0, 33))
    lay(body_, brushed * ramp(-0.006, 0.006, BAND[0] - y) * ramp(-0.006, 0.006, y - BAND[1]), PAINT_WHITE)
    lay(outer, brushed * ramp(-0.006, 0.006, z - 0.26 - 0.1 * (y + 6.83)) * ramp(-0.006, 0.006, 0.44 + 0.08 * (y + 6.83) - z), PAINT_WHITE)


def colours(coat):
    """The paint, a `skin.Coat`: the camouflage, what is glass or bare or painted another colour, and then the wear."""
    n = baked.numbers
    camouflage(coat)
    x, y, z = coat.place.T
    nx, ny, nz = coat.facing.T
    out, at = np.abs(x), coat.place
    is_ = lambda *names: np.isin(coat.part, [n[name] for name in names])
    layer = lambda name: marks.get(name, np.zeros(len(x), dtype=np.float32))
    painted = np.isin(coat.of, (GREEN, TAN))
    below = nz < -0.3

    # Paint that has weathered unevenly, bleached where the sun has it.
    coat.colour *= (0.86 + 0.28 * skin.lumps(at * 0.8, 1))[:, None] * (0.95 + 0.1 * skin.noise(at * 9.0, 5))[:, None]
    coat.colour *= (1.0 + 0.1 * np.clip(nz, 0.0, 1.0) * painted)[:, None]
    # Dirt drawn back by the wind, off every seam and over the belly.
    streaks = ramp(0.55, 0.8, skin.lumps(at * np.array((9.0, 0.7, 9.0), dtype=np.float32), 11))
    coat.lay(0.22 * streaks * painted, (0.05, 0.043, 0.03))
    coat.lay(0.16 * ramp(0.45, 0.75, skin.lumps(at * 1.6, 17)) * painted * below, (0.09, 0.08, 0.06))
    # Oil from the engines, blown back under them.
    oil = ramp(0.56, 0.72, skin.lumps(at * np.array((8.0, 0.8, 8.0), dtype=np.float32), 71)) * is_("nacelles") * (z < -0.45)
    coat.lay(0.45 * oil * painted, (0.03, 0.024, 0.016))
    # Soot from the exhausts, back along the cowlings and over the wings behind them, brown and then grey.
    behind = np.clip((1.9 - y) / 0.9, 0.0, 1.0) * np.clip((y + 2.3) / 2.2, 0.0, 1.0)
    side = np.abs(out - ENGINE_X)
    trail = np.exp(-(((side - 0.47 - 0.05 * np.clip(1.0 - y, 0.0, 3.0)) / (0.12 + 0.04 * np.clip(1.0 - y, 0.0, 3.0))) ** 2))
    height_ = np.where(is_("nacelles"), np.exp(-(((z + 0.2 - 0.05 * np.clip(1.6 - y, 0.0, 3.0)) / 0.13) ** 2)), nz > 0.2)
    soot = behind * height_ * np.where(is_("nacelles"), side > 0.2, trail) * is_("nacelles", "centre", "wing_L", "wing_R")
    coat.lay(0.78 * soot * (0.55 + 0.7 * skin.lumps(at * np.array((6.0, 1.2, 6.0), dtype=np.float32), 61)) * painted, (0.045, 0.034, 0.022))
    coat.lay(0.85 * layer("scorch"), (0.025, 0.02, 0.016))
    # Rubbed through to the metal: along the leading edges, round the hatches, where the crew climb up and by the seams.
    rubbed = ramp(0.01, 0.09, coat.edge)
    coat.lay(0.28 * rubbed * painted, np.minimum(coat.colour * 1.7 + 0.02, 0.6))
    flecks = ramp(0.68, 0.72, skin.lumps(at * 24.0, 41))
    lead = np.where(is_("centre", "wing_L", "wing_R"), 1.0 - ramp(0.0, 0.05, chord(ALL_WING, out, y)), 0.0)
    trodden = is_("centre") * (nz > 0.7) * (out < 1.1) * 0.25
    worn = np.maximum(np.maximum(0.9 * lead, trodden), np.maximum(0.6 * layer("seam"), 0.7 * rubbed))
    coat.lay(0.85 * flecks * worn * painted, (0.36, 0.36, 0.35))
    fine = ramp(0.8, 0.84, skin.lumps(at * 13.0, 47))
    coat.lay(0.5 * fine * painted * (nz > -0.3), (0.42, 0.42, 0.4))

    # What the relief drew: seams, rivets, cloth over its ribs, and the dark of the openings.
    coat.colour *= (1.0 - layer("seam") * (0.16 + 0.34 * skin.lumps(at * 1.3, 23)))[:, None] * (1.0 - 0.14 * layer("rivet"))[:, None]
    grimy = 1.0 - ramp(0.0, 0.5, np.abs(layer("seam") - 0.5))
    coat.lay(0.2 * grimy * painted, (0.03, 0.028, 0.022))
    coat.lay(0.12 * layer("rib"), np.minimum(coat.colour * 1.5, 0.7))
    coat.lay(0.93 * np.maximum(layer("slot"), layer("mouth")), (0.012, 0.014, 0.016))
    lens = layer("lens")
    coat.lay(lens > 0.0, (0.05, 0.055, 0.06))
    coat.lay(ramp(0.35, 0.45, lens), (0.5, 0.52, 0.52))
    coat.lay(ramp(0.72, 0.8, lens), (0.85, 0.85, 0.78))
    # The windows that are painted: under the nose, in its sides and on its back, darker towards their lower edges.
    body_ = is_("body") & painted
    glint = 0.5 + 0.5 * skin.lumps(at * np.array((3.0, 3.0, 5.0), dtype=np.float32), 53)
    tint = np.array((0.035, 0.043, 0.05), dtype=np.float32) * glint[:, None]
    for inside, soft in ((np.where(ny < 0.95, panes(x, y, nz), -1.0), 0.004), (np.where(np.abs(nx) > 0.6, window(y, z), -1.0), 0.02), (np.where(nz > 0.5, np.minimum(hatch(x, y) - 0.012, np.abs(y + 2.16) - 0.014), -1.0), 0.004)):
        coat.lay(body_ * ramp(-soft, soft, inside), tint)
    # The instruments, seen from behind.
    panel = surface.Wall(None, lambda u, h: (u, 2.3, 0.3 + h), (0.0, 5.0, 0.3))
    coat.mark(panel, 0.0, 0.0, 0.56, 0.28, dials(3, 6, 5), opacity=0.95)

    # Tyres brown with dust, the propellers' blades worn at their leading edges, and the bombs' dull paint.
    tyre = coat.of == TYRE
    coat.lay(0.5 * ramp(0.35, 0.7, skin.lumps(at * 7.0, 81)) * tyre, (0.1, 0.075, 0.05))
    coat.lay(0.6 * layer("tread"), (0.012, 0.011, 0.01))
    blade = is_("prop_L") & (coat.of == BLACK)
    coat.lay(0.45 * ramp(0.02, 0.1, coat.edge) * blade, (0.2, 0.2, 0.2))
    coat.lay(0.35 * ramp(0.62, 0.7, skin.lumps(at * 9.0, 91)) * (is_("prop_L") & (coat.of == WHITE)), (0.3, 0.3, 0.3))
    coat.lay(0.3 * ramp(0.5, 0.75, skin.lumps(at * 5.0, 95)) * (coat.of == BOMB), (0.07, 0.066, 0.058))
    # Seams, slots and louvres are dark, and what is shut in from the light is grimy: the Quest draws no other shade there.
    coat.colour *= (1.0 - 0.4 * ramp(0.004, 0.012, -coat.height))[:, None]
    coat.colour *= (0.5 + 0.5 * np.clip(coat.sky, 0.0, 1.0) ** 0.8)[:, None]


def own_place(middle):
    """What on the right is not the left's mirror image: all the camouflage. What is under it, light blue, is shared, and so is
    the inside."""
    x, y, z = middle
    if abs(x - ENGINE_X) < WELL_HALF + 0.02 and WELL[1] - 0.02 < y < WELL[0] + 0.02 and z < -0.1:
        return False
    under_body = z < -0.5 and x < 0.7 or z < -0.88 and x > 1.8
    return not (under_body or y > -1.0 and y < 2.6 and x < 0.4 and -0.3 < z < 0.4)


def share(middle, normal):
    """How much of its fineness each face keeps: what is in the bays, inside or underneath is seen less of."""
    if normal.y < -0.95 and 2.28 < middle.y < 2.32 and middle.z > 0.05:
        # The instruments, right before the pilot's eyes.
        return 2.5
    if abs(middle.x) < 0.41 and middle.z < 0.5 and 0.4 < middle.y < 2.7 and abs(middle.x) + abs(middle.z) < 0.9:
        return 0.45
    return 0.8 if normal.z < -0.5 else 1.0


moving = [mover for mover, _ in movers]
left_gear = [obj for obj in (*legs, *doors) if not obj.name.startswith("gear_R")]
right_gear = [obj for obj in (*legs, *doors) if obj.name.startswith("gear_R")]
GROUPS = [
    # What stays with the airframe shades it; the glass, and what drops or folds, does not.
    [*shells, fixed_obj, *wings, *moving, bars_obj, tub_obj, seats_obj],
    [prop_obj],
    [nose_guns[0]],
    [turret_obj, rear_gun_obj],
    *([obj] for obj in left_gear),
    *([obj] for obj in (bombs[0], bombs[2], bombs[4])),
]
if not PLAIN:
    drawn = [obj for group in GROUPS for obj in group]
    surface.unwrap(drawn, {obj.name: group for group in GROUPS for obj in group}, CLEAR, apart=own_place, coarse=share, cut=lambda middle: middle.y < FRAMES[4], quarters=True)
    surface.lay_as([nose_guns[1], *right_gear], [nose_guns[0], *left_gear])
    baked = surface.Bake([(group, []) for group in GROUPS], [rough for *_, rough in FINISHES], CLEAR, SIDE)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))
    picture = baked.coat([colour for _, colour, _ in FINISHES], colours, keep=arg("--keep"))
    skin.dress([*drawn, nose_guns[1], *right_gear], [m for k, m in enumerate(MATERIALS) if k not in CLEAR], picture, "airframe")

# What does not move by itself is one part, which is one draw of each material.
bpy.ops.object.select_all(action="DESELECT")
for obj in (fixed_obj, *shells, bars_obj, tub_obj, seats_obj, glass_obj):
    obj.select_set(True)
for obj in cockpit_objs:
    if obj.parent is body_obj:
        obj.parent = fixed_obj
bpy.context.view_layer.objects.active = fixed_obj
bpy.ops.object.join()


def under(obj, parent):
    """Hangs `obj` on `parent`, where it is."""
    at = obj.matrix_world.translation.copy()
    obj.parent = parent
    obj.location = at - parent.matrix_world.translation


bpy.context.view_layer.update()
for mover, wing in movers:
    under(mover, wing or fixed_obj)
for obj in (*wings, prop_obj, prop_other, *nose_guns, *legs, *doors, *bombs, turret_obj):
    under(obj, fixed_obj)
under(rear_gun_obj, turret_obj)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
objects = [fixed_obj, *wings, *(mover for mover, _ in movers), prop_obj, prop_other, *nose_guns, turret_obj, rear_gun_obj, *legs, *doors, *bombs]
export(OUT)
triangles = lambda o: sum(len(p.vertices) - 2 for p in o.data.polygons)
print("tris:", sum(map(triangles, objects + cockpit_objs)), ", ".join(f"{o.name} {triangles(o)}" for o in objects), f"cockpit {sum(map(triangles, cockpit_objs))}")
print("wrote", OUT)


def preview(directory):
    """Renders it from its sides, ends and corners, above and below, into `directory`."""
    scene = bpy.context.scene
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL" if PLAIN else "TEXTURE"
    scene.display.shading.show_backface_culling = True
    MATERIALS[GLASS].diffuse_color[3] = 0.3
    scene.render.resolution_x, scene.render.resolution_y = 1400, 800
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    # The gun turned to the tail, as it rests in play.
    turret_obj.rotation_euler = (0.0, 0.0, math.pi)
    middle = Vector((0.0, -2.1, 0.0))
    views = {
        "side": (Vector((-20, -2.1, 0)), middle, 14.0),
        "front": (Vector((0, 20, 0)), middle, 18.5),
        "top": (Vector((0, -2.1, 20)), middle, 19.5),
        "under": (Vector((-9.0, 9.0, -5.0)), Vector((0, -0.8, -0.3)), 0),
        "three": (Vector((-9.0, 8.0, 3.0)), Vector((0, -0.5, 0)), 0),
        "rear": (Vector((9.0, -14.0, 5.0)), Vector((0, -2.5, 0)), 0),
        "canopy": (Vector((-2.6, -1.4, 2.4)), Vector((0, 1.3, 0.6)), 0),
    }
    for name, (at, target, scale) in views.items():
        cam_data.type = "ORTHO" if scale else "PERSP"
        cam_data.ortho_scale = scale or 1.0
        cam.location = at
        cam.rotation_euler = (0.0, 0.0, 0.0) if name == "top" else (target - at).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


if PREVIEW:
    preview(PREVIEW)
