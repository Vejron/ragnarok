"""
Builds the Skua (a jet that folds into a man-shaped walking robot) and exports it to
client/public/models/skua.glb, the one model both of its kinds (KIND_SKUA, KIND_SKUA_ROBOT) are drawn from.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_skua.py -- \
        [--out client/public/models/skua.glb] [--preview DIR] [--check POSES]

Everything is procedural and flat-shaded. The model is built as the jet: a long chined nose with the
canopy, a broad flat back behind it carrying two swept-back wings, a tail deck with two canted
fins, and under them two engine nacelles side by side, intake to nozzle, with the arms stowed between
them. The robot is the same parts moved: the nose stands on its tip as the chest, canopy forward, the
back stands up behind it, the head (a hump behind the canopy as the jet) sits on top, the nacelles
hang down as its legs, the arms come out to its shoulders, the wings fold up its back, their tips
raised behind its shoulders, and the tail deck stands off it as a pack. Each
part's way from one to the other is chosen here so that it goes round the others (the fold's timing).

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
    part of the fold, 0..1, a node moves during. `fold_keys` is its way through it: KEYS poses (x, y, z
    and a quaternion x, y, z, w) evenly spaced over that part, the first as it is built and the last as
    the robot, eased here. `fold_upper` marks what turns with the robot's body as it aims, and
    `fold_pitch` what tips with its guns. The legs carry only the window: the game bends them.
  * `--check FILE` poses the model as the game drew it (the poses `SKUA_POSES=FILE cargo test -p
    client-core -- writes_the_skua_poses` writes, through a fold and a run) and prints every two parts
    that pass through one another more than they do as built; with `--preview DIR` it renders frames.
  * Materials: the parts are built in `paint` (the grey armour), `trim` (the red), `dark`, `metal`,
    `steel` and `vent` (a slatted grille), and all of them are baked into one picture, the material
    `armour`, worn and marked (`skin.py`). `glass` keeps its colour, and `lamp` (the visor, the
    nozzles) is unlit. `--skin N` bakes the picture N texels square (2048).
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
import skin
from common import MATERIALS, arg, export, material

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/skua.glb")))
PREVIEW = arg("--preview")
CHECK = arg("--check")  # a file of poses `client_core::fold` drew the Skua in (its `SKUA_POSES` test)

# --------------------------------------------------------------------------------------------------
# Dimensions (metres), in the game's frame. Keep in step with SKUA_* in crates/shared/src/vehicles/skua.rs.
# --------------------------------------------------------------------------------------------------
NOSE_AT = (0.0, 0.0, -2.0)  # the middle of the nose's rear end as the jet
NOSE_UP = (0.0, 3.7, -0.55)  # and as the robot: the top of its chest
NOSE = 5.2  # its length: the jet is 12.5 m from its tip to its nozzles
HEAD_AT = (0.0, 0.1, -1.8)  # as the jet it lies on its back sunk into the back, its crown aft under the spine
HEAD_UP = (0.0, 3.7, -0.4)
BACK_AT = (0.0, 0.2, -2.0)
BACK_UP = (0.0, 3.9, 0.65)
BACK = 3.2  # its length
PACK_AT = (0.0, 0.3, 1.2)
PACK_UP = (0.0, 3.2, 1.05)
PACK_LEAN = 70.0  # how far it stands off the robot's back, degrees
WING_AT = (2.0, 0.3, 0.0)  # the right wing's root
WING_UP = (2.0, 1.9, 1.05)
WING_RISE = 70.0  # as the robot, how far each wing's span is raised from straight out, degrees,
WING_RAKE = 25.0  # and how far it is swung back off the arms
WING_SPAN = 3.0  # root to tip: SKUA_WING_HALF[0] less the root
WING_MID = -0.2  # the middle of its chord at the root, ahead (+) of its root's origin
ELBOW = (1.12, -0.5, 0.6)  # the right forearm's origin as the jet, on its cannon's line; its muzzle is SKUA_GUN_PIVOTS
ELBOW_UP = (2.5, 1.45, 0.0)  # as the robot, SKUA_ARM_X out and SKUA_ARM_DROP below SKUA_ARM_PIVOT
UPPER = 2.2  # shoulder to elbow
INSIDE = 0.5  # how far inside its cannon's line the arm's own middle is
GUN = 2.6  # SKUA_ARM_LENGTH: the forearm's origin to its muzzle
HIP = (1.7, -0.6, -0.8)  # the right hip as the jet, its nacelle against the fuselage
HIP_UP = (1.1, -0.75, 0.0)  # and as the robot: SKUA_HIP
FOOT = 1.9  # SKUA_FOOT_HALF: how far out from the middle its feet stand, wider than its hips
THIGH, SHIN = 2.4, 3.3  # SKUA_THIGH, SKUA_SHIN
PAD = 0.9  # client_core::fold::FOOT_PAD: ankle to sole
RETRACT = 0.5  # client_core::fold::FOOT_RETRACT: how far each nozzle slides up into its shin as the jet
RAKE = 0.45  # how far each intake's mouth leans back, metres per metre down: its top lip is ahead
STAND = 7.0  # for the preview: how far below the hull's middle the robot stands

# --------------------------------------------------------------------------------------------------
# The fold's timing: the part of the fold (0..1) each part moves during, and the stretches of its own
# way (0..1) it does each thing over, so that the parts take turns and go round one another. The hull
# rises on its legs' springs nearly evenly through the fold, from landed to standing.
# --------------------------------------------------------------------------------------------------
# The arms go first. Each drops ARM_DROP out from between the nacelles as soon as the rising hull leaves
# it room, goes out sideways under them and forward to ARM_LOW (x outward, z), ahead of the wing, folds
# its forearm back ELBOW_FOLD degrees beside its upper arm, outside it, climbs to ARM_TOP in front of the
# wing and comes over to its shoulder turning down about it, and last unfolds its elbow.
ARM_WINDOW = (0.0, 1.0)
ARM_DROP = 1.5
ARM_LOW = (3.2, -2.5)
ARM_TOP = 4.6
ELBOW_FOLD = 165.0
ARM_PHASES = {"drop": (0.0, 0.2), "out": (0.17, 0.32), "forward": (0.28, 0.45), "fold": (0.4, 0.55), "climb": (0.5, 0.85), "turn": (0.7, 0.9), "unfold": (0.85, 1.0)}
# Then the legs swing down under the body (client_core::fold bends them), once the arms are out from
# between them.
LEG_WINDOW = (0.35, 0.75)
# The chest, head, back and pack stand up together. The back first slides aft off the head lying under
# its spine and lifts; the chest lifts and stands on its tip, the head riding it.
NOSE_WINDOW = (0.3, 0.9)
LIFT, TILT = (0.15, 0.7), (0.3, 0.85)
BACK_SLIDE, BACK_LIFT = (0.0, 0.4), (0.2, 0.7)
# The wings stand early, before the arms come over the top.
WING_WINDOW = (0.3, 1.0)
WING_LIFT, WING_TILT = (0.08, 0.55), (0.15, 0.65)

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

MATERIALS[:] = [
    material("paint", (0.27, 0.3, 0.35)),
    material("trim", (0.75, 0.1, 0.07)),
    material("dark", (0.06, 0.06, 0.07)),
    material("metal", (0.16, 0.17, 0.19)),
    material("steel", (0.62, 0.64, 0.67)),
    material("glass", (0.35, 0.2, 0.04)),
    material("lamp", (1.0, 0.25, 0.08)),
    material("vent", (0.07, 0.07, 0.08)),
]
PAINT, TRIM, DARK, METAL, STEEL, GLASS, LAMP, VENT = range(8)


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


KEYS = 49  # how many poses each part's way through the fold is written as, evenly spaced over its window


def ease(s):
    """Smoothstep: a part setting off and coming to rest."""
    s = min(max(s, 0.0), 1.0)
    return s * s * (3.0 - 2.0 * s)


def phase(s, start, end):
    """How far through the stretch from `start` to `end` of a part's way `s` is, eased, 0..1."""
    return ease((s - start) / (end - start))


def straight(rest, up, turn=None, rise=(0.0, 1.0), tilt=(0.0, 1.0)):
    """The way of a part that goes straight from where it is built (`rest`, unturned) to where it is as
    the robot, turning as it goes: (place, turn) in the game's frame, `s` (0..1) of the way. It moves
    over the stretch `rise` of its way and turns over `tilt`: a broad part lifts clear before it turns."""
    turn = turn or Quaternion()
    return lambda s: (Vector(rest).lerp(Vector(up), phase(s, *rise)), Quaternion().slerp(turn, phase(s, *tilt)))


def hung(parent, joint, bend):
    """The way of a part hung from another at `joint` (in the parent's frame as the model is built),
    turned there by `bend(s)` against it: it stays on its joint whatever way the parent goes."""

    def way(s):
        at, turn = parent(s)
        return at + turn @ Vector(joint), turn @ bend(s)

    return way


def folds(obj, window, way=None, upper=False, pitch=False):
    """Writes a node's part in the fold: its window, and its way through it as KEYS poses in the game's
    frame, the first as it is built and the last as the robot."""
    obj["fold_from"], obj["fold_to"] = float(window[0]), float(window[1])
    if way is not None:
        keys = []
        for k in range(KEYS):
            at, turn = way(k / (KEYS - 1))
            # Each turn on the same side as the one before, so the clients go the short way between them.
            if keys and sum(a * b for a, b in zip(keys[-4:], (turn.x, turn.y, turn.z, turn.w))) < 0.0:
                turn = -turn
            keys += [float(at.x), float(at.y), float(at.z), float(turn.x), float(turn.y), float(turn.z), float(turn.w)]
        obj["fold_keys"] = keys
    for name, on in (("fold_upper", upper), ("fold_pitch", pitch)):
        if on:
            obj[name] = 1.0
    return obj


objects = []
robot = {}  # each folding object's pose as the robot, in the game's frame: (position, quaternion)


def moves(obj, window, way, **marks):
    robot[obj] = way(1.0)
    objects.append(folds(obj, window, way, upper=True, **marks))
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
# The canopy: a low bubble, seen through, with two frame bows over it and the seat inside.
nose.loft([(1.5, 0.0, 0.56, 0.14, 0.06), (2.0, 0.0, 0.62, 0.36, 0.26), (2.8, 0.0, 0.56, 0.38, 0.3), (3.5, 0.0, 0.42, 0.3, 0.24), (4.1, 0.0, 0.2, 0.1, 0.06)], GLASS, segments=12, power=2.2, smooth=True)
for y, cz, rx, rz in ((2.95, 0.53, 0.39, 0.31), (3.45, 0.43, 0.33, 0.27)):
    nose.loft([(y - 0.03, 0.0, cz, rx, rz), (y + 0.03, 0.0, cz, rx, rz)], METAL, segments=12, power=2.2, smooth=True)
nose.box((0.0, 2.2, 0.58), (0.34, 0.1, 0.34), DARK)  # the seat's back
nose.box((0.0, 2.2, 0.77), (0.2, 0.1, 0.08), DARK)  # its headrest
nose.loft([(1.45, 0.0, 0.5, 0.46, 0.26), (2.8, 0.0, 0.42, 0.5, 0.26), (4.1, 0.0, 0.12, 0.28, 0.14)], DARK, segments=10, power=2.2)  # the canopy's sill
nose.loft([(0.0, 0.0, 0.62, 0.5, 0.36), (0.8, 0.0, 0.66, 0.46, 0.34), (1.5, 0.0, 0.6, 0.3, 0.2)], TRIM, segments=8, power=3.0)  # the collar under the robot's chin
chine = [(1.3, 0.0), (1.45, 0.5), (1.45, 1.1), (0.9, 3.2), (0.25, 4.7)]
nose.slab(chine + [(-x, y) for x, y in reversed(chine)], -0.1, -0.02, METAL)
for side in (-1, 1):
    nose.box((side * 0.86, 0.75, 0.64), (0.56, 1.1, 0.22), TRIM)  # the plates on its chest
    nose.box((side * 0.86, 0.75, 0.72), (0.36, 0.7, 0.1), VENT)
    nose.box((side * 0.72, 1.75, 0.5), (0.3, 0.5, 0.2), STEEL)
    nose.box((side * 1.26, 0.6, 0.1), (0.12, 1.04, 0.64), TRIM)  # a gill in each flank, framed red
    nose.box((side * 1.28, 0.6, 0.1), (0.14, 0.9, 0.5), VENT)  # a gill in each flank
    nose.box((side * 0.62, 3.0, -0.2), (0.08, 0.7, 0.34), TRIM)
chest = straight(NOSE_AT, NOSE_UP, about_x(-90), LIFT, TILT)
moves(nose.build(), NOSE_WINDOW, chest)

# The head: a narrow helmet with a slit visor in a V, a ridge over its crown and a blade swept back
# from each temple. As the jet it lies on its back sunk into the back, under the spine, and it tips up
# out of it about its neck as the robot stands.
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
head_obj = head.build()
# It rides up on the chest, sliding from where it lies against the chest's rear end as the jet to the
# top of it.
on_chest = [Vector(HEAD_AT) - Vector(NOSE_AT), about_x(90) @ (Vector(HEAD_UP) - Vector(NOSE_UP))]
moves(head_obj, NOSE_WINDOW, lambda s: (chest(s)[0] + chest(s)[1] @ on_chest[0].lerp(on_chest[1], ease(s)), chest(s)[1]))

# --------------------------------------------------------------------------------------------------
# The back: the flat fuselage behind the nose, wide over the nacelles, with the jet's spine along it.
# It stands up behind the chest, its front edge at the robot's shoulders.
# --------------------------------------------------------------------------------------------------
back = Part("back", location=blender(BACK_AT))
plan = [(1.45, 0.0), (2.5, -0.9), (2.5, -2.4), (1.5, -BACK)]
back.slab(plan + [(-x, y) for x, y in reversed(plan)], -0.3, 0.35, PAINT)
# The spine runs on from the red collar behind the canopy, its front the collar's last section, over
# the head lying in it.
back.loft([(0.0, 0.0, 0.42, 0.5, 0.36), (-1.3, 0.0, 0.33, 0.46, 0.3), (-2.4, 0.0, 0.33, 0.4, 0.26), (-BACK, 0.0, 0.33, 0.36, 0.22)], METAL, segments=8, power=3.0)
for side in (-1, 1):
    back.box((side * 1.0, 0.1, 0.05), (0.7, 0.5, 0.5), PAINT)  # a missile box on each shoulder, its top a vent framed red
    back.box((side * 1.0, 0.1, 0.31), (0.74, 0.54, 0.04), TRIM)
    back.box((side * 1.0, 0.1, 0.33), (0.5, 0.32, 0.03), VENT)
    back.box((side * 1.0, 0.36, 0.05), (0.5, 0.04, 0.34), TRIM)
    back.box((side * 1.75, -0.35, -0.05), (0.8, 0.6, 0.5), PAINT)  # shoulder yoke
    back.slab([(side * 1.0, -1.0), (side * 2.35, -1.0), (side * 2.35, -1.3), (side * 1.0, -1.3)], 0.35, 0.37, TRIM)
    back.box((side * 1.3, -1.75, 0.355), (0.56, 0.5, 0.02), METAL)  # a missile tube's door
    back.box((side * 0.95, -2.75, 0.34), (0.5, 0.5, 0.06), VENT)  # vent
    back.slab([(side * 0.7, -0.4), (side * 1.6, -0.4), (side * 2.3, -1.0), (side * 2.3, -2.4), (side * 0.7, -2.9)], -0.33, -0.3, METAL)  # its underside
back.box((0.0, -1.2, -0.47), (1.42, 2.3, 0.36), METAL)  # the belly between them, over the head lying in the back
# It slides aft off the head lying under its spine first, then lifts and stands.
aft_by, up_by = Vector((0.0, 0.0, BACK_UP[2] - BACK_AT[2])), Vector((BACK_UP[0] - BACK_AT[0], BACK_UP[1] - BACK_AT[1], 0.0))
spine = lambda s: (Vector(BACK_AT) + aft_by * phase(s, *BACK_SLIDE) + up_by * phase(s, *BACK_LIFT), Quaternion().slerp(about_x(90), phase(s, *TILT)))
moves(back.build(), NOSE_WINDOW, spine)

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
    pack.box((side * 0.6, -1.4, 0.24), (0.36, 1.2, 0.06), VENT)
# It rides the back, sliding up it from behind its end as the jet to where it stands off it.
on_back = [Vector(PACK_AT) - Vector(BACK_AT), about_x(-90) @ (Vector(PACK_UP) - Vector(BACK_UP))]
lean = about_x(-90) @ about_x(PACK_LEAN)
moves(pack.build(), NOSE_WINDOW, lambda s: (spine(s)[0] + spine(s)[1] @ on_back[0].lerp(on_back[1], ease(s)), spine(s)[1] @ Quaternion().slerp(lean, ease(s))))

# --------------------------------------------------------------------------------------------------
# The wings, swept back. Each is swung about its root to stand up the robot's back, its leading edge
# down and its tip raised behind its shoulder.
# --------------------------------------------------------------------------------------------------
def aft(outline):
    """A wing's outline drawn tip forward, turned end for end about the middle of its chord."""
    return [(x, 2.0 * WING_MID - y) for x, y in outline]


for side, label in ((-1, "L"), (1, "R")):
    wing = Part(f"wing_{label}", location=blender(mirrored(WING_AT, side)))
    s = side
    wing.slab(aft([(0.0, 0.4), (s * WING_SPAN, 1.5), (s * WING_SPAN, 0.7), (s * 1.2, -1.5), (0.0, -1.9)]), -0.08, 0.06, PAINT)
    wing.slab(aft([(s * 2.4, 1.28), (s * (WING_SPAN + 0.02), 1.52), (s * (WING_SPAN + 0.02), 0.68), (s * 2.4, 0.06)]), -0.09, 0.07, TRIM)  # tip
    wing.slab([(s * 0.9, -1.13), (s * 2.3, -1.64), (s * 2.3, -1.3), (s * 0.9, -0.82)], -0.1, 0.08, DARK)  # flap, on its trailing edge
    wing.slab(aft([(s * 0.5, 0.5), (s * 1.6, 0.86), (s * 1.6, 0.6), (s * 0.5, 0.2)]), 0.06, 0.075, STEEL)  # a flash at its root
    # In the game's frame: stood up facing aft, its leading edge up, then its span raised up and out
    # and swung back off the arms.
    sweep = Quaternion((0.0, 1.0, 0.0), -side * math.radians(WING_RAKE)) @ Quaternion((0.0, 0.0, 1.0), side * math.radians(WING_RISE)) @ about_x(90)
    moves(wing.build(), WING_WINDOW, straight(mirrored(WING_AT, side), mirrored(WING_UP, side), sweep, WING_LIFT, WING_TILT))

# --------------------------------------------------------------------------------------------------
# The arms. As the jet they lie side by side between the nacelles: the upper arm forward from the
# shoulder to the elbow, and from there the forearm, a gauntlet with a cannon out of its front. Each
# goes its own way round the body to its shoulder (`reach`), its forearm folded back beside it on the
# way (`elbow_bend`) and hung from its elbow all the way.
# --------------------------------------------------------------------------------------------------
def bezier(points, t):
    """The point `t` of the way along the curve the control `points` make."""
    while len(points) > 1:
        points = [a.lerp(b, t) for a, b in zip(points, points[1:])]
    return points[0]


def reach(side, shoulder, shoulder_up):
    """The way an upper arm goes from lying forward under the jet to hanging from the robot's shoulder
    (ARM_PHASES): down out from between the nacelles, out and forward under the wing, up in front of
    it, and over to the shoulder, turning down about it."""
    dropped = shoulder + Vector((0.0, -ARM_DROP, 0.0))
    out = Vector((side * ARM_LOW[0], dropped.y, shoulder.z))
    low = Vector((side * ARM_LOW[0], dropped.y, ARM_LOW[1]))
    steps = [(dropped - shoulder, "drop"), (out - dropped, "out"), (low - out, "forward")]
    climb = [low, Vector((low.x, ARM_TOP, low.z)), Vector((low.x, ARM_TOP, shoulder_up.z)), shoulder_up]

    def at(s):
        place = shoulder + sum((step * phase(s, *ARM_PHASES[name]) for step, name in steps), Vector())
        return place + bezier(climb, phase(s, *ARM_PHASES["climb"])) - low

    return lambda s: (at(s), Quaternion().slerp(about_x(-90), phase(s, *ARM_PHASES["turn"])))


def elbow_bend(side, s):
    """How a forearm is turned against its upper arm: folded back beside it, outside, for the climb,
    and bent forward at the elbow as the robot holds it."""
    folded = Quaternion((0.0, 1.0, 0.0), -side * math.radians(ELBOW_FOLD))
    if s < ARM_PHASES["unfold"][0]:
        return Quaternion().slerp(folded, phase(s, *ARM_PHASES["fold"]))
    return folded.slerp(about_x(90), phase(s, *ARM_PHASES["unfold"]))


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
    arm.box((side * 0.62, 0.1, 0.02), (0.08, 0.6, 0.3), VENT)
    arm.box((0.0, 1.3, 0.37), (0.44, 0.8, 0.08), STEEL)
    shoulder, shoulder_up = Vector((elbow[0] + inside, elbow[1], elbow[2] + UPPER)), Vector((elbow_up[0] + inside, elbow_up[1] + UPPER, elbow_up[2]))
    arm_way = reach(side, shoulder, shoulder_up)
    moves(arm.build(), ARM_WINDOW, arm_way)

    # The forearm, heavier than the upper arm, with the hand at its end and the cannon along its outside.
    pod = Part(f"pod_{label}", location=blender(elbow))
    pod.cylinder((inside, 0, 0), 0.4, 0.84, METAL, axis="X", segments=10)  # elbow
    pod.loft([(0.05, inside, 0.0, 0.38, 0.36), (0.5, inside, 0.0, 0.45, 0.42), (1.5, inside, 0.0, 0.47, 0.44), (1.85, inside, 0.0, 0.36, 0.34)], PAINT, segments=10, power=4.0)
    pod.box((inside, 1.0, 0.42), (0.6, 1.1, 0.1), TRIM)
    pod.box((inside, 1.0, 0.46), (0.3, 0.7, 0.06), VENT)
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
    moves(pod.build(), ARM_WINDOW, hung(arm_way, (-inside, 0.0, -UPPER), lambda s, side=side: elbow_bend(side, s)), pitch=True)

# --------------------------------------------------------------------------------------------------
# The nacelles, which are the robot's legs: a thigh with the intake ahead of its hip, a shin with a
# tailplane out of its side, and the nozzle, which is its foot
# --------------------------------------------------------------------------------------------------
CUT = -(SHIN - RETRACT) - 0.15  # where the shin's skin ends and the nozzle's begins, from the knee


def rake(part, start, end, slope):
    """Leans a part's front back from the top: each point ahead of `start` (metres along Y) moves
    forward by `slope` times its height, fully from `end` on, so its skin bends into the slant."""
    for vert in part.bm.verts:
        if vert.co.y > start:
            vert.co.y += min((vert.co.y - start) / (end - start), 1.0) * slope * vert.co.z


legs = {}
for side, label in ((-1, "L"), (1, "R")):
    hip = blender(mirrored(HIP, side))
    thigh = Part(f"thigh_{label}", location=hip)
    thigh.cylinder((0, 0, 0), 0.5, 1.1, METAL, axis="X", segments=10)  # hip
    # Its intake reaches forward beside the nose, a red lip round a dark mouth.
    thigh.loft([(1.22, 0.0, 0.0, 0.5, 0.4), (0.8, 0.0, 0.0, 0.58, 0.56), (0.0, 0.0, 0.0, 0.6, 0.6), (-1.2, 0.0, 0.0, 0.57, 0.58), (-2.45, 0.0, 0.0, 0.52, 0.54)], PAINT, segments=12, power=4.0)
    thigh.loft([(1.2, 0.0, 0.0, 0.55, 0.45), (1.36, 0.0, 0.0, 0.55, 0.45)], TRIM, segments=12, power=4.0)
    thigh.loft([(1.355, 0.0, 0.0, 0.43, 0.33), (1.375, 0.0, 0.0, 0.43, 0.33)], DARK, segments=12, power=4.0)  # its mouth
    rake(thigh, 0.8, 1.2, RAKE)
    thigh.box((side * 0.58, -0.95, 0.0), (0.08, 1.3, 0.5), TRIM)
    thigh.box((0.0, -1.05, -0.57), (0.7, 1.5, 0.1), STEEL)  # the plate down its front
    thigh.box((0.0, -1.05, -0.6), (0.3, 1.0, 0.08), VENT)
    thigh.box((0.0, 0.5, 0.5), (0.7, 0.5, 0.12), TRIM)
    thigh_obj = folds(thigh.build(), LEG_WINDOW)

    shin = Part(f"shin_{label}", location=hip + Vector((0.0, -THIGH, 0.0)))
    shin.cylinder((0, 0, 0), 0.48, 1.0, METAL, axis="X", segments=10)  # knee
    shin.prism([(0.6, -0.45), (0.0, -0.74), (-0.65, -0.64), (-0.5, -0.45)], -0.42, 0.42, TRIM)  # knee cap
    # Its skin ends where the nozzle's begins as the jet, as if the nacelle were one solid cut in two.
    shin.loft([(-0.1, 0.0, 0.0, 0.5, 0.5), (-1.2, 0.0, 0.0, 0.7, 0.72), (-2.55, 0.0, 0.0, 0.78, 0.8), (CUT, 0.0, 0.0, 0.75, 0.77)], PAINT, segments=12, power=4.0)
    shin.box((0.0, -1.95, -0.76), (0.8, 2.0, 0.1), STEEL)  # greave
    shin.box((0.0, -1.95, -0.79), (0.36, 1.4, 0.08), VENT)
    shin.box((side * 0.76, -2.0, 0.0), (0.08, 1.6, 0.7), TRIM)
    shin.box((0.0, -2.0, 0.78), (0.7, 1.6, 0.1), VENT)  # calf
    shin.slab([(side * 0.6, -1.2), (side * 2.1, -2.5), (side * 2.1, -2.95), (side * 0.6, -2.8)], 0.0, 0.1, PAINT)  # tailplane
    shin.slab([(side * 1.7, -2.17), (side * 2.12, -2.5), (side * 2.12, -2.97), (side * 1.7, -2.92)], -0.01, 0.11, TRIM)
    shin_obj = folds(shin.build(), LEG_WINDOW)

    # As the jet the nozzle is slid RETRACT up into its shin, so its collar (the robot's ankle) is
    # hidden inside the shin and its skin carries the shin's on.
    foot = Part(f"foot_{label}", location=hip + Vector((0.0, -THIGH - SHIN + RETRACT, 0.0)))
    foot.loft([(0.5, 0.0, 0.0, 0.58, 0.58), (-0.2, 0.0, 0.0, 0.58, 0.58)], STEEL, segments=12, power=4.0)  # collar
    foot.loft([(CUT + SHIN - RETRACT, 0.0, 0.0, 0.74, 0.76), (-PAD, 0.0, -0.03, 0.8, 0.8)], PAINT, segments=12, power=4.0)
    foot.box((0.0, -PAD, -0.03), (1.3, 0.04, 1.3), DARK)  # the nozzle
    foot.box((0.0, -PAD - 0.015, -0.03), (0.7, 0.03, 0.7), LAMP)
    foot.taper(-0.3, -PAD + 0.02, (0.9, 0.3), (1.1, 0.4), PAINT, z=0.72, z1=0.9)  # heel
    foot.taper(-0.35, -PAD + 0.02, (1.2, 0.12), (1.5, 0.1), TRIM, z=-0.66, z1=-0.8)  # toe cap
    foot_obj = folds(foot.build(), LEG_WINDOW)

    objects += [thigh_obj, shin_obj, foot_obj]
    legs[side] = (thigh_obj, shin_obj, foot_obj)

# --------------------------------------------------------------------------------------------------
# The skin: one picture the parts are painted from, grey armour worn at its edges, red trim, slatted
# vents and a few markings, baked from each material's colour (`skin`). Glass and lamps keep their own.
# --------------------------------------------------------------------------------------------------
WORN = (0.42, 0.43, 0.45)  # bare metal where the paint is rubbed off, linear
FINISHES = {
    MATERIALS[PAINT]: ((0.17, 0.19, 0.23), skin.PLAIN, WORN),
    MATERIALS[TRIM]: ((0.36, 0.035, 0.03), skin.PLAIN, WORN),
    MATERIALS[DARK]: ((0.02, 0.02, 0.022), skin.PLAIN, (0.08, 0.08, 0.085)),
    MATERIALS[METAL]: ((0.06, 0.065, 0.072), skin.PLAIN, (0.2, 0.2, 0.21)),
    MATERIALS[STEEL]: ((0.3, 0.32, 0.35), skin.PLAIN, (0.55, 0.56, 0.58)),
    MATERIALS[VENT]: ((0.07, 0.07, 0.08), skin.VENT, (0.15, 0.15, 0.16)),
}
SKIN = int(arg("--skin", "2048"))  # the picture's side, texels
YELLOW = (0.86, 0.66, 0.14)  # the markings, sRGB
PALE = (0.82, 0.82, 0.78)
RED = (0.72, 0.16, 0.13)

skin.unwrap(objects, [MATERIALS.index(m) for m in FINISHES])
picture = skin.Picture(skin.bake(objects, FINISHES, SKIN))
part = bpy.data.objects.__getitem__
for side, label in ((-1, "L"), (1, "R")):
    # Each part's own frame is Blender's as the jet: its markings read upright on the robot.
    shin_up, chest_up = (0.0, 1.0, 0.0), (0.0, -1.0, 0.0)
    picture.stamp(part(f"shin_{label}"), (0.0, 0.3, -1.5), (0.0, 0.0, 1.0), shin_up, (0.7, 0.1), skin.hazard())
    picture.stamp(part(f"thigh_{label}"), (side * 1.5, 0.75, 0.0), (-side, 0.0, 0.0), (0.0, 0.0, 1.0), (0.6, 0.12), skin.words("INTAKE", RED))
    picture.stamp(part("nose"), (side * 0.86, 0.3, 2.0), (0.0, 0.0, -1.0), chest_up, (0.5, 0.085), skin.words("CAUTION", YELLOW))
    picture.stamp(part(f"arm_{label}"), (0.0, 1.3, 2.0), (0.0, 0.0, -1.0), chest_up, (0.4, 0.07), skin.words("CAUTION", YELLOW))
    picture.stamp(part(f"pod_{label}"), (-side * INSIDE, 0.25, 2.0), (0.0, 0.0, -1.0), chest_up, (0.4, 0.07), skin.words("CAUTION", YELLOW))
    picture.stamp(part(f"wing_{label}"), (side * 2.0, 2.0 * WING_MID - 0.3, 1.0), (0.0, 0.0, -1.0), (0.0, 1.0, 0.0), (0.5, 0.32), skin.words("07", PALE))
picture.write()
skin.dress(objects, FINISHES, picture.image)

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
        ankle = Vector((side * FOOT, -STAND + PAD, 0.0))
        knee, ankle = bend(hip, ankle, THIGH, SHIN, Vector((0.0, 0.0, -1.0)))
        place(thigh_obj, hip, along(knee - hip))
        place(shin_obj, knee, along(ankle - knee))
        place(foot_obj, ankle, along((0.0, -1.0, 0.0)))


def preview(directory):
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "TEXTURE"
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
            "game": ("PERSP", Vector((-13, 15, 4.5)), 0),
            "back": ("PERSP", Vector((-7, -17, 2.5)), 0),
            "intake": ("PERSP", Vector((-9, 9, 0.5)), 0),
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


# --------------------------------------------------------------------------------------------------
# The fold checked (optional): the model posed as the game drew it, frame by frame, and every two parts
# that pass through one another named, but for those joined to each other.
# --------------------------------------------------------------------------------------------------
JOINED = {
    frozenset(pair)
    for label in "LR"
    for pair in ((f"arm_{label}", f"pod_{label}"), (f"thigh_{label}", f"shin_{label}"), (f"shin_{label}", f"foot_{label}"), ("hull", f"thigh_{label}"))
}


def check(path, directory):
    import itertools
    import json

    from mathutils.bvhtree import BVHTree

    with open(path) as file:
        poses = json.load(file)
    parts = {obj.name: obj for obj in objects}
    if directory:
        os.makedirs(directory, exist_ok=True)
        scene.render.engine = "BLENDER_WORKBENCH"
        scene.display.shading.light = "STUDIO"
        scene.display.shading.color_type = "TEXTURE"
        scene.render.resolution_x, scene.render.resolution_y = 700, 700
        cam_data = bpy.data.cameras.new("check")
        cam = bpy.data.objects.new("check", cam_data)
        scene.collection.objects.link(cam)
        scene.camera = cam
    def overlaps(frame):
        for name, (x, y, z, qx, qy, qz, qw) in zip(poses["names"], frame["parts"]):
            place(parts[name], (x, y, z), Quaternion((qw, qx, qy, qz)).to_matrix())
        bpy.context.view_layer.update()
        trees, lowest = {}, {}
        for obj in objects:
            points = [obj.matrix_world @ v.co for v in obj.data.vertices]
            trees[obj.name] = BVHTree.FromPolygons(points, [p.vertices[:] for p in obj.data.polygons])
            lowest[obj.name] = min(point.z for point in points)
        counts, where = {}, {}
        for a, b in itertools.combinations(sorted(trees), 2):
            if frozenset((a, b)) not in JOINED:
                pairs = trees[a].overlap(trees[b])
                counts[(a, b)] = len(pairs)
                if pairs:
                    middle = sum((parts[a].matrix_world @ parts[a].data.polygons[i].center for i, _ in pairs), Vector()) / len(pairs)
                    where[(a, b)] = (middle.x, middle.z, -middle.y)  # in the game's frame
        overlaps.where = where
        return counts, lowest

    # What two parts overlap as the model is built, as the jet or standing as the robot, is how they are
    # made to fit together: only more than that is a part passing through another.
    folds = [frame for frame in poses["frames"] if frame["label"].startswith("fold")]
    built = [overlaps(folds[0])[0], overlaps(folds[-1])[0]]
    worst = {}
    for index, frame in enumerate(poses["frames"]):
        counts, lowest = overlaps(frame)
        hits = sorted(((count - max(made[pair] for made in built), *pair) for pair, count in counts.items()), reverse=True)
        hits = [hit for hit in hits if hit[0] > 2]
        for count, a, b in hits:
            if count > worst.get((a, b), (0, ""))[0]:
                worst[(a, b)] = (count, frame["label"])
        under = [f"{name} {frame['ground'] - low:.2f} m" for name, low in lowest.items() if low < frame["ground"] - 0.05]
        print(f"{frame['label']:>10}: " + ", ".join(f"{a}/{b} {n} at ({overlaps.where[(a, b)][0]:.1f}, {overlaps.where[(a, b)][1]:.1f}, {overlaps.where[(a, b)][2]:.1f})" for n, a, b in hits) + (f"  UNDER GROUND: {', '.join(under)}" if under else ""))
        if directory and frame.get("shoot"):
            for view, offset in (("side", Vector((30, 0, 0))), ("three", Vector((16, 16, 7))), ("rear", Vector((-12, -16, 6)))):
                cam_data.type, cam_data.ortho_scale = "ORTHO", 18.0
                middle = Vector((0.0, 0.0, frame["ground"] / 2 + 1.5))
                cam.location = middle + offset
                cam.rotation_euler = (-offset).to_track_quat("-Z", "Y").to_euler()
                scene.render.filepath = os.path.join(directory, f"{index:03}_{view}.png")
                bpy.ops.render.render(write_still=True)
    print("worst of each pair, beyond how they are built:")
    for (a, b), (count, label) in sorted(worst.items(), key=lambda item: -item[1][0]):
        print(f"  {a}/{b}: {count} at {label}")


if PREVIEW and not CHECK:
    preview(PREVIEW)
if CHECK:
    check(CHECK, PREVIEW)
