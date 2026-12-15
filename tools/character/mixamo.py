"""
Mixamo's motion-captured clips (Adobe, free to use in games, not to hand out on their own): the
soldier's stepping, standing, crouching, jumping, getting up off the belly and freefall, which `build_character.py` retargets onto the
game's people (docs/PEOPLE.md).

Mixamo will not hand its packs to a script, so they are downloaded by hand on X Bot, as FBX Binary at
30 frames a second, T-pose, no keyframe reduction, and unpacked into `.cache/characters/mixamo/`:

    rifle/      the Rifle 8-Way Locomotion Pack
    locomotion/ the Locomotion Pack (unarmed)
    unarmed/    Unarmed Run Back, downloaded on its own, Without Skin
    single/     clips downloaded on their own, Without Skin, under their names in lower case: Getting
                Up (Standing From A Lying Prone) and Falling (Falling In The Air Idle)

The packs keep their root motion: the hips carry the body forward. The build reads how far they go
over a cycle (`travel`) and takes that away again as it samples the clip (`drift`), so the clips step
on the spot as the game's do.
"""

import os

import bpy
from bpy_extras import anim_utils
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
MIXAMO = os.path.normpath(os.path.join(HERE, "../../.cache/characters/mixamo"))
# The pack's frame rate, as downloaded.
FPS = 30

# The ways a stride goes, ours and Mixamo's names for them, in the order the gait turns through them.
WAYS = [
    ("fwd", "forward"),
    ("fwd_right", "forward right"),
    ("right", "right"),
    ("back_right", "backward right"),
    ("back", "backward"),
    ("back_left", "backward left"),
    ("left", "left"),
    ("fwd_left", "forward left"),
]

# Every clip the build reads, by a name of its own: the file under `MIXAMO`.
FILES = {"rifle/idle": "rifle/idle.fbx", "rifle/crouch_idle": "rifle/idle crouching.fbx"}
for _ours, _theirs in WAYS:
    FILES[f"rifle/walk_{_ours}"] = f"rifle/run {_theirs}.fbx"
    FILES[f"rifle/run_{_ours}"] = f"rifle/sprint {_theirs}.fbx"
    FILES[f"rifle/crouch_{_ours}"] = f"rifle/walk crouching {_theirs}.fbx"
FILES.update(
    {
        "rifle/jump_up": "rifle/jump up.fbx",
        "rifle/jump_loop": "rifle/jump loop.fbx",
        "rifle/jump_down": "rifle/jump down.fbx",
        "free/idle": "locomotion/idle.fbx",
        "free/walk_fwd": "locomotion/running.fbx",
        "free/walk_left": "locomotion/left strafe.fbx",
        "free/walk_right": "locomotion/right strafe.fbx",
        "free/walk_back": "unarmed/Unarmed Run Back.fbx",
        "getup_front": "single/getting up.fbx",
        "freefall": "single/falling.fbx",
    }
)

# X Bot's bones by the game's names: the same shape as the animation library's (`library.BONE_MAP`).
# Its spine has one bone more than ours; `palm_*` has none of its own and follows the hand, and the
# middle finger's first bone curls ours.
BONE_MAP = {
    "mixamorig:Hips": "hips",
    "mixamorig:Spine": "pelvis",
    "mixamorig:Spine1": "spine",
    "mixamorig:Spine2": "chest",
    "mixamorig:Neck": "neck",
    "mixamorig:Head": "head",
}
for _s, _side in (("L", "Left"), ("R", "Right")):
    BONE_MAP.update(
        {
            f"mixamorig:{_side}Shoulder": f"clavicle_{_s}",
            f"mixamorig:{_side}Arm": f"upper_arm_{_s}",
            f"mixamorig:{_side}ForeArm": f"forearm_{_s}",
            f"mixamorig:{_side}Hand": f"hand_{_s}",
            f"mixamorig:{_side}HandMiddle1": f"fingers_{_s}",
            f"mixamorig:{_side}HandThumb1": f"thumb_{_s}",
            f"mixamorig:{_side}HandThumb2": f"thumb2_{_s}",
            f"mixamorig:{_side}UpLeg": f"thigh_{_s}",
            f"mixamorig:{_side}Leg": f"shin_{_s}",
            f"mixamorig:{_side}Foot": f"foot_{_s}",
        }
    )
# The clips played once rather than round and round: left as captured, not smoothed as a loop.
ONCE = {"rifle/jump_up", "rifle/jump_down", "getup_front"}
# How hard a looping clip is smoothed over its frames (a binomial kernel's weights): the crouch and the
# idles move slowly enough that the capture's stalled frames and flicks at toe-off show, and take the
# wider kernel; the jog and sprint are fast, and a wider one would flatten their knees.
SMOOTHING = {"crouch_": (1, 4, 6, 4, 1), "idle": (1, 4, 6, 4, 1), "": (1, 2, 1)}
HIPS = "mixamorig:Hips"
LEFT_FOOT = "mixamorig:LeftFoot"


def available():
    """Whether every file has been downloaded, or the names of those missing."""
    missing = [f for f in FILES.values() if not os.path.exists(os.path.join(MIXAMO, f))]
    return missing


class Mixamo:
    """Every clip imported onto one armature (`armature`): the clips by our names (`clips`), how far
    each goes over its cycle (`travel`, a world vector), and where X Bot's hips and thighs are at rest,
    for scaling."""

    def __init__(self):
        scene = bpy.context.scene
        fps = scene.render.fps
        self.clips, self.travel = {}, {}
        self.armature = None
        for name, path in FILES.items():
            before = set(bpy.data.objects)
            bpy.ops.import_scene.fbx(filepath=os.path.join(MIXAMO, path))
            new = [o for o in bpy.data.objects if o not in before]
            arm = next(o for o in new if o.type == "ARMATURE")
            act = arm.animation_data.action
            act.name = "MX:" + name
            act.use_fake_user = True
            self.clips[name] = act
            if name not in ONCE:
                smooth_loop(act, next(k for n, k in SMOOTHING.items() if n in name))
            start, end = act.frame_range
            scene.frame_set(int(start))
            first = (arm.matrix_world @ arm.pose.bones[HIPS].head).copy()
            scene.frame_set(int(end))
            last = arm.matrix_world @ arm.pose.bones[HIPS].head
            self.travel[name] = Vector((last.x - first.x, last.y - first.y, 0.0))
            for o in new:
                if o is arm and self.armature is None:
                    self.armature = o
                else:
                    bpy.data.objects.remove(o, do_unlink=True)
        # The import sets the scene's frame rate to the file's.
        scene.render.fps = fps
        self.armature.animation_data.action = None
        world = self.armature.matrix_world
        self.hips = world @ self.armature.data.bones[HIPS].head_local
        self.thigh = (world @ self.armature.data.bones["mixamorig:LeftUpLeg"].head_local).z

    def seconds(self, name):
        """How long clip `name` lasts."""
        start, end = self.clips[name].frame_range
        return (end - start) / FPS

    def remove(self):
        """Takes Mixamo's clips out of the scene, so none of them is exported."""
        for act in self.clips.values():
            bpy.data.actions.remove(act)
        bpy.data.objects.remove(self.armature, do_unlink=True)
        self.clips, self.travel = {}, {}
        self.armature = None


def smooth_loop(act, kernel):
    """Smooths looping clip `act` round its cycle by `kernel`, keyed a frame apart, and eases between
    its frames rather than going in straight lines: Mixamo's capture stalls for a frame here and there
    and flicks the feet at toe-off, which a slow stride shows as a jerk at every step. The clip's travel
    over the cycle (the hips going forward) is kept, and its last frame stays its first carried on by it."""
    bag = anim_utils.action_get_channelbag_for_slot(act, act.slots[0])
    half = len(kernel) // 2
    total = sum(kernel)
    start, end = (int(x) for x in act.frame_range)
    n = end - start
    act.use_frame_range = True
    act.frame_start, act.frame_end = start, end
    by_path = {}
    for fc in bag.fcurves:
        by_path.setdefault(fc.data_path, []).append(fc)
    for path, curves in by_path.items():
        curves.sort(key=lambda fc: fc.array_index)
        values = [[fc.evaluate(start + i) for i in range(n + 1)] for fc in curves]
        if path.endswith("rotation_quaternion") and len(curves) == 4:
            # One hemisphere throughout, so the components blend as the rotation does.
            for i in range(1, n + 1):
                if sum(values[c][i] * values[c][i - 1] for c in range(4)) < 0:
                    for c in range(4):
                        values[c][i] = -values[c][i]
        for fc, v in zip(curves, values):
            trend = (v[n] - v[0]) / n
            flat = [v[i] - trend * i for i in range(n)]
            out = [sum(w * flat[(i + j - half) % n] for j, w in enumerate(kernel)) / total + trend * i for i in range(n)]
            # Two frames more at either end, from the cycle's other end, so the ease runs on through the
            # loop rather than stopping at its first and last frames.
            keys = [(i, out[i % n] + trend * n * (i // n)) for i in range(-2, n + 3)]
            fc.keyframe_points.clear()
            fc.keyframe_points.add(len(keys))
            for k, (i, y) in zip(fc.keyframe_points, keys):
                k.co = (start + i, y)
                k.interpolation = "BEZIER"
                k.handle_left_type = k.handle_right_type = "AUTO_CLAMPED"
            fc.update()
