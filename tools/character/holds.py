"""
How the hands hold each weapon (docs/PEOPLE.md#how-each-weapon-is-held): where each palm lies on it, and the
fingers and the thumb closed until their skin touches it.

`HOLDS` says roughly where a hand goes on a weapon, in the weapon's own space (`weapons.build_parts`: metres from
where the right hand holds it, x its left, -y its muzzle end, z up). `solve` does the rest on the soldier's own skin:
it slides the palm in until it touches, closes the fingers joint by joint, and lays the thumb across from the other
side.
`build_character.py` bakes what comes of it into one clip a weapon (`grip_<name>`), which the clients lay over
whatever the arms are doing.

To see the hands on the weapons from four sides, with how well each sits (all of them take about a minute):

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/character/holds.py -- --preview DIR [--only NAMES]
"""

import math
import os
import sys

import numpy as np
from mathutils import Matrix, Quaternion, Vector
from mathutils.bvhtree import BVHTree

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import weapons  # noqa: E402
from parts import Builder  # noqa: E402

#: The joints of a hand that close, the fingers from the knuckles out and then the thumb.
FINGERS = ("palm", "fingers", "tips")
THUMB = ("thumb", "thumb2")
#: How far each finger joint closes at most, radians.
LIMITS = (1.6, 1.85, 1.2)
#: How deep skin may press into what it holds, metres: flesh gives that much.
GIVE = 0.0015
#: How far a hand may tip up or down from its hold, degrees.
TIPS = (-12, 0, 12)
#: From the wrist along the hand to the middle of the palm, where a hold's `at` is, metres.
PALM = 0.078
#: How far from the wrist's joint the hand's own skin begins, metres.
WRIST = 0.012


def hold(at, way, palm, over=False, shifts=(-0.02, -0.01, 0.0, 0.01, 0.02), rolls=(-24, -12, 0, 12, 24)):
    """Where a hand is on a weapon: the middle of its palm near `at`, its fingers along `way` from the wrist before
    they close, its palm facing `palm`. A hand that is `over` closes over the other hand as well as the weapon. The hand
    may be moved along `way` by any of `shifts` (metres) and rolled about it by any of `rolls` (degrees), and tipped up or
    down by any of `TIPS`."""
    return dict(at=Vector(at), way=Vector(way).normalized(), palm=Vector(palm).normalized(), over=over, shifts=shifts, rolls=rolls)


#: How a left hand under a gun may move along its fingers: not on under it, as the arm reaches no further at the hip.
UNDER = (-0.02, -0.01, 0.0)
#: Each weapon's hold: the right hand's, and the left's, or None for a hand that is not on it.
HOLDS = {
    # Round the raked pistol grip from behind, and under the handguard, its fingers up the far side. The right hand's
    # fingers run on from a forearm that comes up from below, its elbow by the ribs, with the gun at the eye.
    "ak5": dict(R=hold((-0.02, 0.042, -0.05), (0.48, -0.87, -0.05), (0.88, 0.45, 0.05)), L=hold((0.02, -0.215, 0.0), (-0.75, -0.65, 0.05), (-0.25, 0.0, 1.0), shifts=UNDER)),
    "at_rifle": dict(R=hold((-0.02, 0.04, -0.045), (0.35, -0.93, -0.12), (0.95, 0.3, 0.0)), L=hold((0.02, -0.245, 0.0), (-0.85, -0.5, 0.05), (-0.25, 0.0, 1.0), rolls=(-12, 0, 12))),
    # Under the wrist of the stock from the right, the fingers across it and up its left side, the thumb up its right.
    "sniper": dict(R=hold((-0.004, 0.075, -0.05), (0.7, -0.7, 0.0), (0.2, 0.0, 0.98)), L=hold((0.02, -0.225, 0.0), (-0.75, -0.65, 0.05), (-0.25, 0.0, 1.0), shifts=UNDER)),
    "k98": dict(R=hold((-0.006, 0.018, -0.045), (0.75, -0.65, -0.1), (0.3, 0.1, 0.95)), L=hold((0.02, -0.23, 0.0), (-0.75, -0.65, 0.05), (-0.25, 0.0, 1.0), shifts=UNDER)),
    "shotgun": dict(R=hold((-0.004, 0.075, -0.05), (0.7, -0.7, 0.0), (0.2, 0.0, 0.98)), L=hold((0.02, -0.22, 0.0), (-0.75, -0.65, 0.05), (-0.25, 0.0, 1.0), shifts=UNDER)),
    "revolver": dict(R=hold((-0.01, 0.05, -0.035), (0.2, -0.95, -0.2), (1.0, 0.3, 0.0)), L=hold((0.02, 0.0, -0.05), (-0.45, -0.85, -0.2), (-1.0, 0.0, 0.2), over=True)),
    "carl_gustaf": dict(R=hold((-0.02, 0.0, 0.07), (0.2, -1.0, -0.1), (1.0, 0.2, 0.0)), L=hold((0.0, -0.18, 0.1), (-0.2, -1.0, 0.0), (-1.0, 0.2, 0.0))),
    # A fist round the grenade, and one round each end of the bandage.
    "grenade": dict(R=hold((0.0, -0.03, -0.05), (0.3, -1.0, -0.1), (0.5, 0.0, 0.85)), L=None),
    "bandage": dict(R=hold((-0.06, -0.03, -0.01), (0.15, -1.0, 0.1), (0.9, 0.0, 0.45)), L=hold((0.06, -0.03, -0.01), (-0.15, -1.0, 0.1), (-0.9, 0.0, 0.45))),
}


def frame(way, palm):
    """The turn whose y axis is `way`, and whose x axis is `palm` made square to it."""
    y = way.normalized()
    x = (palm - y * palm.dot(y)).normalized()
    return Matrix((x, y, x.cross(y))).transposed()


class Hand:
    """One of the soldier's hands as skin: its points at rest (the T-pose), what of each follows which joint, and
    where the joints are."""

    def __init__(self, body, armature, side):
        self.side = side
        self.out = 1.0 if side == "L" else -1.0
        bones = armature.data.bones
        self.rest = {n: bones[f"{n}_{side}"].matrix_local.copy() for n in ("hand", *FINGERS, *THUMB)}
        self.head = {n: np.array(m.to_translation()) for n, m in self.rest.items()}
        self.tip = np.array(bones[f"thumb2_{side}"].tail_local)
        groups = {body.vertex_groups[f"{n}_{side}"].index: k for k, n in enumerate(("hand", *FINGERS, *THUMB))}
        points, weights, normals, index = [], [], [], {}
        for v in body.data.vertices:
            w = np.zeros(6)
            for g in v.groups:
                if g.group in groups:
                    w[groups[g.group]] += g.weight
            # The hand alone, not the sleeve's end about the wrist.
            if w.sum() > 0.5 and (v.co.x - self.head["hand"][0]) * self.out > WRIST:
                index[v.index] = len(points)
                points.append(v.co[:])
                normals.append(v.normal[:])
                weights.append(w / w.sum())
        self.points, self.normals, self.weights = np.array(points), np.array(normals), np.array(weights)
        self.faces = [[index[i] for i in p.vertices] for p in body.data.polygons if all(i in index for i in p.vertices)]
        self.part = self.weights.argmax(axis=1)
        # The skin of the palm's side, which is what touches: down in the T-pose.
        self.inner = self.normals[:, 2] < -0.35
        # The thumb's pad faces the palm, and the way the fingers go.
        way = self.tip - self.head["thumb2"]
        way /= np.linalg.norm(way)
        pad = np.array([self.out * 0.5, 0.35, -0.8])
        pad -= way * (pad @ way)
        self.pad = pad / np.linalg.norm(pad)
        self.bend = np.cross(way, self.pad)

    def turns(self, curl, thumb):
        """Each joint's own turn about its head, in the T-pose's axes: the fingers folded by `curl` (a turn a
        joint), and the thumb by `thumb`: swung under the palm, across it, and bent at its middle."""
        fold = [Quaternion((0, 1, 0), self.out * a) for a in curl]
        under, across, bent = thumb
        root = Quaternion((1, 0, 0), under) @ Quaternion((0, 0, 1), -self.out * across)
        return dict(zip(FINGERS, fold)) | {"thumb": root, "thumb2": Quaternion(self.bend, bent)}

    def posed(self, curl, thumb):
        """The points with the fingers and the thumb folded so, the hand still where it rests."""
        turn = self.turns(curl, thumb)

        def about(name):
            h = Vector(self.head[name])
            return Matrix.Translation(h) @ turn[name].to_matrix().to_4x4() @ Matrix.Translation(-h)

        at = [Matrix.Identity(4)]
        for name in FINGERS:
            at.append(at[-1] @ about(name))
        at.append(about("thumb"))
        at.append(at[-1] @ about("thumb2"))
        h = np.hstack([self.points, np.ones((len(self.points), 1))])
        out = np.zeros_like(self.points)
        for k, m in enumerate(at):
            out += self.weights[:, k : k + 1] * (h @ np.array(m).T)[:, :3]
        return out

    def placed(self, way, palm, at):
        """The matrix that takes the hand from where it rests to where its fingers run along `way`, its palm faces
        `palm` and the middle of its palm's skin is at `at`."""
        turn = frame(way, palm) @ frame(Vector((self.out, 0, 0)), Vector((0, 0, -1))).transposed()
        middle = Vector(self.head["hand"]) + Vector((self.out * PALM, 0, 0))
        near = self.points[(self.part <= 1) & self.inner & (np.abs(self.points[:, 0] - middle.x) < 0.03)]
        middle.z = float(near[:, 2].min())
        return Matrix.Translation(at) @ turn.to_4x4() @ Matrix.Translation(-middle)

    def matrix(self, place):
        """The hand's joint where `place` puts the hand, in the weapon's space."""
        return place @ self.rest["hand"]

    def basis(self, curl, thumb):
        """The fingers' and the thumb's turns as their joints have them, each from its own rest: {joint: turn}."""
        out = {}
        for name, turn in self.turns(curl, thumb).items():
            rest = self.rest[name].to_quaternion()
            out[f"{name}_{self.side}"] = rest.inverted() @ turn @ rest
        return out


class Solid:
    """What is held, for how far points are from it: `triangles` in the weapon's space. A point between the faces to
    its left and its right is in it, which suits what is made about a middle plane and has no hollow sides."""

    def __init__(self, points, faces):
        self.tree = BVHTree.FromPolygons([tuple(p) for p in points], [tuple(f) for f in faces])

    def distance(self, points):
        """Each point's distance from the surface, metres, less than nothing inside."""
        out = np.empty(len(points))
        for i, p in enumerate(points):
            _, _, _, d = self.tree.find_nearest(p)
            y, z = float(p[1]), float(p[2])
            left, *_ = self.tree.ray_cast((1.0, y, z), (-1, 0, 0))
            if left is not None and p[0] < left.x:
                right, *_ = self.tree.ray_cast((-1.0, y, z), (1, 0, 0))
                if right is not None and p[0] > right.x:
                    d = -d
            out[i] = d
        return out


def moved(place, points):
    m = np.array(place)
    return points @ m[:3, :3].T + m[:3, 3]


def settle(score, starts, low, high, size, least):
    """The best pose by `score` (lowest): the best of `starts`, and then stepped about from there, an axis at a time and
    by smaller and smaller steps from `size` to `least`, between `low` and `high`."""
    best = min(((score(s), tuple(s)) for s in starts), key=lambda s: s[0])
    while size > least:
        better = False
        for axis in range(len(low)):
            for way in (-size, size):
                t = list(best[1])
                t[axis] = min(max(t[axis] + way, low[axis]), high[axis])
                s = score(tuple(t))
                if s < best[0] - 1e-7:
                    best, better = (s, tuple(t)), True
        if not better:
            size /= 2
    return best


def too_deep(d):
    """What a pose costs for how far skin at distances `d` is in what it holds."""
    deep = np.clip(-GIVE - d, 0.0, None)
    return 12.0 * deep.max() + 3.0 * deep.mean()


def close(hand, solid, place):
    """The fingers closed on `solid`, the hand at `place`: of the ways they can fold, the one that lies nearest to it
    all along with nothing in it, after what that scores (metres, less is better)."""
    whole = (hand.part >= 1) & (hand.part <= 3)
    inner = [(hand.part == 1 + k) & hand.inner for k in range(3)]

    def score(curl):
        d = np.full(len(hand.points), 1.0)
        d[whole] = solid.distance(moved(place, hand.posed(curl, (0, 0, 0)))[whole])
        gaps = [np.clip(d[m], 0.0, 0.05).mean() for m in inner]
        # The ends count the most: fingers that stand off a grip at their tips look open.
        return (0.6 * gaps[0] + 1.0 * gaps[1] + 1.3 * gaps[2]) + too_deep(d[whole]) + 0.0006 * sum(curl)

    starts = [(a, b, c) for a in np.linspace(0.0, 1.5, 6) for b in np.linspace(0.1, 1.7, 6) for c in np.linspace(0.1, 1.1, 3)]
    return settle(score, starts, (-0.1, 0.0, 0.0), LIMITS, 0.12, 0.015)


def lay_thumb(hand, solid, place, curl):
    """The thumb laid on `solid`: of the ways it can swing and bend, the one whose pad is nearest it all along with
    nothing in it, after what that scores."""
    whole = hand.part >= 4
    inner = whole & ((hand.normals @ hand.pad) > 0.1)

    def score(thumb):
        d = np.full(len(hand.points), 1.0)
        d[whole] = solid.distance(moved(place, hand.posed(curl, thumb))[whole])
        pad = np.clip(d[inner], 0.0, 0.05)
        # A thumb that is comfortable, other things being equal.
        ease = 0.0008 * (abs(thumb[0] - 0.5) + abs(thumb[1] - 0.2) + abs(thumb[2] - 0.5))
        return pad.mean() + 0.5 * np.sort(pad)[: max(3, len(pad) // 3)].mean() + too_deep(d[whole]) + ease

    starts = [(u, a, b) for u in np.linspace(-0.3, 1.3, 7) for a in np.linspace(-0.5, 0.9, 6) for b in np.linspace(0.0, 1.2, 5)]
    return settle(score, starts, (-0.5, -0.7, 0.0), (1.5, 1.1, 1.4), 0.14, 0.02)


def slide_in(hand, solid, way, palm, at, curl=(0.0, 0.0, 0.0)):
    """The hand brought in along its palm until the skin of the palm rests on `solid`: its place."""
    palmar = (hand.part <= 1) & hand.inner
    points = hand.posed(curl, (0, 0, 0))[palmar]

    def nearest(back):
        return solid.distance(moved(hand.placed(way, palm, at - palm * back), points)).min()

    far, near = 0.06, -0.05
    # The first touch on the way in, and then the last bit by halves.
    back = far
    while back > near and nearest(back) > -GIVE:
        back -= 0.004
    lo, hi = back, back + 0.004
    for _ in range(6):
        mid = (lo + hi) / 2
        if nearest(mid) > -GIVE:
            hi = mid
        else:
            lo = mid
    return hand.placed(way, palm, at - palm * hi)


def solve(hand, solid, spec):
    """`hand` on `solid` as `spec` (`hold`) has it: its place, its fingers' curl and its thumb. The hand may shift along
    its fingers, roll about them and tip up or down a little from where the hold has it, to where it closes best."""
    best = None
    flat = hand.part == 0
    across = spec["way"].cross(spec["palm"]).normalized()
    for tip in TIPS:
        tipped = Quaternion(across, math.radians(tip))
        way = tipped @ spec["way"]
        for roll in spec["rolls"]:
            palm = Quaternion(way, math.radians(roll)) @ (tipped @ spec["palm"])
            for along in spec["shifts"]:
                place = slide_in(hand, solid, way, palm, spec["at"] + way * along)
                fingers, curl = close(hand, solid, place)
                pad, thumb = lay_thumb(hand, solid, place, curl)
                d = solid.distance(moved(place, hand.points[flat]))
                rest = np.clip(d[hand.inner[flat]], 0.0, 0.05).mean() + too_deep(d)
                # A little for how far it is from what was asked, so that a tie stays there.
                score = fingers + 0.6 * pad + 0.8 * rest + 0.05 * abs(along) + 0.0001 * (abs(roll) + abs(tip))
                if best is None or score < best[0]:
                    best = (score, place, curl, thumb)
    return best[1:]


def report(hand, solid, solved):
    """How well a hold sits, metres: for the palm, each joint of the fingers and the thumb, how near its inner skin
    comes and how near half of it is, and how deep any of the hand goes in."""
    place, curl, thumb = solved
    at = moved(place, hand.posed(curl, thumb))
    d = solid.distance(at)
    parts = {"palm": (hand.part == 0) & hand.inner, "knuckles": (hand.part == 1) & hand.inner, "fingers": (hand.part == 2) & hand.inner, "tips": (hand.part == 3) & hand.inner, "thumb": (hand.part == 5) & ((hand.normals @ hand.pad) > 0.1)}
    return {n: (float(d[m].min()), float(np.median(d[m]))) for n, m in parts.items()} | {"deepest": float(-d.min())}


def faces_of(name):
    """Weapon `name` with its magazine in, in its own space: its points and its faces."""
    _, _, body, _, mag = next(w for w in weapons.WEAPONS if w[0] == name)
    B = Builder({"gun": 0})
    for parts in (body, mag):
        if parts:
            weapons.build_parts(B, parts, Vector(), Matrix.Identity(4), "gun")
    B.weld()
    B.bm.verts.index_update()
    points = [v.co.copy() for v in B.bm.verts]
    faces = [tuple(v.index for v in f.verts) for f in B.bm.faces]
    B.bm.free()
    return points, faces


def fit(body, armature, names=None):
    """Both hands of `body` (the soldier) closed on each weapon: {weapon: {side: (the hand, its place, curl, thumb)}},
    printing how well each sits."""
    hands = {side: Hand(body, armature, side) for side in "RL"}
    out = {}
    for name in names or HOLDS:
        points, faces = faces_of(name)
        out[name] = {}
        for side in "RL":
            spec = HOLDS[name][side]
            if spec is None:
                continue
            hand = hands[side]
            held = Solid(points, faces)
            if spec["over"]:
                other, *solved = out[name]["R"]
                n = len(points)
                skin = moved(solved[0], other.posed(*solved[1:]))
                held = Solid([*points, *map(tuple, skin)], [*faces, *(tuple(i + n for i in f) for f in other.faces)])
            solved = solve(hand, held, spec)
            out[name][side] = (hand, *solved)
            sits = report(hand, held, solved)
            deepest = sits.pop("deepest")
            joints = " ".join(f"{math.degrees(a):.0f}" for a in (*solved[1], *solved[2]))
            print(f"HOLD {name} {side}: " + ", ".join(f"{part} {near * 100:.1f} ({half * 100:.1f})" for part, (near, half) in sits.items()) + f" cm off, {deepest * 1000:.1f} mm in; joints {joints}")
    return out


# --------------------------------------------------------------------------------------------------
# Preview
# --------------------------------------------------------------------------------------------------
VIEWS = {"right": (-1.0, -0.12, 0.1), "left": (1.0, -0.12, 0.1), "under": (-0.25, -0.25, -1.0), "back": (-0.35, 1.0, 0.55)}


def preview(directory, names):
    """Draws the soldier's hands on each weapon from four sides, the right hand red and the left blue."""
    import bpy
    import dummy
    import people

    bpy.ops.wm.read_factory_settings(use_empty=True)
    people.BODIES = ["soldier_man"]
    groups = {n: i for i, n in enumerate([*dummy.PARENT, *people.STUMPS])}
    armature, bodies, _, _ = people.build(groups, [bpy.data.materials.new(n) for n in ("outfit", "gear", "skin", "uniform")], None, None)
    held = fit(bodies["soldier_man"], armature, names)
    scene = bpy.context.scene
    for obj in scene.objects:
        obj.hide_render = True
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "OBJECT"
    scene.display.shading.show_cavity = True
    scene.view_settings.view_transform = "Standard"
    scene.display.shading.background_type = "VIEWPORT"
    scene.display.shading.background_color = (0.55, 0.6, 0.65)
    scene.render.resolution_x = scene.render.resolution_y = 460
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    camera.data.type = "ORTHO"
    scene.collection.objects.link(camera)
    scene.camera = camera

    def show(points, faces, colour, smooth):
        mesh = bpy.data.meshes.new("shown")
        mesh.from_pydata([tuple(p) for p in points], [], faces)
        mesh.polygons.foreach_set("use_smooth", [smooth] * len(mesh.polygons))
        obj = bpy.data.objects.new("shown", mesh)
        obj.color = colour
        scene.collection.objects.link(obj)
        return obj

    for name, sides in held.items():
        shown = [show(*faces_of(name), (0.12, 0.14, 0.17, 1.0), False)]
        middles = []
        for side, (hand, place, curl, thumb) in sides.items():
            at = moved(place, hand.posed(curl, thumb))
            middles.append(at.mean(axis=0))
            shown.append(show(at, hand.faces, (0.85, 0.6, 0.45, 1.0) if side == "R" else (0.45, 0.65, 0.85, 1.0), True))
        middle = Vector(np.mean(middles, axis=0))
        camera.data.ortho_scale = max(0.3, float(np.ptp(np.array(middles), axis=0).max()) + 0.26)
        for view, way in VIEWS.items():
            way = Vector(way).normalized()
            camera.location = middle + way * 3
            camera.rotation_euler = (-way).to_track_quat("-Z", "Y").to_euler()
            scene.render.filepath = os.path.join(directory, f"{name}_{view}.png")
            bpy.ops.render.render(write_still=True)
        for obj in shown:
            bpy.data.objects.remove(obj)


if __name__ == "__main__" and "--preview" in sys.argv:
    preview(os.path.abspath(sys.argv[sys.argv.index("--preview") + 1]), sys.argv[sys.argv.index("--only") + 1].split(",") if "--only" in sys.argv else None)
