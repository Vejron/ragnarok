"""
Builds the ape, the gorilla a player in a headset is (docs/APE.md): its mesh, its skeleton and the
few clips its body plays, into `client/public/models/ape.glb`.

  Blender -b -P tools/character/build_ape.py -- [--out X.glb] [--preview DIR] [--strip CLIPS]

Unlike the soldier (`build_character.py`), nothing is fetched or retargeted: the body is made here of
lofted tubes and blobs, skinned softly across each joint, since its arms are not posed by clips but
bent to wherever a player's hands are. The clips are for the rest of it, and each one poses the arms
too, for wherever the game is not moving them:

  idle   stood on its knuckles, breathing and shifting its weight (a loop)
  air    in a leap, legs tucked up and arms ahead (a loop)
  hang   hanging by its hands, legs swaying under it (a loop)
  land   taking a landing in a deep crouch and rising to `idle` (once)

Conventions are the soldier's: metres, x the ape's left, -y forward, z up, the origin on the ground
between its feet, 60 frames a second, exported y-up so the model faces +z. The rest pose stands
upright with the arms straight out to the sides, palms down. Bones the soldier also has carry the
soldier's names (`upper_arm_L`, `forearm_L`, `hand_L`, `palm_L`, `thigh_L`, `chest`, `head` ...).

`--preview DIR` renders contact sheets of the rest pose, each clip and the arms reaching (`reach`),
one row a view; `--strip a,b` only those clips, eight phases each.
"""

import math
import os
import random
import sys

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
from parts import sharpen, srgb  # noqa: E402

sys.path.insert(0, os.path.join(HERE, ".."))
import gltf_prune  # noqa: E402

argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []


def arg(name, default=None):
    return argv[argv.index(name) + 1] if name in argv else default


OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/ape.glb")))
PREVIEW = arg("--preview")
# With `--preview`: only these clips (comma-separated), eight phases each instead of four.
STRIP = [c for c in arg("--strip", "").split(",") if c]

FPS = 60

# --------------------------------------------------------------------------------------------------
# Proportions, metres, in the rest pose (upright, arms out to the sides)
# --------------------------------------------------------------------------------------------------
# Heights of the joints up the legs and the trunk.
ANKLE_Z = 0.07
KNEE_Z = 0.31
HIP_Z = 0.57
SPINE_Z = 0.71
CHEST_Z = 0.89
NECK_Z = 1.19
HEAD_Z = 1.27
# How far the neck and the head sit ahead of the spine: a gorilla's head juts forward.
NECK_Y = -0.015
HEAD_Y = -0.04
# How far each hip joint is out from the middle.
LEG_X = 0.15
# The shoulder joint: how far out, and how high.
SHOULDER_X = 0.32
SHOULDER_Z = 1.12
# The arm's bones: shoulder to elbow, elbow to wrist, wrist to knuckles, knuckles to fingertips. The
# arm is about a quarter longer than a man's, so a player's own reach leaves its elbow bent.
UPPER_ARM = 0.40
FOREARM = 0.40
PALM = 0.12
FINGERS = 0.10
# Where the ball of the foot and the tips of its toes are ahead of the ankle (forward is -y).
BALL_Y = -0.11
TOE_Y = -0.20

# How much bigger the head is than it was first drawn, and where an eye is from the head's joint
# before that.
HEAD = 1.2
EYE_AT = (0.042, -0.103, 0.108)

ELBOW_X = SHOULDER_X + UPPER_ARM
WRIST_X = ELBOW_X + FOREARM
KNUCKLE_X = WRIST_X + PALM
TIP_X = KNUCKLE_X + FINGERS
THIGH = HIP_Z - KNEE_Z
SHIN = KNEE_Z - ANKLE_Z

SIDES = (("L", 1), ("R", -1))

# --------------------------------------------------------------------------------------------------
# Scene and armature
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.fps = FPS

arm_data = bpy.data.armatures.new("Armature")
arm_obj = bpy.data.objects.new("Armature", arm_data)
scene.collection.objects.link(arm_obj)
bpy.context.view_layer.objects.active = arm_obj
bpy.ops.object.mode_set(mode="EDIT")

# name: (parent, head, tail, up). `up` is a direction square to the bone that `Pose.aim` keeps hold
# of: the back of the hand for an arm's bones, the front for a leg's and the trunk's.
BONES = {}

FRONT = (0, -1, 0)
TOP = (0, 0, 1)


def bone(name, parent, head, tail, up):
    BONES[name] = (parent, Vector(head), Vector(tail), Vector(up))


bone("root", None, (0, 0, 0), (0, 0, 0.15), FRONT)
bone("hips", "root", (0, 0, HIP_Z), (0, 0, SPINE_Z), FRONT)
bone("spine", "hips", (0, 0, SPINE_Z), (0, 0, CHEST_Z), FRONT)
bone("chest", "spine", (0, 0, CHEST_Z), (0, NECK_Y, NECK_Z), FRONT)
bone("neck", "chest", (0, NECK_Y, NECK_Z), (0, HEAD_Y, HEAD_Z), FRONT)
bone("head", "neck", (0, HEAD_Y, HEAD_Z), (0, HEAD_Y, HEAD_Z + 0.2), FRONT)
for side, sx in SIDES:
    z = SHOULDER_Z
    bone(f"clavicle_{side}", "chest", (sx * 0.07, 0, z - 0.01), (sx * SHOULDER_X, 0, z), TOP)
    bone(f"upper_arm_{side}", f"clavicle_{side}", (sx * SHOULDER_X, 0, z), (sx * ELBOW_X, 0, z), TOP)
    bone(f"forearm_{side}", f"upper_arm_{side}", (sx * ELBOW_X, 0, z), (sx * WRIST_X, 0, z), TOP)
    bone(f"hand_{side}", f"forearm_{side}", (sx * WRIST_X, 0, z), (sx * KNUCKLE_X, 0, z), TOP)
    # The middle of the palm, where a controller's grip is: it carries no skin.
    bone(f"palm_{side}", f"hand_{side}", (sx * (WRIST_X + 0.075), 0, z - 0.02), (sx * (WRIST_X + 0.075), 0, z - 0.07), FRONT)
    # The four fingers together from the knuckles, and the thumb from the heel of the hand.
    bone(f"fingers_{side}", f"hand_{side}", (sx * KNUCKLE_X, 0, z), (sx * TIP_X, 0, z), TOP)
    bone(f"thumb_{side}", f"hand_{side}", (sx * (WRIST_X + 0.03), -0.055, z - 0.005), (sx * (WRIST_X + 0.11), -0.125, z - 0.015), TOP)
    bone(f"thigh_{side}", "hips", (sx * LEG_X, 0, HIP_Z), (sx * LEG_X, 0, KNEE_Z), FRONT)
    bone(f"shin_{side}", f"thigh_{side}", (sx * LEG_X, 0, KNEE_Z), (sx * LEG_X, 0, ANKLE_Z), FRONT)
    bone(f"foot_{side}", f"shin_{side}", (sx * LEG_X, 0, ANKLE_Z), (sx * LEG_X, BALL_Y, 0.03), TOP)
    # The toes from the ball of the foot.
    bone(f"toes_{side}", f"foot_{side}", (sx * LEG_X, BALL_Y, 0.03), (sx * LEG_X, TOE_Y, 0.03), TOP)

for name, (parent, head, tail, _) in BONES.items():
    eb = arm_data.edit_bones.new(name)
    eb.head, eb.tail = head, tail
    eb.roll = 0.0
    if parent:
        eb.parent = arm_data.edit_bones[parent]
        eb.use_connect = False
bpy.ops.object.mode_set(mode="OBJECT")

# Rest orientation of every bone, to turn a rotation given in the armature's axes into the bone's own.
REST3 = {b.name: b.matrix_local.to_3x3() for b in arm_data.bones}
for pb in arm_obj.pose.bones:
    pb.rotation_mode = "QUATERNION"


# --------------------------------------------------------------------------------------------------
# Mesh
# --------------------------------------------------------------------------------------------------
def smooth(t):
    """0 below 0, 1 above 1, and an eased step between."""
    t = min(1.0, max(0.0, t))
    return t * t * (3.0 - 2.0 * t)


def chain(t, first, *links):
    """The bones a point is skinned to along a limb: `first` up to the first joint, then each
    `(at, blend, bone)` from where `t` passes `at`, eased over `blend` metres either side of it."""
    weights = {first: 1.0}
    current = first
    for at, blend, name in links:
        share = smooth((t - (at - blend)) / (2.0 * blend))
        weights[name] = weights[current] * share
        weights[current] *= 1.0 - share
        current = name
    return weights


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def shade(colour, by):
    return (colour[0] * by, colour[1] * by, colour[2] * by, 1.0)


class Skin:
    """The ape's mesh under construction. Each part is given what its points are skinned to (a bone,
    or a function of a point returning bones and their shares) and their colour (an rgba, or a
    function of a point and its normal)."""

    def __init__(self):
        self.bm = bmesh.new()
        self.deform = self.bm.verts.layers.deform.verify()
        self.colors = self.bm.loops.layers.float_color.new("Color")
        self.groups = {name: index for index, name in enumerate(BONES)}

    def finish(self, verts, weight, colour):
        faces = set()
        for v in verts:
            faces.update(v.link_faces)
        bmesh.ops.recalc_face_normals(self.bm, faces=list(faces))
        self.bm.normal_update()
        for v in verts:
            shares = {weight: 1.0} if isinstance(weight, str) else weight(v.co)
            total = sum(shares.values())
            for name, share in shares.items():
                if share / total > 1e-3:
                    v[self.deform][self.groups[name]] = share / total
            c = colour(v.co, v.normal) if callable(colour) else colour
            for loop in v.link_loops:
                loop[self.colors] = c
        for f in faces:
            f.smooth = True

    def tube(self, rings, u, v, weight, colour, sides=10):
        """A closed tube through cross-sections. Each ring is `(centre, ra, rb)` or
        `(centre, ra, rb, square)`: an ellipse about `centre` with half-widths `ra` along `u` and `rb`
        along `v`, pushed towards a rectangle by `square` (0..1)."""
        u, v = Vector(u), Vector(v)
        verts, loops = [], []
        for ring in rings:
            centre, ra, rb = Vector(ring[0]), ring[1], ring[2]
            square = ring[3] if len(ring) > 3 else 0.0
            loop = []
            for i in range(sides):
                angle = (i + 0.5) / sides * 2 * math.pi
                a, b = math.cos(angle), math.sin(angle)
                if square:
                    k = 1.0 / max(abs(a), abs(b))
                    s = 1.0 + (k - 1.0) * square
                    a, b = a * s, b * s
                loop.append(self.bm.verts.new(centre + u * (ra * a) + v * (rb * b)))
            verts += loop
            loops.append(loop)
        for lo, hi in zip(loops, loops[1:]):
            for i in range(sides):
                j = (i + 1) % sides
                self.bm.faces.new((lo[i], lo[j], hi[j], hi[i]))
        self.bm.faces.new(loops[0][::-1])
        self.bm.faces.new(loops[-1])
        self.finish(verts, weight, colour)

    def blob(self, centre, radii, weight, colour, subdivisions=2):
        """An icosphere stretched to `radii` along x, y and z."""
        verts = bmesh.ops.create_icosphere(self.bm, subdivisions=subdivisions, radius=1.0)["verts"]
        for v in verts:
            v.co = Vector((v.co.x * radii[0], v.co.y * radii[1], v.co.z * radii[2])) + Vector(centre)
        self.finish(verts, weight, colour)


# The colours, as they are drawn: the Quest tints nothing.
FUR = srgb(0x34343A)
SILVER = srgb(0x97989A)
HIDE = srgb(0x403B38)
HIDE_DARK = srgb(0x1F1C1B)
EYE = srgb(0x7A4A16)

rng = random.Random(7)


def fur(co=None, normal=None):
    """Fur, each point a little lighter or darker than the next so it is not one flat black."""
    return shade(FUR, rng.uniform(0.8, 1.25))


def trunk_colour(co, normal):
    """The trunk's fur, with the silver saddle across the back and the bare chest."""
    by = rng.uniform(0.85, 1.2)
    saddle = smooth((normal.y - 0.05) / 0.5) * smooth((co.z - 0.54) / 0.08) * (1.0 - smooth((co.z - 0.93) / 0.14))
    bare = smooth((-normal.y - 0.5) / 0.3) * smooth((co.z - 0.91) / 0.05) * (1.0 - smooth((co.z - 1.07) / 0.05)) * (1.0 - smooth((abs(co.x) - 0.14) / 0.07))
    return mix(mix(shade(FUR, by), shade(SILVER, by), saddle), HIDE, bare)


def arm_colour(co, normal):
    """Fur down to the wrist, bare hide on the hand, darker under it and on the fingers."""
    t = abs(co.x)
    hide = mix(HIDE, HIDE_DARK, max(smooth(-normal.z * 2.0), smooth((t - KNUCKLE_X + 0.02) / 0.06)))
    return mix(fur(), hide, smooth((t - WRIST_X + 0.01) / 0.04))


def leg_colour(co, normal):
    return mix(fur(), HIDE, 1.0 - smooth((co.z - 0.05) / 0.05))


def foot_colour(co, normal):
    return mix(HIDE, HIDE_DARK, smooth(-normal.z * 2.0))


def trunk_weight(co):
    weights = chain(co.z, "hips", (SPINE_Z - 0.03, 0.06, "spine"), (CHEST_Z - 0.01, 0.06, "chest"), (NECK_Z - 0.005, 0.035, "neck"), (HEAD_Z + 0.01, 0.03, "head"))
    # The shoulders' share of the chest goes with the collar bones, so a shrug lifts them.
    share = smooth((abs(co.x) - 0.13) / 0.14) * smooth((co.z - 0.94) / 0.10)
    weights["clavicle_L" if co.x > 0 else "clavicle_R"] = weights["chest"] * share
    weights["chest"] *= 1.0 - share
    return weights


def build_body():
    skin = Skin()
    X, Y, Z = (1, 0, 0), (0, 1, 0), (0, 0, 1)

    # The trunk: narrow hips under a big belly, a barrel chest, and the neck's muscle sloping up into
    # the back of the head. `(z, y of the middle, half-width, half-depth)`.
    trunk = [
        (0.50, 0.0, 0.10, 0.09),
        (0.54, 0.0, 0.19, 0.155),
        (0.61, 0.0, 0.225, 0.195),
        (0.71, -0.015, 0.245, 0.23),
        (0.81, -0.02, 0.258, 0.24),
        (0.91, -0.01, 0.275, 0.235),
        (1.01, 0.0, 0.295, 0.225),
        (1.10, 0.005, 0.29, 0.205),
        (1.17, 0.01, 0.225, 0.18),
        (1.24, 0.005, 0.155, 0.15),
        (1.30, -0.01, 0.115, 0.125),
        (1.34, -0.01, 0.07, 0.08),
    ]
    skin.tube([((0, y, z), ra, rb) for z, y, ra, rb in trunk], X, Y, trunk_weight, trunk_colour, sides=14)

    # The head, all of it on the head's bone: the skull and the crest along its top, the brow, the
    # bare face and its jaw, the nose, the eyes under the brow and the ears.
    hy, hz = HEAD_Y, HEAD_Z

    def head(centre, radii, colour, subdivisions=2):
        skin.blob((centre[0] * HEAD, hy + centre[1] * HEAD, hz + centre[2] * HEAD), tuple(r * HEAD for r in radii), "head", colour, subdivisions)

    head((0, 0.04, 0.11), (0.105, 0.13, 0.115), fur)
    head((0, 0.075, 0.195), (0.058, 0.105, 0.07), fur)
    head((0, -0.075, 0.135), (0.098, 0.045, 0.03), HIDE_DARK)
    head((0, -0.085, 0.06), (0.078, 0.078, 0.07), lambda co, n: mix(HIDE, HIDE_DARK, smooth((hz + 0.05 - co.z) / 0.09)))
    head((0, -0.04, 0.01), (0.088, 0.09, 0.05), fur)
    head((0, -0.155, 0.075), (0.036, 0.02, 0.024), HIDE_DARK, 1)
    for sx in (1, -1):
        head((sx * EYE_AT[0], EYE_AT[1], EYE_AT[2]), (0.014, 0.012, 0.012), EYE, 1)
        head((sx * 0.106, 0.04, 0.11), (0.014, 0.026, 0.034), HIDE, 1)

    for side, sx in SIDES:
        # The arm, shoulder to fingertips, out along x: `(distance out, half-depth, half-height)`
        # and how square the section is. The forearm is the thickest of it, as a gorilla's is.
        arm = [
            (0.25, 0.060, 0.065, 0.0),
            (0.29, 0.085, 0.090, 0.0),
            (0.36, 0.105, 0.110, 0.0),
            (0.46, 0.100, 0.103, 0.0),
            (0.58, 0.090, 0.090, 0.0),
            (0.67, 0.080, 0.080, 0.0),
            (ELBOW_X, 0.078, 0.076, 0.0),
            (0.80, 0.092, 0.088, 0.0),
            (0.92, 0.088, 0.080, 0.0),
            (1.04, 0.072, 0.062, 0.0),
            (WRIST_X, 0.060, 0.045, 0.2),
            (WRIST_X + 0.04, 0.072, 0.038, 0.5),
            (KNUCKLE_X - 0.01, 0.076, 0.036, 0.5),
            (KNUCKLE_X + 0.01, 0.074, 0.032, 0.5),
            (KNUCKLE_X + 0.055, 0.070, 0.028, 0.5),
            (TIP_X - 0.01, 0.060, 0.024, 0.4),
            (TIP_X, 0.040, 0.014, 0.2),
        ]
        arm_weight = lambda co, side=side: chain(
            abs(co.x),
            f"clavicle_{side}",
            (SHOULDER_X - 0.05, 0.025, f"upper_arm_{side}"),
            (ELBOW_X, 0.055, f"forearm_{side}"),
            (WRIST_X, 0.03, f"hand_{side}"),
            (KNUCKLE_X, 0.015, f"fingers_{side}"),
        )
        skin.tube([((sx * t, 0, SHOULDER_Z), ra, rb, sq) for t, ra, rb, sq in arm], Y, Z, arm_weight, arm_colour)
        # The arm goes whole with its upper bone from just inside the shoulder, where the trunk hides
        # its end. Balls about the shoulder and the elbow turn in place with the bone below each, so
        # a joint bent far still has its bulk where the tube's skin thins.
        skin.blob((sx * SHOULDER_X, 0, SHOULDER_Z), (0.108, 0.108, 0.115), f"upper_arm_{side}", fur)
        skin.blob((sx * ELBOW_X, 0, SHOULDER_Z), (0.075, 0.075, 0.073), f"forearm_{side}", fur)
        # The thumb, off the heel of the hand towards the front.
        (_, t0, t1, _) = BONES[f"thumb_{side}"]
        way = (t1 - t0).normalized()
        across = way.cross(Vector(Z)).normalized()
        skin.tube(
            [(t0 - way * 0.02, 0.014, 0.016), (t0 + way * 0.02, 0.023, 0.021), (t1 - way * 0.02, 0.021, 0.018), (t1, 0.011, 0.011)],
            across,
            Z,
            f"thumb_{side}",
            lambda co, n: mix(HIDE, HIDE_DARK, smooth(-n.z * 2.0)),
            sides=6,
        )

        # The leg, hip to heel, down along z: `(z, y of the middle, half-width, half-depth)`.
        leg = [
            (0.64, 0.0, 0.100, 0.110),
            (0.55, 0.0, 0.125, 0.135),
            (0.44, 0.0, 0.110, 0.120),
            (0.36, -0.003, 0.092, 0.097),
            (KNEE_Z, -0.006, 0.082, 0.088),
            (0.25, 0.010, 0.080, 0.090),
            (0.15, 0.006, 0.062, 0.068),
            (ANKLE_Z, 0.0, 0.054, 0.060),
            (0.02, 0.005, 0.050, 0.058),
            (0.004, 0.005, 0.038, 0.046),
        ]
        leg_weight = lambda co, side=side: chain(
            -co.z,
            "hips",
            (-HIP_Z - 0.05, 0.03, f"thigh_{side}"),
            (-KNEE_Z, 0.05, f"shin_{side}"),
            (-ANKLE_Z - 0.005, 0.025, f"foot_{side}"),
        )
        skin.tube([((sx * LEG_X, y, z), ra, rb) for z, y, ra, rb in leg], X, Y, leg_weight, leg_colour)
        skin.blob((sx * LEG_X, 0, HIP_Z), (0.115, 0.125, 0.115), f"thigh_{side}", fur)
        skin.blob((sx * LEG_X, -0.004, KNEE_Z), (0.08, 0.086, 0.08), f"shin_{side}", fur)

        # The foot, heel to toes, forward along -y: `(y, z of the middle, half-width, half-height)`.
        foot = [
            (0.070, 0.034, 0.034, 0.026, 0.0),
            (0.03, 0.040, 0.055, 0.040, 0.0),
            (-0.05, 0.036, 0.064, 0.036, 0.2),
            (BALL_Y, 0.029, 0.070, 0.029, 0.4),
            (-0.16, 0.025, 0.068, 0.024, 0.4),
            (TOE_Y, 0.021, 0.054, 0.017, 0.3),
            (TOE_Y - 0.012, 0.018, 0.032, 0.010, 0.2),
        ]
        foot_weight = lambda co, side=side: chain(-co.y, f"foot_{side}", (-BALL_Y, 0.02, f"toes_{side}"))
        skin.tube([((sx * LEG_X, y, z), ra, rb, sq) for y, z, ra, rb, sq in foot], X, Z, foot_weight, foot_colour, sides=8)
        # The big toe, set apart on the inside like a thumb.
        inner = Vector((-sx, -1.0, 0)).normalized()
        start = Vector((sx * (LEG_X - 0.055), -0.055, 0.026))
        skin.tube(
            [(start - inner * 0.02, 0.012, 0.012), (start + inner * 0.02, 0.019, 0.017), (start + inner * 0.07, 0.017, 0.015), (start + inner * 0.09, 0.009, 0.009)],
            inner.cross(Vector(Z)),
            Z,
            f"foot_{side}",
            foot_colour,
            sides=6,
        )

    mesh = bpy.data.meshes.new("body_ape")
    skin.bm.to_mesh(mesh)
    skin.bm.free()
    sharpen(mesh)
    mesh.attributes.active_color = mesh.color_attributes["Color"]
    material = bpy.data.materials.new("fur")
    material.use_nodes = True
    nodes = material.node_tree.nodes
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 1.0
    bsdf.inputs["Metallic"].default_value = 0.0
    attr = nodes.new("ShaderNodeVertexColor")
    attr.layer_name = "Color"
    material.node_tree.links.new(attr.outputs["Color"], bsdf.inputs["Base Color"])
    mesh.materials.append(material)
    obj = bpy.data.objects.new("body_ape", mesh)
    scene.collection.objects.link(obj)
    for name in BONES:
        obj.vertex_groups.new(name=name)
    modifier = obj.modifiers.new("Armature", "ARMATURE")
    modifier.object = arm_obj
    obj.parent = arm_obj
    return obj


body = build_body()


# --------------------------------------------------------------------------------------------------
# Posing
# --------------------------------------------------------------------------------------------------
def frame(axis, up):
    """The turn that takes x to `axis` and y to `up`, as near as a direction square to `axis` can be."""
    a = Vector(axis).normalized()
    u = Vector(up)
    u = u - a * u.dot(a)
    if u.length < 1e-6:
        u = a.orthogonal()
    u.normalize()
    w = a.cross(u)
    return Matrix((a, u, w)).transposed()


REST_AXIS = {name: (tail - head).normalized() for name, (_, head, tail, _) in BONES.items()}
REST_FRAME = {name: frame(REST_AXIS[name], up) for name, (_, _, _, up) in BONES.items()}


class Pose:
    """A pose of the skeleton, worked out here and not by Blender, so that a limb can be solved onto a
    point from where the trunk has already put its shoulder or hip. Each bone has a turn from its
    rest, in the armature's axes, on top of its parent's."""

    def __init__(self):
        self.local = {name: Matrix.Identity(3) for name in BONES}
        # How far the hips are moved from where they rest, metres.
        self.offset = Vector((0, 0, 0))

    def delta(self, name):
        """The whole turn of a bone from its rest."""
        parent = BONES[name][0]
        return self.delta(parent) @ self.local[name] if parent else self.local[name].copy()

    def at(self, name):
        """Where a bone's head is."""
        parent, head, _, _ = BONES[name]
        if not parent:
            return head.copy()
        moved = self.offset if name == "hips" else Vector((0, 0, 0))
        return self.at(parent) + self.delta(parent) @ (head - BONES[parent][1]) + moved

    def point(self, name, rest_point):
        """Where a point that rides a bone is, given where it is at rest."""
        return self.at(name) + self.delta(name) @ (Vector(rest_point) - BONES[name][1])

    def turn(self, name, wx=0.0, wy=0.0, wz=0.0):
        """Turns a bone from where its parent carries it: about x tips it forward, about z turns it to
        its left."""
        self.local[name] = Euler((wx, wy, wz), "XYZ").to_matrix()

    def world(self, name, delta):
        """Gives a bone its whole turn from rest, whatever its parent's."""
        self.local[name] = self.delta(BONES[name][0]).transposed() @ delta

    def aim(self, name, direction, up):
        """Points a bone along `direction`, with its `up` side (the back of a hand, the front of a
        shin) as near `up` as it can be."""
        self.world(name, frame(direction, up) @ REST_FRAME[name].transposed())

    def limb(self, upper, lower, target, pole, sx=0, end_up=None):
        """Bends the two bones `upper` and `lower` so that `lower` ends at `target` (or as near as the
        limb reaches), the joint between them towards `pole`. For an arm give its side `sx`, and
        `end_up` to turn the forearm half way to where the back of the hand will face; with no side
        it is a leg. Returns where the limb ends."""
        root = self.at(upper)
        a = (BONES[lower][1] - BONES[upper][1]).length
        b = (BONES[lower][2] - BONES[lower][1]).length
        to = Vector(target) - root
        reach = min(max(to.length, abs(a - b) + 1e-3), a + b - 1e-3)
        way = to.normalized()
        along = (a * a + reach * reach - b * b) / (2 * reach)
        out = Vector(pole) - way * Vector(pole).dot(way)
        out = out.normalized() if out.length > 1e-6 else way.orthogonal().normalized()
        joint = root + way * along + out * math.sqrt(max(a * a - along * along, 0.0))
        end = root + way * reach
        first, second = (joint - root).normalized(), (end - joint).normalized()
        hinge = first.cross(second)
        hinge = hinge.normalized() if hinge.length > 1e-6 else first.cross(out).normalized()
        if sx:
            up_first = up_second = hinge * -sx
            if end_up is not None:
                blended = up_second + Vector(end_up).normalized()
                up_second = blended if blended.length > 1e-3 else up_second
        else:
            up_first, up_second = first.cross(hinge), second.cross(hinge)
        self.aim(upper, first, up_first)
        self.aim(lower, second, up_second)
        return end

    def apply(self):
        """Poses the armature."""
        for pb in arm_obj.pose.bones:
            rest = REST3[pb.name]
            pb.rotation_quaternion = (rest.inverted() @ self.local[pb.name] @ rest).to_quaternion()
            pb.location = rest.inverted() @ self.offset if pb.name == "hips" else (0, 0, 0)


def spline(t, keys):
    """A smooth curve through `keys` (`(t, value)` in rising order) that does not stop at them."""
    times = [k[0] for k in keys]
    values = [k[1] for k in keys]
    if t <= times[0]:
        return values[0]
    if t >= times[-1]:
        return values[-1]
    i = max(j for j in range(len(times) - 1) if times[j] <= t)
    span = times[i + 1] - times[i]
    s = (t - times[i]) / span

    def slope(j):
        lo, hi = max(j - 1, 0), min(j + 1, len(times) - 1)
        return (values[hi] - values[lo]) / (times[hi] - times[lo])

    h00, h10 = 2 * s**3 - 3 * s**2 + 1, s**3 - 2 * s**2 + s
    h01, h11 = -2 * s**3 + 3 * s**2, s**3 - s**2
    return h00 * values[i] + h10 * span * slope(i) + h01 * values[i + 1] + h11 * span * slope(i + 1)


TAU = 2 * math.pi

# How thick the fingers are where they lie on the ground, metres from their middle.
FINGER_HALF = 0.03
# Where each ankle is planted when it stands, and each set of knuckles, from the origin.
FEET = (0.19, 0.16)
KNUCKLES = (0.32, -0.30)


def knuckle_hand(pose, side, sx, knuckle, pole=None):
    """Plants a hand's knuckles at `knuckle` on the ground: the hand comes down on to it with its
    back to the front and the fingers folded under."""
    down = Vector((0, -0.22, -1)).normalized()
    front = Vector((0, -1, 0.1))
    wrist = Vector(knuckle) - down * PALM
    pose.limb(f"upper_arm_{side}", f"forearm_{side}", wrist, pole or (sx * 0.8, 1.0, 0.1), sx, end_up=front)
    pose.aim(f"hand_{side}", down, front)
    pose.turn(f"fingers_{side}", wy=sx * 1.65)
    pose.turn(f"thumb_{side}", wy=sx * 0.5)


def plant_foot(pose, side, sx, ankle, toe_out=0.3):
    """Stands a foot flat on the ground with its ankle at `ankle`, the knee out to the front."""
    pose.limb(f"thigh_{side}", f"shin_{side}", ankle, (sx * 0.55, -1.0, 0.0))
    pose.world(f"foot_{side}", Euler((0, 0, -sx * toe_out), "XYZ").to_matrix())


def stand(hips_y, hips_z, lean, lift, sway=0.0, roll=0.0, look=0.0, breath=0.0, knuckle_z=FINGER_HALF):
    """Stood on its feet and its knuckles: the hips at `hips_y` behind the origin and `hips_z` up,
    the trunk tipped `lean` forward, and the head lifted `lift` back from it to look ahead. `sway`
    shifts the hips to its left, metres, `roll` tips them, `look` turns the head, and `breath` fills
    the chest, all small."""
    pose = Pose()
    pose.offset = Vector((sway, hips_y, hips_z - HIP_Z))
    pose.turn("hips", lean, roll, 0)
    pose.turn("spine", 0.10 - breath, -roll * 0.6, 0)
    pose.turn("chest", 0.10 - breath, -roll * 0.4, 0)
    pose.turn("neck", -lift * 0.5 + breath, 0, look * 0.4)
    pose.turn("head", -lift * 0.5, 0, look * 0.6)
    for side, sx in SIDES:
        plant_foot(pose, side, sx, (sx * FEET[0], FEET[1], ANKLE_Z))
        knuckle_hand(pose, side, sx, (sx * KNUCKLES[0], KNUCKLES[1], knuckle_z))
    return pose


# How it stands at ease: the height of its hips, how far behind the origin, the trunk's lean and
# the head's lift, radians.
IDLE = dict(hips_y=0.20, hips_z=0.44, lean=0.55, lift=0.66)


def idle(t):
    slow, breath = math.sin(TAU * t), math.sin(TAU * 2 * t)
    return stand(
        IDLE["hips_y"] + 0.004 * breath,
        IDLE["hips_z"] + 0.006 * breath,
        IDLE["lean"],
        IDLE["lift"] + 0.03 * math.sin(TAU * 2 * t + 1.0),
        sway=0.018 * slow,
        roll=0.025 * slow,
        look=0.16 * math.sin(TAU * t + 0.9) + 0.05 * math.sin(TAU * 3 * t),
        breath=0.022 * breath,
    )


def land(t):
    """From the feet touching, down into the crouch that takes the fall, and up to `idle`."""
    at = lambda *values: spline(t, list(zip((0.0, 0.28, 0.62, 1.0), values)))
    return stand(
        at(0.16, 0.27, 0.24, IDLE["hips_y"]),
        at(0.54, 0.31, 0.39, IDLE["hips_z"]),
        at(0.42, 0.98, 0.76, IDLE["lean"]),
        at(0.50, 0.95, 0.82, IDLE["lift"]),
        knuckle_z=at(0.16, FINGER_HALF, FINGER_HALF, FINGER_HALF),
    )


def air(t):
    """In a leap: the legs tucked up under it, the trunk curled over them, the arms ahead."""
    a, b = math.sin(TAU * t), math.sin(TAU * t + 1.3)
    pose = Pose()
    pose.offset = Vector((0, 0.05, 0.0))
    pose.turn("hips", 0.30 + 0.03 * a, 0, 0)
    pose.turn("spine", 0.18, 0, 0)
    pose.turn("chest", 0.18 - 0.02 * a, 0, 0)
    pose.turn("neck", -0.25, 0, 0)
    pose.turn("head", -0.25 + 0.03 * b, 0, 0)
    hips = pose.at("hips")
    for side, sx in SIDES:
        wave = a if sx > 0 else b
        ankle = hips + Vector((sx * 0.21, -0.19 + 0.02 * wave, -0.25 + 0.025 * wave))
        pose.limb(f"thigh_{side}", f"shin_{side}", ankle, (sx * 0.7, -1.0, 0.3))
        pose.turn(f"foot_{side}", 0.5, 0, 0)
        pose.turn(f"toes_{side}", 0.4, 0, 0)
        shoulder = pose.at(f"upper_arm_{side}")
        wrist = shoulder + Vector((sx * 0.10, -0.40 - 0.02 * wave, -0.32 + 0.03 * wave))
        pose.limb(f"upper_arm_{side}", f"forearm_{side}", wrist, (sx * 1.0, 0.6, 0.2), sx)
        pose.turn(f"hand_{side}", 0, sx * 0.25, 0)
        pose.turn(f"fingers_{side}", wy=sx * 0.7)
        pose.turn(f"thumb_{side}", wy=sx * 0.3)
    return pose


# How it sits in a seat: the height of its hip joints over the origin, metres, and the trunk's lean
# forward, radians. A seat is made for a man, so its short legs hang short of the floor.
SIT = dict(hips_z=0.45, lean=0.14)


def sit(t):
    """In a seat: the hips on it, the thighs ahead along it, the shins hanging, the forearms on the
    thighs and the hands on the knees, breathing and looking about."""
    breath, look = math.sin(TAU * 2 * t), math.sin(TAU * t + 0.4)
    pose = Pose()
    pose.offset = Vector((0, 0.04, SIT["hips_z"] - HIP_Z))
    pose.turn("hips", SIT["lean"], 0, 0)
    pose.turn("spine", 0.06 - 0.02 * breath, 0, 0)
    pose.turn("chest", 0.06 - 0.02 * breath, 0, 0)
    # The head is lifted back as far as the trunk leans, to look ahead.
    pose.turn("neck", -0.13 + 0.02 * breath, 0, 0.06 * look)
    pose.turn("head", -0.13, 0, 0.1 * look + 0.03 * math.sin(TAU * 3 * t))
    for side, sx in SIDES:
        hip = pose.at(f"thigh_{side}")
        ankle = hip + Vector((sx * 0.04, -0.30, -0.20))
        pose.limb(f"thigh_{side}", f"shin_{side}", ankle, (sx * 0.25, -1.0, 0.6))
        pose.turn(f"foot_{side}", 0.25, 0, 0)
        pose.turn(f"toes_{side}", 0.2, 0, 0)
        knee = pose.at(f"shin_{side}")
        wrist = knee + Vector((sx * 0.02, 0.10 + 0.005 * breath, 0.09))
        pose.limb(f"upper_arm_{side}", f"forearm_{side}", wrist, (sx * 1.0, 0.7, -0.1), sx, end_up=(sx * 0.3, 0, 1))
        pose.aim(f"hand_{side}", (sx * 0.1, -1.0, -0.45), (0, 0, 1))
        pose.turn(f"fingers_{side}", wy=sx * 1.2)
        pose.turn(f"thumb_{side}", wy=sx * 0.4)
    return pose


def hang(t):
    """Hanging by its hands: the trunk long under the shoulders, the legs loose and swaying after it."""
    swing, after = math.sin(TAU * t), math.sin(TAU * t - 0.9)
    pose = Pose()
    pose.offset = Vector((0, 0.03 * swing, 0.10))
    pose.turn("hips", -0.04 + 0.07 * swing, 0, 0.03 * swing)
    pose.turn("spine", -0.04, 0, 0)
    pose.turn("chest", -0.06, 0, 0)
    pose.turn("neck", 0.05, 0, 0)
    pose.turn("head", -0.10 + 0.04 * after, 0, 0)
    for side, sx in SIDES:
        lag = math.sin(TAU * t - 0.9 - (0.35 if sx > 0 else 0.0))
        pose.turn(f"thigh_{side}", -0.32 + 0.14 * lag, sx * 0.10, 0)
        pose.turn(f"shin_{side}", 0.62 + 0.16 * lag, 0, 0)
        pose.turn(f"foot_{side}", 0.55, 0, 0)
        pose.turn(f"toes_{side}", 0.3, 0, 0)
        # The collar bones lift into the hang, and the hands hold still over the head.
        pose.turn(f"clavicle_{side}", 0, -sx * 0.45, 0)
        wrist = Vector((sx * 0.27, -0.03, SHOULDER_Z + 0.10 + 0.74))
        pose.limb(f"upper_arm_{side}", f"forearm_{side}", wrist, (sx * 1.0, -0.25, 0.0), sx, end_up=(0, 1, 0))
        pose.aim(f"hand_{side}", (0, 0, 1), (0, 1, 0))
        pose.turn(f"fingers_{side}", wy=sx * 1.5)
        pose.turn(f"thumb_{side}", wy=sx * 0.6)
    return pose


# The arms' reach, as a headset will ask it of them: where each palm is put, from its shoulder,
# metres (x out to its own side).
REACH = {
    "over": (0.05, -0.10, 0.74),
    "ahead": (0.00, -0.72, 0.00),
    "ground": (0.02, -0.42, -0.62),
    "side": (0.74, -0.05, -0.05),
    "across": (-0.34, -0.36, -0.08),
    "behind": (0.16, 0.34, -0.46),
}


def reach(name):
    """Sat up with both hands put where `REACH[name]` says, the hands open along the forearms."""
    pose = Pose()
    pose.offset = Vector((0, 0.10, -0.10))
    pose.turn("hips", 0.22, 0, 0)
    pose.turn("neck", -0.1, 0, 0)
    pose.turn("head", -0.1, 0, 0)
    out, front, up = REACH[name]
    for side, sx in SIDES:
        plant_foot(pose, side, sx, (sx * FEET[0], 0.0, ANKLE_Z))
        wrist = pose.at(f"upper_arm_{side}") + Vector((sx * out, front, up))
        pose.limb(f"upper_arm_{side}", f"forearm_{side}", wrist, (sx * 0.7, 0.6, -0.5), sx)
    return pose


# --------------------------------------------------------------------------------------------------
# Clips
# --------------------------------------------------------------------------------------------------
def new_action(name):
    act = bpy.data.actions.new(name)
    act.use_fake_user = True
    arm_obj.animation_data_create()
    arm_obj.animation_data.action = act
    return act


def bake(name, frames, pose_fn, loop=True):
    """One action: `pose_fn(phase)` gives the pose for phase 0..1. A looping clip repeats its first
    key last."""
    new_action(name)
    scene.frame_start, scene.frame_end = 0, frames
    last = {}
    for f in range(frames + 1):
        pose_fn((f % frames) / frames if loop else f / frames).apply()
        for pb in arm_obj.pose.bones:
            # A quaternion and its negative are one turn: keep each key on its neighbour's side, or
            # the frames between them go the long way round.
            q = pb.rotation_quaternion
            if pb.name in last and last[pb.name].dot(q) < 0:
                pb.rotation_quaternion = -q
            last[pb.name] = pb.rotation_quaternion.copy()
            pb.keyframe_insert("rotation_quaternion", frame=f, group=pb.name)
            if pb.name == "hips":
                pb.keyframe_insert("location", frame=f, group=pb.name)


CLIPS = {"idle": (240, idle, True), "air": (120, air, True), "hang": (180, hang, True), "land": (48, land, False), "sit": (240, sit, True)}
for clip, (frames, pose_fn, loop) in CLIPS.items():
    bake(clip, frames, pose_fn, loop)


# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
def export():
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    bpy.ops.object.select_all(action="DESELECT")
    arm_obj.select_set(True)
    body.select_set(True)
    bpy.context.view_layer.objects.active = arm_obj
    kwargs = dict(
        filepath=OUT,
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_apply=False,
        export_skins=True,
        export_animations=True,
        export_animation_mode="ACTIONS",
        export_frame_range=False,
        export_force_sampling=True,
        export_optimize_animation_size=True,
        export_cameras=False,
        export_lights=False,
        export_vertex_color="MATERIAL",
        export_all_vertex_colors=False,
        export_active_vertex_color_when_no_material=False,
        export_extras=False,
    )
    valid = bpy.ops.export_scene.gltf.get_rna_type().properties.keys()
    bpy.ops.export_scene.gltf(**{k: v for k, v in kwargs.items() if k in valid})
    # Blender writes every bone's every track; the ones that only hold the rest pose go (tools/gltf_prune.py).
    tracks, left, _, _ = gltf_prune.prune(OUT)
    print(f"pruned {tracks} tracks to {left}")


export()
print("bones:", len(arm_data.bones), "vertices:", len(body.data.vertices), "triangles:", sum(len(p.vertices) - 2 for p in body.data.polygons))
print("clips:", sorted(CLIPS))
print("wrote", OUT)

# The numbers the game will want of it (docs/APE.md).
stood = idle(0.0)
eye = stood.point("head", (0, HEAD_Y + EYE_AT[1] * HEAD, HEAD_Z + EYE_AT[2] * HEAD))
print(f"ARM upper {UPPER_ARM:.2f} forearm {FOREARM:.2f} palm {PALM:.2f} fingers {FINGERS:.2f}")
print(f"SHOULDER rest ({SHOULDER_X:.2f}, 0, {SHOULDER_Z:.2f})  idle ({stood.at('upper_arm_L').x:.2f}, {stood.at('upper_arm_L').y:.2f}, {stood.at('upper_arm_L').z:.2f})")
print(f"EYE idle (0, {eye.y:.2f}, {eye.z:.2f})  HEAD TOP idle {stood.point('head', (0, HEAD_Y + 0.075 * HEAD, HEAD_Z + 0.265 * HEAD)).z:.2f}")


# --------------------------------------------------------------------------------------------------
# Preview renders (optional)
# --------------------------------------------------------------------------------------------------
def preview(directory):
    import numpy as np

    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "VERTEX"
    scene.display.shading.show_cavity = True
    scene.display.shading.cavity_type = "BOTH"
    scene.view_settings.view_transform = "Standard"
    world = bpy.data.worlds.new("sky")
    world.color = (0.55, 0.62, 0.70)
    scene.world = world
    size = 420
    scene.render.resolution_x, scene.render.resolution_y = size, size
    cam_data = bpy.data.cameras.new("cam")
    cam_data.type = "ORTHO"
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    # The ground, so that what stands on it and what sinks into it can be told apart.
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, -0.01), scale=(3.0, 3.0, 0.02))

    middle = Vector((0, -0.05, 1.0))
    close = Vector((0, -0.12, 0.62))
    views = {
        "side": Vector((6, 0, 0)),
        "front": Vector((0, -6, 0)),
        "three": Vector((-3.6, -4.6, 2.2)),
        "back": Vector((3.0, 5.0, 2.4)),
        "top": Vector((0, 0.001, 6)),
    }

    def shoot(path, view, scale, about):
        cam_data.ortho_scale = scale
        cam.location = about + views[view]
        cam.rotation_euler = (-views[view]).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = path
        bpy.ops.render.render(write_still=True)

    def sheet(name, columns, scale, pose_column, about=middle):
        """Writes `name.png`: a row for each view, a column for each of `columns`, which
        `pose_column` poses the ape for."""
        rows = {view: [] for view in views}
        for column in range(columns):
            pose_column(column)
            for view in views:
                path = os.path.join(directory, f"_{name}_{column}_{view}.png")
                shoot(path, view, scale, about)
                image = bpy.data.images.load(path)
                rows[view].append(np.array(image.pixels[:]).reshape(size, size, 4))
                bpy.data.images.remove(image)
                os.remove(path)
        # Blender's rows run bottom to top, so the first view goes last to end up on top.
        tiled = np.concatenate([np.concatenate(rows[view], axis=1) for view in reversed(list(views))], axis=0)
        height, width, _ = tiled.shape
        out = bpy.data.images.new(name, width, height, alpha=True)
        out.pixels = tiled.ravel()
        out.filepath_raw = os.path.join(directory, f"{name}.png")
        out.file_format = "PNG"
        out.save()
        bpy.data.images.remove(out)

    def at(action, frame):
        data = arm_obj.animation_data
        data.action = bpy.data.actions[action]
        if hasattr(data, "action_slot") and data.action.slots:
            data.action_slot = data.action.slots[0]
        scene.frame_set(frame)

    # The reach poses as a clip of their own, made after the export so it is not in the file.
    names = list(REACH)
    bake("reach", len(names), lambda t: reach(names[min(int(t * len(names) + 0.5), len(names) - 1)]), loop=False)

    if not STRIP:
        bake("rest", 1, lambda t: Pose(), loop=False)
        sheet("rest", 1, 2.9, lambda column: at("rest", 0))
        sheet("close", 1, 1.5, lambda column: at("idle", 0), close)
        sheet("reach", len(names), 2.5, lambda column: at("reach", column))
    for clip, (frames, _, _) in CLIPS.items():
        if STRIP and clip not in STRIP:
            continue
        phases = 8 if STRIP else 4
        sheet(clip, phases, 2.5, lambda column: at(clip, column * frames // phases))
    print("previews in", directory)


if PREVIEW:
    preview(PREVIEW)
