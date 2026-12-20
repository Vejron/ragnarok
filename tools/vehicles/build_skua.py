"""
Builds the Skua (a jet that folds into a man-shaped walking robot) and exports it to
client/public/models/skua.glb, the one model both of its kinds (KIND_SKUA, KIND_SKUA_ROBOT) are drawn from.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_skua.py -- \
        [--out client/public/models/skua.glb] [--preview DIR]

Everything is procedural and flat-shaded. The model is built as the jet: a long chined nose with the
canopy, a broad flat back behind it carrying two forward-swept wings, a tail deck with two canted
fins, and under them two engine nacelles side by side, intake to nozzle, with the arms stowed between
them. The robot is the same parts moved: the nose stands on its tip as the chest, canopy forward, the
back stands up behind it, the head (a hump behind the canopy as the jet) sits on top, the nacelles
hang down as its legs, the arms come out to its shoulders, the wings fold down its back and the tail
deck stands off it as a pack.

Conventions
  * Blender: Z up, the nose points +Y, the right hand side is +X. The glTF exporter turns that into Y
    up, nose along -Z, which is the game's vehicle frame (+X right, +Y up, -Z forward).
  * Origin is the centre of the hull collider: the jet's fuselage box, and the robot's pelvis.
  * Nodes the game looks up by name, each a child of nothing, with its origin on the hinge it turns on:
      `hull`          the pelvis, between the nacelles as the jet. It does not move.
      `nose`          the nose and canopy: the robot's chest, origin at the middle of its rear end
      `head`          the robot's head, origin at its neck; it lies on its back behind the canopy
      `back`          the flat fuselage behind the nose, origin on its front edge
      `pack`          the tail deck and its fins, origin on its front edge
      `wing_L/R`      a wing, origin on its root
      `arm_L/R`       an upper arm, origin at the shoulder, lying forward UPPER metres to the elbow
      `pod_L/R`       a forearm and its cannon: origin at the elbow, SKUA_ARM_LENGTH behind the muzzle
      `thigh_L/R`     the front of a nacelle, origin at the hip, reaching back THIGH metres
      `shin_L/R`      the rear of it, origin at the knee, reaching back SHIN metres
      `foot_L/R`      the nozzle, origin at the ankle; its sole is PAD behind
  * The fold (client_core::fold reads these, in the game's frame): `fold_from` and `fold_to` are the
    part of the fold, 0..1, a node moves during. `fold_t*` and `fold_q*` are where a node's origin is
    and how it is turned as the robot. `fold_upper` marks what turns with the robot's body as it
    aims, and `fold_pitch` what tips with its guns. The legs carry only the window: the game bends them.
  * Materials: `paint` (the skin) and `trim` (the second colour) are tinted per vehicle at runtime;
    `dark`, `metal`, `steel` and `glass` keep their colours, and `lamp` (the visor, the nozzles)
    is unlit.
"""

import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
from common import MATERIALS, arg, export, material

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/skua.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres), in the game's frame. Keep in step with SKUA_* in crates/shared/src/vehicles/skua.rs.
# --------------------------------------------------------------------------------------------------
NOSE_AT = (0.0, 0.0, -2.0)  # the middle of the nose's rear end as the jet
NOSE_UP = (0.0, 3.7, -0.55)  # and as the robot: the top of its chest
NOSE = 5.2  # its length: the jet is 13.0 m from its tip to its nozzles
HEAD_AT = (0.0, 0.75, -1.95)
HEAD_UP = (0.0, 3.7, -0.4)
BACK_AT = (0.0, 0.2, -2.0)
BACK_UP = (0.0, 3.9, 0.65)
BACK = 3.2  # its length
PACK_AT = (0.0, 0.3, 1.2)
PACK_UP = (0.0, 3.2, 1.05)
PACK_LEAN = 70.0  # how far it stands off the robot's back, degrees
WING_AT = (2.0, 0.3, 0.0)  # the right wing's root
WING_UP = (2.0, 1.9, 1.05)
WING_SWEEP = 62.0  # how far each wing is swung back to hang down the robot's back, degrees
WING_SPAN = 3.0  # root to tip: SKUA_WING_HALF[0] less the root
ELBOW = (1.12, -0.95, 0.6)  # the right forearm's origin as the jet, on its cannon's line; its muzzle is SKUA_GUN_PIVOTS
ELBOW_UP = (2.5, 1.45, 0.0)  # as the robot, SKUA_ARM_X out and SKUA_ARM_DROP below SKUA_ARM_PIVOT
UPPER = 2.2  # shoulder to elbow
INSIDE = 0.5  # how far inside its cannon's line the arm's own middle is
GUN = 2.6  # SKUA_ARM_LENGTH: the forearm's origin to its muzzle
HIP = (1.9, -0.6, -0.8)  # the right hip as the jet
HIP_UP = (1.5, -0.75, 0.0)  # and as the robot: SKUA_HIP
THIGH, SHIN = 2.4, 3.3  # SKUA_THIGH, SKUA_SHIN
PAD = 0.9  # client_core::fold::FOOT_PAD: ankle to sole
STAND = 7.0  # for the preview: how far below the hull's middle the robot stands

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

MATERIALS[:] = [
    material("paint", (0.27, 0.3, 0.35)),
    material("trim", (0.75, 0.1, 0.07)),
    material("dark", (0.06, 0.06, 0.07)),
    material("metal", (0.16, 0.17, 0.19)),
    material("steel", (0.62, 0.64, 0.67)),
    material("glass", (0.5, 0.33, 0.1)),
    material("lamp", (1.0, 0.25, 0.08)),
]
PAINT, TRIM, DARK, METAL, STEEL, GLASS, LAMP = range(7)


def blender(game):
    """A point of the game's frame in Blender's."""
    x, y, z = game
    return Vector((x, -z, y))


def mirrored(point, side):
    return (side * point[0], point[1], point[2])


# Turns a rotation of the game's frame into Blender's, and back.
TO_BLENDER = Matrix(((1, 0, 0), (0, 0, -1), (0, 1, 0)))


def about_x(degrees):
    return Quaternion((1.0, 0.0, 0.0), math.radians(degrees))


class Part(common.Part):
    def slab(self, outline, z0, z1, mat):
        """A flat plate with this (x, y) outline, from z0 up to z1."""
        if sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(outline, outline[1:] + outline[:1])) < 0:
            outline = outline[::-1]
        low = [self.bm.verts.new((x, y, z0)) for x, y in outline]
        high = [self.bm.verts.new((x, y, z1)) for x, y in outline]
        faces = [self.bm.faces.new(high), self.bm.faces.new(low[::-1])]
        for i in range(len(outline)):
            j = (i + 1) % len(outline)
            faces.append(self.bm.faces.new((low[i], low[j], high[j], high[i])))
        for face in faces:
            face.material_index = mat

    def taper(self, y0, y1, near, far, mat, x=0.0, z=0.0, z1=None):
        """A box along Y from y0 to y1 whose (width, height) goes from `near` to `far`."""
        z1 = z if z1 is None else z1
        ring = lambda y, size, zc: [self.bm.verts.new((x + sx * size[0] / 2, y, zc + sz * size[1] / 2)) for sx, sz in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        a, b = ring(y0, near, z), ring(y1, far, z1)
        faces = [self.bm.faces.new(a), self.bm.faces.new(b[::-1])]
        for i in range(4):
            j = (i + 1) % 4
            faces.append(self.bm.faces.new((a[i], b[i], b[j], a[j])))
        for face in faces:
            face.material_index = mat

    def fin(self, x, z, outline, cant, mat, thick=0.07):
        """A thin blade standing on (x, z): `outline` is (y, height) points up it, and it leans `cant`
        radians out along +X."""
        s, c = math.sin(cant), math.cos(cant)
        sides = [[self.bm.verts.new((x + h * s + k * thick * c, y, z + h * c - k * thick * s)) for y, h in outline] for k in (-1, 1)]
        n = len(outline)
        faces = [self.bm.faces.new(sides[0]), self.bm.faces.new(sides[1][::-1])]
        faces += [self.bm.faces.new((sides[0][i], sides[1][i], sides[1][(i + 1) % n], sides[0][(i + 1) % n])) for i in range(n)]
        for face in faces:
            face.material_index = mat


def cut(outline, share):
    """A four-cornered (y, height) outline standing on its first two points, split `share` of the way
    up: the part below and the part above."""
    a, b, c, d = outline
    low = lambda p, q: (p[0] + (q[0] - p[0]) * share, p[1] + (q[1] - p[1]) * share)
    return [a, b, low(b, c), low(a, d)], [low(a, d), low(b, c), c, d]


def folds(obj, window, at=None, turn=None, upper=False, pitch=False):
    """Writes a node's part in the fold: its window, and where it is and how it is turned as the robot."""
    obj["fold_from"], obj["fold_to"] = float(window[0]), float(window[1])
    if at is not None:
        turn = turn or Quaternion()
        obj["fold_tx"], obj["fold_ty"], obj["fold_tz"] = (float(c) for c in at)
        obj["fold_qx"], obj["fold_qy"], obj["fold_qz"], obj["fold_qw"] = float(turn.x), float(turn.y), float(turn.z), float(turn.w)
    for name, on in (("fold_upper", upper), ("fold_pitch", pitch)):
        if on:
            obj[name] = 1.0
    return obj


objects = []
robot = {}  # each folding object's pose as the robot, in the game's frame: (position, quaternion)


def moves(obj, window, at, turn=None, **marks):
    robot[obj] = (at, turn or Quaternion())
    objects.append(folds(obj, window, at, turn, upper=True, **marks))
    return obj


# --------------------------------------------------------------------------------------------------
# The hull: the pelvis, a block between the nacelles with the axle their hips turn on
# --------------------------------------------------------------------------------------------------
hull = Part("hull")
hull.loft([(0.3, 0.0, -0.15, 0.8, 0.3), (-0.1, 0.0, -0.15, 0.88, 0.32), (-0.6, 0.0, -0.12, 0.7, 0.28)], PAINT, segments=8, power=4.0)
hull.cylinder((0.0, 0.0, -0.75), 0.3, 1.9, METAL, axis="X", segments=10)
for side in (-1, 1):
    hull.taper(-0.3, 0.3, (0.3, 0.5), (0.3, 0.4), METAL, x=side * 0.72, z=-0.6)
hull.box((0.0, -0.62, -0.12), (1.0, 0.08, 0.36), DARK)
hull.taper(0.3, 0.42, (1.0, 0.4), (0.7, 0.24), TRIM, z=-0.15)
objects.append(hull.build())

# --------------------------------------------------------------------------------------------------
# The nose: a chined forebody with the canopy, broad at its rear end. Stood on its tip, canopy
# forward, it is the robot's chest: broad at the shoulders, narrow at the waist.
# --------------------------------------------------------------------------------------------------
nose = Part("nose", location=blender(NOSE_AT))
TIP = 4.5
nose.loft(
    [(0.0, 0.0, 0.0, 1.3, 0.8), (0.9, 0.0, 0.0, 1.24, 0.8), (1.7, 0.0, -0.02, 0.95, 0.74), (2.6, 0.0, -0.06, 0.74, 0.62), (3.6, 0.0, -0.12, 0.55, 0.46), (TIP, 0.0, -0.19, 0.3, 0.25)],
    PAINT,
    segments=12,
    power=2.8,
)
nose.loft([(TIP, 0.0, -0.19, 0.3, 0.25), (4.95, 0.0, -0.23, 0.14, 0.12), (NOSE, 0.0, -0.25, 0.02, 0.02)], TRIM, segments=12, power=2.8)
nose.loft([(1.5, 0.0, 0.58, 0.16, 0.08), (2.0, 0.0, 0.66, 0.4, 0.3), (2.8, 0.0, 0.58, 0.42, 0.36), (3.5, 0.0, 0.42, 0.34, 0.28), (4.15, 0.0, 0.18, 0.12, 0.08)], GLASS, segments=10, power=2.2)
nose.loft([(1.45, 0.0, 0.5, 0.46, 0.26), (2.8, 0.0, 0.42, 0.5, 0.26), (4.1, 0.0, 0.12, 0.28, 0.14)], DARK, segments=10, power=2.2)  # the canopy's sill
nose.loft([(0.0, 0.0, 0.62, 0.5, 0.36), (0.8, 0.0, 0.66, 0.46, 0.34), (1.5, 0.0, 0.6, 0.3, 0.2)], TRIM, segments=8, power=3.0)  # the collar under the robot's chin
chine = [(1.3, 0.0), (1.45, 0.5), (1.45, 1.1), (0.9, 3.2), (0.25, 4.7)]
nose.slab(chine + [(-x, y) for x, y in reversed(chine)], -0.1, -0.02, METAL)
for side in (-1, 1):
    nose.box((side * 0.86, 0.75, 0.64), (0.56, 1.1, 0.22), TRIM)  # the plates on its chest
    nose.box((side * 0.86, 0.75, 0.72), (0.36, 0.7, 0.1), DARK)
    nose.box((side * 0.72, 1.75, 0.5), (0.3, 0.5, 0.2), STEEL)
    nose.box((side * 1.28, 0.6, 0.1), (0.14, 0.9, 0.5), DARK)  # a gill in each flank
    nose.box((side * 0.62, 3.0, -0.2), (0.08, 0.7, 0.34), TRIM)
moves(nose.build(), (0.45, 0.9), NOSE_UP, about_x(-90))

# The head: a narrow helmet with a slit visor in a V, a ridge over its crown and a blade swept back
# from each temple. As the jet it lies on its back behind the canopy, the hump of the jet's spine.
head = Part("head", location=blender(HEAD_AT))
head.cylinder((0.0, -0.12, 0.0), 0.3, 0.3, METAL, axis="Y", segments=8)  # neck
head.loft([(-0.2, 0.0, 0.0, 0.36, 0.4), (-0.55, 0.0, 0.04, 0.48, 0.52), (-0.95, 0.0, 0.02, 0.5, 0.55), (-1.25, 0.0, -0.05, 0.4, 0.46), (-1.45, 0.0, -0.12, 0.22, 0.3)], PAINT, segments=10, power=3.0)
head.box((0.0, -0.72, 0.5), (0.74, 0.5, 0.16), DARK)  # the face
head.taper(-0.2, -0.5, (0.3, 0.22), (0.46, 0.3), STEEL, z=0.36, z1=0.46)  # jaw
head.bar((0.0, -0.9, 0.56), (0.0, -1.5, 0.2), 0.14, 0.2, TRIM)  # the ridge
for side in (-1, 1):
    head.bar((0.0, -0.66, 0.6), (side * 0.36, -0.9, 0.57), 0.1, 0.1, LAMP)  # visor
    head.box((side * 0.5, -0.6, 0.08), (0.12, 0.56, 0.5), STEEL)  # cheek guard
    head.bar((side * 0.5, -0.8, 0.1), (side * 0.82, -1.95, -0.25), 0.3, 0.09, TRIM)  # blade
moves(head.build(), (0.6, 1.0), HEAD_UP, about_x(-90))

# --------------------------------------------------------------------------------------------------
# The back: the flat fuselage behind the nose, wide over the nacelles, with the jet's spine along it.
# It stands up behind the chest, its front edge at the robot's shoulders.
# --------------------------------------------------------------------------------------------------
back = Part("back", location=blender(BACK_AT))
plan = [(1.45, 0.0), (2.5, -0.9), (2.5, -2.4), (1.5, -BACK)]
back.slab(plan + [(-x, y) for x, y in reversed(plan)], -0.3, 0.35, PAINT)
back.loft([(-1.3, 0.0, 0.33, 0.46, 0.3), (-2.4, 0.0, 0.33, 0.4, 0.26), (-BACK, 0.0, 0.33, 0.36, 0.22)], METAL, segments=8, power=3.0)  # spine
for side in (-1, 1):
    back.box((side * 1.0, 0.1, 0.05), (0.7, 0.5, 0.5), METAL)  # a missile box on each shoulder
    back.box((side * 1.0, 0.36, 0.05), (0.5, 0.04, 0.34), TRIM)
    back.box((side * 1.75, -0.35, -0.05), (0.8, 0.6, 0.5), METAL)  # shoulder yoke
    back.slab([(side * 1.0, -1.0), (side * 2.35, -1.0), (side * 2.35, -1.3), (side * 1.0, -1.3)], 0.35, 0.37, TRIM)
    back.box((side * 1.3, -1.75, 0.34), (0.56, 0.5, 0.06), DARK)  # a missile tube's door
    back.box((side * 0.95, -2.75, 0.34), (0.5, 0.5, 0.06), DARK)  # vent
    back.slab([(side * 0.7, -0.4), (side * 1.6, -0.4), (side * 2.3, -1.0), (side * 2.3, -2.4), (side * 0.7, -2.9)], -0.33, -0.3, METAL)  # its underside
moves(back.build(), (0.45, 0.9), BACK_UP, about_x(90))

# The tail deck: the jet's two fins, canted out, and a small nozzle either side of its spine. It
# stands off the robot's back as a pack, the fins raked up behind its shoulders.
pack = Part("pack", location=blender(PACK_AT))
deck = [(1.5, 0.0), (1.0, -3.2)]
pack.slab(deck + [(-x, y) for x, y in reversed(deck)], -0.4, 0.25, PAINT)
pack.loft([(0.0, 0.0, 0.23, 0.36, 0.22), (-2.9, 0.0, 0.23, 0.2, 0.12)], METAL, segments=8, power=3.0)
blade = [(-1.0, 0.0), (-3.0, 0.0), (-3.6, 2.0), (-2.9, 2.0)]
low, high = cut(blade, 0.72)
for side in (-1, 1):
    pack.fin(side * 1.0, 0.2, low, side * math.radians(24), PAINT)
    pack.fin(side * 1.0, 0.2, high, side * math.radians(24), TRIM)
    pack.cylinder((side * 0.55, -3.25, -0.08), 0.26, 0.3, METAL, axis="Y", segments=8, radius2=0.2)
    pack.cylinder((side * 0.55, -3.41, -0.08), 0.17, 0.03, LAMP, axis="Y", segments=8)
    pack.box((side * 0.6, -1.4, 0.24), (0.36, 1.2, 0.06), DARK)
moves(pack.build(), (0.5, 1.0), PACK_UP, about_x(PACK_LEAN))

# --------------------------------------------------------------------------------------------------
# The wings, swept forward. Each is swung back about its root to hang down the robot's back.
# --------------------------------------------------------------------------------------------------
for side, label in ((-1, "L"), (1, "R")):
    wing = Part(f"wing_{label}", location=blender(mirrored(WING_AT, side)))
    s = side
    wing.slab([(0.0, 0.4), (s * WING_SPAN, 1.5), (s * WING_SPAN, 0.7), (s * 1.2, -1.5), (0.0, -1.9)], -0.08, 0.06, PAINT)
    wing.slab([(s * 2.4, 1.28), (s * (WING_SPAN + 0.02), 1.52), (s * (WING_SPAN + 0.02), 0.68), (s * 2.4, 0.06)], -0.09, 0.07, TRIM)  # tip
    wing.slab([(s * 1.3, -1.25), (s * 2.3, 0.0), (s * 2.1, 0.14), (s * 1.15, -1.05)], -0.1, 0.08, DARK)  # flap
    wing.slab([(s * 0.5, 0.5), (s * 1.6, 0.86), (s * 1.6, 0.6), (s * 0.5, 0.2)], 0.06, 0.075, STEEL)  # a flash at its root
    sweep = about_x(90) @ Quaternion((0.0, 1.0, 0.0), -side * math.radians(WING_SWEEP))
    moves(wing.build(), (0.5, 1.0), mirrored(WING_UP, side), sweep)

# --------------------------------------------------------------------------------------------------
# The arms. As the jet they lie side by side between the nacelles: the upper arm forward from the
# shoulder to the elbow, and from there the forearm, a gauntlet with a cannon out of its front.
# --------------------------------------------------------------------------------------------------
for side, label in ((-1, "L"), (1, "R")):
    elbow, elbow_up = mirrored(ELBOW, side), mirrored(ELBOW_UP, side)
    inside = -side * INSIDE
    arm = Part(f"arm_{label}", location=blender((elbow[0] + inside, elbow[1], elbow[2] + UPPER)))
    arm.cylinder((0, 0, 0), 0.42, 0.9, METAL, axis="X", segments=10)  # shoulder
    arm.loft([(0.2, 0.0, 0.0, 0.36, 0.36), (1.1, 0.0, 0.0, 0.4, 0.38), (1.95, 0.0, 0.0, 0.34, 0.34)], PAINT, segments=8, power=4.0)
    # The pauldron: a broad angular cap over the shoulder, its point out over the upper arm.
    arm.prism([(-0.6, -0.42), (-0.95, 0.05), (-0.6, 0.46), (0.75, 0.46), (1.15, 0.05), (0.8, -0.42)], -0.6, 0.6, PAINT)
    arm.prism([(-0.5, 0.44), (-0.75, 0.2), (-1.3, 0.3), (-0.6, 0.6), (0.5, 0.56)], side * 0.1 - 0.42, side * 0.1 + 0.42, TRIM)  # the plate raked up off its top
    arm.box((side * 0.6, 0.1, 0.02), (0.08, 1.2, 0.56), TRIM)
    arm.box((side * 0.62, 0.1, 0.02), (0.08, 0.6, 0.3), DARK)
    arm.box((0.0, 1.3, 0.37), (0.44, 0.8, 0.08), STEEL)
    moves(arm.build(), (0.3, 0.75), (elbow_up[0] + inside, elbow_up[1] + UPPER, elbow_up[2]), about_x(-90))

    # The forearm, heavier than the upper arm, with the hand at its end and the cannon along its outside.
    pod = Part(f"pod_{label}", location=blender(elbow))
    pod.cylinder((inside, 0, 0), 0.4, 0.84, METAL, axis="X", segments=10)  # elbow
    pod.loft([(0.05, inside, 0.0, 0.38, 0.36), (0.5, inside, 0.0, 0.45, 0.42), (1.5, inside, 0.0, 0.47, 0.44), (1.85, inside, 0.0, 0.36, 0.34)], PAINT, segments=10, power=4.0)
    pod.box((inside, 1.0, 0.42), (0.6, 1.1, 0.1), TRIM)
    pod.box((inside, 1.0, 0.46), (0.3, 0.7, 0.06), DARK)
    pod.box((inside - side * 0.45, 1.0, 0.0), (0.08, 0.9, 0.4), STEEL)
    pod.taper(-0.1, -0.9, (0.36, 0.5), (0.06, 0.1), TRIM, x=inside, z=0.1, z1=0.26)  # a spur off the elbow
    pod.cylinder((inside, 1.93, 0.0), 0.24, 0.16, METAL, axis="Y", segments=8)  # wrist
    pod.box((inside, 2.2, 0.02), (0.56, 0.4, 0.6), STEEL)  # the hand: its palm,
    for k in range(4):
        pod.box((inside, 2.5, 0.25 - k * 0.155), (0.52, 0.26, 0.13), METAL)  # four fingers closed over it,
    pod.box((inside + side * 0.2, 2.63, 0.02), (0.24, 0.1, 0.56), METAL)
    pod.box((inside - side * 0.33, 2.38, 0.2), (0.14, 0.4, 0.2), METAL)  # and a thumb
    pod.cylinder((0.0, 0.9, 0.0), 0.17, 1.5, METAL, axis="Y", segments=8)  # the cannon's housing
    pod.cylinder((0.0, 2.0, 0.0), 0.1, 0.9, STEEL, axis="Y", segments=8)  # its barrel
    pod.cylinder((0.0, GUN - 0.12, 0.0), 0.15, 0.24, DARK, axis="Y", segments=8)  # muzzle
    moves(pod.build(), (0.3, 0.75), elbow_up, pitch=True)

# --------------------------------------------------------------------------------------------------
# The nacelles, which are the robot's legs: a thigh with the intake ahead of its hip, a shin with a
# tailplane out of its side, and the nozzle, which is its foot
# --------------------------------------------------------------------------------------------------
legs = {}
for side, label in ((-1, "L"), (1, "R")):
    hip = blender(mirrored(HIP, side))
    thigh = Part(f"thigh_{label}", location=hip)
    thigh.cylinder((0, 0, 0), 0.5, 1.1, METAL, axis="X", segments=10)  # hip
    thigh.loft([(0.9, 0.0, 0.0, 0.5, 0.34), (0.45, 0.0, 0.0, 0.58, 0.56), (0.0, 0.0, 0.0, 0.6, 0.6), (-1.2, 0.0, 0.0, 0.57, 0.58), (-2.2, 0.0, 0.0, 0.5, 0.52)], PAINT, segments=12, power=4.0)
    thigh.box((0.0, 0.9, 0.0), (0.84, 0.06, 0.52), DARK)  # the intake's mouth
    thigh.box((side * 0.58, -0.95, 0.0), (0.08, 1.3, 0.5), TRIM)
    thigh.box((0.0, -1.05, -0.57), (0.7, 1.5, 0.1), STEEL)  # the plate down its front
    thigh.box((0.0, -1.05, -0.6), (0.3, 1.0, 0.08), DARK)
    thigh.box((0.0, 0.5, 0.5), (0.7, 0.5, 0.12), TRIM)
    thigh_obj = folds(thigh.build(), (0.0, 0.55))

    shin = Part(f"shin_{label}", location=hip + Vector((0.0, -THIGH, 0.0)))
    shin.cylinder((0, 0, 0), 0.48, 1.0, METAL, axis="X", segments=10)  # knee
    shin.prism([(0.6, -0.45), (0.0, -0.74), (-0.65, -0.64), (-0.5, -0.45)], -0.42, 0.42, TRIM)  # knee cap
    shin.loft([(-0.3, 0.0, 0.0, 0.5, 0.5), (-1.2, 0.0, 0.0, 0.7, 0.72), (-2.55, 0.0, 0.0, 0.78, 0.8), (-3.15, 0.0, 0.0, 0.72, 0.74)], PAINT, segments=12, power=4.0)
    shin.box((0.0, -1.95, -0.76), (0.8, 2.0, 0.1), STEEL)  # greave
    shin.box((0.0, -1.95, -0.79), (0.36, 1.4, 0.08), DARK)
    shin.box((side * 0.76, -2.0, 0.0), (0.08, 1.6, 0.7), TRIM)
    shin.box((0.0, -2.0, 0.78), (0.7, 1.6, 0.1), DARK)  # calf
    shin.slab([(side * 0.6, -1.6), (side * 2.1, -2.9), (side * 2.1, -3.35), (side * 0.6, -3.2)], 0.0, 0.1, PAINT)  # tailplane
    shin.slab([(side * 1.7, -2.57), (side * 2.12, -2.9), (side * 2.12, -3.37), (side * 1.7, -3.32)], -0.01, 0.11, TRIM)
    shin_obj = folds(shin.build(), (0.0, 0.55))

    foot = Part(f"foot_{label}", location=hip + Vector((0.0, -THIGH - SHIN, 0.0)))
    foot.cylinder((0, 0, 0), 0.46, 1.1, METAL, axis="X", segments=10)  # ankle
    foot.loft([(-0.15, 0.0, 0.0, 0.66, 0.66), (-PAD, 0.0, -0.03, 0.8, 0.8)], PAINT, segments=12, power=4.0)
    foot.box((0.0, -PAD, -0.03), (1.3, 0.04, 1.3), DARK)  # the nozzle
    foot.box((0.0, -PAD - 0.015, -0.03), (0.7, 0.03, 0.7), LAMP)
    foot.taper(-0.3, -PAD + 0.02, (0.9, 0.3), (1.1, 0.4), METAL, z=0.72, z1=0.9)  # heel
    foot.taper(-0.35, -PAD + 0.02, (1.2, 0.12), (1.5, 0.1), TRIM, z=-0.66, z1=-0.8)  # toe cap
    foot_obj = folds(foot.build(), (0.0, 0.55))

    objects += [thigh_obj, shin_obj, foot_obj]
    legs[side] = (thigh_obj, shin_obj, foot_obj)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
print("tris:", sum(len(p.vertices) - 2 for o in objects for p in o.data.polygons))
print("wrote", OUT)


# --------------------------------------------------------------------------------------------------
# Preview renders (optional): the jet as built, then the robot, posed as the game poses it
# --------------------------------------------------------------------------------------------------
def along(direction):
    """A leg bone's turn in the game's frame: its own +Z (the way it reaches as the jet) laid along
    `direction`, with its X kept as near the hull's as it can be. As `client_core::fold`."""
    z = Vector(direction).normalized()
    x = (Vector((1.0, 0.0, 0.0)) - z * z.x).normalized()
    y = z.cross(x)
    return Matrix((x, y, z)).transposed()


def bend(root, target, a, b, pole):
    """Two-bone IK, as `shared::vehicles::titan::bend`: where the joint is."""
    line = target - root
    reach = max(abs(a - b) + 0.01, min(a + b - 0.01, line.length))
    line.normalize()
    foot = (a * a - b * b + reach * reach) / (2.0 * reach)
    off = math.sqrt(max(a * a - foot * foot, 0.0))
    side = (pole - line * pole.dot(line)).normalized()
    return root + line * foot + side * off, root + line * reach


def place(obj, at, turn):
    """Puts `obj` where the game's frame has it at `at`, turned by the game-frame rotation `turn`."""
    obj.matrix_world = Matrix.Translation(blender(at)) @ (TO_BLENDER @ turn @ TO_BLENDER.transposed()).to_4x4()


def stand():
    for obj, (at, turn) in robot.items():
        place(obj, at, turn.to_matrix())
    for side, (thigh_obj, shin_obj, foot_obj) in legs.items():
        hip = Vector(mirrored(HIP_UP, side))
        ankle = Vector((hip.x, -STAND + PAD, 0.0))
        knee, ankle = bend(hip, ankle, THIGH, SHIN, Vector((0.0, 0.0, -1.0)))
        place(thigh_obj, hip, along(knee - hip))
        place(shin_obj, knee, along(ankle - knee))
        place(foot_obj, ankle, along((0.0, -1.0, 0.0)))


def preview(directory):
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.render.resolution_x, scene.render.resolution_y = 1000, 800
    cam_data = bpy.data.cameras.new("cam")
    cam_data.clip_end = 300.0
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam

    def shoot(prefix, middle, scale):
        views = {
            "side": ("ORTHO", Vector((40, 0, 0)), scale),
            "front": ("ORTHO", Vector((0, 40, 0)), scale),
            "top": ("ORTHO", Vector((0, 0.01, 40)), scale),
            "three": ("PERSP", Vector((14, 18, 6)), 0),
            "low": ("PERSP", Vector((-9, 20, -1)), 0),
            "rear": ("PERSP", Vector((-14, -19, 8)), 0),
        }
        for name, (kind, offset, size) in views.items():
            cam_data.type = kind
            if kind == "ORTHO":
                cam_data.ortho_scale = size
            cam.location = middle + offset
            cam.rotation_euler = (-offset).to_track_quat("-Z", "Y").to_euler()
            scene.render.filepath = os.path.join(directory, f"{prefix}_{name}.png")
            bpy.ops.render.render(write_still=True)

    shoot("jet", Vector((0, 0, 0)), 17.0)
    stand()
    shoot("robot", Vector((0, 0, -0.8)), 17.0)


if PREVIEW:
    preview(PREVIEW)
