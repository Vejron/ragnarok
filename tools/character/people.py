"""
The game's people: men and women made by MPFB 2 (MakeHuman), fitted onto the game's own skeleton
(docs/PEOPLE.md). `mpfb_bodies.py` makes them, dressed for each look, into
`.cache/characters/mpfb/people.blend`; this reads that file, so the build needs no MPFB.

`build(groups, materials)` builds the target armature (the game's bone names, `dummy.PARENT`, standing in
a T-pose with the feet at the origin, facing -Y) and returns it with one skinned mesh per body and the
joints (metres). On the way, each look is:

- **stood in the T-pose** the clips are retargeted by. MPFB rests with its arms down at an angle and its
  legs apart; each of its bones is turned (`STRAIGHT`) so the arms stand out level and the legs straight,
  carrying its children with it, and every vertex follows its bones as skinning moves it. A woman is
  then fitted onto the man's joints: each bone moved to where his is, turned along his and stretched
  to his length, so every body shares one skeleton and every clip.
- **weighted to the game's bones** (`WEIGHTS`): MPFB's 53 bones folded onto the game's 39, at most four
  to a vertex. The weights stay smooth: a body bends at its joints as a person's does.
- **textured**: the body by its skin (`skin_<tone>_<sex>`, put on by the client per person), everything
  else from one atlas (`ATLAS`): the clothes in greys, coloured by their vertex colours (a uniform's
  olive, a civilian's own colour in `outfit`), the shoes, hair and eyes in their own colours.
- **dressed**: a soldier and an army officer in the uniform (`uniform.py`), whose colours and surface are
  pictures of its own, in place of MakeHuman's clothes, with what it hides of the body and the hair
  taken away (`bare`).
- **given its gear**: a police officer's cap, lofted over the body as measured (`Frame`). A police officer's and a medic's high-visibility vests are not built: they
  are painted over the shirt by the clients, where the shirt's pattern (`vest_pattern`) says, on a shirt
  marked with their role (`ROLE`).

Lengths are metres in the game's frame: x is the body's left, -y its front, z up.
"""

import math
import os

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Quaternion, Vector
from mathutils.bvhtree import BVHTree

import dummy
import uniform
from parts import MAT_GEAR, MAT_OUTFIT, MAT_SKIN, MAT_UNIFORM, Builder, srgb

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
#: What `mpfb_bodies.py` writes.
SOURCE = os.path.join(ROOT, ".cache", "characters", "mpfb", "people.blend")

#: The bodies the game draws, `body_<name>`, each MPFB's look of that name (or the one it borrows, `BORROWS`).
BODIES = [
    "soldier_man",
    "commander_man",
    "officer_man",
    "officer_woman",
    "medic_man",
    "medic_woman",
    "civilian_tee",
    "civilian_jacket",
    "civilian_shirt",
    "civilian_blouse",
    "civilian_sport",
    "civilian_jeans",
]
#: The bodies made from another's look, in colours and gear of their own: an army officer wears the
#: soldier's uniform.
BORROWS = {"commander_man": "soldier_man"}
#: The kinds of look that wear the soldiers' uniform (`uniform.py`), and which of them has the cap instead of the
#: helmet.
UNIFORMED, CAPPED = ("soldier", "commander"), "commander"
#: The look the skeleton is measured on: every other body is fitted onto its joints.
REFERENCE = "soldier_man"

# --------------------------------------------------------------------------------------------------
# The skeleton
# --------------------------------------------------------------------------------------------------
#: Where each of MPFB's bones points in the T-pose: the arms out level to their sides, the legs straight
#: down. The rest keep their turn from the bone they hang from.
STRAIGHT = {}
for _s, _x in (("l", 1.0), ("r", -1.0)):
    STRAIGHT.update({f"upperarm_{_s}": (_x, 0, 0), f"lowerarm_{_s}": (_x, 0, 0), f"hand_{_s}": (_x, 0, 0), f"thigh_{_s}": (0, 0, -1), f"calf_{_s}": (0, 0, -1)})

#: How much of the fan MakeHuman's hand spreads its fingers in is closed: the index, the ring and the little finger
#: turn this share of the way to lying along the middle one, so that they close on a grip side by side.
FINGERS_TOGETHER = 0.85

#: Which of the game's bones each of MPFB's weighs on. The game's hand bends its four fingers together at three
#: joints, the knuckles (`palm`), the middle of the fingers (`fingers`) and their ends (`tips`), and its thumb at two.
WEIGHTS = {"Root": "root", "pelvis": "hips", "spine_01": "spine", "spine_02": "spine", "spine_03": "chest", "neck_01": "neck", "head": "head"}
for _s, _g in (("l", "L"), ("r", "R")):
    WEIGHTS.update(
        {
            f"clavicle_{_s}": f"clavicle_{_g}",
            f"upperarm_{_s}": f"upper_arm_{_g}",
            f"lowerarm_{_s}": f"forearm_{_g}",
            f"hand_{_s}": f"hand_{_g}",
            f"thumb_01_{_s}": f"thumb_{_g}",
            f"thumb_02_{_s}": f"thumb2_{_g}",
            f"thumb_03_{_s}": f"thumb2_{_g}",
            f"thigh_{_s}": f"thigh_{_g}",
            f"calf_{_s}": f"shin_{_g}",
            f"foot_{_s}": f"foot_{_g}",
            f"ball_{_s}": f"foot_{_g}",
        }
    )
    for _f in ("index", "middle", "ring", "pinky"):
        WEIGHTS.update({f"{_f}_01_{_s}": f"palm_{_g}", f"{_f}_02_{_s}": f"fingers_{_g}", f"{_f}_03_{_s}": f"tips_{_g}"})

#: The most bones a vertex follows, as both clients skin.
INFLUENCES = 4

#: How much of the upper arm a lost arm keeps, and of the thigh a lost leg: the arm comes off just
#: below the shoulder, the leg through the middle of the thigh.
ARM_STUB = 0.35
LEG_STUB = 0.5
#: The ends where a limb or the head comes off, each on a bone of its own (`stump_<bone>`, a
#: child of the bone it rides) at the cut, `share` of the way down the bone that is cut through from
#: its top joint to its bottom one. Each end bone rests shrunk to nothing (the build's export gives
#: it a scale of 0 and no tracks), so no end shows until a client grows it.
#:
#: - The body's end (`body`): once the limb is lost, the client squashes the bone that is cut along its
#:   length to `share` of it, so the stub is that long, folds what hung below it into the stub's end,
#:   and grows the end there (`hideLimbs`, `gibs::fold`). The clients read the share from where the end
#:   bone is. The head comes off with its neck, at the neck's root.
#: - The thrown piece's own end (`piece`): it rides the piece, which is cut out of the mesh as it was
#:   bound (`splitLimbs`, `gibs::cut`): the cut bone's skin past the end goes with the piece below.
#:
#: (end bone, the bone it rides, the cut bone's top joint, its bottom joint, share, the bones of what
#: comes off, whose end it is.)
STUMP_CUTS = [("stump_chest", "chest", "chest", "neck", 1.0, ("neck", "head"), "body")]
for _s in ("L", "R"):
    _arm = tuple(f"{b}_{_s}" for b in ("forearm", "hand", "palm", "fingers", "tips", "thumb", "thumb2"))
    _leg = (f"shin_{_s}", f"foot_{_s}")
    STUMP_CUTS += [
        (f"stump_upper_arm_{_s}", f"upper_arm_{_s}", f"upper_arm_{_s}", f"forearm_{_s}", ARM_STUB, _arm, "body"),
        (f"stump_forearm_{_s}", f"forearm_{_s}", f"upper_arm_{_s}", f"forearm_{_s}", ARM_STUB, _arm, "piece"),
        (f"stump_thigh_{_s}", f"thigh_{_s}", f"thigh_{_s}", f"shin_{_s}", LEG_STUB, _leg, "body"),
        (f"stump_shin_{_s}", f"shin_{_s}", f"thigh_{_s}", f"shin_{_s}", LEG_STUB, _leg, "piece"),
    ]
#: The end bones, in the order they are added after the game's skeleton (`dummy.PARENT`).
STUMPS = [cut[0] for cut in STUMP_CUTS]


def depth(bone):
    d = 0
    while bone.parent:
        bone, d = bone.parent, d + 1
    return d


class Pose:
    """A look's rig stood in the T-pose: each bone's head, tail and turn, from MPFB's rest."""

    def __init__(self, rig):
        mw = rig.matrix_world
        self.rest = {}
        self.head, self.tail, self.turn = {}, {}, {}
        moved = {}
        for b in sorted(rig.data.bones, key=depth):
            h, t = mw @ b.head_local, mw @ b.tail_local
            self.rest[b.name] = (h, t)
            if b.parent:
                pm, pr = moved[b.parent.name]
            else:
                pm, pr = Matrix.Identity(4), Quaternion()
            head = pm @ h
            way = pr @ (t - h).normalized()
            want = STRAIGHT.get(b.name)
            turn = (way.rotation_difference(Vector(want)) if want else self.together(b, way, pr, mw)) @ pr
            m = Matrix.Translation(head) @ turn.to_matrix().to_4x4() @ Matrix.Translation(-h)
            moved[b.name] = (m, turn)
            self.head[b.name] = head
            self.tail[b.name] = head + turn @ (t - h)
            self.turn[b.name] = turn

    @staticmethod
    def together(b, way, turn, mw):
        """The turn that brings finger `b` in beside the middle one (`FINGERS_TOGETHER`): about the way through the
        palm, which is up and down in the T-pose. Nothing for any other bone. `way` is where the finger points and
        `turn` the hand's turn from MPFB's rest."""
        finger, _, rest = b.name.partition("_01_")
        if finger not in ("index", "ring", "pinky") or not rest:
            return Quaternion()
        beside = b.id_data.bones[f"middle_01_{rest}"]
        middle = turn @ (mw @ beside.tail_local - mw @ beside.head_local)
        out = math.atan2(way.x * middle.y - way.y * middle.x, way.x * middle.x + way.y * middle.y)
        return Quaternion((0, 0, 1), out * FINGERS_TOGETHER)

    def onto(self, ref):
        """Each bone's skinning matrix from MPFB's rest: stood in the T-pose, then moved, turned and
        stretched onto `ref`'s bone of the same name (`self` for the reference itself)."""
        out = {}
        for name, (h, t) in self.rest.items():
            axis = (t - h).normalized()
            length = (t - h).length
            to = ref.tail[name] - ref.head[name]
            s = to.length / length if length > 1e-6 else 1.0
            stretch = Matrix.Identity(3) + (s - 1.0) * Matrix([[a * b for b in axis] for a in axis])
            turn = self.turn[name]
            mine = turn @ axis
            fix = mine.rotation_difference(to.normalized()) if to.length > 1e-6 else Quaternion()
            m3 = (fix @ turn).to_matrix() @ stretch
            out[name] = Matrix.Translation(ref.head[name]) @ m3.to_4x4() @ Matrix.Translation(-h)
        return out


def joints_of(ref):
    """The game's joints, metres, from the reference body stood in the T-pose."""
    H = ref.head
    hips = Vector((0.0, (H["thigh_l"].y + H["thigh_r"].y) / 2, (H["thigh_l"].z + H["thigh_r"].z) / 2))
    spine = H["spine_01"].copy()
    j = {
        "root": Vector(),
        "hips": hips,
        "pelvis": (hips + spine) / 2,
        "spine": spine,
        "chest": H["spine_03"].copy(),
        "neck": H["neck_01"].copy(),
        "head": H["head"].copy(),
    }
    for s, g in (("l", "L"), ("r", "R")):
        j.update(
            {
                f"clavicle_{g}": H[f"clavicle_{s}"].copy(),
                f"upper_arm_{g}": H[f"upperarm_{s}"].copy(),
                f"forearm_{g}": H[f"lowerarm_{s}"].copy(),
                f"hand_{g}": H[f"hand_{s}"].copy(),
                f"palm_{g}": H[f"middle_01_{s}"].copy(),
                f"fingers_{g}": H[f"middle_02_{s}"].copy(),
                f"tips_{g}": H[f"middle_03_{s}"].copy(),
                f"thumb_{g}": H[f"thumb_01_{s}"].copy(),
                f"thumb2_{g}": H[f"thumb_02_{s}"].copy(),
                f"thigh_{g}": H[f"thigh_{s}"].copy(),
                f"shin_{g}": H[f"calf_{s}"].copy(),
                f"foot_{g}": H[f"foot_{s}"].copy(),
            }
        )
    for name in ("chest", "neck", "head", "spine"):
        j[name].x = 0.0
    return j


# --------------------------------------------------------------------------------------------------
# Meshes
# --------------------------------------------------------------------------------------------------
def weights_of(obj, bones):
    """`obj`'s weights as an array, a row a vertex and a column for each of `bones` (MPFB's)."""
    index = {name: i for i, name in enumerate(bones)}
    by_group = {g.index: index[g.name] for g in obj.vertex_groups if g.name in index}
    w = np.zeros((len(obj.data.vertices), len(bones)), np.float64)
    for v in obj.data.vertices:
        for g in v.groups:
            col = by_group.get(g.group)
            if col is not None:
                w[v.index, col] += g.weight
    return w


def skin(coords, w, matrices):
    """Moves `coords` (n×3) by each bone's matrix, blended by the weights `w` (n×bones)."""
    total = w.sum(axis=1, keepdims=True)
    lone = total[:, 0] < 1e-6
    w = np.where(total > 1e-6, w / np.maximum(total, 1e-9), 0.0)
    h = np.hstack([coords, np.ones((len(coords), 1))])
    out = np.zeros_like(coords)
    for col, m in enumerate(matrices):
        if not w[:, col].any():
            continue
        out += w[:, col : col + 1] * (h @ np.array(m).T)[:, :3]
    out[lone] = coords[lone]
    return out


def ours(w, bones, groups):
    """MPFB's weights (n×bones) folded onto the game's bones (`WEIGHTS`): at most `INFLUENCES` a
    vertex, adding up to one. Returns (n×groups)."""
    out = np.zeros((len(w), len(groups)), np.float64)
    for col, name in enumerate(bones):
        out[:, groups[WEIGHTS.get(name, "root")]] += w[:, col]
    if out.shape[1] > INFLUENCES:
        keep = np.argsort(-out, axis=1)[:, :INFLUENCES]
        mask = np.zeros_like(out, bool)
        np.put_along_axis(mask, keep, True, axis=1)
        out = np.where(mask, out, 0.0)
    total = out.sum(axis=1, keepdims=True)
    return np.where(total > 1e-6, out / np.maximum(total, 1e-9), 0.0)


def decimate(obj, most, only=None):
    """Coarsens `obj` to at most `most` vertices, keeping its seams, groups and UVs; with `only`, a share for each
    vertex, taking none away where it is nought."""
    n = len(obj.data.vertices)
    if n <= most:
        return
    mod = obj.modifiers.new("Decimate", "DECIMATE")
    mod.ratio = most / n
    if only is not None:
        group = obj.vertex_groups.new(name="thin")
        for v in np.nonzero(only)[0]:
            group.add([int(v)], float(only[v]), "REPLACE")
        mod.vertex_group = group.name
    mod.use_collapse_triangulate = False
    with bpy.context.temp_override(object=obj, active_object=obj):
        bpy.ops.object.modifier_apply(modifier=mod.name)
    if only is not None:
        obj.vertex_groups.remove(obj.vertex_groups["thin"])


def drop(obj, hidden):
    """Takes away the vertices of `obj` that `hidden` says so of, by their places."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if hidden(v.co)], context="VERTS")
    bm.to_mesh(obj.data)
    bm.free()


def bare(obj, piece, brim):
    """Takes away what the uniform hides of a body's skin or its hair, and thins what is left of it: the neck under the
    collar, and the hair over the helmet's or the cap's `brim`, a height. The hands keep fewer faces than MakeHuman's."""
    if piece == "body":
        drop(obj, lambda at: at.z < NECK_BARE + 0.06 * (abs(at.x) > 0.066) and abs(at.x) < 0.3)
        hands = np.array([abs(v.co.x) > 0.69 for v in obj.data.vertices])
        decimate(obj, len(hands) - hands.sum() + HANDS_MOST, hands)
    elif piece == "hair":
        drop(obj, lambda at: at.z > brim)
        decimate(obj, HAIR_BARE)


def cut_above(obj, z):
    """Takes away what of `obj` is over `z` metres: a shoe's sock where trousers come down over it."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    gone = [v for v in bm.verts if (obj.matrix_world @ v.co).z > z]
    bmesh.ops.delete(bm, geom=gone, context="VERTS")
    bm.to_mesh(obj.data)
    bm.free()


def diffuse_of(obj):
    """The image `obj`'s MPFB material colours it by."""
    for mat in obj.data.materials:
        if not mat or not mat.node_tree:
            continue
        images = [n.image for n in mat.node_tree.nodes if n.type == "TEX_IMAGE" and n.image]
        for img in images:
            name = img.name.lower()
            if "normal" not in name and "_ao" not in name and "bump" not in name and "spec" not in name:
                return img
    return None


# --------------------------------------------------------------------------------------------------
# The atlas
# --------------------------------------------------------------------------------------------------
#: The atlas's size, pixels: the clothes, shoes, hair and eyes of every body.
ATLAS = (2048, 1280)
#: How big each kind of image is in it, pixels, square.
SLOT = {"clothes": 512, "shoes": 256, "hair": 256, "eyes": 128}
#: Pixels round each image in the atlas, its edge repeated, so a far-off mip does not bleed its
#: neighbour in.
MARGIN = 4
#: The flat patches in the atlas: white, what the gear's vertex colours (and an end's) are drawn
#: over. (name, colour).
PATCHES = [("white", (1.0, 1.0, 1.0))]
PATCH = 32
#: What a greyed image's median is brought to: light, so a tint over it keeps its colour.
GREY_MEDIAN = 0.82
#: The pictures (by the item they dress) greyed by the median of their cloth alone. The jacket's is
#: mostly black round its pieces, which brought its median near nothing and blew the cloth out white,
#: losing its pockets and seams. The shirt the uniforms are made of has black round it too, but measured
#: so its stripes come out dark pinstripes; it is left faint.
UNBLACK = ("male_casualsuit05",)
#: How much of a suit's ambient occlusion (MakeHuman's `ao_<item>`) is baked into its picture: 1 is
#: all of it, the shade under a jacket's edge, in the armpits and round the collar.
OCCLUSION = 1.0
#: The size, pixels, an occlusion map is read at before it is scaled to its slot: its black outside
#: the cloth is lifted to white there, finely enough that the cloth's edges keep no dark rim.
OCCLUSION_READ = 2048


def pixels(img, size):
    """`img` scaled to `size`² pixels, as a (size, size, 4) float array, rows from the bottom."""
    copy = img.copy()
    copy.scale(size, size)
    px = np.array(copy.pixels[:], np.float32).reshape(size, size, 4)
    bpy.data.images.remove(copy)
    return px


def occlusion(img, size):
    """`img`, an ambient-occlusion map, as a (size, size) array of how much light reaches each pixel,
    rows from the bottom. MakeHuman's maps are black outside the cloth; that is made white, so a
    mip or a filtered edge does not darken the cloth's seams."""
    read = min(OCCLUSION_READ, img.size[0])
    copy = img.copy()
    copy.scale(read, read)
    ao = np.array(copy.pixels[:], np.float32).reshape(read, read, 4)[..., 0]
    bpy.data.images.remove(copy)
    ao = np.where(ao < 0.02, 1.0, ao)
    out = bpy.data.images.new("occlusion", read, read, alpha=False, float_buffer=True)
    out.pixels.foreach_set(np.repeat(ao[..., None], 4, axis=2).ravel())
    out.scale(size, size)
    ao = np.array(out.pixels[:], np.float32).reshape(size, size, 4)[..., 0]
    bpy.data.images.remove(out)
    return 1.0 - OCCLUSION * (1.0 - ao)


def greyed(px, unblack=False):
    """`px` in greys, its median brought to `GREY_MEDIAN`: the folds and seams kept, the colour taken
    away for vertex colours (or a tint) to put back. With `unblack`, the median is of the cloth alone,
    not the black round its pieces (`UNBLACK`)."""
    lum = px[..., 0] * 0.2126 + px[..., 1] * 0.7152 + px[..., 2] * 0.0722
    covered = px[..., 3] > 0.5
    if unblack:
        covered &= lum > 0.02
    median = float(np.median(lum[covered])) if covered.any() else 0.5
    lum = np.clip(lum * (GREY_MEDIAN / max(median, 1e-3)), 0.0, 1.0)
    out = px.copy()
    out[..., 0] = out[..., 1] = out[..., 2] = lum
    return out


def unlogo(px, size, u0, v0, u1, v1):
    """Paints over the logo in (u0, v0)-(u1, v1) of `px` (rows from the bottom, so v from the top is
    flipped) with the median of the cloth in a band round it."""
    x0, x1 = int(u0 * size), int(u1 * size)
    y0, y1 = size - int(v1 * size), size - int(v0 * size)
    band = 6
    ring = np.concatenate(
        [px[max(y0 - band, 0) : y0, x0:x1].reshape(-1, 4), px[y1 : y1 + band, x0:x1].reshape(-1, 4), px[y0:y1, max(x0 - band, 0) : x0].reshape(-1, 4), px[y0:y1, x1 : x1 + band].reshape(-1, 4)]
    )
    px[y0:y1, x0:x1] = np.median(ring, axis=0)


class Atlas:
    """The atlas being packed: each image's place in it, rows from the top, and its pixels. Images are
    squares of powers of two, placed biggest first, each in a free square split in four until it fits."""

    def __init__(self):
        w, h = ATLAS
        self.px = np.zeros((h, w, 4), np.float32)
        self.px[..., 3] = 1.0
        self.places = {}
        # The free squares: (x, y, size), rows from the top.
        self.free = []
        y = 0
        while y < h:
            size = 1 << int(math.log2(min(w, h - y)))
            self.free += [(x, y, size) for x in range(0, w, size)]
            y += size

    def place(self, size):
        fits = sorted((f for f in self.free if f[2] >= size), key=lambda f: (f[2], f[1], f[0]))
        if not fits:
            raise RuntimeError(f"The atlas is full ({ATLAS}): make it bigger or the images smaller.")
        x, y, s = fits[0]
        self.free.remove(fits[0])
        while s > size:
            s //= 2
            self.free += [(x + s, y, s), (x, y + s, s), (x + s, y + s, s)]
        return x, y

    def add(self, key, img, size, grey_it, ao=None):
        """Puts `img` in at `size`² pixels (darkened by the occlusion map `ao`, if any, then greyed if
        `grey_it`) and returns its place."""
        if key in self.places:
            return self.places[key]
        x, y = self.place(size)
        inner = size - 2 * MARGIN
        px = pixels(img, inner)
        if ao is not None:
            px[..., :3] *= occlusion(ao, inner)[..., None]
        if grey_it:
            px = greyed(px, key.startswith(UNBLACK))
        for u0, v0, u1, v1 in LOGOS.get(key, ()):
            unlogo(px, inner, u0, v0, u1, v1)
        px[..., 3] = 1.0
        # Rows from the top in the atlas; Blender's pixels are from the bottom.
        padded = np.pad(px[::-1], ((MARGIN, MARGIN), (MARGIN, MARGIN), (0, 0)), mode="edge")
        self.px[y : y + size, x : x + size] = padded
        self.places[key] = (x + MARGIN, y + MARGIN, inner)
        return self.places[key]

    def patch(self, name, colour):
        x, y = self.place(PATCH)
        self.px[y : y + PATCH, x : x + PATCH, :3] = colour
        self.places[name] = (x + PATCH // 4, y + PATCH // 4, PATCH // 2)
        return self.places[name]

    def uv(self, key, u, v):
        """Where (u, v) of the image `key` lands in the atlas, Blender's UVs (v up)."""
        x, y, size = self.places[key]
        w, h = ATLAS
        return (x + u * size) / w, 1.0 - (y + (1.0 - v) * size) / h

    def image(self, name):
        w, h = ATLAS
        img = bpy.data.images.new(name, w, h, alpha=True)
        img.pixels.foreach_set(self.px[::-1].ravel())
        img.pack()
        return img


# --------------------------------------------------------------------------------------------------
# What each look wears
# --------------------------------------------------------------------------------------------------
NAVY = dummy.NAVY
#: The colour of each look's clothes, drawn over their greys, but the uniform's (`uniform.py`): (top, legs). `None` is the person's own
#: colour (`outfit`, tinted by the client).
CLOTHES = {
        "officer": (srgb(0x2A3550), srgb(0x1F2638)),
    "medic": (srgb(0x2E5A3A), srgb(0x24302A)),
    "civilian_tee": (None, srgb(0x5A7AA8)),
    "civilian_jacket": (None, srgb(0x5A7AA8)),
    "civilian_shirt": (None, srgb(0x3C3F48)),
    "civilian_blouse": (None, srgb(0x4A4E55)),
    "civilian_sport": (None, srgb(0x2C2C30)),
    "civilian_jeans": (None, srgb(0x5A7AA8)),
}
#: The mark on the shirt of a look that wears a high-visibility vest over it, in the alpha of its
#: vertex colours (1 elsewhere): the clients paint the vest's colours for that role where the shirt's
#: pattern says (`VEST`). The uniform's mark, which says that it is dyed, is `uniform.MARK`.
ROLE = {"officer": 0.5, "medic": 0.25}
#: The levels of the vest's pattern, in the alpha of the shirt's picture in the atlas (1 elsewhere):
#: the vest, the cross on its back and its two reflective bands. The clients blend the colours of the
#: levels a picture read between pixels falls between (`standard.wgsl.ts`, the Quest's `world.wgsl`),
#: so each part of the vest is next to the vest in this order and the edges are smooth: an officer's
#: vest is yellow with grey bands and no cross, a medic's green-yellow with grey bands and a white cross.
VEST = {"vest": 0.8, "cross": 0.6, "band": 0.4}
#: The looks whose fitted shirt the pattern is drawn from, one for each shirt.
PATTERNED = ("officer_man", "officer_woman")
#: How many pixels past its triangles the pattern is carried into the atlas's gutters, so a picture
#: read between pixels at a seam does not take in the cloth's level.
VEST_BLEED = 6
#: How far inside the trunk's side the vest's side and armholes are, metres.
VEST_INSET = 0.02
#: The colour drawn over a look's hair, where its hair's own is not right for it (a white bob).
HAIR = {"civilian_blouse": srgb(0x5A3A26), "civilian_jeans": srgb(0xC9A66B)}
#: Logos printed on MakeHuman's clothes, painted over with the cloth round them: (image, [(u0, v0, u1,
#: v1)]), fractions of the image from its top left.
LOGOS = {
    "female_casualsuit01_diffuse.png": [(0.70, 0.17, 0.885, 0.34)],
    "male_casualsuit06_diffuse.png": [(0.17, 0.09, 0.66, 0.21)],
}
#: Looks whose shoes keep their socks: bare legs over them.
SOCKS = {"civilian_blouse"}
#: How high a shoe reaches once its sock is cut away under trousers, metres.
SHOE_TOP = 0.13
#: The most vertices a pair of shoes and a head of hair keep.
SHOES_MOST, HAIR_MOST = 500, 700
#: The same of the hair seen under a helmet or a cap, and of a soldier's two hands; and how far down the uniform's
#: collar the neck goes, metres.
HAIR_BARE, HANDS_MOST, NECK_BARE = 190, 420, 1.395
#: The coarser copies of each body, `body_<name>_lod<n>`, drawn further off: the most vertices each keeps.
LODS = {1: 1500, 2: 400}
#: How far over the head's joint (the base of the skull) the middle of the head is, metres, measured on
#: the reference body by `build`: where the client puts a seated person's head point.
HEAD_MIDDLE = 0.0


def suit(src):
    """Whether `src` is a suit of clothes (drawn in greys under its colours), not a pair of shoes."""
    return src["piece"] == "clothes" and not src["item"].startswith("shoes")


def kind_of(name):
    return name.rsplit("_", 1)[0] if name.endswith(("_man", "_woman")) else name


class Frame:
    """A fitted body measured for its gear: the chest's sections (as `dummy.CHEST`) and the head's box,
    from what it wears over its bones."""

    def __init__(self, pieces, joints):
        verts = []  # (position, dominant game bone)
        for coords, w, groups_inv in pieces:
            dom = np.argmax(w, axis=1)
            for p, d in zip(coords, dom):
                verts.append((p, groups_inv[d]))
        trunk = np.array([p for p, b in verts if b in ("spine", "chest", "hips", "pelvis", "neck") or b.startswith("clavicle")])
        head = np.array([p for p, b in verts if b == "head"])
        self.hips_z = joints["hips"].z
        self.neck_z = joints["neck"].z
        self.shoulder = joints["upper_arm_L"]
        rows = []
        for z in np.linspace(self.hips_z + 0.1, self.neck_z - 0.005, 14):
            near = trunk[np.abs(trunk[:, 2] - z) < 0.012]
            if len(near) < 6:
                continue
            x, y = near[:, 0], near[:, 1]
            # The trunk's width without the arms: as far out as the shoulder joint.
            x = x[np.abs(x) < self.shoulder.x - 0.02]
            rows.append((float(z), float((y.min() + y.max()) / 2), float(np.abs(x).max()) if len(x) else 0.1, float((y.max() - y.min()) / 2), 0.4))
        self.chest = rows
        self.head_lo, self.head_hi = float(head[:, 2].min()), float(head[:, 2].max())
        self.head_w = float(np.abs(head[:, 0]).max())
        self.head_y = (float(head[:, 1].min()), float(head[:, 1].max()))
        self.joints = joints

    def z(self, dz):
        """A dummy's height (`dummy.py`, hips 0.875 m to neck 1.42 m) on this body."""
        return self.hips_z + (dz - dummy.HIP_Z) * (self.neck_z - self.hips_z) / (dummy.NECK_Z - dummy.HIP_Z)

    def head_map(self):
        """The dummy's head, chin to crown, onto this one's: a matrix for gear made on the dummy's."""
        d_lo, d_hi, d_w, d_d = 1.445, dummy.HEIGHT, 0.082, 0.105
        sz = (self.head_hi - self.head_lo) / (d_hi - d_lo)
        sx = self.head_w / d_w
        sy = (self.head_y[1] - self.head_y[0]) / 2 / d_d
        cy = (self.head_y[0] + self.head_y[1]) / 2
        return Matrix.Translation((0, cy, self.head_lo)) @ Matrix.Diagonal((sx, sy, sz, 1.0)) @ Matrix.Translation((0, -0.0, -d_lo))


#: The colours where a limb or the head comes off, linear: the bone, its marrow, and the cut flesh
#: closing a thrown piece.
BONE = (0.80, 0.74, 0.60, 1.0)
MARROW = (0.24, 0.015, 0.015, 1.0)
FLESH = (0.30, 0.035, 0.03, 1.0)
#: The radius of the bone in each cut, by the bone cut through, metres: the spine's at the neck, a
#: humerus, a femur.
BONE_R = {"chest": 0.012, "upper_arm": 0.012, "thigh": 0.017}
#: How far the bone runs back into the stump and stands out of it, metres.
BONE_IN = 0.025
BONE_OUT = 0.03


def measure_cut(pieces, joints, top, bottom, share, gone, closes):
    """Where an end goes and how big the cut is, from the body as it was fitted (`pieces`): (centre,
    the way out of the end, the cut's radius, metres).

    The body's end: once what comes off is lost, the bone that is cut is squashed to `share` of its
    length and everything below folds into the cut point on the bone's line, so the stub narrows to
    there and the bone stands out of it there.

    The thrown piece's end stands across the cut bone at the cut, closing the piece from above."""
    a, e = joints[top], joints[bottom]
    down = (e - a).normalized()
    cut = a.lerp(e, share)
    if closes == "body":
        return cut, down, 0.0
    w = np.array(down)
    rows = []  # (along `down` from the bottom joint, the way out xyz)
    for coords, weights, inv in pieces:
        cols = [i for i, name in inv.items() if name in gone or name == top]
        # Only what the cut bone and what comes off move: not the other limbs, nor the trunk beside them.
        mine = weights[:, cols].sum(axis=1)
        d = coords - np.array(e)
        along = d @ w
        across = d - np.outer(along, w)
        rows.append(np.column_stack([along, across])[mine > 0.5])
    rows = np.concatenate(rows)
    rows = rows[np.linalg.norm(rows[:, 1:4], axis=1) < 0.12]
    ring = rows[np.abs(rows[:, 0] + (e - cut).length) < 0.015]
    r = float(np.percentile(np.linalg.norm(ring[:, 1:4] - ring[:, 1:4].mean(axis=0), axis=1), 80)) if len(ring) else 0.04
    print(f"  piece end on {top} {share:.2f} down: {r:.3f} m round")
    return cut, -down, r


def bone_end(b, centre, way, r, bone, bone_r, seed, sides=6):
    """Where a limb comes off, bound to `bone`: the bone standing out along `way` from `centre`, in the
    middle of the cut, broken off jagged with its marrow showing. A thrown piece's end (`r` above 0)
    is closed across too, by a flat disc of cut flesh `r` round (metres)."""
    rng = np.random.default_rng(seed)
    w = Vector(way).normalized()
    u = w.orthogonal().normalized()
    v = w.cross(u)
    colour = {}
    verts = []
    faces = []

    def loop(t, rr, jag, c):
        out = []
        for i in range(sides):
            a = (i + 0.5) / sides * 2 * math.pi
            lift = jag * float(rng.uniform(-1, 1))
            vert = b.bm.verts.new(centre + w * (t + lift) + (u * math.cos(a) + v * math.sin(a)) * rr)
            colour[vert] = c
            out.append(vert)
        verts.extend(out)
        return out

    tube = [loop(-BONE_IN, bone_r, 0.0, BONE), loop(BONE_OUT, bone_r, 0.006 * bone_r / 0.012, BONE)]
    faces.append(b.bm.faces.new(tube[0][::-1]))
    for i in range(sides):
        k = (i + 1) % sides
        faces.append(b.bm.faces.new((tube[0][i], tube[0][k], tube[1][k], tube[1][i])))
    marrow = b.bm.verts.new(centre + w * (BONE_OUT - 0.004))
    colour[marrow] = MARROW
    verts.append(marrow)
    for i in range(sides):
        faces.append(b.bm.faces.new((tube[1][i], tube[1][(i + 1) % sides], marrow)))
    if r > 0:
        disc = loop(0.0, r, 0.0, FLESH)
        middle = b.bm.verts.new(centre)
        colour[middle] = FLESH
        verts.append(middle)
        n = len(disc)
        for i in range(n):
            faces.append(b.bm.faces.new((disc[i], disc[(i + 1) % n], middle)))
    bmesh.ops.recalc_face_normals(b.bm, faces=faces)

    def paint(vert):
        return colour[vert]

    paint.per_vertex = True
    b.finish(verts, bone, MAT_GEAR, paint)


def ends(pieces, joints, groups, sides=6):
    """Every end (`STUMP_CUTS`) of a body fitted as `pieces`, each on its own end bone."""
    b = Builder(groups)
    for k, (name, on, top, bottom, share, gone, closes) in enumerate(STUMP_CUTS):
        centre, way, r = measure_cut(pieces, joints, top, bottom, share, gone, closes)
        base = top[:-2] if top[-2:] in ("_L", "_R") else top
        bone_end(b, centre, way, r, name, BONE_R[base], seed=k, sides=sides)
    return b


def add_stumps(target, joints):
    """Adds the end bones (`STUMP_CUTS`) to the target armature, each at its cut, turned as the bone
    it rides."""
    bpy.context.view_layer.objects.active = target
    bpy.ops.object.mode_set(mode="EDIT")
    bones = target.data.edit_bones
    for name, on, top, bottom, share, _, _ in STUMP_CUTS:
        eb = bones.new(name)
        eb.head = joints[top].lerp(joints[bottom], share)
        eb.tail = eb.head + (bones[on].tail - bones[on].head).normalized() * 0.05
        eb.roll = bones[on].roll
        eb.parent = bones[on]
        eb.use_connect = False
    bpy.ops.object.mode_set(mode="OBJECT")
    for name in STUMPS:
        target.pose.bones[name].rotation_mode = "QUATERNION"


def head_gear(b, frame, make):
    """Makes head gear with `make(b)` on the dummy's head, then fits it onto this body's."""
    b.bm.verts.ensure_lookup_table()
    start = len(b.bm.verts)
    make(b)
    b.bm.verts.ensure_lookup_table()
    m = frame.head_map()
    for v in b.bm.verts[start:]:
        v.co = m @ v.co


def gear(look, frame, groups):
    """The gear `look` wears over its clothes, lofted over the body as `frame` measures it."""
    kind = kind_of(look)
    b = Builder(groups)
    saved = dummy.CHEST
    dummy.CHEST = frame.chest
    Z = frame.z
    try:
        if kind == "officer":
            head_gear(b, frame, dummy.police_cap)
    finally:
        dummy.CHEST = saved
    return b


# --------------------------------------------------------------------------------------------------
# Building
# --------------------------------------------------------------------------------------------------
def load():
    """Brings the looks and the skins in from `SOURCE`: {body name: collection}, one for each body that
    borrows another's as well."""
    if not os.path.exists(SOURCE):
        raise SystemExit(f"The people's source is not at {SOURCE}: run tools/character/mpfb_bodies.py (docs/PEOPLE.md).")
    with bpy.data.libraries.load(SOURCE, link=False) as (src, dst):
        dst.collections = [c for c in src.collections if c.startswith("look_")]
        dst.images = [i for i in src.images if i.startswith(("skin_", "ao_", "normal_"))]
    for col in dst.collections:
        bpy.context.scene.collection.children.link(col)
    looks = {c.name[len("look_") :]: c for c in dst.collections}
    return looks | {body: looks[look] for body, look in BORROWS.items()}


def skins(size=1024):
    """The skin images, each scaled to `size`²: {`skin_<tone>_<sex>`: image}."""
    out = {}
    for img in bpy.data.images:
        if img.name.startswith("skin_") and img.name.count("_") == 2:
            if tuple(img.size) != (size, size):
                img.scale(size, size)
            img.pack()
            out[img.name] = img
    return out


def fitted(src, bones, matrices, groups):
    """`src`'s points stood in the T-pose on the shared skeleton, and what they weigh on of the game's bones."""
    at = np.zeros(len(src.data.vertices) * 3)
    src.data.vertices.foreach_get("co", at)
    w = weights_of(src, bones)
    return skin(at.reshape(-1, 3), w, matrices), ours(w, bones, groups)


def tailored(look, rig, ref, joints, groups):
    """The uniform (`uniform.Uniform`) made for the soldier, whose `look` and `rig` these are."""
    inv = {i: name for name, i in groups.items()}
    bones = [b.name for b in rig.data.bones]
    matrices = Pose(rig).onto(ref)
    worn = {}
    for src in look.objects:
        if src.type == "MESH":
            worn[src["item"] if src["piece"] == "clothes" else src["piece"]] = (src.data, *fitted(src, bones, [matrices[name] for name in bones], groups))
    frame = Frame([(at, on, inv) for _, at, on in worn.values()], joints)
    me, at, _ = worn["body"]
    face = BVHTree.FromPolygons([tuple(p) for p in at], [tuple(p.vertices) for p in me.polygons])
    return uniform.Uniform(uniform.Wearer(worn[uniform.SUIT], worn[uniform.SHOES], face, frame.head_map()), groups)


def build(groups, materials, surface=None, keep=None):
    """The target armature, {body name: skinned mesh object}, the joints (metres), and the textures
    {name: image} (the atlas, the uniform and the skins). `materials` are (outfit, gear, skin, uniform). The
    uniform's surface is baked to `<surface>.normal.ktx2` and `<surface>.surface.ktx2` (`uniform.Uniform.bake`);
    without `surface` it is not baked, and has its colours in its vertex colours. `keep` is a directory for
    the bake's PNGs."""
    looks = load()
    rigs = {name: next(o for o in col.objects if o.type == "ARMATURE") for name, col in looks.items()}
    ref = Pose(rigs[REFERENCE])
    joints = joints_of(ref)
    target = dummy.build_armature(joints)
    add_stumps(target, joints)
    inv = {i: name for name, i in groups.items()}
    fatigues = tailored(looks["soldier_man"], rigs["soldier_man"], ref, joints, groups)
    if surface:
        fatigues.lay_out()
        painted = fatigues.bake(surface, keep)

    atlas = Atlas()
    wanted = {}
    for look in BODIES:
        for src in looks[look].objects:
            if src.type == "MESH" and src["piece"] != "body" and not (kind_of(look) in UNIFORMED and src["piece"] == "clothes"):
                img = diffuse_of(src)
                if img:
                    kind_slot = "shoes" if src["item"].startswith("shoes") else src["piece"]
                    wanted[img.name] = (img, SLOT[kind_slot], suit(src), bpy.data.images.get(f"ao_{src['item']}"))
    for key, (img, size, grey_it, ao) in sorted(wanted.items(), key=lambda kv: -kv[1][1]):
        atlas.add(key, img, size, grey_it, ao)
    for name, colour in PATCHES:
        atlas.patch(name, colour)
    global WHITE
    WHITE = atlas.places["white"]
    bodies = {}
    for look in BODIES:
        col = looks[look]
        rig = rigs[look]
        bones = [b.name for b in rig.data.bones]
        matrices = Pose(rig).onto(ref)
        mats = [matrices[name] for name in bones]
        kind = kind_of(look)
        dressed = kind in UNIFORMED
        top, legs = CLOTHES.get(kind, (None, None))
        pieces = []
        patterned = []
        objs = []
        for src in sorted((o for o in col.objects if o.type == "MESH"), key=lambda o: o.name):
            piece = src["piece"]
            item = src["item"]
            if dressed and piece == "clothes":
                pieces.append((*fitted(src, bones, mats, groups), inv))
                continue
            if item.startswith("shoes"):
                if look not in SOCKS:
                    cut_above(src, SHOE_TOP)
                decimate(src, SHOES_MOST)
            if piece == "hair":
                decimate(src, HAIR_MOST)
            me = src.data.copy()
            me.name = f"{look}.{piece}.{item}"
            n = len(me.vertices)
            coords, mine = fitted(src, bones, mats, groups)
            me.vertices.foreach_set("co", coords.ravel())
            pieces.append((coords, mine, inv))
            obj = bpy.data.objects.new(me.name, me)
            bpy.context.scene.collection.objects.link(obj)
            obj.vertex_groups.clear()
            for gname in groups:
                obj.vertex_groups.new(name=gname)
            for vi in range(n):
                for gi in np.nonzero(mine[vi])[0]:
                    obj.vertex_groups[int(gi)].add([vi], float(mine[vi, gi]), "REPLACE")
            me.materials.clear()
            for m in materials:
                me.materials.append(m)
            # What it is drawn by: the body by its skin; everything else by the atlas, the clothes in
            # greys under their colour.
            colour = {}
            if piece == "body":
                role = MAT_SKIN
            else:
                img = diffuse_of(src)
                key = img.name if img else "white"
                uv = me.uv_layers.active
                data = np.zeros(len(me.loops) * 2)
                uv.data.foreach_get("uv", data)
                data = data.reshape(-1, 2)
                if img:
                    data = np.array([atlas.uv(key, u - math.floor(u) if u > 1.0 else u, v - math.floor(v) if v > 1.0 else v) for u, v in data])
                else:
                    x, y, s = atlas.places["white"]
                    data[:] = ((x + s / 2) / ATLAS[0], 1.0 - (y + s / 2) / ATLAS[1])
                uv.data.foreach_set("uv", data.ravel())
                role = MAT_GEAR
            for uvl in list(me.uv_layers)[1:]:
                me.uv_layers.remove(uvl)
            me.uv_layers[0].name = "UVMap"
            # Each face's material and the colour drawn over its texture.
            attr = me.color_attributes.new("Color", "FLOAT_COLOR", "CORNER")
            cols = np.ones((len(me.loops), 4), np.float32)
            if suit(src):
                parts = loose_parts(me)
                highs = np.zeros(len(me.polygons), bool)
                for p in me.polygons:
                    high = highs[p.index] = parts[p.index] > joints["hips"].z
                    c = top if high else legs
                    p.material_index = MAT_OUTFIT if c is None else MAT_GEAR
                    for li in p.loop_indices:
                        cols[li] = (1.0, 1.0, 1.0, 1.0) if c is None else c
                        if high and kind in ROLE:
                            cols[li, 3] = ROLE[kind]
                if look in PATTERNED:
                    patterned.append((key, me, coords, highs))
            else:
                c = HAIR.get(look, (1.0, 1.0, 1.0, 1.0)) if piece == "hair" else (1.0, 1.0, 1.0, 1.0)
                cols[:] = c
                for p in me.polygons:
                    p.material_index = role
            attr.data.foreach_set("color", cols.ravel())
            me.attributes.active_color = attr
            for p in me.polygons:
                p.use_smooth = True
            objs.append(obj)

        frame = Frame(pieces, joints)
        for key, me, coords, highs in patterned:
            vest_pattern(atlas, key, me, coords, highs, frame)
        if look == REFERENCE:
            global HEAD_MIDDLE
            body_coords = pieces[0][0]
            head = body_coords[np.argmax(pieces[0][1], axis=1) == groups["head"]]
            HEAD_MIDDLE = float((head[:, 2].min() + head[:, 2].max()) / 2 - joints["head"].z)
            print(f"HEAD_MIDDLE: {HEAD_MIDDLE:.3f} m over the head's joint")
        if dressed:
            brim = (frame.head_map() @ Vector((0.0, 0.0, uniform.BRIM))).z
            for obj in objs:
                bare(obj, obj.name.split(".")[1], brim)
            objs.append(fatigues.object(f"{look}.uniform", kind == CAPPED, MAT_UNIFORM, plain=not surface))
            for m in materials:
                objs[-1].data.materials.append(m)
        b = gear(look, frame, groups)
        if b.bm.verts:
            objs.append(builder_object(f"{look}.gear", b, groups, materials, atlas))
        body = join(objs, f"body_{look}")
        bodies[look] = body
        for level, most in LODS.items():
            lod = body.copy()
            lod.data = body.data.copy()
            lod.name = lod.data.name = f"body_{look}_lod{level}"
            bpy.context.scene.collection.objects.link(lod)
            decimate(lod, most)
            # Coarsened this far, faces may fold onto each other, which a model file cannot hold.
            lod.data.validate()
            # The ends are made after the coarsening, which would take them apart: coarse ones
            # on the nearer level, none on the furthest, where nobody makes them out.
            if level == 1:
                lod = join([lod, builder_object(f"{look}.ends{level}", ends(pieces, joints, groups, sides=4), groups, materials, atlas)], lod.name)
            bodies[lod.name[len("body_") :]] = lod
        body = join([body, builder_object(f"{look}.ends", ends(pieces, joints, groups), groups, materials, atlas)], body.name)
        for obj in [body] + [bodies[f"{look}_lod{level}"] for level in LODS]:
            mod = obj.modifiers.new("Armature", "ARMATURE")
            mod.object = target
            obj.parent = target
            print(f"{obj.name}: {len(obj.data.vertices)} vertices, {sum(len(p.vertices) - 2 for p in obj.data.polygons)} tris, {max(v.co.z for v in obj.data.vertices):.3f} m tall")

    for col in set(looks.values()):
        for o in list(col.objects):
            bpy.data.objects.remove(o)
        bpy.data.collections.remove(col)
    textures = {"atlas": atlas.image("people_atlas")}
    if surface:
        textures["uniform"] = painted
    textures.update(skins())
    return target, bodies, joints, textures


def vest_pattern(atlas, key, me, coords, highs, frame):
    """Draws the high-visibility vest's pattern (`VEST`) into the alpha of shirt `key`'s picture in
    the atlas, from shirt `me` as it is fitted: each pixel of each of its triangles above the hips is
    found on the body (`coords`, metres) and given the level
    of the vest there, its heights the old built vests' on this body (`frame.z`)."""
    w, h = ATLAS
    x0, y0, size = atlas.places[key]
    alpha = atlas.px[..., 3]
    drawn = np.zeros((h, w), bool)
    uv = np.zeros(len(me.loops) * 2)
    me.uv_layers[0].data.foreach_get("uv", uv)
    uv = uv.reshape(-1, 2)
    Z = frame.z
    lo, hi = Z(1.04), Z(1.37)
    bands = [(Z(1.25), Z(1.275)), (Z(1.13), Z(1.155))]
    # The cross on the back, above the upper band: its middle, and its arms' half length and width.
    cross_z, arm, thick = Z(1.32), 0.04, 0.014
    middle_z = np.array([row[0] for row in frame.chest])
    middle_y = np.array([row[1] for row in frame.chest])
    # How far out from the middle the vest reaches at each height: the trunk's half width without the
    # arms, less a little, so its side and its armholes are one smooth line, not the shirt's triangles.
    half_w = np.array([row[2] for row in frame.chest]) - VEST_INSET
    me.calc_loop_triangles()
    for tri in me.loop_triangles:
        if not highs[tri.polygon_index]:
            continue
        corners = np.array([(uv[li][0] * w, (1.0 - uv[li][1]) * h) for li in tri.loops])
        where = coords[list(tri.vertices)]
        xa, ya = np.floor(corners.min(axis=0)).astype(int)
        xb, yb = np.ceil(corners.max(axis=0)).astype(int)
        xs, ys = np.meshgrid(np.arange(xa, xb + 1) + 0.5, np.arange(ya, yb + 1) + 0.5)
        (ax, ay), (bx, by), (cx, cy) = corners
        area = (bx - ax) * (cy - ay) - (cx - ax) * (by - ay)
        if abs(area) < 1e-9:
            continue
        l1 = ((xs - ax) * (cy - ay) - (cx - ax) * (ys - ay)) / area
        l2 = ((bx - ax) * (ys - ay) - (xs - ax) * (by - ay)) / area
        l0 = 1.0 - l1 - l2
        inside = (l0 >= -1e-4) & (l1 >= -1e-4) & (l2 >= -1e-4)
        px, py = np.floor(xs[inside]).astype(int), np.floor(ys[inside]).astype(int)
        p = l0[inside, None] * where[0] + l1[inside, None] * where[1] + l2[inside, None] * where[2]
        level = np.ones(len(p))
        x, y, z = p[:, 0], p[:, 1], p[:, 2]
        vest = (z >= lo) & (z <= hi) & (np.abs(x) <= np.interp(z, middle_z, half_w))
        level[vest] = VEST["vest"]
        for b0, b1 in bands:
            level[vest & (z >= b0) & (z <= b1)] = VEST["band"]
        back = y > np.interp(z, middle_z, middle_y)
        dz = np.abs(z - cross_z)
        cross = back & (((np.abs(x) <= arm) & (dz <= thick)) | ((np.abs(x) <= thick) & (dz <= arm)))
        level[vest & cross] = VEST["cross"]
        keep = (px >= x0) & (px < x0 + size) & (py >= y0) & (py < y0 + size)
        alpha[py[keep], px[keep]] = np.minimum(np.where(drawn[py[keep], px[keep]], alpha[py[keep], px[keep]], 1.0), level[keep])
        drawn[py[keep], px[keep]] = True
    # Into the gutters round the triangles: each pixel not drawn takes the lowest level beside it.
    region = (slice(y0 - MARGIN, y0 + size + MARGIN), slice(x0 - MARGIN, x0 + size + MARGIN))
    a, d = alpha[region], drawn[region]
    for _ in range(VEST_BLEED):
        best = np.full(a.shape, 2.0)
        for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            best = np.minimum(best, np.where(np.roll(d, (dy, dx), (0, 1)), np.roll(a, (dy, dx), (0, 1)), 2.0))
        grow = ~d & (best < 2.0)
        a[grow] = best[grow]
        d |= grow
    counts = {name: int((np.abs(a - v) < 0.01).sum()) for name, v in VEST.items()}
    print(f"  vest pattern on {key}: {counts} pixels")


def loose_parts(me):
    """Each face's loose part's middle height, metres: a top's faces are above the hips, a pair of
    trousers' below, however low a shirt's tail hangs."""
    bm = bmesh.new()
    bm.from_mesh(me)
    bm.faces.ensure_lookup_table()
    out = {}
    seen = set()
    for f in bm.faces:
        if f.index in seen:
            continue
        stack, part = [f], []
        seen.add(f.index)
        while stack:
            g = stack.pop()
            part.append(g)
            for e in g.edges:
                for h in e.link_faces:
                    if h.index not in seen:
                        seen.add(h.index)
                        stack.append(h)
        mid = sum((g.calc_center_median().z for g in part)) / len(part)
        for g in part:
            out[g.index] = mid
    bm.free()
    return out


def white_uv():
    """The UV of the middle of the atlas's white patch: where an untextured mesh is drawn from."""
    w, h = ATLAS
    x, y, s = WHITE
    return (x + s / 2) / w, 1.0 - (y + s / 2) / h


#: The white patch's place in the atlas (x, y, size), once packed.
WHITE = (0, 0, 1)


def builder_object(name, b, groups, materials, atlas):
    """A Builder's mesh (the gear, the ends) as an object: its UVs on the atlas's white patch,
    under its vertex colours."""
    me = bpy.data.meshes.new(name)
    b.weld()
    b.bm.to_mesh(me)
    b.bm.free()
    obj = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(obj)
    for m in materials:
        me.materials.append(m)
    for gname in groups:
        if gname not in obj.vertex_groups:
            obj.vertex_groups.new(name=gname)
    uv = me.uv_layers.new(name="UVMap")
    x, y, s = atlas.places["white"]
    centre = ((x + s / 2) / ATLAS[0], 1.0 - (y + s / 2) / ATLAS[1])
    uv.data.foreach_set("uv", np.tile(centre, len(me.loops)))
    me.attributes.active_color = me.color_attributes["Color"]
    return obj


def join(objs, name):
    """Joins `objs` into one object named `name`."""
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    with bpy.context.temp_override(active_object=objs[0], selected_editable_objects=objs, selected_objects=objs):
        bpy.ops.object.join()
    body = objs[0]
    body.name = body.data.name = name
    return body
