"""
The game's people: classic crash-test dummies, made here from nothing (docs/PEOPLE.md). A
yellow shell in rigid segments with black joints between them, black-and-yellow targets on the head,
the chest, the hips and the knees, and a blank face, built onto the game's own skeleton with a
person's proportions, so every clip, the ragdoll, the gibs and the IK work on them.

`build(groups)` builds the target armature (the game's bone names, standing in a T-pose with the feet
at the origin, facing -Y) and returns it with one skinned mesh per body. Every segment is bound whole
to one bone, as a dummy's are rigid: a bent knee or elbow is closed by a black joint, and each segment's
end is a round hidden in the one above it at rest.

Every body is the same dummy; what it wears over it says who it is: a soldier's helmet and vest, an
officer's cap and hi-vis vest, a medic's green vest, a civilian's top and now and then a hat.

Lengths are metres in the game's frame: x is the dummy's left, -y its front, z up.

Three materials, as the client tints them: `outfit` (white shades, tinted per person: a civilian's top,
a soldier's patches in the player's colour), `gear` (the final colours) and `skin` (white, tinted the
dummy's yellow, or a zombie's grey-green): the dummy's shell.
"""

import math

import bmesh
import bpy
from mathutils import Vector

from parts import MAT_GEAR, MAT_OUTFIT, MAT_SKIN, Builder, bands, chequered, grey, srgb

#: How tall a dummy stands, metres, to the top of its bare head: the 1.7 m capsule it moves with.
HEIGHT = 1.70
# Joints, metres: the source rig's, on which every clip is posed (`build_character.py`'s dimensions, a
# person 1.75 m tall), scaled to `HEIGHT`, so the clips fit the dummy as they were made.
ANKLE_Z = 0.095
KNEE_Z = 0.465
HIP_Z = 0.875
LEG_X = 0.105
PELVIS_Z = 0.90
SPINE_Z = 0.97
CHEST_Z = 1.145
SHOULDER_Z = 1.36
SHOULDER_X = 0.24
CLAVICLE_X = 0.06
NECK_Z = 1.42
HEAD_Z = 1.475
UPPER_ARM = 0.33
FOREARM = 0.31
WRIST_X = SHOULDER_X + UPPER_ARM + FOREARM

# Each target bone's parent, the game's skeleton: the root, the hips with the legs, and the trunk up
# through the pelvis, spine and chest to the neck and head, the arms off the chest by the clavicles.
PARENT = {
    "root": None,
    "hips": "root",
    "pelvis": "hips",
    "spine": "pelvis",
    "chest": "spine",
    "neck": "chest",
    "head": "neck",
}
for _s in ("L", "R"):
    PARENT.update(
        {
            f"clavicle_{_s}": "chest",
            f"upper_arm_{_s}": f"clavicle_{_s}",
            f"forearm_{_s}": f"upper_arm_{_s}",
            f"hand_{_s}": f"forearm_{_s}",
            f"palm_{_s}": f"hand_{_s}",
            f"fingers_{_s}": f"palm_{_s}",
            f"tips_{_s}": f"fingers_{_s}",
            f"thumb_{_s}": f"hand_{_s}",
            f"thumb2_{_s}": f"thumb_{_s}",
            f"thigh_{_s}": "hips",
            f"shin_{_s}": f"thigh_{_s}",
            f"foot_{_s}": f"shin_{_s}",
        }
    )
# Where each bone's tail goes: towards this child's head, or along a fixed direction (metres) when it
# has none to point at.
TAIL_TO = {"root": (0, 0, 0.15), "hips": "pelvis", "pelvis": "spine", "spine": "chest", "chest": "neck", "neck": "head", "head": (0, 0, 0.22)}
for _s, _x in (("L", 1), ("R", -1)):
    TAIL_TO.update(
        {
            f"clavicle_{_s}": f"upper_arm_{_s}",
            f"upper_arm_{_s}": f"forearm_{_s}",
            f"forearm_{_s}": f"hand_{_s}",
            f"hand_{_s}": f"palm_{_s}",
            f"palm_{_s}": f"fingers_{_s}",
            f"fingers_{_s}": f"tips_{_s}",
            f"tips_{_s}": (_x * 0.03, 0, 0),
            f"thumb_{_s}": f"thumb2_{_s}",
            f"thumb2_{_s}": (_x * 0.03, -0.03, 0),
            f"thigh_{_s}": f"shin_{_s}",
            f"shin_{_s}": f"foot_{_s}",
            f"foot_{_s}": (0, -0.13, 0),
        }
    )
# The side of each bone's suffix: its left is +x.
SIDE = {"L": 1, "R": -1}


def joints():
    """The skeleton's joints, metres. The arms stand out level to the sides in the T-pose the clips are
    moved by, palms down; the legs stand straight."""
    j = {
        "root": (0, 0, 0),
        "hips": (0, 0, HIP_Z),
        "pelvis": (0, 0, PELVIS_Z),
        "spine": (0, 0, SPINE_Z),
        "chest": (0, 0, CHEST_Z),
        "neck": (0, 0, NECK_Z),
        "head": (0, 0, HEAD_Z),
    }
    for side, s in SIDE.items():
        j.update(
            {
                f"clavicle_{side}": (s * CLAVICLE_X, 0, SHOULDER_Z),
                f"upper_arm_{side}": (s * SHOULDER_X, 0, SHOULDER_Z),
                f"forearm_{side}": (s * (SHOULDER_X + UPPER_ARM), 0, SHOULDER_Z),
                f"hand_{side}": (s * WRIST_X, 0, SHOULDER_Z),
                f"palm_{side}": (s * (WRIST_X + 0.065), 0, SHOULDER_Z),
                f"fingers_{side}": (s * (WRIST_X + 0.11), 0, SHOULDER_Z),
                f"tips_{side}": (s * (WRIST_X + 0.135), 0, SHOULDER_Z),
                f"thumb_{side}": (s * (WRIST_X + 0.03), -0.03, SHOULDER_Z),
                f"thumb2_{side}": (s * (WRIST_X + 0.06), -0.055, SHOULDER_Z),
                f"thigh_{side}": (s * LEG_X, 0, HIP_Z),
                f"shin_{side}": (s * LEG_X, 0, KNEE_Z),
                f"foot_{side}": (s * LEG_X, 0, ANKLE_Z),
            }
        )
    return {name: Vector(p) for name, p in j.items()}


def build_armature(joints):
    """The target armature: the game's bone names, heads at `joints` (metres)."""
    data = bpy.data.armatures.new("Armature")
    obj = bpy.data.objects.new("Armature", data)
    bpy.context.scene.collection.objects.link(obj)
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.mode_set(mode="EDIT")
    for name in PARENT:
        eb = data.edit_bones.new(name)
        eb.head = joints[name]
        to = TAIL_TO[name]
        eb.tail = joints[to] if isinstance(to, str) else joints[name] + Vector(to)
        if (eb.tail - eb.head).length < 0.01:
            eb.tail = eb.head + Vector((0, 0, 0.05))
        eb.roll = 0.0
    for name, parent in PARENT.items():
        if parent:
            data.edit_bones[name].parent = data.edit_bones[parent]
            data.edit_bones[name].use_connect = False
    bpy.ops.object.mode_set(mode="OBJECT")
    for pb in obj.pose.bones:
        pb.rotation_mode = "QUATERNION"
    return obj


# --------------------------------------------------------------------------------------------------
# Colours
# --------------------------------------------------------------------------------------------------
#: The dummy's joints and the black of its targets.
JOINT = srgb(0x1C1C1E)
#: The yellow of its targets, as near the shell's as a fixed colour is (`DUMMY_SKIN` in the client).
TARGET_YELLOW = srgb(0xF2BF1A)
OLIVE, OLIVE_DARK, STRAP = srgb(0x56603F), srgb(0x3D4530), srgb(0x2E3426)
HELMET = srgb(0x4B5437)
NAVY = srgb(0x1F2B45)
HIVIS, HIVIS_GREEN, SHINE = srgb(0xDCDD3A), srgb(0xC8DE3C), srgb(0xBAC1C9)
GREEN = srgb(0x2E5A3A)
BLACK = srgb(0x17181B)
WHITE = srgb(0xE8E8E4)
ZIP = srgb(0x9A9A9A)
TIE = srgb(0x8C2F2F)
BEANIE_RED = srgb(0xA8322D)
FLAT_CAP = srgb(0x5C5A50)
BALL_CAP = srgb(0x24324F)


def shell():
    """The dummy's yellow, tinted on the client."""
    return MAT_SKIN, grey(1.0)


def joint():
    return MAT_GEAR, JOINT


def outfit():
    return MAT_OUTFIT, grey(1.0)


def gear(colour):
    return MAT_GEAR, colour


# --------------------------------------------------------------------------------------------------
# Making parts
# --------------------------------------------------------------------------------------------------
def tube(b, loops, bone, material, color, caps=(True, True)):
    """A closed tube through `loops`, each a list of points the same length: `Builder.loft` for
    sections that do not lie square to an axis, as a curled hand's."""
    rings = [[b.bm.verts.new(p) for p in loop] for loop in loops]
    faces = []
    n = len(loops[0])
    for lo, hi in zip(rings, rings[1:]):
        for i in range(n):
            j = (i + 1) % n
            faces.append(b.bm.faces.new((lo[i], lo[j], hi[j], hi[i])))
    if caps[0]:
        faces.append(b.bm.faces.new(rings[0][::-1]))
    if caps[1]:
        faces.append(b.bm.faces.new(rings[-1]))
    bmesh.ops.recalc_face_normals(b.bm, faces=faces)
    return b.finish([v for ring in rings for v in ring], bone, material, color)


def frame(axis):
    """Two unit vectors square to `axis` and to each other."""
    axis = Vector(axis).normalized()
    other = Vector((0, 0, 1)) if abs(axis.z) < 0.9 else Vector((1, 0, 0))
    u = axis.cross(other).normalized()
    v = axis.cross(u).normalized()
    return u, v


def disc(b, centre, normal, r, thick, bone, material, color, sides=12):
    """A short round of radius `r` and `thick` metres along `normal`, centred on `centre`: a joint's
    pin, an ear."""
    n = Vector(normal).normalized()
    c = Vector(centre)
    b.prism(c - n * thick / 2, c + n * thick / 2, r, r, bone, material, color, sides=sides)


def target(b, centre, normal, r, bone, sides=16):
    """A crash-test target: a disc of four quarters, black and yellow in turn, laid a hair proud of the
    surface at `centre`, facing along `normal`."""
    n = Vector(normal).normalized()
    u, v = frame(n)
    c = Vector(centre) + n * 0.0025
    per = sides // 4
    for q in range(4):
        points = [c]
        for k in range(per + 1):
            a = (q * per + k) / sides * 2 * math.pi
            points.append(c + (u * math.cos(a) + v * math.sin(a)) * r)
        verts = [b.bm.verts.new(p) for p in points]
        face = b.bm.faces.new(verts)
        face.normal_update()
        if face.normal.dot(n) < 0:
            face.normal_flip()
        b.finish(verts, bone, MAT_GEAR, JOINT if q % 2 == 0 else TARGET_YELLOW)


def plate(b, points, bone, material, color, facing):
    """A flat print laid on a surface: `points` in order round it, the face turned to look along
    `facing`."""
    verts = [b.bm.verts.new(p) for p in points]
    face = b.bm.faces.new(verts)
    face.normal_update()
    if face.normal.dot(Vector(facing)) < 0:
        face.normal_flip()
    b.finish(verts, bone, material, color)


# --------------------------------------------------------------------------------------------------
# The dummy
# --------------------------------------------------------------------------------------------------
#: The chest's sections, rising: (height, middle's y, half width, half depth, squareness).
CHEST = [
    (1.02, -0.005, 0.135, 0.095, 0.35),
    (1.08, -0.010, 0.150, 0.105, 0.35),
    (1.18, -0.015, 0.165, 0.115, 0.40),
    (1.28, -0.012, 0.172, 0.112, 0.40),
    (1.34, -0.005, 0.168, 0.100, 0.45),
    (1.38, 0.000, 0.145, 0.085, 0.45),
    (1.405, 0.000, 0.095, 0.062, 0.30),
    (1.418, 0.000, 0.050, 0.040, 0.00),
]
#: The pelvis's, likewise.
PELVIS = [
    (0.80, 0.000, 0.100, 0.070, 0.30),
    (0.83, 0.000, 0.150, 0.095, 0.40),
    (0.88, 0.005, 0.168, 0.105, 0.45),
    (0.93, 0.005, 0.163, 0.100, 0.45),
    (0.965, 0.000, 0.140, 0.090, 0.40),
    (0.98, 0.000, 0.110, 0.075, 0.30),
]
#: The head's, from the chin to the crown: (height, middle's y, half width, half depth).
HEAD = [
    (1.445, -0.030, 0.030, 0.030),
    (1.46, -0.020, 0.060, 0.070),
    (1.49, -0.005, 0.070, 0.090),
    (1.53, 0.000, 0.078, 0.100),
    (1.58, 0.005, 0.082, 0.105),
    (1.63, 0.008, 0.078, 0.100),
    (1.665, 0.010, 0.062, 0.080),
    (1.69, 0.010, 0.035, 0.045),
    (HEIGHT, 0.010, 0.006, 0.008),
]


def section(table, z, grow=0.0):
    """`table`'s section at height `z`, between its rows, `grow` metres proud all round: a loft ring."""
    z = min(max(z, table[0][0]), table[-1][0])
    for lo, hi in zip(table, table[1:]):
        if lo[0] <= z <= hi[0]:
            f = (z - lo[0]) / (hi[0] - lo[0]) if hi[0] > lo[0] else 0.0
            row = [a + (c - a) * f for a, c in zip(lo, hi)]
            break
    _, y, w, d, *rest = row
    return (0.0, y, z, w + grow, d + grow, *rest)


def chest_front(z, grow=0.0):
    """How far forward the chest's front is at height `z`, `grow` metres proud of it: its y."""
    _, y, _, _, d, _ = section(CHEST, z, grow)
    return y - d


def chest_back(z, grow=0.0):
    _, y, _, _, d, _ = section(CHEST, z, grow)
    return y + d


#: The upper arm's and the forearm's sections out from their joints: (how far out, half width, half
#: height), metres.
UPPER = [(0.025, 0.046, 0.048), (0.08, 0.050, 0.052), (0.22, 0.043, 0.045), (0.30, 0.037, 0.039), (0.325, 0.026, 0.028)]
FORE = [(0.02, 0.038, 0.040), (0.08, 0.041, 0.042), (0.22, 0.033, 0.033), (0.285, 0.028, 0.027), (0.30, 0.020, 0.020)]


def radii(table, dx):
    """`table`'s half width and half height `dx` out, between its rows."""
    dx = min(max(dx, table[0][0]), table[-1][0])
    for lo, hi in zip(table, table[1:]):
        if lo[0] <= dx <= hi[0]:
            f = (dx - lo[0]) / (hi[0] - lo[0])
            return lo[1] + (hi[1] - lo[1]) * f, lo[2] + (hi[2] - lo[2]) * f
    return table[-1][1:]


def dummy(b):
    """The bare dummy: shell, joints and targets."""
    # The pelvis, the hip joints hidden in it, an H-point target on each hip.
    b.loft([section(PELVIS, z) for z, *_ in PELVIS], "hips", *shell(), sides=16)
    for s in (1, -1):
        target(b, (s * 0.167, 0.005, 0.89), (s, 0, 0), 0.03, "hips")
    # The black lumbar spine between the pelvis and the chest.
    b.loft([(0, 0.0, 0.95, 0.12, 0.085), (0, 0.0, 0.975, 0.128, 0.09), (0, -0.003, 1.03, 0.128, 0.09), (0, -0.005, 1.05, 0.118, 0.085)], "spine", *joint(), sides=16)
    # The ribcage jacket, rounded shoulders on it, and a target on each side.
    b.loft([section(CHEST, z) for z, *_ in CHEST], "chest", *shell(), sides=16)
    for s in (1, -1):
        b.blob((s * 0.195, 0.0, 1.352), (0.062, 0.075, 0.055), "chest", *shell(), subdivisions=2)
        target(b, (s * 0.168, -0.012, 1.21), (s, 0, 0), 0.03, "chest")
    # The rubber neck, in rings.
    rings = []
    for k in range(4):
        z = 1.40 + k * 0.022
        rings += [(0, 0.008, z, 0.042, 0.040), (0, 0.008, z + 0.006, 0.050, 0.047), (0, 0.008, z + 0.016, 0.050, 0.047)]
    rings.append((0, 0.008, 1.49, 0.040, 0.038))
    b.loft(rings, "neck", *joint(), sides=12)
    head(b)
    for side, s in SIDE.items():
        arm(b, side, s)
        leg(b, side, s)


def head(b):
    """The head: an egg with a chin, a blank face with a brow and a nose, ears, and a target above
    each ear."""
    b.loft([(0, y, z, w, d) for z, y, w, d in HEAD], "head", *shell(), sides=18)
    b.blob((0, -0.093, 1.597), (0.056, 0.016, 0.011), "head", *shell(), subdivisions=2)
    b.loft([(0, -0.098, 1.585, 0.011, 0.006), (0, -0.108, 1.565, 0.014, 0.012), (0, -0.111, 1.548, 0.016, 0.013), (0, -0.100, 1.542, 0.012, 0.006)], "head", *shell(), sides=8)
    for s in (1, -1):
        disc(b, (s * 0.082, 0.012, 1.555), (s, 0, 0), 0.024, 0.016, "head", *shell())
        target(b, (s * 0.081, 0.006, 1.612), (s, 0, 0), 0.022, "head")


def arm(b, side, s):
    """One arm out along x in the T-pose: a black ball at the shoulder, the upper arm, a black elbow,
    the forearm, a black wrist and a curled hand."""
    x0 = s * SHOULDER_X
    elbow = s * (SHOULDER_X + UPPER_ARM)
    wrist = s * WRIST_X
    z = SHOULDER_Z
    upper, fore, hand = f"upper_arm_{side}", f"forearm_{side}", f"hand_{side}"
    b.ball((x0, 0, z), 0.054, upper, *joint())
    b.loft([(x0 + s * dx, 0, z, ry, rz) for dx, ry, rz in UPPER], upper, *shell(), sides=12, axis="x")
    b.ball((elbow, 0, z), 0.04, fore, *joint())
    b.loft([(elbow + s * dx, 0, z, ry, rz) for dx, ry, rz in FORE], fore, *shell(), sides=12, axis="x")
    # The wrist's black ring, and the hand: a palm and fingers curled down and back under it, round
    # where a grip runs (forward and back, palms down in the T-pose), and a thumb along the front.
    b.loft([(wrist - s * 0.012, 0, z, 0.026, 0.024), (wrist + s * 0.014, 0, z, 0.027, 0.025)], hand, *joint(), sides=10, axis="x")
    b.loft([(wrist + s * dx, -0.002, z + dz, ry, rz, 0.55) for dx, dz, ry, rz in ((0.008, 0.0, 0.032, 0.020), (0.03, 0.001, 0.042, 0.021), (0.055, 0.0, 0.044, 0.020))], hand, *shell(), sides=10, axis="x")
    centre = Vector((wrist + s * 0.055, -0.002, z - 0.03))
    loops = []
    for k in range(9):
        a = math.radians(90 - 220 * k / 8)
        out = Vector((s * math.cos(a), 0, math.sin(a)))
        mid = centre + out * 0.03
        h, w = 0.0105 - 0.002 * k / 8, 0.042 - 0.008 * k / 8
        loop = []
        for ang in range(10):
            t = (ang + 0.5) / 10 * 2 * math.pi
            loop.append(mid + out * math.cos(t) * h + Vector((0, 1, 0)) * math.sin(t) * w)
        loops.append(loop)
    tube(b, loops, hand, *shell())
    b.loft([(wrist + s * dx, -0.04, z + dz, ry, rz) for dx, dz, ry, rz in ((0.012, -0.004, 0.014, 0.014), (0.035, -0.014, 0.012, 0.012), (0.055, -0.026, 0.010, 0.010), (0.062, -0.032, 0.007, 0.007))], hand, *shell(), sides=8, axis="x")


def leg(b, side, s):
    """One leg: the thigh, a black knee with its target and a cap in front, the shin, a black ankle and
    the foot, its sole black."""
    x = s * LEG_X
    thigh, shin, foot = f"thigh_{side}", f"shin_{side}", f"foot_{side}"
    b.loft([(x, y, z, rx, ry) for z, y, rx, ry in ((0.91, 0.0, 0.07, 0.075), (0.84, -0.005, 0.085, 0.09), (0.70, -0.005, 0.075, 0.08), (0.56, -0.005, 0.06, 0.065), (0.50, 0.0, 0.052, 0.055), (0.48, 0.0, 0.04, 0.045))], thigh, *shell(), sides=14)
    disc(b, (x, 0.0, KNEE_Z), (1, 0, 0), 0.046, 0.104, shin, *joint(), sides=14)
    target(b, (x + s * 0.052, 0.0, KNEE_Z), (s, 0, 0), 0.026, shin)
    b.blob((x, -0.05, KNEE_Z + 0.005), (0.042, 0.022, 0.046), shin, *shell(), subdivisions=2)
    b.loft([(x, y, z, rx, ry) for z, y, rx, ry in ((0.45, 0.0, 0.048, 0.05), (0.42, 0.003, 0.055, 0.058), (0.33, 0.008, 0.052, 0.058), (0.20, 0.0, 0.040, 0.042), (0.12, 0.0, 0.034, 0.036), (0.105, 0.0, 0.026, 0.028))], shin, *shell(), sides=14)
    disc(b, (x, 0.0, ANKLE_Z), (1, 0, 0), 0.03, 0.07, foot, *joint(), sides=12)
    b.loft([(x, y, zc, rx, rz, sq) for y, zc, rx, rz, sq in ((0.065, 0.045, 0.035, 0.035, 0.5), (0.03, 0.05, 0.045, 0.05, 0.6), (-0.04, 0.042, 0.05, 0.042, 0.6), (-0.12, 0.034, 0.05, 0.034, 0.6), (-0.18, 0.03, 0.04, 0.028, 0.6), (-0.20, 0.028, 0.02, 0.016, 0.5))], foot, *shell(), sides=12, axis="y")
    b.loft([(x, y, 0.004, rx, 0.004, 0.7) for y, rx in ((0.07, 0.033), (0.03, 0.047), (-0.12, 0.052), (-0.19, 0.035))], foot, *joint(), sides=12, axis="y")


# --------------------------------------------------------------------------------------------------
# What they wear
# --------------------------------------------------------------------------------------------------
def over_chest(b, z0, z1, grow, color, material=MAT_GEAR, bone="chest", steps=()):
    """A shell over the chest `grow` metres proud of it, from height `z0` to `z1`: a vest or a top.
    `steps` are heights where its colour changes (bands), so each band has an edge of its own."""
    heights = sorted({z0, z1, *(z for z, *_ in CHEST if z0 < z < z1), *steps})
    b.loft([section(CHEST, z, grow) for z in heights], bone, material, color, sides=16)


def sleeve(b, side, s, to, grow, color, material=MAT_OUTFIT):
    """A sleeve over the shoulder and the arm out to `to` metres from the shoulder joint, `grow` metres
    proud: past the elbow, its forearm part is bound to the forearm."""
    x0 = s * SHOULDER_X
    b.blob((s * 0.195, 0.0, 1.355), (0.062 + grow, 0.075 + grow, 0.057 + grow), "chest", material, color, subdivisions=2)
    # Round the shoulder's ball first, then along the arm as it narrows; a long sleeve's upper part ends
    # round the elbow's ball.
    end = min(to, UPPER_ARM)
    rings = [(x0, 0, SHOULDER_Z, 0.058 + grow, 0.058 + grow)]
    for dx in [d for d, *_ in UPPER[1:] if d < end] + [end]:
        ry, rz = radii(UPPER, dx)
        if to > UPPER_ARM and dx > 0.25:
            ry, rz = max(ry, 0.042), max(rz, 0.042)
        rings.append((x0 + s * dx, 0, SHOULDER_Z, ry + grow, rz + grow))
    b.loft(rings, f"upper_arm_{side}", material, color, sides=12, axis="x")
    if to > UPPER_ARM:
        elbow = s * (SHOULDER_X + UPPER_ARM)
        rest = to - UPPER_ARM
        rings = [(elbow - s * 0.02, 0, SHOULDER_Z, 0.044 + grow, 0.044 + grow)]
        for dx in [d for d, *_ in FORE if d < rest] + [rest]:
            ry, rz = radii(FORE, dx)
            rings.append((elbow + s * dx, 0, SHOULDER_Z, ry + grow, rz + grow))
        b.loft(rings, f"forearm_{side}", material, color, sides=12, axis="x")


def top(b, z0=1.0, sleeves=0.12, grow=0.008):
    """A civilian's top in their own colour (`outfit`): over the chest from `z0` up, with sleeves
    `sleeves` metres down the arm (none at 0)."""
    over_chest(b, z0, 1.405, grow, grey(1.0), MAT_OUTFIT)
    if sleeves:
        for side, s in SIDE.items():
            sleeve(b, side, s, sleeves, grow, grey(1.0))


def front_strip(b, points, grow, color, bone="chest"):
    """A print down the front of the chest (a tie, a zip): `points` are (x, z) round it, laid on the
    front `grow` metres proud of the chest."""
    plate(b, [(x, chest_front(z, grow) - 0.002, z) for x, z in points], bone, MAT_GEAR, color, (0, -1, 0))


def helmet(b):
    """A soldier's helmet over the crown, a band in the player's colour round it."""
    rings = [(1.575, 0.097, 0.122), (1.595, 0.097, 0.122), (1.64, 0.093, 0.117), (1.685, 0.078, 0.100), (1.715, 0.05, 0.065), (1.73, 0.02, 0.025)]
    b.loft([(0, 0.006, z, w, d) for z, w, d in rings], "head", *gear(HELMET), sides=18)
    b.loft([(0, 0.006, 1.60, 0.0985, 0.1235), (0, 0.006, 1.622, 0.0975, 0.1225)], "head", *outfit(), sides=18)


def soldier(b):
    dummy(b)
    helmet(b)
    # The vest with its pouches. A backpack is the game's own, worn when one is carried (GAME-MODES.md#the-backpack).
    over_chest(b, 1.03, 1.37, 0.012, OLIVE)
    for x in (-0.07, 0.0, 0.07):
        b.box((x, chest_front(1.12, 0.012) - 0.012, 1.12), (0.06, 0.028, 0.08), "chest", *gear(STRAP))
    b.loft([(0, -0.002, 0.975, 0.133, 0.095), (0, -0.002, 1.015, 0.133, 0.095)], "spine", *gear(OLIVE_DARK), sides=16)
    # The player's colour round both upper arms.
    for side, s in SIDE.items():
        b.loft([(s * (SHOULDER_X + dx), 0, SHOULDER_Z, 0.050, 0.052) for dx in (0.13, 0.17)], f"upper_arm_{side}", *outfit(), sides=12, axis="x")


def police_cap(b):
    """A peaked cap with a chequered band."""
    b.loft([(0, 0.006, 1.595, 0.090, 0.113), (0, 0.006, 1.625, 0.090, 0.113)], "head", MAT_GEAR, chequered(BLACK, WHITE, 1.595, 0.015, 18), sides=18)
    b.loft([(0, 0.010, z, w, d) for z, w, d in ((1.625, 0.091, 0.114), (1.66, 0.100, 0.124), (1.69, 0.104, 0.128), (1.70, 0.090, 0.112), (1.703, 0.02, 0.02))], "head", *gear(NAVY), sides=18)
    b.box((0, -0.13, 1.592), (0.13, 0.055, 0.01), "head", *gear(BLACK), taper=(0.9, 1.0))


def officer(b):
    dummy(b)
    police_cap(b)
    z = [1.04, 1.13, 1.155, 1.25, 1.275]
    over_chest(b, z[0], 1.37, 0.012, bands((0, HIVIS), (z[1], SHINE), (z[2], HIVIS), (z[3], SHINE), (z[4], HIVIS)), steps=z[1:])


def medic(b):
    dummy(b)
    z0, z1 = 1.15, 1.175
    over_chest(b, 1.04, 1.37, 0.012, bands((0, HIVIS_GREEN), (z0, SHINE), (z1, HIVIS_GREEN), (1.33, GREEN)), steps=(z0, z1, 1.33))
    # A white cross on the back.
    yb = chest_back(1.26, 0.012) + 0.003
    cross = [(-0.018, 1.21), (0.018, 1.21), (0.018, 1.242), (0.05, 1.242), (0.05, 1.278), (0.018, 1.278), (0.018, 1.31), (-0.018, 1.31), (-0.018, 1.278), (-0.05, 1.278), (-0.05, 1.242), (-0.018, 1.242)]
    plate(b, [(x, yb, z) for x, z in cross], "chest", MAT_GEAR, WHITE, (0, 1, 0))


def flat_cap(b):
    b.loft([(0, -0.004, z, w, d) for z, w, d in ((1.615, 0.090, 0.115), (1.645, 0.097, 0.125), (1.668, 0.090, 0.117), (1.675, 0.03, 0.03))], "head", *gear(FLAT_CAP), sides=18)
    b.box((0, -0.125, 1.613), (0.15, 0.05, 0.01), "head", *gear(srgb(0x4A4840)), taper=(0.85, 1.0))


def beanie(b):
    b.loft([(0, 0.006, 1.585, 0.089, 0.112), (0, 0.006, 1.615, 0.089, 0.112)], "head", *gear(srgb(0x8A2A26)), sides=18)
    b.loft([(0, 0.008, z, w, d) for z, w, d in ((1.615, 0.085, 0.108), (1.66, 0.080, 0.102), (1.69, 0.058, 0.074), (1.705, 0.02, 0.02))], "head", *gear(BEANIE_RED), sides=18)
    b.blob((0, 0.008, 1.708), (0.022, 0.022, 0.018), "head", *gear(WHITE), subdivisions=2)


def ball_cap(b):
    b.loft([(0, 0.008, z, w, d) for z, w, d in ((1.60, 0.088, 0.112), (1.64, 0.086, 0.110), (1.68, 0.068, 0.088), (1.703, 0.03, 0.035))], "head", *gear(BALL_CAP), sides=18)
    b.box((0, -0.14, 1.598), (0.13, 0.08, 0.01), "head", *gear(BALL_CAP), taper=(0.8, 1.0))


def civilian_tee(b):
    dummy(b)
    top(b)


def civilian_jacket(b):
    dummy(b)
    top(b, z0=0.985, sleeves=UPPER_ARM + FOREARM - 0.03, grow=0.012)
    front_strip(b, [(-0.004, 0.99), (0.004, 0.99), (0.004, 1.39), (-0.004, 1.39)], 0.012, ZIP)


def civilian_shirt(b):
    dummy(b)
    top(b, sleeves=0.2)
    front_strip(b, [(-0.05, 1.40), (0.0, 1.355), (0.05, 1.40), (0.0, 1.375)], 0.008, WHITE)
    front_strip(b, [(-0.012, 1.37), (0.012, 1.37), (0.02, 1.12), (0.0, 1.10), (-0.02, 1.12)], 0.009, TIE)


def civilian_vest(b):
    dummy(b)
    top(b, z0=1.01, sleeves=0, grow=0.01)
    flat_cap(b)


def civilian_beanie(b):
    dummy(b)
    top(b, sleeves=UPPER_ARM + FOREARM - 0.04, grow=0.01)
    beanie(b)


def civilian_cap(b):
    dummy(b)
    top(b)
    ball_cap(b)


# Every body: its name in the model (`body_<name>`) and how it is made. The client shows one, picked
# by the person's look and id (`BODIES_OF` in client/src/render/character.ts).
BODIES = {
    "soldier": soldier,
    "officer": officer,
    "medic": medic,
    "civilian_tee": civilian_tee,
    "civilian_jacket": civilian_jacket,
    "civilian_shirt": civilian_shirt,
    "civilian_vest": civilian_vest,
    "civilian_beanie": civilian_beanie,
    "civilian_cap": civilian_cap,
}


def build(groups):
    """Builds the target armature and every body. Returns the armature, {body name: Builder} and the
    joints (metres)."""
    j = joints()
    target = build_armature(j)
    bodies = {}
    for name, make in BODIES.items():
        b = Builder(groups)
        make(b)
        bodies[name] = b
    return target, bodies, j
