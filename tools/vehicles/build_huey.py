"""
Builds the Huey (a UH-1D in the Swedish army's olive green, with a heavy machine gun in its open right-hand
door) and exports it to client/public/models/huey.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_huey.py -- \
        [--out client/public/models/huey.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (panel seams, rivets, hinges, grilles, rounded edges, ambient occlusion and roughness) is baked beside it
into huey.normal.ktx2 and huey.surface.ktx2 (`surface.py`), and its paint, markings and wear into a third picture inside
the `.glb` (`skin.Coat`), which the Quest draws too. That takes half a minute; `--plain` leaves it out, for a quick look
at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural, under 5,000 triangles in all. It was traced from a three-view of a UH-1D at 105 pixels a metre
(its rotor is drawn too short there, and is its real 7.3 m here).

Conventions
  * Blender: Z up, the nose points along +Y, the right hand side is +X. The glTF exporter turns that into
    the game's vehicle frame (+X right, +Y up, -Z forward), so a game point (x, y, z) is (x, -z, y) here.
  * Origin is the centre of the hull box (HUEY_HALF_EXTENTS). The skids' soles are 1.15 m below it.
  * The cabin is hollow, with glass for windows and the right-hand cargo door slid back, so whoever sits in it
    shows. Its skin has a lining, the same faces turned inwards, since the game draws only the fronts of faces.
  * Nodes the game looks up by name:
      `hull`        everything fixed to the airframe
      `rotor`       origin on the rotor head: the game spins it about Y
      `tail_rotor`  origin on the tail rotor's hub: the game spins it about X
      `turret`      the door gun's cradle and its gunner's stool, origin on its post: the game turns it about Y (yaw)
      `gun`         the gun, child of `turret`, origin on the same point: the game tips it about X (pitch).
                    It is built pointing at the nose; the game swings it out of the door
      `cockpit`     the pilot's stick, collective (`lift_lever`) and dials (`common.cockpit`), drawn only from the
                    pilot's seat in first person
      `seat_0..5`   each seat's head point (HUEY_SEAT_HEADS)
  * Materials: `glass` and `tint` (the green panes over the pilots) are drawn translucent, `lamp` is the searchlight's
    lens, and everything else is `airframe`, painted from the model's picture. The cockpit keeps its own flat ones.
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
from common import MATERIALS, about_y, about_z, arg, argv, convex, export, material

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/huey.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with HUEY_* in crates/shared/src/vehicles/huey.rs.
# --------------------------------------------------------------------------------------------------
GROUND = -1.15
FLOOR = -0.3  # the cabin's floor, level with the doors' sills
COCKPIT_FLOOR = -0.2
ROTOR_HEAD = Vector((0.0, -0.9, 2.97))  # game [0, 2.97, 0.9]
ROTOR_RADIUS = 7.3
TAIL_HUB = Vector((-0.3, -9.56, 2.5))  # game [-0.3, 2.5, 9.56]
TAIL_RADIUS = 1.3
LAMP_AT = Vector((0.0, 1.95, -0.62))  # game [0, -0.62, -1.95]
GUN_PIVOT = Vector((1.15, -0.7, 0.3))  # game [1.15, 0.3, 0.7]
GUN_LENGTH = 1.1
# The pilot front right, the door gunner's head with the gun at the nose (the game swings both out), whoever sits
# beside the pilot, and three on the bench across the back, which stands to the left to leave the gunner room.
GUN_HEAD = 0.65  # how far behind the gun's post the gunner sits
SEAT_HEADS = [(0.52, 1.3, 0.78), (GUN_PIVOT.x, GUN_PIVOT.y - GUN_HEAD, 0.7), (-0.52, 1.3, 0.78), (-0.92, -1.42, 0.64), (-0.4, -1.42, 0.64), (0.12, -1.42, 0.64)]
SEAT_UNDER = 0.765  # how far a sitting body's seat is under its head
# The cargo doorway along the cabin's side, and how far the right-hand door is slid back and stands off.
DOOR_FRONT, DOOR_BACK = 0.22, -1.74
DOOR_SLID, DOOR_OUT = -1.93, 0.05

# --------------------------------------------------------------------------------------------------
# Scene and materials (linear colours, and how rough each is)
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

FINISHES = [
    ("olive", (0.118, 0.142, 0.082), 0.52),
    ("black", (0.017, 0.018, 0.019), 0.75),
    ("dark", (0.022, 0.024, 0.024), 0.7),
    ("steel", (0.3, 0.31, 0.3), 0.42),
    ("lining", (0.12, 0.135, 0.11), 0.8),
    ("canvas", (0.075, 0.08, 0.04), 0.9),
    ("deck", (0.045, 0.048, 0.045), 0.8),
    ("blade", (0.026, 0.028, 0.029), 0.6),
    ("gunmetal", (0.032, 0.034, 0.035), 0.42),
    ("red", (0.42, 0.02, 0.012), 0.35),
    ("glass", (0.3, 0.4, 0.42), 0.1),
    ("tint", (0.05, 0.22, 0.09), 0.1),
    ("lamp", (0.95, 0.95, 0.85), 0.3),
    ("dial", (0.86, 0.85, 0.8), 0.5),
    ("needle", (0.95, 0.42, 0.08), 0.5),
]
MATERIALS[:] = [material(name, colour) for name, colour, _ in FINISHES]
OLIVE, BLACK, DARK, STEEL, LINING, CANVAS, DECK, BLADE, GUNMETAL, RED, GLASS, TINT, LAMP, DIAL, NEEDLE = range(len(FINISHES))
# What is not painted from the picture.
CLEAR = {GLASS, TINT, LAMP, DIAL, NEEDLE}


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
            wide = r / max((before or after).dot(along), 0.5)
            up = (Vector((0.013, 0.021, 1.0)) if abs(along.z) < 0.9 else Vector((1.0, 0.0, 0.0))) if up is None else up
            u = (up - along * up.dot(along)).normalized()
            up, v = u, along.cross(u)
            rings.append([self.bm.verts.new(p + (u * math.cos(a) + v * math.sin(a)) * wide) for a in (2 * math.pi * (k + 0.5) / sides for k in range(sides))])
        for a, b in zip(rings, rings[1:]):
            for i in range(sides):
                face = self.bm.faces.new((a[i], a[(i + 1) % sides], b[(i + 1) % sides], b[i]))
                face.material_index, face.smooth = mat, True
        for ring in (rings[0], rings[-1]) if capped else ():
            self.bm.faces.new(ring).material_index = mat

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

    def block(self, x, y, z, mat):
        """An upright box, each of `x`, `y` and `z` its (from, to)."""
        convex(self, [(a, b, c) for a in x for b in y for c in z], mat)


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
        self.bm.faces.new([self.bm.verts.new(point) for point in corners]).material_index = mat

    def both(self, points, mat, out):
        """The same on the right and, mirrored, on the left."""
        for side in (1, -1):
            flip = Vector((side, 1, 1))
            self.face([Vector(p) * flip for p in points], mat, Vector(out) * flip)

    def build(self):
        bmesh.ops.remove_doubles(self.bm, verts=self.bm.verts, dist=1e-4)
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for m in MATERIALS:
            mesh.materials.append(m)
        obj = bpy.data.objects.new(self.name, mesh)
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


# --------------------------------------------------------------------------------------------------
# The cabin's skin. Its section at each of the `CABIN` rows, from the belly's middle round to the roof's, for the right.
# --------------------------------------------------------------------------------------------------
# (how far forward, half width, belly, roof)
CABIN = [(2.02, 1.09, -0.43, 1.4), (1.58, 1.15, -0.49, 1.48), (1.04, 1.215, -0.545, 1.505), (DOOR_FRONT, 1.29, -0.605, 1.505), (-0.8, 1.33, -0.63, 1.475), (DOOR_BACK, 1.28, -0.57, 1.42)]
SILL_LOW, WAIST, SILL, HEAD, GUTTER = FLOOR, 0.02, 0.37, 1.02, 1.22
# (the height, or None where it is given from the belly or the roof; the share of the half width)
WALL = [(SILL_LOW, 0.955), (WAIST, 1.0), (SILL, 0.985), (HEAD, 0.93), (GUTTER, 0.89)]
VENT = 1.14  # the cockpit doors' windows reach up to here


def wall_x(y, z):
    """How far out the cabin's side is there, between the sill under the doors and the gutter over them."""
    half = table(CABIN, y)[1]
    for (low, a), (high, b) in zip(WALL, WALL[1:]):
        if low - 1e-6 <= z <= high + 1e-6:
            return half * lerp(a, b, (z - low) / (high - low))
    raise ValueError(f"no wall at {z}")


def wall(y, z):
    return Vector((wall_x(y, z), y, z))


def under(y):
    """The belly's points at `y`, from its middle out to the sill."""
    _, half, belly, _ = table(CABIN, y)
    return [Vector(p) for p in ((0.0, y, belly), (0.54 * half, y, belly + 0.025), (0.8 * half, y, belly + 0.11))] + [wall(y, SILL_LOW)]


def over(y):
    """The roof's points at `y`, from the gutter in to its middle."""
    _, half, _, roof = table(CABIN, y)
    return [wall(y, GUTTER)] + [Vector(p) for p in ((0.815 * half, y, roof - 0.12), (0.62 * half, y, roof - 0.04), (0.24, y, roof - 0.008), (0.0, y, roof))]


UP, DOWN, OUT_RIGHT, AHEAD, ASTERN = Vector((0, 0, 1)), Vector((0, 0, -1)), Vector((1, 0, 0)), Vector((0, 1, 0)), Vector((0, -1, 0))
MIDDLE = Vector((0.0, 0.0, 0.4))
shell, lining = Skin("shell"), Skin("lining")


def away(points):
    """From the cabin's long axis out to the middle of `points`."""
    middle = sum((Vector(p) for p in points), Vector()) / len(points)
    return Vector((middle.x, 0.0, middle.z - MIDDLE.z))


def plate(points, mat, side=0, out=None, lined=True):
    """A piece of the skin, and its lining: on the right (1), the left (-1) or both (0)."""
    out = away(points) if out is None else Vector(out)
    for s in (1, -1) if side == 0 else (side,):
        flip = Vector((s, 1, 1))
        placed = [Vector(p) * flip for p in points]
        shell.face(placed, mat, out * flip)
        if lined and mat not in (GLASS, TINT):
            lining.face(placed, LINING, -out * flip)


def window(corners, cut=0.075):
    """A pane in the opening `corners`, whose corners are rounded off by the skin: the pane, and the skin in each corner."""
    pane, filled = [], []
    for before, corner, after in zip(corners[-1:] + corners[:-1], corners, corners[1:] + corners[:1]):
        one, other = (before - corner).normalized() * cut, (after - corner).normalized() * cut
        a, b, middle = corner + one, corner + other, corner + (one + other) * (1.0 - math.sqrt(0.5))
        pane += [a, middle, b]
        filled += [[a, corner, middle], [corner, b, middle]]
    return pane, filled


def pane_in(at, y0, y1, side=0, top=HEAD, mat=OLIVE, put=plate):
    """A window in the wall `at` between `y0` and `y1`, from the sill to `top`."""
    pane, filled = window([at(y0, SILL), at(y1, SILL), at(y1, top), at(y0, top)])
    if top > HEAD:
        # The wall bends at the height the others end at: a pane either side of it.
        first = next(i for i, p in enumerate(pane) if p.z > HEAD)
        rising = pane[first:] + pane[:first]
        put([at(y1, HEAD), *(p for p in rising if p.z > HEAD), at(y0, HEAD)], GLASS, side)
        put([at(y0, HEAD), *(p for p in rising if p.z <= HEAD), at(y1, HEAD)], GLASS, side)
    else:
        put(pane, GLASS, side)
    for corner in filled:
        put(corner, mat, side)


# The windows along the cabin's side: a cockpit door's, the little door's behind it and the cargo door's two.
COCKPIT_PANE, LITTLE_PANE, CARGO_PANES = (1.53, 1.1), (0.65, 0.33), ((0.0, -0.69), (-0.9, -1.56))

ROWS = [row[0] for row in CABIN[1:]]
for a, b in zip(ROWS, ROWS[1:]):
    front, back = under(a), under(b)
    for i in range(3):
        plate([front[i], front[i + 1], back[i + 1], back[i]], OLIVE, lined=False)
    front, back = over(a), over(b)
    for i in range(4):
        tinted = i == 2 and a == ROWS[0]
        plate([front[i], front[i + 1], back[i + 1], back[i]], TINT if tinted else OLIVE, lined=a == ROWS[0])
    # The walls, and none across the right-hand doorway.
    side = -1 if a <= DOOR_FRONT else 0
    plate([wall(a, SILL_LOW), wall(b, SILL_LOW), wall(b, WAIST), wall(a, WAIST)], OLIVE, side)
    panes = [p for p in (COCKPIT_PANE, LITTLE_PANE, *CARGO_PANES) if a >= p[0] and p[1] >= b]
    (y0, y1), = panes
    plate([wall(a, WAIST), wall(b, WAIST), wall(b, SILL), wall(y1, SILL), wall(y0, SILL), wall(a, SILL)], OLIVE, side)
    plate([wall(a, SILL), wall(y0, SILL), wall(y0, HEAD), wall(a, HEAD)], OLIVE, side)
    plate([wall(y1, SILL), wall(b, SILL), wall(b, HEAD), wall(y1, HEAD)], OLIVE, side)
    top = VENT if (y0, y1) == COCKPIT_PANE else HEAD
    pane_in(wall, y0, y1, side, top)
    if top > HEAD:
        plate([wall(a, HEAD), wall(y0, HEAD), wall(y0, top), wall(a, GUTTER)], OLIVE, side)
        plate([wall(y1, HEAD), wall(b, HEAD), wall(b, GUTTER), wall(y1, top)], OLIVE, side)
        plate([wall(y0, top), wall(y1, top), wall(b, GUTTER), wall(a, GUTTER)], OLIVE, side)
    else:
        plate([wall(a, HEAD), wall(y0, HEAD), wall(y1, HEAD), wall(b, HEAD), wall(b, GUTTER), wall(a, GUTTER)], OLIVE, side)

# --------------------------------------------------------------------------------------------------
# The nose: rows from the belly up over the chin windows and the black top to the windscreen, each from the middle out
# to the pillar ahead of the door.
# --------------------------------------------------------------------------------------------------
NOSE = [
    [(0.0, 2.43, -0.39), (0.36, 2.41, -0.385), (0.62, 2.35, -0.375), (0.8, 2.24, -0.355), (0.9, 2.12, -0.325)],
    [(0.0, 2.86, -0.18), (0.35, 2.82, -0.18), (0.65, 2.67, -0.175), (0.87, 2.43, -0.165), (1.03, 2.15, -0.15)],
    [(0.0, 2.985, 0.02), (0.36, 2.945, 0.02), (0.7, 2.78, 0.02), (0.935, 2.5, 0.02), (1.075, 2.17, 0.02)],
    [(0.0, 3.0, 0.24), (0.36, 2.955, 0.24), (0.71, 2.79, 0.24), (0.94, 2.51, 0.24), (1.08, 2.17, 0.24)],
    [(0.0, 2.9, 0.47), (0.36, 2.855, 0.465), (0.7, 2.69, 0.43), (0.92, 2.42, 0.375), (1.06, 2.15, 0.32)],
    [(0.0, 2.69, 0.615), (0.35, 2.645, 0.6), (0.68, 2.49, 0.54), (0.9, 2.29, 0.45), (1.02, 2.12, 0.375)],
    [(0.0, 2.41, 0.72), (0.34, 2.385, 0.7), (0.65, 2.3, 0.62), (0.86, 2.185, 0.51), (0.97, 2.09, 0.42)],
]
NOSE = [[Vector(p) for p in row] for row in NOSE]
SCREEN = [Vector(p) for p in ((0.0, 1.8, 1.37), (0.33, 1.795, 1.365), (0.62, 1.775, 1.35), (0.8, 1.75, 1.325), (0.9, 1.7, 1.285))]


def rounder(row):
    """`row` with a point more in the middle of each of its two pieces that bend the most, on the curve through the rest."""
    a, b, c, d, e = row
    between = lambda p, q, r, t: (9.0 * (q + r) - p - t) / 16.0
    return [a, b, between(a, b, c, d), c, between(b, c, d, e), d, e]


NOSE, SCREEN = [rounder(row) for row in NOSE], rounder(SCREEN)
POST = 0.045  # half the post up the windscreen's middle
NOSE_OUT = Vector((0.0, 1.6, 0.1))
for r, (low, high) in enumerate(zip(NOSE, NOSE[1:])):
    for c in range(6):
        points = [low[c], low[c + 1], high[c + 1], high[c]]
        middle = sum(points, Vector()) / 4
        mat = GLASS if r < 3 and c >= 1 else BLACK if r >= 3 else OLIVE
        if r == 0 and c in (1, 5):
            # The windows' lower corners are rounded off.
            near, far = (points[3], points[1]) if c == 1 else (points[2], points[0])
            corner, other = (points[0], points[2]) if c == 1 else (points[1], points[3])
            plate([near, corner, far], OLIVE, out=middle - NOSE_OUT)
            plate([near, far, other], GLASS, out=middle - NOSE_OUT)
        else:
            plate(points, mat, out=middle - NOSE_OUT)
foot, head = NOSE[-1], SCREEN
split = lambda row: row[0].lerp(row[1], POST / row[1].x)
for a, b, c, d in ((split(foot), foot[1], head[1], split(head)), *((foot[k], foot[k + 1], head[k + 1], head[k]) for k in range(1, 6))):
    plate([a, b, c, d], GLASS, out=(0, 1, 0.6))
flip = Vector((-1, 1, 1))
for points in ([split(foot), split(head), split(head) * flip, split(foot) * flip],):
    shell.face(points, OLIVE, (0, 1, 0.6))
    lining.face(points, LINING, (0, -1, -0.6))

# The pillar between the nose and the door, and the wall with the little window ahead of the cockpit door's.
edge = [row[-1] for row in NOSE] + [SCREEN[-1]]
FORE = CABIN[0][0]
low, waist, sill, top = wall(FORE, SILL_LOW), wall(FORE, WAIST), wall(FORE, SILL), wall(ROWS[0], GUTTER)
SIDE_OUT = (1.0, 0.45, 0.0)
plate([edge[0], edge[1], low], OLIVE, out=SIDE_OUT)
plate([edge[1], edge[2], waist, low], OLIVE, out=SIDE_OUT)
plate([edge[2], edge[3], edge[4], sill, waist], OLIVE, out=SIDE_OUT)
plate([edge[4], edge[5], edge[6], sill], OLIVE, out=SIDE_OUT)
plate([edge[6], edge[7], top, sill], OLIVE, out=SIDE_OUT)
A = ROWS[0]
plate([low, waist, wall(A, WAIST), wall(A, SILL_LOW)], OLIVE)
plate([waist, sill, wall(A, SILL), wall(A, WAIST)], OLIVE)
pane = [wall(1.92, SILL + 0.035), wall(1.63, SILL + 0.035), wall(1.63, 0.99)]
# On the plane of the wall they are cut in, which leans in from the pillar.
normal = (wall(A, SILL) - sill).cross(top - sill).normalized()
pane = [p - normal * (p - sill).dot(normal) for p in pane]
plate(pane, GLASS)
plate([sill, wall(A, SILL), pane[1], pane[0]], OLIVE)
plate([wall(A, SILL), wall(A, HEAD), pane[2], pane[1]], OLIVE)
plate([wall(A, HEAD), top, pane[2]], OLIVE)
plate([top, sill, pane[0], pane[2]], OLIVE)

# The roof's front edge over the windscreen, and the belly back from the nose.
roof = over(A)
for points in ([SCREEN[6], roof[1], roof[0]], [SCREEN[6], SCREEN[5], roof[1]], [*SCREEN[5:2:-1], roof[2], roof[1]], [*SCREEN[3:0:-1], roof[3], roof[2]], [SCREEN[1], SCREEN[0], roof[4], roof[3]]):
    plate(points, OLIVE, out=(0, 0.2, 1))
belly, first = under(A), NOSE[0]
for points in ([first[0], first[1], belly[1], belly[0]], [*first[1:4], belly[1]], [*first[3:6], belly[2], belly[1]], [first[5], first[6], low, belly[3], belly[2]]):
    plate(points, OLIVE, out=(0.2, 0, -1))

# Inside it: the floors, the step down between them, the cockpit's front edge over the chin windows, the ceiling, the
# step up from that to the cockpit's roof and the quilted wall behind the bench.
BACK_OF_COCKPIT = ROWS[1]
ACROSS = lambda right: right + [p * flip for p in reversed(right) if p.x > 1e-6]
rows = [y for y in ROWS if y <= BACK_OF_COCKPIT]
lining.face(ACROSS([wall(y, FLOOR) for y in rows]), DECK, UP)
toes = [wall(y, COCKPIT_FLOOR) for y in (FORE, A, BACK_OF_COCKPIT)]
lining.face(ACROSS(toes), DECK, UP)
lining.face(ACROSS([wall(BACK_OF_COCKPIT, FLOOR), wall(BACK_OF_COCKPIT, COCKPIT_FLOOR)]), DECK, ASTERN)
lining.face(ACROSS([toes[0], low] + [Vector(p) for p in ((0.87, FORE, -0.35), (0.6, FORE, -0.42), (0.0, FORE, -0.44))]), LINING, AHEAD)
lining.face(ACROSS([wall(y, GUTTER) for y in rows]), LINING, DOWN)
lining.face(ACROSS([p for p in over(BACK_OF_COCKPIT)]), LINING, AHEAD)
BULKHEAD = DOOR_BACK + 0.01
lining.face(ACROSS([wall(DOOR_BACK, z) + Vector((0, 0.01, 0)) for z, _ in WALL]), CANVAS, AHEAD)

# --------------------------------------------------------------------------------------------------
# Behind the cabin: the body draws in to the boom, and the boom runs back to the fin.
# --------------------------------------------------------------------------------------------------
# (how far forward, half width, bottom, the shoulders' height, the top's)
BODY = [(-2.35, 1.17, -0.475, 1.3, 1.36), (-2.87, 0.97, -0.36, 1.17, 1.26), (-3.3, 0.72, -0.225, 1.03, 1.15), (-3.6, 0.49, -0.09, 0.93, 1.07)]
BOOM = [(-3.6, 0.49, -0.09, 0.93, 1.07), (-4.75, 0.41, 0.03, 0.97, 1.11), (-6.35, 0.31, 0.335, 1.05, 1.165), (-8.1, 0.2, 0.68, 1.17, 1.24), (-9.12, 0.06, 0.97, 1.15, 1.19)]


def tail_ring(row):
    y, half, low, shoulder, top = row
    at = lambda x, t: (x * half, y, lerp(low, shoulder, t))
    return [Vector(p) for p in ((0.0, y, low), at(0.6, 0.05), at(0.92, 0.23), at(1.0, 0.5), at(0.95, 0.78), at(0.76, 1.0), (0.42 * half, y, lerp(shoulder, top, 0.75)), (0.0, y, top))]


def waist_ring(row):
    """The first of those sections, with a point for each of the cabin's."""
    y, half, low, shoulder, top = row
    at = lambda x, t: Vector((x * half, y, lerp(low, shoulder, t)))
    lid = lambda x, t: Vector((x * half, y, lerp(shoulder, top, t)))
    return [at(0.0, 0.0), at(0.55, 0.035), at(0.75, 0.07), at(0.86, 0.12), at(0.96, 0.28), at(1.0, 0.48), at(0.94, 0.84), at(0.86, 0.945), lid(0.76, 0.0), lid(0.58, 0.55), lid(0.24, 0.9), lid(0.0, 1.0)]


cabin_back = under(DOOR_BACK) + [wall(DOOR_BACK, z) for z, _ in WALL[1:4]] + over(DOOR_BACK)
waist, tail = waist_ring(BODY[0]), tail_ring(BODY[1])
for i in range(11):
    plate([cabin_back[i], cabin_back[i + 1], waist[i + 1], waist[i]], OLIVE, lined=False)
# Behind it a few points fewer: which of the tail's each of them runs back to.
MEETS = (0, 1, 1, 2, 2, 3, 4, 5, 5, 6, 6, 7)
for i in range(11):
    plate([waist[i], waist[i + 1], tail[MEETS[i + 1]], tail[MEETS[i]]], OLIVE, lined=False)
for rows in (BODY[1:], BOOM):
    for a, b in zip(map(tail_ring, rows), map(tail_ring, rows[1:])):
        for i in range(7):
            points = [a[i], a[i + 1], b[i + 1], b[i]]
            middle = sum(points, Vector()) / 4
            plate(points, OLIVE, out=(middle.x, 0.0, middle.z - (a[0].z + a[7].z) / 2), lined=False)
last = tail_ring(BOOM[-1])
shell.face(last + [p * flip for p in last[-2:0:-1]], OLIVE, ASTERN)

# --------------------------------------------------------------------------------------------------
# What is fixed to it
# --------------------------------------------------------------------------------------------------
hull = Part("hull")

# The fairing round the mast, and behind it the engine's cowling, wider by its intakes, with the exhaust out of its back.
# (how far forward, half width, foot, top)
FAIRING = [(-0.02, 0.1, 1.4, 1.5), (-0.2, 0.33, 1.4, 1.65), (-0.5, 0.45, 1.38, 1.755), (-0.9, 0.48, 1.36, 1.8), (-1.3, 0.49, 1.34, 1.82)]
COWLING = [(-1.28, 0.6, 1.32, 1.845), (-1.74, 0.6, 1.27, 1.84), (-2.4, 0.57, 1.18, 1.815), (-2.9, 0.51, 1.05, 1.77), (-3.26, 0.4, 0.98, 1.68), (-3.42, 0.3, 0.98, 1.3)]


def cowl_ring(row):
    y, half, low, top = row
    tall = top - low
    right = [(half, low), (half, low + 0.55 * tall), (0.93 * half, low + 0.8 * tall), (0.68 * half, low + 0.965 * tall), (0.25 * half, top)]
    return [(x, y, z) for x, z in right] + [(-x, y, z) for x, z in reversed(right)]


hull.rings([cowl_ring(row) for row in FAIRING], OLIVE, caps=(True, False))
hull.rings([cowl_ring(row) for row in COWLING], OLIVE)
EXHAUST = [(0.0, -3.26, 1.455), (0.0, -3.47, 1.475)]
hull.tube(EXHAUST, [0.2, 0.225], DARK, sides=12, capped=False)
hull.tube(EXHAUST[::-1], [0.205, 0.17], BLACK, sides=12, capped=False)
hull.cylinder((0.0, -3.4, 1.47), 0.195, 0.01, BLACK, axis="Y", segments=12)

# The fin, swept back from the boom, the tailplane, and the tail rotor's gearbox on its shaft.
# (height, leading edge, trailing edge, half its thickness)
FIN = [(1.08, -7.8, -9.16, 0.085), (1.45, -8.22, -9.4, 0.08), (2.05, -8.9, -9.73, 0.07), (2.5, -9.38, -9.66, 0.06)]


def aerofoil(point, front, back, half):
    """A thin wing's section between `front` and `back`: `point` places (along the chord, across it)."""
    chord = back - front
    return [point(front, 0.0), point(front + 0.28 * chord, half), point(front + 0.7 * chord, 0.62 * half), point(back, 0.0), point(front + 0.7 * chord, -0.62 * half), point(front + 0.28 * chord, -half)]


hull.rings([aerofoil(lambda y, x, z=z: (x, y, z), a, b, half) for z, a, b, half in FIN], OLIVE)
TAILPLANE = 0.78
for side in (-1, 1):
    hull.rings([aerofoil(lambda y, z, x=x: (side * x, y, TAILPLANE + z), a, b, half) for x, a, b, half in ((0.18, -6.55, -7.32, 0.05), (1.42, -6.57, -7.3, 0.042))], OLIVE)
hull.tube([(0.0, -9.28, 2.44), (0.0, -9.45, 2.5), (0.0, -9.68, 2.5), (0.0, -9.86, 2.49)], [0.06, 0.115, 0.115, 0.03], OLIVE, sides=8)
hull.tube([(0.0, TAIL_HUB.y, TAIL_HUB.z), (-0.2, TAIL_HUB.y, TAIL_HUB.z)], [0.085, 0.06], OLIVE, sides=8)
hull.tube([(0.0, -8.75, 0.84), (0.0, -9.5, 0.72), (0.0, -9.66, 0.78)], 0.022, OLIVE, sides=5)

# The skids, turned up at the front, on their two bowed cross tubes.
SKID_X = 1.4
for side in (-1, 1):
    x = side * SKID_X
    hull.tube([(x, 1.86, -0.8), (x, 1.5, -0.965), (x, 1.13, -1.07), (x, 0.75, GROUND + 0.065), (x, -1.8, GROUND + 0.065), (x, -2.1, -1.02)], 0.065, OLIVE, sides=8)
    for y in (0.85, -1.58):
        hull.tube([(side * 0.55, y, -0.54), (side * 0.86, y, -0.59), (side * 1.12, y, -0.74), (side * 1.3, y, -0.94), (x, y, GROUND + 0.06)], 0.052, OLIVE, sides=7, capped=False)
        hull.tube([(x, y + 0.13, GROUND + 0.075), (x, y - 0.13, GROUND + 0.075)], 0.08, OLIVE, sides=8)

# The wire cutters over and under the nose, the aerials on the roof and the red beacon on the cowling.
hull.prism([(2.08, 1.95), (1.8, 1.67), (1.76, 1.52), (1.5, 1.47), (1.62, 1.56)], -0.012, 0.012, OLIVE)
hull.prism([(2.42, -0.78), (2.12, -0.38), (1.86, -0.44)], -0.012, 0.012, OLIVE)
hull.prism([(1.47, 1.46), (1.42, 1.87), (1.27, 1.87), (1.2, 1.46)], 0.17, 0.2, BLACK)
hull.tube([(-0.3, 0.7, 1.47), (-0.3, 0.92, 1.97)], [0.03, 0.016], OLIVE, sides=5)
hull.tube([(-0.3, 0.93, 1.965), (-0.3, 0.1, 2.08)], 0.009, BLACK, sides=3)
hull.tube([(0.0, -9.62, 2.5), (0.0, -9.93, 3.5)], [0.014, 0.006], BLACK, sides=3)
hull.cylinder((0.0, -3.0, 1.79), 0.055, 0.1, RED, segments=8, radius2=0.035)
hull.cylinder((0.0, -3.0, 1.75), 0.1, 0.06, OLIVE, segments=8, radius2=0.075)
# The searchlight under the nose.
hull.cylinder(LAMP_AT + Vector((0.0, -0.03, 0.0)), 0.075, 0.16, DARK, axis="Y", segments=10, radius2=0.13, smooth=True)
hull.cylinder(LAMP_AT + Vector((0.0, 0.055, 0.0)), 0.115, 0.012, LAMP, axis="Y", segments=10)
hull.block((-0.03, 0.03), (LAMP_AT.y - 0.05, LAMP_AT.y + 0.0), (LAMP_AT.z + 0.08, -0.42), DARK)

# The vents on the roof's shoulders, the handles by the yellow band, the wipers, and the brackets the right-hand door
# has slid back along.
for side in (-1, 1):
    convex(hull, [(side * x, y, z) for x, y, z in ((0.82, -0.36, 1.34), (1.08, -0.36, 1.27), (0.86, -0.37, 1.47), (1.02, -0.37, 1.44), (0.93, -0.78, 1.37), (0.95, -0.72, 1.33))], OLIVE)
    hull.tube([(side * 0.18, -7.85, 0.76), (side * 0.3, -7.87, 0.76), (side * 0.29, -8.25, 0.8), (side * 0.15, -8.27, 0.8)], 0.014, OLIVE, sides=4, capped=False)
    hull.bar((side * 0.68, 1.86, 1.295), (side * 0.44, 2.07, 1.045), 0.016, 0.016, BLACK)
convex(hull, [(x, y, z) for x, y in ((0.95, -1.76), (1.19, -1.76), (1.19, -2.9), (0.82, -2.5)) for z in (1.17, 1.2)], OLIVE)
convex(hull, [(x, y, z) for x, y in ((1.05, -1.76), (1.25, -1.76), (1.25, -2.9), (0.8, -2.5)) for z in (-0.26, -0.23)], OLIVE)

# --------------------------------------------------------------------------------------------------
# Inside
# --------------------------------------------------------------------------------------------------
inside = Part("inside")
# The doorway's frame: a post either end, and its head.
for a, b in ((DOOR_FRONT - 0.05, DOOR_FRONT - 0.002), (DOOR_BACK + 0.012, DOOR_BACK + 0.06)):
    convex(inside, [wall(c, z) + Vector((d, 0, 0)) for c in (a, b) for z in (SILL_LOW, WAIST, HEAD, GUTTER - 0.005) for d in (-0.075, -0.003)], OLIVE)
convex(inside, [wall(y, z) + Vector((d, 0, 0)) for y in (DOOR_FRONT, -0.8, DOOR_BACK + 0.012) for z in (GUTTER - 0.06, GUTTER - 0.005) for d in (-0.1, -0.002)], OLIVE)


def chair(x, y, seat, width=0.48):
    """A pilot's seat: a cushion in a bucket with armoured sides, and a tall back."""
    across = (x - width / 2, x + width / 2)
    inside.block((x - 0.17, x + 0.17), (y - 0.16, y + 0.18), (COCKPIT_FLOOR, seat - 0.12), DARK)
    inside.block(across, (y - 0.2, y + 0.3), (seat - 0.12, seat), CANVAS)
    convex(inside, [(a, y + b, seat + c) for a in across for b, c in ((-0.18, -0.02), (-0.27, -0.02), (-0.34, 0.68), (-0.26, 0.68))], CANVAS)
    for side in (-1, 1):
        edge = x + side * (width / 2 + 0.015)
        convex(inside, [(edge + a, y + b, seat + c) for a in (-0.012, 0.012) for b, c in ((0.24, -0.1), (0.2, 0.12), (-0.14, 0.42), (-0.3, 0.42), (-0.26, -0.1))], OLIVE)


for x, y, z in (SEAT_HEADS[0], SEAT_HEADS[2]):
    chair(x, y, z - SEAT_UNDER)
# The bench: a canvas seat and back on a tube frame, with its legs.
_, y, z = SEAT_HEADS[3]
pan = z - SEAT_UNDER
inside.block((-1.19, 0.4), (y - 0.18, y + 0.29), (pan - 0.05, pan), CANVAS)
inside.block((-1.19, 0.4), (y - 0.235, y - 0.19), (pan - 0.02, pan + 0.68), CANVAS)
inside.tube([(-1.19, y + 0.29, pan - 0.03), (0.4, y + 0.29, pan - 0.03)], 0.022, STEEL, sides=5)
for x in (-1.12, -0.66, -0.14, 0.33):
    inside.tube([(x, y + 0.27, pan - 0.03), (x, y + 0.2, FLOOR)], 0.017, STEEL, sides=4, capped=False)
# The instruments under their glare shield, the console between the pilots, and the pilots' consoles overhead.
convex(inside, [(x, y, z) for x in (-0.82, 0.82) for y, z in ((1.93, 0.2), (1.88, 0.56), (2.12, 0.62), (2.2, 0.2))], DARK)
convex(inside, [(s * x, y, z) for s in (-1, 1) for x, y, z in ((0.86, 1.78, 0.6), (0.74, 2.14, 0.6), (0.86, 1.78, 0.64), (0.74, 2.14, 0.65))], BLACK)
inside.block((-0.14, 0.14), (1.12, 2.0), (COCKPIT_FLOOR, 0.12), DARK)
inside.block((-0.16, 0.16), (1.1, 1.62), (1.36, 1.44), DARK)
inside.tube([(-0.52, 1.72, COCKPIT_FLOOR), (-0.52, 1.66, 0.12), (-0.52, 1.72, 0.3)], 0.016, DARK, sides=4)
# The first-aid box and the extinguisher on the bulkhead's right, by the door.
inside.block((0.8, 1.05), (DOOR_BACK + 0.05, DOOR_BACK + 0.15), (0.55, 0.8), OLIVE)
inside.cylinder((0.95, DOOR_BACK + 0.13, 0.15), 0.065, 0.36, RED, segments=8, smooth=True)

# The door gun's post, on its foot by the sill.
inside.block((1.02, 1.22), (GUN_PIVOT.y - 0.15, GUN_PIVOT.y + 0.15), (FLOOR, FLOOR + 0.03), STEEL)
inside.tube([(GUN_PIVOT.x, GUN_PIVOT.y, FLOOR), (GUN_PIVOT.x, GUN_PIVOT.y, GUN_PIVOT.z - 0.1)], 0.036, STEEL, sides=8)

# --------------------------------------------------------------------------------------------------
# The right cargo door, slid back along the body's side behind the opening: the left one's own shape, with a lining.
# --------------------------------------------------------------------------------------------------
door_skin = Skin("door")
OFF = Vector((DOOR_OUT, DOOR_SLID, 0.0))
THICK = Vector((-0.035, 0.0, 0.0))
ENDS = (DOOR_FRONT - 0.02, DOOR_BACK + 0.02)


def door_plate(points, mat, side=1):
    """A piece of the door's outside, `points` where it would be with the door shut, and of its inside."""
    points = [Vector(p) + OFF for p in points]
    door_skin.face(points, mat, OUT_RIGHT)
    if mat != GLASS:
        door_skin.face([p + THICK for p in points], LINING, -OUT_RIGHT)


a, m, b = ENDS[0], -0.8, ENDS[1]
for (y0, y1), (p0, p1) in zip(((a, m), (m, b)), CARGO_PANES):
    door_plate([wall(y0, SILL_LOW), wall(y1, SILL_LOW), wall(y1, WAIST), wall(y0, WAIST)], OLIVE)
    door_plate([wall(y0, WAIST), wall(y1, WAIST), wall(y1, SILL), wall(p1, SILL), wall(p0, SILL), wall(y0, SILL)], OLIVE)
    door_plate([wall(y0, SILL), wall(p0, SILL), wall(p0, HEAD), wall(y0, HEAD)], OLIVE)
    door_plate([wall(p1, SILL), wall(y1, SILL), wall(y1, HEAD), wall(p1, HEAD)], OLIVE)
    pane_in(wall, p0, p1, put=door_plate)
    door_plate([wall(y0, HEAD), wall(p0, HEAD), wall(p1, HEAD), wall(y1, HEAD), wall(y1, GUTTER), wall(y0, GUTTER)], OLIVE)
levels = [z for z, _ in WALL]
for y, out in ((a, AHEAD), (b, ASTERN)):
    line = [wall(y, z) + OFF for z in levels]
    door_skin.face(line + [p + THICK for p in reversed(line)], OLIVE, out)
for z, out in ((SILL_LOW, DOWN), (GUTTER, UP)):
    line = [wall(y, z) + OFF for y in (a, m, b)]
    door_skin.face(line + [p + THICK for p in reversed(line)], OLIVE, out)

shell_obj, lining_obj, hull_obj, inside_obj, door_obj = (part.build() for part in (shell, lining, hull, inside, door_skin))

# --------------------------------------------------------------------------------------------------
# The door gun: its cradle and the gunner's stool on the post, and the gun with its grips, its ammunition box and long barrel.
# --------------------------------------------------------------------------------------------------
turret = Part("turret", location=GUN_PIVOT)
turret.cylinder((0.0, 0.0, -0.085), 0.045, 0.05, STEEL, segments=8, smooth=True)
turret.block((-0.075, 0.075), (-0.06, 0.06), (-0.065, -0.05), STEEL)
for side in (-1, 1):
    turret.block(sorted((side * 0.062, side * 0.075)), (-0.05, 0.05), (-0.055, 0.05), STEEL)
# The gunner's stool, hung on the post, so it swings round with the gun.
stool = SEAT_HEADS[1][2] - SEAT_UNDER - GUN_PIVOT.z
turret.cylinder((0.0, 0.0, stool - 0.09), 0.055, 0.08, STEEL, segments=8, smooth=True)
turret.tube([(0.0, -0.03, stool - 0.09), (0.0, 0.05 - GUN_HEAD, stool - 0.075)], 0.024, STEEL, sides=6, capped=False)
turret.cylinder((0.0, -GUN_HEAD, stool - 0.03), 0.2, 0.06, CANVAS, segments=14)
turret_obj = turret.build()

gun = Part("gun", parent=turret_obj)
BORE = 0.045
gun.block((-0.052, 0.052), (-0.36, 0.26), (BORE - 0.075, BORE + 0.045), GUNMETAL)  # the receiver
convex(gun, [(x, y, z) for x in (-0.046, 0.046) for y, z in ((-0.3, BORE + 0.04), (-0.27, BORE + 0.075), (0.02, BORE + 0.075), (0.09, BORE + 0.04))], GUNMETAL)  # its cover
gun.tube([(0.0, 0.25, BORE), (0.0, 0.6, BORE)], 0.042, GUNMETAL, sides=8)  # the barrel's jacket
gun.tube([(0.0, 0.58, BORE), (0.0, GUN_LENGTH - 0.1, BORE)], [0.027, 0.022], GUNMETAL, sides=7, capped=False)
gun.tube([(0.0, GUN_LENGTH - 0.11, BORE), (0.0, GUN_LENGTH, BORE)], [0.036, 0.03], GUNMETAL, sides=7)
gun.block((-0.31, -0.13), (-0.17, 0.12), (BORE - 0.2, BORE + 0.02), OLIVE)  # the ammunition box
convex(gun, [(x, y, z) for x, z in ((-0.2, BORE + 0.02), (-0.24, BORE + 0.02), (-0.05, BORE + 0.05), (-0.05, BORE + 0.02)) for y in (-0.08, 0.03)], STEEL)  # the belt into the gun
for side in (-1, 1):
    gun.tube([(side * 0.075, -0.46, BORE - 0.09), (side * 0.075, -0.46, BORE + 0.06)], 0.019, DARK, sides=6)
gun.block((-0.09, 0.09), (-0.45, -0.36), (BORE - 0.03, BORE - 0.005), GUNMETAL)
gun.block((-0.008, 0.008), (0.53, 0.56), (BORE + 0.035, BORE + 0.095), GUNMETAL)  # the front sight
gun_obj = gun.build()

# --------------------------------------------------------------------------------------------------
# Main rotor: the mast, the head with its grips, two long, wide blades, and the stabiliser bar across them, whose links
# come up from the swashplate. Tail rotor: two blades on their hub.
# --------------------------------------------------------------------------------------------------
rotor = Part("rotor", location=ROTOR_HEAD)
rotor.tube([(0, 0, -1.2), (0, 0, 0.12)], 0.062, STEEL, sides=8)
rotor.cylinder((0, 0, -0.9), 0.21, 0.07, STEEL, segments=12, smooth=True)
rotor.cylinder((0, 0, -1.03), 0.17, 0.12, DARK, segments=10, radius2=0.12, smooth=True)
rotor.cylinder((0, 0, -0.55), 0.1, 0.05, STEEL, segments=8, smooth=True)
convex(rotor, [(s * x, t * y, z) for s in (-1, 1) for t in (-1, 1) for x, y, z in ((0.14, 0.15, 0.06), (0.14, 0.15, -0.06), (0.36, 0.09, 0.05), (0.36, 0.09, -0.05))], STEEL)
PITCH = (0.16, 0.13, 0.06, 0.0, 0.0)  # how far the blade is twisted at each of its stations, radians
STATIONS = ((0.92, 0.075, 0.15, 0.04), (1.75, 0.13, 0.4, 0.034), (4.4, 0.13, 0.4, 0.03), (6.85, 0.13, 0.4, 0.027), (ROTOR_RADIUS, 0.13, 0.4, 0.024))
for k in range(2):
    turn = about_z(k * math.pi) @ about_y(-0.022)

    def placed(x, y, z, pitch=0.0):
        """A point of the blade, `y` towards where it goes, twisted about its own length to raise its leading edge."""
        c, s = math.cos(pitch), math.sin(pitch)
        return turn @ Vector((x, y * c - z * s, y * s + z * c))

    sections = []
    for (x, lead, trail, half), pitch in zip(STATIONS, PITCH):
        chord = lead + trail
        shape = ((lead, 0.0), (lead - 0.12 * chord, 0.85 * half), (lead - 0.4 * chord, half), (-trail, 0.0), (lead - 0.4 * chord, -0.7 * half), (lead - 0.12 * chord, -0.7 * half))
        sections.append([placed(x, y, z, pitch) for y, z in shape])
    rotor.rings(sections, BLADE)
    # The grip that holds it, and the bolts through its root.
    convex(rotor, [placed(x, y, z, 0.16 if x > 0.5 else 0.0) for x, wide, tall in ((0.3, 0.1, 0.07), (0.62, 0.095, 0.075), (1.0, 0.075, 0.055)) for y in (-wide, wide) for z in (-tall, tall)], STEEL)
    for y in (0.03, -0.1):
        at = placed(1.02, y, 0.0, 0.16)
        rotor.cylinder(at, 0.05, 0.17, STEEL, segments=7, smooth=True)
    # The brace from the grip back to the blade's trailing root.
    rotor.bar(placed(0.5, -0.09, 0.03), placed(1.3, -0.2, 0.01, 0.16), 0.03, 0.025, STEEL)
    # Half the stabiliser bar, with its weight, and the link from it down to the swashplate.
    s = 1 - 2 * k
    rotor.tube([(0, s * 0.3, 0.27), (0, s * 1.24, 0.27)], 0.016, STEEL, sides=5, capped=False)
    rotor.tube([(0, s * 1.2, 0.27), (0, s * 1.25, 0.27), (0, s * 1.3, 0.27)], [0.025, 0.05, 0.025], STEEL, sides=6)
    rotor.bar((s * 0.05, s * 0.24, 0.25), (s * 0.03, s * 0.17, -0.88), 0.022, 0.022, STEEL)
convex(rotor, [(x, s * y, z) for s in (-1, 1) for x, y in ((-0.085, 0.0), (0.085, 0.0), (0.02, 0.42), (-0.02, 0.42)) for z in (0.245, 0.295)], STEEL)
rotor_obj = rotor.build()

fan = Part("tail_rotor", location=TAIL_HUB)
fan.cylinder((0.0, 0, 0), 0.05, 0.24, STEEL, axis="X", segments=8, smooth=True)
fan.block((-0.035, 0.035), (-0.055, 0.055), (-0.24, 0.24), STEEL)
for side in (-1, 1):
    # The blades are set to push the tail to the right.
    ring = lambda r, front, back, half, pitch: [(x * math.cos(pitch) + y * math.sin(pitch), side * (y * math.cos(pitch) - x * math.sin(pitch)), side * r) for y, x in ((front, 0.0), (front - 0.3 * (front - back), half), (back, 0.0), (front - 0.3 * (front - back), -half))]
    fan.rings([ring(0.17, 0.05, -0.05, 0.022, 0.2), ring(0.42, 0.075, -0.14, 0.018, 0.2), ring(TAIL_RADIUS, 0.075, -0.14, 0.012, 0.08)], OLIVE)
fan_obj = fan.build()

# --------------------------------------------------------------------------------------------------
# Joining it up
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
everything = [shell_obj, hull_obj, inside_obj, lining_obj, door_obj]
for obj in (hull_obj, inside_obj):
    surface.drop_unseen(obj, everything, {GLASS, TINT})
surface.shade_round(shell_obj, math.radians(48))
for obj in everything[1:]:
    obj.parent = shell_obj
for obj in (hull_obj, inside_obj, rotor_obj, fan_obj, gun_obj):
    # Boxes stay crisp and what is round stays round.
    obj.data.set_sharp_from_angle(angle=math.radians(50))


# The pilot's cockpit (`common.cockpit`), seen only from the seat: the pilot's eye is HUEY_SEAT_HEADS[0]. A
# helicopter has no throttle (its rotor is governed), and its lift lever is the collective.
EYE = (SEAT_HEADS[0][0], SEAT_HEADS[0][2], -SEAT_HEADS[0][1])
cockpit_objs = common.cockpit(common.Part, shell_obj, EYE, {"dark": DARK, "metal": STEEL, "dial": DIAL, "needle": NEEDLE}, throttle=False, lift=True)

for index, at in enumerate(SEAT_HEADS):
    marker = bpy.data.objects.new(f"seat_{index}", None)
    marker.location = at
    scene.collection.objects.link(marker)
bpy.context.view_layer.update()

# --------------------------------------------------------------------------------------------------
# Its surface: the fine detail, the paint, the markings and the wear, each drawn on the model as it is seen square on
# from the side, from above or from behind, by where it is in the vehicle's frame.
# --------------------------------------------------------------------------------------------------
CODE, SERIAL = "58", "03358"
INK, YELLOW, WHITE, WARNING = (0.05, 0.052, 0.05), (0.93, 0.71, 0.08), (0.86, 0.86, 0.82), (0.72, 0.1, 0.06)
BAND = (-7.46, -8.06)  # the yellow band round the boom
WALKWAY = 0.62  # half the width of the dark walkway on the roof
# What `detail` leaves for `colours`, a number for each texel of the picture: the rubber round the windows and in the doors'
# edges, the rivets' heads, and meshes.
marks = {}


class Sheet:
    """Draws on the texels `where` of the relief `r`, by (`u`, `v`) metres over them."""

    def __init__(self, r, where, u, v):
        self.r, self.k = r, np.nonzero(where)[0]
        self.u, self.v = u[self.k], v[self.k]

    def runs(self, points, closed=False):
        """How far along and how far off each piece of the line through `points` each texel is, and how long the piece is."""
        points = [np.array(p, dtype=np.float32) for p in points]
        for a, b in zip(points, points[1:] + points[:1] if closed else points[1:]):
            long = float(np.hypot(*(b - a)))
            along = (b - a) / max(long, 1e-6)
            du, dv = self.u - a[0], self.v - a[1]
            yield du * along[0] + dv * along[1], du * along[1] - dv * along[0], long

    def off(self, points, closed=False):
        """How far from the line through `points` each texel is."""
        nearest = np.full(len(self.k), 9.0, dtype=np.float32)
        for t, side, long in self.runs(points, closed):
            nearest = np.minimum(nearest, np.hypot(t - np.clip(t, 0.0, long), side))
        return nearest

    def inside(self, outline):
        """How far inside the convex `outline` each texel is; under nought outside it."""
        middle = np.mean(np.array(outline, dtype=np.float32), axis=0)
        depth = np.full(len(self.k), 9.0, dtype=np.float32)
        for (a, b), (c, d) in zip(outline, outline[1:] + outline[:1]):
            long = math.hypot(c - a, d - b)
            if long < 1e-6:
                continue
            across = lambda u, v: ((u - a) * (d - b) - (v - b) * (c - a)) / long
            depth = np.minimum(depth, across(self.u, self.v) * np.sign(across(*middle)))
        return depth

    def add(self, amount):
        self.r.height[self.k] += amount

    def ink(self, name, amount):
        layer = marks.setdefault(name, np.zeros(len(self.r.height), dtype=np.float32))
        layer[self.k] = np.maximum(layer[self.k], amount)

    def seam(self, points, closed=False, width=0.02, deep=0.005):
        """A gap between two panels."""
        self.add(-deep * (1.0 - surface.step(0.25 * width, 0.75 * width, self.off(points, closed))))

    def rib(self, points, closed=False, width=0.05, high=0.01):
        """A round-shouldered ridge."""
        self.add(high * (1.0 - surface.step(0.25 * width, 0.6 * width, self.off(points, closed))))

    def rivets(self, points, closed=False, pitch=0.075, radius=0.011):
        """A row of rivets' heads."""
        for t, side, long in self.runs(points, closed):
            apart = long / max(1, round(long / pitch))
            near = np.hypot((t / apart + 0.5) % 1.0 * apart - 0.5 * apart, side)
            head = (1.0 - surface.step(0.5 * radius, 1.3 * radius, near)) * ((t > -radius) & (t < long + radius))
            self.add(0.0035 * head)
            self.ink("rivets", head)

    def hatch(self, u0, u1, v0, v1, radius=0.03, rivets=False):
        """A small cover let into the skin, held by a screw in each corner or by a row of rivets round it."""
        outline = surface.rounded(u0, u1, v0, v1, radius)
        self.seam(outline, closed=True, width=0.018)
        if rivets:
            self.rivets(surface.box_of(u0, u1, v0, v1, -0.03), closed=True, pitch=0.06)
        for u, v in surface.box_of(u0, u1, v0, v1, 0.03):
            self.rivets([(u, v), (u, v + 1e-3)], pitch=1.0)

    def plate(self, outline, high=0.01, edge=0.012):
        self.add(high * surface.step(0.0, edge, self.inside(outline)))

    def louvres(self, u0, u1, v0, v1, pitch, deep=0.022, upright=False):
        """Slats across an opening, or down it, each leaning in under the next."""
        inside = np.minimum(np.minimum(self.u - u0, u1 - self.u), np.minimum(self.v - v0, v1 - self.v))
        t = ((self.u - u0 if upright else self.v - v0) / pitch) % 1.0
        shut = np.where(t < 0.7, t / 0.7, (1.0 - t) / 0.3)
        self.add(-deep * shut * surface.step(0.0, 0.01, inside))
        self.r.behind[self.k] = np.maximum(self.r.behind[self.k], np.where(inside > 0, 0.1 + 0.9 * surface.step(0.25, 0.75, shut), 0.0))

    def mesh(self, outline):
        """An opening with wire mesh over it."""
        inside = self.inside(outline)
        self.add(-0.012 * surface.step(0.0, 0.012, inside))
        self.ink("mesh", (inside > 0.004).astype(np.float32))

    def rubber(self, outline, width=0.024):
        """The black seal round a pane."""
        off = self.off(outline, closed=True)
        self.add(0.006 * (1.0 - surface.step(0.35 * width, 0.8 * width, off)))
        self.ink("rubber", 1.0 - surface.step(0.75 * width, 1.05 * width, off))

    def handle(self, u, v):
        """A door's handle lying in its pocket."""
        self.plate(surface.box_of(u - 0.085, u + 0.085, v - 0.032, v + 0.032), high=-0.012)
        self.rib([(u - 0.055, v), (u + 0.055, v)], width=0.032, high=0.03)
        self.ink("bare", (self.off([(u - 0.05, v), (u + 0.05, v)]) < 0.012).astype(np.float32))

    def hinge(self, u, v):
        self.rib([(u - 0.08, v), (u + 0.08, v)], width=0.042, high=0.024)
        self.seam(surface.box_of(u - 0.105, u + 0.105, v - 0.034, v + 0.034), closed=True, width=0.014)


def pane_outline(y0, y1, top=HEAD, by=0.0):
    return surface.rounded(y1, y0, SILL, top, 0.075, by, steps=4)


COCKPIT_DOOR = [(2.03, -0.17), (2.1, 0.02), (2.1, 0.3), (2.03, 0.42), (1.6, 1.2), (1.04, 1.2), (1.04, -0.17)]


def cargo_door(sheet):
    """What is drawn on a cargo door's outside, by where it is when the door is shut."""
    for y0, y1 in CARGO_PANES:
        sheet.rubber(pane_outline(y0, y1))
        sheet.rivets(pane_outline(y0, y1, by=-0.06), closed=True)
    sheet.rivets([(DOOR_FRONT - 0.05, 0.27), (DOOR_BACK + 0.05, 0.22)])
    sheet.rivets([(-0.8, GUTTER - 0.04), (-0.8, -0.25)])
    sheet.rivets([(DOOR_FRONT - 0.045, -0.255), (DOOR_BACK + 0.04, -0.255), (DOOR_BACK + 0.04, GUTTER - 0.04)])
    sheet.handle(0.1, 0.44)
    sheet.rib([(DOOR_FRONT - 0.03, 1.19), (DOOR_BACK + 0.03, 1.19)], width=0.05, high=0.012)


def detail(r):
    """The fine detail, a `surface.Relief`."""
    n = baked.numbers
    x, y, z = r.place.T
    nx, ny, nz = r.facing.T
    aside = np.abs(nx) > 0.5

    # The cabin's sides.
    skin_ = r.part == n["shell"]
    flank = Sheet(r, skin_ & aside, y, z)
    flank.seam(COCKPIT_DOOR, closed=True, width=0.026, deep=0.008)
    flank.rubber(pane_outline(*COCKPIT_PANE, top=VENT))
    flank.rubber([(1.92, SILL + 0.035), (1.63, SILL + 0.035), (1.63, 0.99)])
    flank.rivets([(2.0, -0.12), (1.09, -0.12)])
    flank.handle(1.15, 0.24)
    for v in (0.33, -0.08):
        flank.hinge(2.09, v)
    little = surface.box_of(DOOR_FRONT, 0.74, -0.2, 1.21)
    flank.seam(little, closed=True, width=0.026, deep=0.008)
    flank.rubber(pane_outline(*LITTLE_PANE))
    flank.rivets(surface.rounded(0.28, 0.69, -0.11, 1.12, 0.09), closed=True)
    for v in (1.1, 0.3):
        flank.hinge(0.745, v)
    flank.rivets([(1.0, 0.75), (0.78, 0.75)])
    flank.rivets([(1.0, 0.33), (0.78, 0.33)])
    flank.rivets([(1.0, -0.06), (0.78, -0.06)])
    left = Sheet(r, skin_ & aside & (x < 0), y, z)
    cargo_door(left)
    left.seam(surface.box_of(DOOR_BACK + 0.0, DOOR_FRONT, -0.292, 1.215), closed=True, width=0.03, deep=0.01)
    door = Sheet(r, (r.part == n["door"]) & (nx > 0.5), y - DOOR_SLID, z)
    cargo_door(door)
    # Under the doors.
    for points in ([(2.12, -0.33), (2.12, 0.35)], [(1.1, -0.21), (1.1, -0.56)], [(0.52, -0.24), (0.52, -0.6)], [(0.0, -0.32), (0.0, -0.63)], [(-1.27, -0.32), (-1.27, -0.62)]):
        flank.rivets(points)
    flank.hatch(1.42, 1.58, -0.37, -0.23)
    flank.hatch(-0.56, -0.42, -0.52, -0.42)

    # The roof, by (across, forward).
    roof = Sheet(r, skin_ & (nz > 0.5) & (y > -3.7), np.abs(x), y)
    for v in (1.02, 0.02, DOOR_BACK + 0.01):
        roof.seam([(0.0, v), (1.3, v)], width=0.018)
        roof.rivets([(0.0, v - 0.035), (1.2, v - 0.035)])
    roof.seam([(WALKWAY, 1.0), (WALKWAY, DOOR_BACK)], width=0.014, deep=0.003)
    roof.rivets([(WALKWAY + 0.05, 1.0), (WALKWAY + 0.05, DOOR_BACK)])
    roof.rubber(surface.box_of(0.24, 0.72, 1.04, 1.58, 0.0))
    roof.rivets([(0.2, 1.62), (0.8, 1.62)])
    roof.hatch(0.78, 0.98, -2.15, -1.95)
    # The belly.
    belly = Sheet(r, skin_ & (nz < -0.5) & (y > -3.7), np.abs(x), y)
    for v in (1.55, 0.85, 0.02, -0.8, -1.58):
        belly.rivets([(0.0, v), (1.1, v)])
        belly.seam([(0.0, v + 0.04), (1.1, v + 0.04)], width=0.016)
    belly.hatch(0.2, 0.6, 0.2, 0.7, rivets=True)
    belly.hatch(0.15, 0.55, -1.35, -0.95)

    # The nose: the hatch over the electronics, and the rivets round the glass.
    nose = Sheet(r, skin_ & (y > 2.0), x, z)
    nose.seam([(-0.36, 0.7), (-0.36, 0.24), (0.36, 0.24), (0.36, 0.7)], width=0.016)
    nose.rivets([(-1.02, 0.275), (1.02, 0.275)])
    nose.rivets([(-0.32, 0.2), (-0.32, -0.36)])
    nose.rivets([(0.32, 0.2), (0.32, -0.36)])
    nose.seam([(-1.1, 0.235), (1.1, 0.235)], width=0.022)

    # The body behind the doors, and the boom.
    aft = Sheet(r, skin_ & aside & (y < DOOR_BACK - 0.01), y, z)
    aft.seam([(-1.75, 0.62), (-3.6, 0.57)], deep=0.007)
    aft.seam([(-1.75, 0.11), (-3.6, 0.06)], deep=0.007)
    for v in (-2.85, -3.6):
        aft.seam([(v, 1.4), (v, -0.5)])
        aft.rivets([(v + 0.05, 1.3), (v + 0.05, -0.4)])
        aft.rivets([(v - 0.05, 1.2), (v - 0.05, -0.3)])
    aft.rivets([(-2.0, 0.57), (-2.0, 0.15)])
    aft.rivets([(-2.02, 0.05), (-2.02, -0.3)])
    aft.hatch(-2.22, -1.95, 0.78, 0.94)
    aft.hatch(-3.07, -2.9, 0.76, 0.98)
    aft.hatch(-2.46, -2.25, 0.16, 0.28)
    aft.hatch(-2.63, -2.49, -0.12, -0.03)
    aft.hatch(-2.82, -2.74, 0.23, 0.51)
    aft.louvres(-2.62, -2.47, 0.39, 0.5, 0.036)
    aft.louvres(-3.3, -3.16, 0.3, 0.41, 0.036)
    # Along the boom: the cover over the tail rotor's shaft, the stringers' rivets and the frames.
    along = lambda y, t: lerp(table(BOOM, y)[2], table(BOOM, y)[3], t)
    stations = (-3.62, -4.75, -6.35, -8.1, -9.1)
    aft.seam([(v, along(v, 0.96)) for v in stations], width=0.026, deep=0.007)
    aft.rivets([(v, along(v, 0.8)) for v in stations])
    aft.rivets([(v, along(v, 0.14)) for v in stations[:4]])
    for v in (-4.68, -6.42, -8.74):
        aft.seam([(v, along(v, 1.1)), (v, along(v, -0.1))], width=0.016)
        aft.rivets([(v + 0.04, along(v, 0.93)), (v + 0.04, along(v, 0.0))])
    aft.hatch(-8.56, -8.34, 0.83, 0.93)
    ridge = Sheet(r, skin_ & (nz > 0.5) & (y < -3.6), y, np.abs(x))
    for v in (-4.1, -5.0, -5.9, -6.8, -7.7):
        ridge.seam([(v, 0.0), (v, 0.4)], width=0.018)

    # The engine's cowling: its intake's slats, the mesh over its sides and the slots behind them.
    fixed = r.part == n["hull"]
    cowl = Sheet(r, fixed & aside & (z > 1.15) & (y < -0.1) & (y > -3.5), y, z)
    cowl.louvres(-1.67, -1.34, 1.43, 1.79, 0.075, deep=0.03)
    cowl.seam(surface.box_of(-1.71, -1.3, 1.4, 1.815), closed=True)
    cowl.mesh(surface.rounded(-2.2, -1.82, 1.43, 1.69, 0.05))
    cowl.mesh([(-2.3, 1.41), (-2.3, 1.66), (-2.7, 1.61), (-2.72, 1.33)])
    cowl.seam([(-1.75, 1.85), (-1.75, 1.25)])
    cowl.seam([(-2.83, 1.8), (-2.83, 1.05)])
    cowl.rivets([(-1.79, 1.8), (-1.79, 1.28)])
    for v in (-2.92, -3.02, -3.12):
        for low in (1.18, 1.44):
            cowl.louvres(v - 0.028, v + 0.028, low, low + 0.2, 0.06, upright=True)
    cowl.rivets([(-0.95, 1.7), (-0.95, 1.45)])
    top = Sheet(r, fixed & (nz > 0.5) & (z > 1.6) & (np.abs(x) < 0.7) & (y < -0.1) & (y > -3.5), np.abs(x), y)
    top.louvres(0.1, 0.42, -1.66, -1.36, 0.06)
    top.seam([(0.0, -1.75), (0.6, -1.75)])
    top.seam([(0.0, -2.83), (0.6, -2.83)])
    top.seam([(0.0, -1.75), (0.0, -3.2)], width=0.018)
    for u in (0.2, 0.29, 0.38):
        top.louvres(u - 0.025, u + 0.025, -2.2, -1.95, 0.05, upright=True)
        top.louvres(u - 0.025, u + 0.025, -2.7, -2.45, 0.05, upright=True)
    # The fin and the tailplane.
    fin = Sheet(r, fixed & aside & (y < -7.7) & (z > 1.1), y, z)
    fin.rivets([(-8.45, 1.33), (-9.35, 2.35)])
    fin.rivets([(-8.8, 1.2), (-9.55, 2.1)])
    fin.rivets([(-8.6, 1.5), (-9.45, 1.6)])
    fin.seam([(-8.25, 1.44), (-8.55, 1.32), (-8.42, 1.15)], width=0.016)
    fin.louvres(-8.35, -8.12, 1.2, 1.31, 0.04)
    plane = Sheet(r, fixed & (np.abs(nz) > 0.6) & (y < -6.4) & (y > -7.4) & (z < 1.0), np.abs(x), y)
    plane.rivets([(0.3, -6.82), (1.4, -6.82)])
    plane.rivets([(0.3, -7.08), (1.4, -7.08)])
    plane.rivets([(0.85, -6.6), (0.85, -7.3)])

    # Inside: the deck's tread and tie-down rings, the quilting on the walls, and the seams of the canvas.
    with r.on(n["lining"]) as inner:
        inner.tread((-1.3, -1.8, FLOOR), (1.3, 1.1, FLOOR), UP)
    deck = Sheet(r, (r.part == n["lining"]) & (nz > 0.9) & (y < 1.0), np.abs(x), y)
    for u in (0.3, 0.9):
        for v in (0.7, -0.1, -0.9):
            deck.plate(surface.rounded(u - 0.06, u + 0.06, v - 0.06, v + 0.06, 0.05), high=-0.012)
            deck.rib(surface.rounded(u - 0.03, u + 0.03, v - 0.03, v + 0.03, 0.03), closed=True, width=0.02, high=0.012)
    walls_ = Sheet(r, (r.part == n["lining"]) & aside, y, z)
    for v in (0.0, 0.3, 1.1):
        walls_.seam([(2.0, v), (-1.7, v)], width=0.02)
    for u in np.arange(-1.6, 2.0, 0.28):
        walls_.seam([(u, -0.3), (u, 0.33)], width=0.02)
    quilt = Sheet(r, (r.part == n["lining"]) & (ny > 0.9) & (y < -1.5), x, z)
    stitched = [np.abs((quilt.u + s * quilt.v) / 0.22 % 1.0 - 0.5) for s in (-1, 1)]
    quilt.add(0.016 * surface.step(0.0, 0.3, 0.5 - np.maximum(*stitched)))
    overhead = Sheet(r, (r.part == n["lining"]) & (nz < -0.9) & (z > 1.0), np.abs(x), y)
    for v in (0.6, 0.0, -0.6, -1.2):
        overhead.rib([(0.0, v), (1.2, v)], width=0.07, high=0.014)
    canvas = (np.rint(baked.images["of"][baked.images["covered"][..., 0] > 0.5, 0]) == CANVAS) & (r.part == n["inside"])
    for u in (-0.66, -0.14):
        Sheet(r, canvas & (y < -1.1) & (ny + nz > 0.6), x, y + z).seam([(u, -3.0), (u, 0.0)], width=0.022)


def crowns(side=160):
    """The Swedish air arms' mark: three yellow crowns, two over one, on a blue disc with a yellow rim."""
    v, u = np.mgrid[0:side, 0:side]
    u, v = (u + 0.5) / side * 2 - 1, 1 - (v + 0.5) / side * 2
    picture = np.zeros((side, side, 4), dtype=np.float32)
    out = np.hypot(u, v)
    picture[out < 0.99] = (*YELLOW, 1.0)
    picture[out < 0.87] = (0.02, 0.17, 0.45, 1.0)
    for cx, cy in ((-0.37, 0.25), (0.37, 0.25), (0.0, -0.38)):
        a, b = (u - cx) / 0.33, (v - cy) / 0.33
        # A band along its foot, and three points up out of it with a ball on each.
        crown = (np.abs(a) < 0.72 + 0.1 * (b + 0.75)) & (b > -0.75) & (b < -0.4)
        for at, tall in ((-0.72, 0.42), (0.0, 0.6), (0.72, 0.42)):
            up = (b + 0.45) / (tall + 0.45)
            crown |= (up > 0) & (up < 1) & (np.abs(a - at * (0.72 + 0.28 * up)) < 0.36 * (1.0 - up) + 0.04)
            crown |= np.hypot(a - at, b - tall) < 0.17
        picture[crown] = (*YELLOW, 1.0)
    return picture


def lettered(text, rgb, tall=72, bold=0.028):
    """A decal of `text`, as wide as its letters are, `tall` dots high, in Blender's own sans serif."""
    curve = bpy.data.curves.new("text", "FONT")
    curve.body, curve.offset, curve.resolution_u = text, bold, 4
    obj = bpy.data.objects.new("text", curve)
    scene.collection.objects.link(obj)
    mesh = obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
    mesh.calc_loop_triangles()
    points = np.array([v.co[:2] for v in mesh.vertices])
    corners = [points[list(t.vertices)] for t in mesh.loop_triangles]
    bpy.data.objects.remove(obj)
    low, high = points.min(axis=0), points.max(axis=0)
    dot = (high[1] - low[1]) / tall
    v, u = np.mgrid[0:tall, 0 : math.ceil((high[0] - low[0]) / dot)]
    u, v = low[0] + (u + 0.5) * dot, high[1] - (v + 0.5) * dot
    ink = np.zeros(u.shape, dtype=bool)
    for a, b, c in corners:
        sides = [(q[0] - p[0]) * (v - p[1]) - (q[1] - p[1]) * (u - p[0]) for p, q in ((a, b), (b, c), (c, a))]
        ink |= (np.minimum.reduce(sides) >= 0) | (np.maximum.reduce(sides) <= 0)
    return skin.paint(ink.astype(np.float32), rgb)


def write_on(coat, wall, u, h, high, text, rgb, opacity=0.94):
    """`text` in letters `high` metres tall about (u, h) on `wall`."""
    picture = lettered(text, rgb)
    coat.mark(wall, u, h, high * picture.shape[1] / picture.shape[0], high, picture, opacity=opacity)


def small_print(lines, wide, rgb):
    """Lines too small to read, as stencilled instructions are from any way off."""
    rng = np.random.default_rng(lines * 31 + wide)
    ink = np.zeros((lines * 3, wide * 4), dtype=np.float32)
    for line in range(lines):
        ink[line * 3 : line * 3 + 2, : int(wide * 4 * (0.6 + 0.4 * rng.random()))] = 1.0
        ink[line * 3 : line * 3 + 2, rng.integers(0, wide * 4, wide)] = 0.0
    return skin.paint(ink, rgb)


def dials(rows, columns, seed, dots=28):
    """A panel of round instruments, each a dark face with its marks and hand in a grey ring."""
    rng = np.random.default_rng(seed)
    v, u = np.mgrid[0 : rows * dots, 0 : columns * dots]
    a, b = (u % dots + 0.5) / dots * 2 - 1, (v % dots + 0.5) / dots * 2 - 1
    out, turn = np.hypot(a, b), np.arctan2(b, a)
    hand = rng.uniform(-math.pi, math.pi, (rows, columns))[v // dots, u // dots]
    picture = skin.paint((out < 0.86).astype(np.float32), (0.3, 0.31, 0.31))
    picture[out < 0.74, :3] = (0.03, 0.03, 0.035)
    ticks = (out > 0.5) & (out < 0.68) & (np.abs((turn / (math.pi / 4) + 0.5) % 1.0 - 0.5) < 0.16)
    needle = (out < 0.55) & (np.abs(np.angle(np.exp(1j * (turn - hand)))) * out < 0.1)
    picture[ticks | needle, :3] = (0.8, 0.8, 0.74)
    return picture


def seen_from(side, at, slope=0.0):
    """The `surface.Wall` of a side seen square on, `side` 1 the right and -1 the left, (0, 0) at the point `at` (its x
    without the side) on it; its lines run aft at `slope` up."""
    return surface.Wall(None, lambda u, h: (side * at[0], at[1] + side * u, at[2] + h - side * u * slope), (0.0, at[1], at[2]))


def colours(coat):
    """The paint, a `skin.Coat`: what is painted another colour, the markings, and then the wear."""
    n = baked.numbers
    x, y, z = coat.place.T
    nx, ny, nz = coat.facing.T
    ramp, linear = surface.step, lambda rgb: np.array(rgb, dtype=np.float32) ** 2.2
    of_colour = lambda index: np.array(FINISHES[index][1], dtype=np.float32)
    skin_, fixed = coat.part == n["shell"], coat.part == n["hull"]
    layer = lambda name: marks.get(name, np.zeros(len(x), dtype=np.float32))

    # The walkway along the roof, the yellow band round the boom, and the rotors' tips and leading edges.
    walk = skin_ & (nz > 0.7) & (np.abs(x) < WALKWAY) & (y < 1.0) & (y > DOOR_BACK)
    coat.lay(walk, (0.04, 0.042, 0.042))
    coat.lay(skin_ & (y < BAND[0]) & (y > BAND[1]), linear(YELLOW))
    main, tail = coat.part == n["rotor"], coat.part == n["tail_rotor"]
    coat.lay(main & (np.abs(x) > ROTOR_RADIUS - 0.3), linear(YELLOW))
    ahead = np.where(x > 0, y - ROTOR_HEAD.y, ROTOR_HEAD.y - y)
    coat.lay(main & (np.abs(x) > 1.8) & (np.abs(x) < ROTOR_RADIUS - 0.3) & (ahead > 0.095) & (coat.of == BLADE), (0.2, 0.205, 0.21))
    out = np.hypot(y - TAIL_HUB.y, z - TAIL_HUB.z)
    coat.lay(tail & (out > TAIL_RADIUS - 0.18), linear(YELLOW))

    # The markings.
    band = 0.5 * (BAND[0] + BAND[1])
    slope = 0.12  # how the boom's middle climbs, going aft
    for side in (-1, 1):
        # In the flat of its side, which is all of it the right has to itself.
        middle = lambda y: 0.5 * (table(BOOM, y)[2] + table(BOOM, y)[3])
        half = lambda y: table(BOOM, y)[1]
        # Read from the left, aft is to the right; from the right it is to the left.
        wall_ = lambda y: seen_from(side, (half(y), y, middle(y)), slope)
        coat.mark(wall_(-4.18), 0.0, 0.0, 0.56, 0.56, crowns(), opacity=0.96)
        write_on(coat, wall_(-5.5), 0.0, 0.0, 0.27, "ARMÉN", INK)
        write_on(coat, wall_(band), 0.0, 0.092, 0.085, "FARA", WARNING)
        aft = skin.arrow(WARNING, side=48).swapaxes(0, 1)
        aft = aft[:, ::-1] if side < 0 else aft
        coat.mark(wall_(band), -side * 0.17, 0.0, 0.1, 0.1, aft)
        coat.mark(wall_(band), side * 0.05, 0.0, 0.34, 0.032, skin.paint(np.ones((1, 1), dtype=np.float32), WARNING))
        write_on(coat, wall_(band), 0.0, -0.09, 0.068, "ROTOR", WARNING)
        fin = seen_from(side, (0.07, -9.0, 1.76))
        write_on(coat, fin, 0.0, 0.0, 0.42, CODE, INK)
        write_on(coat, fin, side * 0.13, -0.34, 0.1, SERIAL, INK)
        # Stencils by the handles, the hatches and the filler, and the lamps on its flanks.
        for at, wide, high, print_ in (((1.2, 1.3, 0.13), 0.2, 0.06, small_print(2, 9, YELLOW)), ((1.3, -0.02, 0.33), 0.2, 0.05, small_print(2, 9, YELLOW)), ((1.0, -2.08, 0.7), 0.24, 0.05, small_print(2, 10, WHITE)), ((0.9, -2.98, 0.68), 0.2, 0.05, small_print(2, 8, WHITE)), ((1.28, -1.0, -0.4), 0.3, 0.04, small_print(1, 14, WHITE))):
            if at[1] > 0.3 or at[1] < -1.8 or side < 0:
                coat.mark(seen_from(side, at), 0.0, 0.0, wide, high, print_, opacity=0.8)
        for v, h in ((0.9, -0.27), (-0.42, 1.3)):
            lamp = np.hypot((y - v) * 0.7, z - h)
            coat.lay(skin_ & (np.sign(x) == side) & (np.abs(x) > 0.8) & (lamp < 0.055), (0.03, 0.03, 0.03))
            coat.lay(skin_ & (np.sign(x) == side) & (np.abs(x) > 0.8) & (lamp < 0.036), (0.5, 0.03, 0.02))
    print_ = small_print(2, 9, YELLOW)
    coat.mark(seen_from(1, (1.35, -0.02 + DOOR_SLID, 0.33)), 0.0, 0.0, 0.2, 0.05, print_, opacity=0.8)
    front = surface.Wall(None, lambda u, h: (-u, 2.97, 0.13 + h), (0.0, 0.0, 0.0))
    write_on(coat, front, 0.0, 0.0, 0.17, CODE, INK)
    # The instruments, seen from behind; the badges on the boxes inside.
    panel = surface.Wall(None, lambda u, h: (u, 1.905 - 0.139 * h, 0.38 + h), (0.0, 5.0, 0.4))
    for u in (-0.44, 0.44):
        coat.mark(panel, u, 0.0, 0.62, 0.31, dials(3, 6, 5 + int(u > 0)), opacity=0.95)
    aid = surface.Wall(None, lambda u, h: (0.925 - u, DOOR_BACK + 0.15, 0.675 + h), (0.0, -9.0, 0.6))
    coat.mark(aid, 0.0, 0.0, 0.16, 0.16, skin.paint(np.ones((1, 1), dtype=np.float32), WHITE))
    for wide, high in ((0.12, 0.04), (0.04, 0.12)):
        coat.mark(aid, 0.0, 0.0, wide, high, skin.paint(np.ones((1, 1), dtype=np.float32), WARNING))
    # The belts lying on the seats: down each back and over the cushion.
    canvas = (coat.of == CANVAS) & (coat.part == n["inside"])
    for seat in (-0.52, 0.52, -0.92, -0.4, 0.12):
        belts = np.minimum(np.abs(x - seat - 0.11), np.abs(x - seat + 0.11)) < 0.024
        coat.lay(canvas & belts & ((y > 0.8) == (abs(seat) == 0.52)) & (np.abs(nx) < 0.5), (0.13, 0.125, 0.085))

    # What the relief drew: rubber, mesh, bare handles, rivets.
    coat.lay(layer("rubber"), (0.012, 0.012, 0.013))
    weave = 0.5 + 0.5 * np.sign(np.sin(y * 2 * math.pi / 0.03)) * np.sign(np.sin(z * 2 * math.pi / 0.03))
    coat.lay(layer("mesh"), (0.012, 0.012, 0.011))
    coat.lay(0.4 * layer("mesh") * weave, (0.05, 0.052, 0.046))
    coat.lay(0.8 * layer("bare"), (0.34, 0.34, 0.32))
    coat.colour *= (1.0 - 0.38 * layer("rivets"))[:, None]

    # The wear: paint that has weathered unevenly, bleached where the sun has it, with streaks down the sides.
    at = coat.place
    painted = np.isin(coat.of, (OLIVE, BLACK))
    olive = coat.of == OLIVE
    coat.colour *= (0.84 + 0.32 * skin.lumps(at * 0.9, 1))[:, None] * (0.95 + 0.1 * skin.noise(at * 9.0, 5))[:, None]
    coat.colour *= (1.0 + 0.12 * np.clip(nz, 0.0, 1.0) * olive)[:, None]
    runs = ramp(0.58, 0.8, skin.lumps(at * np.array((5.0, 5.0, 0.7), dtype=np.float32), 11))
    coat.lay(0.22 * runs * painted * (np.abs(nz) < 0.6), (0.035, 0.032, 0.024))
    # Rubbed pale along the edges, and through to the metal where boots and hands go: the skids, the doorway and the grips.
    rubbed = ramp(0.01, 0.09, coat.edge)
    coat.lay(0.4 * rubbed * painted, np.minimum(coat.colour * 1.7 + 0.02, 0.6))
    flecks = ramp(0.58, 0.66, skin.lumps(at * 7.0, 41))
    trodden = fixed & (z < -0.9) | (coat.part == n["door"]) & (coat.edge > 0.02) | skin_ & (np.abs(z - FLOOR) < 0.04) & (y < 1.0) & (y > DOOR_BACK)
    coat.lay(0.75 * flecks * trodden * (0.35 + rubbed), (0.26, 0.26, 0.24))
    coat.lay(0.5 * ramp(0.6, 0.75, skin.lumps(at * 3.0, 21)) * (coat.of == DECK), (0.13, 0.13, 0.12))
    # The exhaust's soot over the boom's root and the cowling's back, oil under the engine, and the dust of the field on
    # its belly and its skids.
    soot = np.clip(1.0 - np.hypot((y + 3.55) / 1.7, x / 0.34, (z - 1.3) / 0.5), 0.0, 1.0) * (y < -3.2)
    coat.lay(0.85 * soot * (0.6 + 0.6 * skin.lumps(at * 2.5, 61)) * (skin_ | fixed), (0.012, 0.012, 0.012))
    oil = ramp(0.6, 0.72, skin.lumps(at * np.array((7.0, 7.0, 0.9), dtype=np.float32), 71)) * (y < -1.8) * (y > -3.4) * (z > 0.6) * (np.abs(nx) > 0.5)
    coat.lay(0.45 * oil, (0.016, 0.014, 0.01))
    dusty = np.where(z < -0.9, 0.55, np.clip((-0.15 - z) / 0.5, 0.0, 1.0) * 0.45) * (skin_ | fixed)
    coat.lay(dusty * (0.35 + 0.8 * skin.lumps(at * 2.2, 51)), (0.16, 0.135, 0.09))
    # Seams, slots and louvres are dark, and what is shut in from the light is grimy: the Quest draws no other shade there.
    coat.colour *= (1.0 - 0.82 * np.where(coat.behind > 0, coat.behind, ramp(0.0008, 0.0045, -coat.height) * (layer("mesh") < 0.5)))[:, None]
    coat.colour *= (0.5 + 0.5 * np.clip(coat.sky, 0.0, 1.0) ** 0.8)[:, None]


def own_place(middle):
    """What of the right-hand side is not the left's mirror image: the lettering on the boom, the band and the fin, and the
    code on the nose."""
    x, y, z = middle
    lettered_boom = -8.1 < y < -4.75 and x > 0.88 * table(BOOM, y)[1]
    return lettered_boom or (y < -7.9 and z > 1.12 and x < 0.1) or (y > 2.7 and x < 0.36 and z < 0.24)


def share(middle, normal):
    """How much of its fineness each face keeps: the blades are long, plain and seen from below; the inside from afar."""
    if middle.z > 2.75 and abs(middle.x) > 1.0:
        return 0.25
    if normal.y < -0.9 and 1.85 < middle.y < 1.95:
        # The instruments, right before the pilot's eyes.
        return 3.0
    if middle.z > 1.9:
        return 0.6
    if middle.z < 1.6 and abs(middle.x) < 1.1 and (normal.z > 0.75 or normal.z < -0.25):
        # The roof and the belly run on into the boom's top and underside: long strips, and plain.
        return 0.6
    if middle.z < -0.62:
        return 0.55 if middle.z < -0.7 or normal.z > -0.5 else 1.0
    return 1.0


DRAWN = [shell_obj, hull_obj, inside_obj, lining_obj, door_obj, rotor_obj, fan_obj, turret_obj, gun_obj]
if "--plain" not in argv:
    ship, arms = DRAWN[:5], DRAWN[7:]
    around = {o.name: ship for o in ship} | {o.name: arms for o in arms} | {o.name: [o] for o in (rotor_obj, fan_obj)}
    surface.unwrap(DRAWN, around, CLEAR, apart=own_place, coarse=share)
    # The lining lies on the skin itself, so each is shaded without the other.
    baked = surface.Bake([([shell_obj, hull_obj, door_obj], [inside_obj]), ([lining_obj, inside_obj], []), ([rotor_obj], []), ([fan_obj], []), (arms, [])], [rough for *_, rough in FINISHES], CLEAR, 1024)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))
    picture = baked.coat([colour for _, colour, _ in FINISHES], colours, keep=arg("--keep"))
    skin.dress(DRAWN, [m for k, m in enumerate(MATERIALS) if k not in CLEAR], picture, "airframe")

# What does not move by itself is one part, which is one draw of each material.
bpy.ops.object.select_all(action="DESELECT")
for obj in (hull_obj, shell_obj, inside_obj, lining_obj):
    obj.select_set(True)
for obj in (*cockpit_objs, door_obj):
    if obj.parent is shell_obj:
        obj.parent = hull_obj
hull_obj.parent = None
bpy.context.view_layer.objects.active = hull_obj
bpy.ops.object.join()

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
objects = [hull_obj, door_obj, rotor_obj, fan_obj, turret_obj, gun_obj]
export(OUT)
triangles = lambda o: sum(len(p.vertices) - 2 for p in o.data.polygons)
print("tris:", sum(map(triangles, objects + cockpit_objs)), ", ".join(f"{o.name} {triangles(o)}" for o in objects), f"cockpit {sum(map(triangles, cockpit_objs))}")
print("wrote", OUT)


# --------------------------------------------------------------------------------------------------
# Preview renders (optional)
# --------------------------------------------------------------------------------------------------
def preview(directory):
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "TEXTURE" if "--plain" not in argv else "MATERIAL"
    scene.display.shading.show_cavity = True
    # As the game draws it: fronts of faces only, and glass to see through.
    scene.display.shading.show_backface_culling = True
    for m, clear in ((GLASS, 0.3), (TINT, 0.6)):
        MATERIALS[m].diffuse_color[3] = clear
    scene.render.resolution_x, scene.render.resolution_y = 1400, 800
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    middle = Vector((0.0, -3.3, 0.9))
    # The gun swung out of the door, as it is in play.
    turret_obj.rotation_euler = (0.0, 0.0, -math.pi / 2)
    views = {
        "side": ("ORTHO", Vector((-20, -3.3, 0.9)), middle, 14.5),
        "right": ("ORTHO", Vector((20, -3.3, 0.9)), middle, 14.5),
        "door": ("PERSP", Vector((6.5, 1.2, 1.4)), Vector((0, -0.6, 0.3)), 0),
        "top": ("ORTHO", Vector((0, -3.3, 16)), middle, 14.5),
        "inside": ("PERSP", Vector((3.2, 0.2, 1.5)), Vector((0, -0.7, 0.2)), 0),
        "under": ("PERSP", Vector((-5.0, 4.5, -3.2)), Vector((0, -0.8, 0.0)), 0),
        "front": ("ORTHO", Vector((0, 14, 0.9)), Vector((0, 0, 0.9)), 7.0),
        "three": ("PERSP", Vector((-6.5, 8.5, 2.6)), Vector((0, -1.2, 0.5)), 0),
        "nose": ("PERSP", Vector((3.2, 6.0, 1.7)), Vector((0, 1.0, 0.4)), 0),
        "rear": ("PERSP", Vector((8.5, -15.5, 4.5)), Vector((0, -3.5, 0.9)), 0),
        "head": ("PERSP", Vector((-3.4, 1.8, 4.2)), Vector((0, -0.9, 2.3)), 0),
    }
    for name, (kind, at, target, scale) in views.items():
        cam_data.type = kind
        if kind == "ORTHO":
            cam_data.ortho_scale = scale
        cam.location = at
        cam.rotation_euler = (0.0, 0.0, -math.pi / 2) if name == "top" else (target - at).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


if PREVIEW:
    preview(PREVIEW)
