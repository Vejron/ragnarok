"""
The soldiers' uniform (docs/PEOPLE.md): a coat to the middle of the thigh in the side's colour with lace on its
edges, two belts crossed over it, a webbing belt with pouches, olive trousers bloused over gaiters, and a brimmed
helmet with a band of the coat's cloth knotted behind, or an army officer's peaked cap.

`Uniform` makes it for the man who wears it:

- **The suit and the shoes are MakeHuman's** (`male_casualsuit03`, `shoes04`), cut at the belt and under the knee,
  shaped (`shaped`) and thinned.
- **The rest is built** (`Piece`, `sheet`) to the body as it is measured: the skirt, collar, belt, pouches, gaiters,
  helmet and cap. Only what is seen from its edge is built; the rest is drawn.
- **It is baked once**, by the vehicles' baker (`tools/vehicles/surface.py`), into a normal map and an ambient
  occlusion and roughness (`player.normal.ktx2`, `player.surface.ktx2`) and a picture of its colours. MakeHuman's
  own normal maps are baked in, so its folds are kept. `draw` lays the lace, belts, buttons, seams, flaps and straps
  on, their height and their colour together, by where on the body each texel is.

The colours' picture says in its alpha what is dyed in the wearer's colour by the clients (`DYE`).

Lengths are metres in the game's frame: x is the body's left, -y its front, z up.
"""

import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

from parts import srgb

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "vehicles"))
import skin as painting  # noqa: E402
import surface  # noqa: E402

#: The clothes of MakeHuman's the uniform is made from.
SUIT, SHOES = "male_casualsuit03", "shoes04"
#: How many times larger than a car's the uniform's detail is, for the baker.
SIZE = 0.25
#: The side of the normals' picture and the colours', texels; the occlusion's is half of it.
SIDE = 1024

#: What the picture's alpha says of each texel: the coat, dyed the wearer's colour; a cuff, dyed too but on a blue
#: coat, which has yellow ones; and what is painted as it is. A clear texel would lose its colour in a WebP file, so
#: none is 0. The clients read it (`dyed` in `standard.wgsl.ts` and `bodies.slang`).
DYE = {"coat": 1.0, "cuff": 0.6, "painted": 0.2}

# --------------------------------------------------------------------------------------------------
# Where things are, metres, on the one skeleton every body has
# --------------------------------------------------------------------------------------------------
#: The belt's lower and upper edge.
BELT = (1.000, 1.044)
#: Where the coat's skirt begins, under the belt, and its hem.
SKIRT_TOP, HEM = 1.018, 0.655
#: Where the coat's body ends, inside the skirt.
COAT_END = 0.970
#: How far either side of the middle the skirt's front edges are at the hem, and how much of its height it is shut
#: from the top.
OPENING, SHUT = 0.055, 0.22
#: How far the skirt stands out from the hips at the hem.
FLARE = 0.045
#: Where the turned-back cuffs begin along the arms, and how far they stand out.
CUFF, CUFF_OUT = 0.590, 0.008
#: How far in from its end the sleeve's inside is kept.
CUFF_INSIDE = 0.665
#: Where the trousers end, tucked into the gaiters, and the gaiters' top.
TROUSERS_END, GAITER_TOP = 0.405, 0.425
#: The gaiters' rings: height, middle's distance from the body's and y, half width, half depth.
GAITER = [(0.062, 0.112, -0.012, 0.0480, 0.080), (0.108, 0.112, 0.003, 0.0460, 0.061), (0.20, 0.113, 0.018, 0.049, 0.054), (0.32, 0.113, 0.028, 0.059, 0.064), (GAITER_TOP, 0.113, 0.027, 0.057, 0.061)]
#: How much wider the trousers are made at each height, bagging over the gaiters.
BAGGY = [(TROUSERS_END, 0.0), (0.43, 0.018), (0.46, 0.022), (0.52, 0.016), (0.62, 0.010), (0.80, 0.0)]
#: Half the width of the strip down the front that is cut out of MakeHuman's shirt, with its open neck and its edges,
#: and closed.
FRONT = 0.030
#: Where the coat is drawn to close, right over left.
LAP = 0.010
#: The crossed belts: where each goes over the shoulder and where it meets the belt on the other side, (x, z).
CROSS, CROSS_WIDE = ((0.092, 1.43), (-0.150, 1.03)), 0.050
#: Where the pouches hang, metres along the belt from the middle of the front or the back.
POUCHES_FRONT, POUCHES_BACK = (0.068, 0.146), (0.062,)
POUCH = (0.070, 0.092, 0.030)

#: The height on the dummy's head over which its hat hides the hair.
BRIM = 1.622

#: How many faces each of MakeHuman's pieces is thinned to, triangles.
SHIRT_MOST, TROUSERS_MOST, SHOE_MOST = 1420, 820, 210

# --------------------------------------------------------------------------------------------------
# Colours and finishes
# --------------------------------------------------------------------------------------------------
#: The coat's cloth before it is dyed, and the lace. The clients turn what is as light as lace yellow on a blue coat.
CLOTH, LACE = (0.80, 0.80, 0.80), (0.78, 0.76, 0.70)
BONE = srgb(0xE3D7BC)[:3]
OLIVE, CANVAS, WEB = srgb(0x625F3B)[:3], srgb(0x6E5D3A)[:3], srgb(0x505032)[:3]
LEATHER, SOLE, BLACK = srgb(0x5A3A22)[:3], srgb(0x2A2420)[:3], srgb(0x17181B)[:3]
STEEL, BRASS = srgb(0x5A5C3B)[:3], srgb(0xC8A24A)[:3]
DUST = srgb(0x8A7B5C)[:3]

#: Each finish: its colour, what of `DYE` it is, its roughness, and which of MakeHuman's normal maps its folds are read
#: from, with how strongly.
FINISHES = {
    "coat": (CLOTH, "coat", 0.86, SUIT, 1.5),
    "cuff": (LACE, "cuff", 0.86, SUIT, 0.8),
    "trousers": (OLIVE, "painted", 0.90, SUIT, 1.6),
    "shoe": (LEATHER, "painted", 0.55, SHOES, 1.0),
    "skirt": (CLOTH, "coat", 0.86, None, 0),
    "lining": ((0.22, 0.22, 0.22), "coat", 0.92, None, 0),
    "belt": (WEB, "painted", 0.80, None, 0),
    "pouch": (WEB, "painted", 0.78, None, 0),
    "gaiter": (CANVAS, "painted", 0.88, None, 0),
    "helmet": (STEEL, "painted", 0.62, None, 0),
    "band": (CLOTH, "coat", 0.86, None, 0),
    "strap": (LEATHER, "painted", 0.6, None, 0),
    "trim": (LACE, "painted", 0.8, None, 0),
    "peak": (BLACK, "painted", 0.35, None, 0),
    "badge": (BRASS, "painted", 0.35, None, 0),
}
FINISH = {name: i for i, name in enumerate(FINISHES)}
#: How finely each piece is laid out in the picture, 1 for the coat's front.
FINE = {"trousers": 0.72, "skirt": 0.9, "lining": 0.3, "gaiter": 0.8, "shoe": 0.8, "under": 0.3, "helmet": 0.85, "crown": 0.7, "tail": 0.75, "pouch": 1.25, "collar": 1.2}


# --------------------------------------------------------------------------------------------------
# Meshes
# --------------------------------------------------------------------------------------------------
class Piece:
    """A piece of the uniform: its points `at` (n×3) and what each weighs on (`on`, n×the game's bones),
    its `faces`, each its points' numbers, with each face's corners in the picture (`uv`) and its `finish`. `folds`
    are its corners on MakeHuman's own normal map. A piece may be drawn from the place in the picture of another, its
    `twin`, which it is a copy of, or a mirror image (`mirrored`)."""

    def __init__(self, name, at, on, faces, uv, finish, folds=None, twin=None, mirrored=False):
        self.name, self.at, self.on, self.faces, self.uv, self.folds = name, np.asarray(at, float), np.asarray(on, float), faces, uv, folds
        self.finish = [FINISH[finish]] * len(faces) if isinstance(finish, str) else finish
        self.twin, self.mirrored = twin, mirrored

    def mirror(self, name, sides):
        """This piece on the body's other side: `sides` gives for each bone the one it is the mirror image of."""
        flipped = [f[::-1] for f in self.faces]
        folds = self.folds and [f[::-1] for f in self.folds]
        return Piece(name, self.at * (-1, 1, 1), self.on[:, sides], flipped, [f[::-1] for f in self.uv], self.finish, folds, twin=self.name, mirrored=True)

    def object(self, name):
        """The piece as an object to lay out and bake, a material for each finish."""
        me = bpy.data.meshes.new(name)
        me.from_pydata([tuple(p) for p in self.at], [], self.faces)
        for layer, corners in (("UVMap", self.uv), ("folds", self.folds or self.uv)):
            me.uv_layers.new(name=layer).data.foreach_set("uv", [c for face in corners for at in face for c in at])
        me.uv_layers.active = me.uv_layers["UVMap"]
        for finish in FINISHES:
            me.materials.append(bpy.data.materials.get(f"finish {finish}") or bpy.data.materials.new(f"finish {finish}"))
        me.polygons.foreach_set("material_index", self.finish)
        me.polygons.foreach_set("use_smooth", [True] * len(me.polygons))
        me.set_sharp_from_angle(angle=math.radians(60))
        obj = bpy.data.objects.new(name, me)
        bpy.context.scene.collection.objects.link(obj)
        return obj

    def triangles(self):
        return sum(len(f) - 2 for f in self.faces)


def sheet(name, rows, on, finish, closed=False, inside=False, twin=None):
    """A piece from `rows` of points, each as long, a strip of faces between each two: closed into a tube, or open.
    It faces the way that is out when the rows rise and run counter-clockwise seen from above, or in with `inside`.
    `on` are the weights of each row's points. It is laid out as it is long and wide, in metres."""
    rows = np.asarray(rows, float)
    m, n = rows.shape[:2]
    wide = np.concatenate([rows, rows[:, :1]], axis=1) if closed else rows
    across = np.concatenate([[0.0], np.cumsum(np.linalg.norm(np.diff(wide, axis=1), axis=2).mean(axis=0))])
    along = np.concatenate([[0.0], np.cumsum(np.linalg.norm(np.diff(wide, axis=0), axis=2).mean(axis=1))])
    faces, uv = [], []
    for i in range(m - 1):
        for j in range(n if closed else n - 1):
            k = (j + 1) % n
            face = [i * n + j, i * n + k, (i + 1) * n + k, (i + 1) * n + j]
            corners = [(across[j], along[i]), (across[j + 1], along[i]), (across[j + 1], along[i + 1]), (across[j], along[i + 1])]
            faces.append(face[::-1] if inside else face)
            uv.append(corners[::-1] if inside else corners)
    return Piece(name, rows.reshape(-1, 3), np.asarray(on, float).reshape(m * n, -1), faces, uv, finish, twin=twin)


def dome(name, rings, on, finish, sides=16):
    """A closed cap through `rings`, rising, each (height, middle's y, half width, half depth) and, if it is tipped, how
    much higher it is a metre behind its middle, to a point at the last. It is laid out as it is seen from above, spread
    by how far down its side each ring is."""
    top = rings[-1]
    at, spread = [], []
    profile = [(max(w, d), z) for z, _, w, d, *_ in rings]
    lengths = [math.dist(a, b) for a, b in zip(profile, profile[1:])]
    for k, (z, y, w, d, *tip) in enumerate(rings[:-1]):
        down = sum(lengths[k:])
        for i in range(sides):
            a = (i + 0.5) / sides * 2 * math.pi
            at.append((w * math.cos(a), y + d * math.sin(a), z + sum(tip) * d * math.sin(a)))
            spread.append((down * math.cos(a), down * math.sin(a)))
    at.append((0.0, top[1], top[0]))
    spread.append((0.0, 0.0))
    faces = []
    for k in range(len(rings) - 2):
        for i in range(sides):
            j = (i + 1) % sides
            faces.append([k * sides + i, k * sides + j, (k + 1) * sides + j, (k + 1) * sides + i])
    last = (len(rings) - 2) * sides
    faces += [[last + i, last + (i + 1) % sides, len(at) - 1] for i in range(sides)]
    return Piece(name, at, np.tile(on, (len(at), 1)), faces, [[spread[v] for v in f] for f in faces], finish)


def ring(z, y, w, d, sides, tip=0.0):
    """An oval of points round (0, y), counter-clockwise seen from above, `tip` metres higher a metre behind its middle."""
    return [(w * math.cos(a), y + d * math.sin(a), z + tip * d * math.sin(a)) for a in ((i + 0.5) / sides * 2 * math.pi for i in range(sides))]


class Garment:
    """One of MakeHuman's clothes as a body wears it: its points `at` and what they weigh `on`, its `faces` and their
    corners in its own pictures, `folds`."""

    def __init__(self, at, on, faces, folds):
        self.at, self.on, self.faces, self.folds = at, on, faces, folds
        self.corners = np.array([(f[0], f[i], f[i + 1]) for f in faces for i in range(1, len(f) - 1)])

    @classmethod
    def of(cls, me, at, on, keep=None):
        """The faces of the mesh `me` whose numbers are in `keep` (all without), fitted to `at`."""
        uv = me.uv_layers[0].data
        polygons = [p for p in me.polygons if keep is None or p.index in keep]
        used = sorted({v for p in polygons for v in p.vertices})
        number = {v: i for i, v in enumerate(used)}
        return cls(at[used], on[used], [[number[v] for v in p.vertices] for p in polygons], [[tuple(uv[k].uv) for k in p.loop_indices] for p in polygons])

    def fitted(self):
        """These clothes shaped into the uniform's (`shaped`), with the creases modelled into the sleeves smoothed out:
        thinned they would stand up as spikes, and the folds are the normal map's to show."""
        at = shaped(self.at)
        ends = np.array(sorted({(min(a, b), max(a, b)) for f in self.faces for a, b in zip(f, f[1:] + f[:1])}))
        count = np.bincount(ends.ravel(), minlength=len(at))[:, None]
        x, z = np.abs(at[:, 0]), at[:, 2]
        loose = (step(0.18, 0.26, x) * step(CUFF - 0.004, CUFF - 0.03, x) * (z > 1.1))[:, None]
        for _ in range(8):
            total = np.zeros_like(at)
            np.add.at(total, ends[:, 0], at[ends[:, 1]])
            np.add.at(total, ends[:, 1], at[ends[:, 0]])
            at = at + loose * 0.6 * (total / np.maximum(count, 1) - at)
        return Garment(at, self.on, self.faces, self.folds)

    def rim(self, near):
        """The points of its open edges that `near` picks out."""
        count = {}
        for face in self.faces:
            for a, b in zip(face, face[1:] + face[:1]):
                edge = (min(a, b), max(a, b))
                count[edge] = count.get(edge, 0) + 1
        found = {v for edge, n in count.items() if n == 1 for v in edge}
        return np.array([self.at[v] for v in sorted(found) if near(self.at[v])])

    def tree(self):
        return BVHTree.FromPolygons([tuple(p) for p in self.at], [tuple(t) for t in self.corners], all_triangles=True)

    def weights(self, points):
        """What each of `points` near these clothes weighs on, as the nearest of their cloth does: at most four bones
        each, adding up to one."""
        tree = self.tree()
        on = np.zeros((len(points), self.on.shape[1]))
        for i, p in enumerate(points):
            near, _, k, _ = tree.find_nearest(tuple(p))
            a, b, c = (self.at[v] for v in self.corners[k])
            u, v, w = b - a, c - a, np.array(near) - a
            uu, uv, vv, wu, wv = u @ u, u @ v, v @ v, w @ u, w @ v
            det = max(uu * vv - uv * uv, 1e-18)
            s, t = np.clip((vv * wu - uv * wv) / det, 0, 1), np.clip((uu * wv - uv * wu) / det, 0, 1)
            on[i] = np.array((1 - s - t, s, t)) @ self.on[self.corners[k]]
        least = np.sort(on, axis=1)[:, -4][:, None]
        on = np.where(on >= np.maximum(least, 0.01), on, 0.0)
        return on / on.sum(axis=1, keepdims=True)

    def bmesh(self):
        bm = bmesh.new()
        layer = bm.loops.layers.uv.new("folds")
        points = [bm.verts.new(tuple(p)) for p in self.at]
        for face, corners in zip(self.faces, self.folds):
            try:
                made = bm.faces.new([points[v] for v in face])
            except ValueError:
                continue
            for loop, at in zip(made.loops, corners):
                loop[layer].uv = at
        return bm

    def cut(self, planes, gone):
        """This garment with an edge along each of `planes` ((point, normal) each) and without the faces `gone` picks out
        by their middle and the way they face."""
        bm = self.bmesh()
        for point, normal in planes:
            bmesh.ops.bisect_plane(bm, geom=[*bm.verts, *bm.edges, *bm.faces], dist=1e-4, plane_co=point, plane_no=normal)
        bm.normal_update()
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if gone(f.calc_center_median(), f.normal)], context="FACES")
        return self.taken(bm)

    def close_front(self):
        """Closes the gap cut down the shirt's front with faces between its two sides, laid out beside the cloth on its
        left."""
        left, right = (sorted((i for i, p in enumerate(self.at) if p[1] < 0 and abs(p[0] - side * FRONT) < 1e-3), key=lambda i: self.at[i][2]) for side in (1, -1))
        cloth = [(self.at[v], at) for f, corners in zip(self.faces, self.folds) for v, at in zip(f, corners) if FRONT - 1e-3 < self.at[v][0] < 0.10 and self.at[v][1] < -0.05]
        flat, *_ = np.linalg.lstsq(np.array([(p[0], p[2], 1.0) for p, _ in cloth]), np.array([at for _, at in cloth]), rcond=None)
        i = j = 0
        while i + 1 < len(right) or j + 1 < len(left):
            # Up whichever side is behind.
            if j + 1 == len(left) or (i + 1 < len(right) and self.at[right[i + 1]][2] < self.at[left[j + 1]][2]):
                face, i = [right[i], left[j], right[i + 1]], i + 1
            else:
                face, j = [right[i], left[j], left[j + 1]], j + 1
            self.faces.append(face)
            self.folds.append([tuple(np.array((self.at[v][0], self.at[v][2], 1.0)) @ flat) for v in face])
        self.__init__(self.at, self.on, self.faces, self.folds)

    def taken(self, bm):
        """The garment `bm` has been made of this one, its weights carried over."""
        layer = bm.loops.layers.uv["folds"]
        bm.verts.index_update()
        at = np.array([tuple(v.co) for v in bm.verts])
        faces = [[v.index for v in f.verts] for f in bm.faces]
        folds = [[tuple(loop[layer].uv) for loop in f.loops] for f in bm.faces]
        bm.free()
        return Garment(at, self.weights(at), faces, folds)

    def thinned(self, triangles, dear):
        """This garment at about so many `triangles`. `dear` gives for each point how much it is worth keeping, 0 to 1:
        1 is never taken away."""
        me = bpy.data.meshes.new("thin")
        bm = self.bmesh()
        bmesh.ops.triangulate(bm, faces=bm.faces)
        count = len(bm.faces)
        bm.to_mesh(me)
        bm.free()
        obj = bpy.data.objects.new("thin", me)
        bpy.context.scene.collection.objects.link(obj)
        group = obj.vertex_groups.new(name="thin")
        for i, share in enumerate(dear):
            group.add([i], 1.0 - float(share), "REPLACE")
        mod = obj.modifiers.new("thin", "DECIMATE")
        mod.ratio, mod.vertex_group, mod.vertex_group_factor = min(1.0, triangles / count), group.name, 1.0
        done = bpy.data.meshes.new_from_object(obj.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        bm = bmesh.new()
        bm.from_mesh(done)
        out = self.taken(bm)
        bpy.data.objects.remove(obj)
        bpy.data.meshes.remove(me)
        bpy.data.meshes.remove(done)
        return out


def islands(me):
    """The faces of `me` of each piece its uvs are cut into, by the smallest number in each."""
    parent = list(range(len(me.polygons)))

    def top(a):
        while parent[a] != a:
            parent[a] = parent[parent[a]]
            a = parent[a]
        return a

    seen, uv = {}, me.uv_layers[0].data
    for p in me.polygons:
        for k in p.loop_indices:
            key = (me.loops[k].vertex_index, round(uv[k].uv.x, 5), round(uv[k].uv.y, 5))
            a, b = sorted((top(p.index), top(seen.setdefault(key, p.index))))
            parent[b] = a
    out = {}
    for p in me.polygons:
        out.setdefault(top(p.index), []).append(p.index)
    return out


def step(low, high, x):
    t = np.clip((x - low) / (high - low), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


# --------------------------------------------------------------------------------------------------
# Tailoring
# --------------------------------------------------------------------------------------------------
class Wearer:
    """A body to dress: its `shirt`, `trousers` and `shoes` (`Garment`), its `face` (a tree of its skin), and `head`, the
    matrix that fits gear made on the dummy's head (`dummy.HEAD`) onto its own."""

    def __init__(self, suit, shoes, face, head):
        """`suit` and `shoes` are each (the mesh, its points as fitted, their weights)."""
        me, at, on = suit
        whole = islands(me)
        middle = {k: float(np.mean([at[v][2] for f in faces for v in me.polygons[f].vertices])) for k, faces in whole.items()}
        low = {k: min(at[v][2] for f in faces for v in me.polygons[f].vertices) for k, faces in whole.items()}
        # The collar is the two pieces that lie wholly round the neck: the coat has a collar of its own.
        self.shirt = Garment.of(me, at, on, {f for k, faces in whole.items() if middle[k] > 1.0 and low[k] < 1.34 for f in faces})
        self.trousers = Garment.of(me, at, on, {f for k, faces in whole.items() if middle[k] < 1.0 for f in faces})
        self.shoes = Garment.of(*shoes)
        self.face, self.head = face, head


def shaped(at):
    """The suit's points shaped into the uniform's: the sleeves' ends turned back into cuffs, and the trousers bagged
    over the knee and drawn in to go into the gaiters."""
    at = at.copy()
    x, y, z = at.T
    arm = (np.abs(x) > CUFF + 1e-4) & (z > 1.1)
    out = at[arm] - np.array((0.0, -0.017, 1.353))
    out[:, 0] = 0.0
    at[arm] += out / np.maximum(np.linalg.norm(out, axis=1, keepdims=True), 1e-6) * CUFF_OUT
    leg = z < BAGGY[-1][0]
    side = np.sign(x[leg])
    middle = np.stack([side * 0.112, np.full(leg.sum(), 0.020)], axis=1)
    off = at[leg, :2] - middle
    far = np.maximum(np.linalg.norm(off, axis=1), 1e-6)
    grown = far + np.interp(z[leg], *zip(*BAGGY))
    # Its last ring goes into the gaiter, hanging over its top.
    end = z[leg] < TROUSERS_END + 0.004
    _, cx, cy, rx, ry = GAITER[-1]
    way = np.arctan2(off[:, 1], off[:, 0])
    tucked = np.stack([side * cx + (rx - 0.004) * np.cos(way), cy + (ry - 0.004) * np.sin(way)], axis=1)
    at[leg, :2] = np.where(end[:, None], tucked, middle + off / far[:, None] * grown[:, None])
    at[leg, 2] = np.where(end, TROUSERS_END + 0.008, z[leg])
    return at


def opened(down):
    """How far from the middle the front edges are `down`, 0 to 1, from the skirt's top to its hem: closed under the
    belt, and from there open."""
    return 0.001 + OPENING * np.clip((down - SHUT) / (1.0 - SHUT), 0.0, 1.0) ** 1.1


class Uniform:
    """The uniform made for `wearer` (a `Wearer`): its `pieces`, {name: Piece}. `groups` are the game's bones, each its
    column in the weights."""

    def __init__(self, wearer, groups):
        self.groups = groups
        names = list(groups)
        swap = {name: name[:-2] + ("_R" if name.endswith("_L") else "_L") if name[-2:] in ("_L", "_R") else name for name in names}
        self.sides = [groups[swap[name]] for name in names]
        self.pieces = self.make(wearer)

    @staticmethod
    def dear(name, at):
        """How much each point of a part is worth keeping as it is thinned: the cuffs' and the trousers' ends whole, the
        elbows, knees and shoulders finer, and what is under the skirt coarser."""
        x, z = np.abs(at[:, 0]), at[:, 2]
        if name == "shirt":
            dear = 0.35 * (np.exp(-(((x - 0.43) / 0.06) ** 2)) + np.exp(-(((x - 0.20) / 0.06) ** 2)))
            dear[x > CUFF - 0.001] = 0.85
            dear[(x > CUFF - 0.001) & (x < CUFF + 0.005)] = 1.0
            dear[z < SKIRT_TOP] = 0.0
            dear[(z > 1.40) & (x < 0.10)] = 0.9
        else:
            dear = 0.45 * np.exp(-(((z - 0.49) / 0.06) ** 2))
            dear[z < TROUSERS_END + 0.03] = 0.97
        return dear

    def make(self, wearer):
        """Every piece of the uniform on `wearer`, {name: Piece}."""
        edges = [((0, 0, COAT_END), (0, 0, 1))]
        edges += [((side * x, 0, 0), (1, 0, 0)) for side in (1, -1) for x in (CUFF, CUFF + 0.004, CUFF_INSIDE, FRONT)]

        def spare(c, normal):
            """The strip down the front, and the sleeve turned up inside itself but for what is seen past the hand."""
            inside = CUFF - 0.1 < abs(c.x) < CUFF_INSIDE and normal.y * (c.y + 0.017) + normal.z * (c.z - 1.353) < 0
            return c.z < COAT_END or (abs(c.x) < FRONT and c.y < 0) or inside

        shirt = wearer.shirt.cut(edges, spare)
        shirt.close_front()
        shirt = shirt.fitted().thinned(SHIRT_MOST, self.dear("shirt", shirt.at))
        cuffed = [all(abs(shirt.at[v][0]) > CUFF + 0.002 for v in f) for f in shirt.faces]
        trousers = wearer.trousers.cut([((0, 0, z), (0, 0, 1)) for z in (TROUSERS_END, 0.43, 0.455, 0.49)], lambda c, normal: c.z < TROUSERS_END or c.z > 0.95)
        trousers = trousers.fitted().thinned(TROUSERS_MOST, self.dear("trousers", trousers.at))
        shoe = wearer.shoes.cut([((0, 0, 0.092), (0, 0, 1))], lambda c, normal: c.x < 0 or c.z > 0.092)
        shoe = shoe.thinned(SHOE_MOST, np.zeros(len(shoe.at)))
        out = {
            name: Piece(name, garment.at, garment.on, garment.faces, garment.folds, finish, garment.folds)
            for name, garment, finish in (("shirt", shirt, [FINISH["cuff" if cuff else "coat"] for cuff in cuffed]), ("trousers", trousers, "trousers"), ("shoe", shoe, "shoe"))
        }
        self.trunk(out, wearer.shirt)
        self.legs(out)
        out["shoe_R"] = out["shoe"].mirror("shoe_R", self.sides)
        self.head(out, wearer)
        return out

    def bone(self, **shares):
        """A row of weights: so much of each bone."""
        row = np.zeros(len(self.groups))
        for name, share in shares.items():
            row[self.groups[name]] = share
        return row

    def trunk(self, out, shirt):
        """The skirt with its lining, the belt with its pouches and the collar, on the fitted `shirt`."""
        tree = shirt.tree()
        middle = Vector((0.0, -0.025, 0.0))

        def reach(angle, z):
            """How far out the shirt is at the height `z`, `angle` round from the front towards the left."""
            way = Vector((math.sin(angle), -math.cos(angle), 0.0))
            hit, *_ = tree.ray_cast(middle + Vector((0, 0, z)) + way * 0.6, -way, 0.6)
            return (hit - middle - Vector((0, 0, z))).length if hit else None

        def outline(z):
            """The shirt's reach at `z` in every direction, its hollows and creases smoothed over."""
            turns = np.linspace(-math.pi, math.pi, 73)[:-1]
            got = [reach(a, z) for a in turns]
            known = [i for i, r in enumerate(got) if r]
            r = np.interp(np.arange(72), known, [got[i] for i in known], period=72)
            wide = np.max([np.roll(r, k) for k in (-1, 0, 1)], axis=0)
            wide = (wide + np.roll(wide, 1) + np.roll(wide, -1)) / 3
            return lambda a: float(np.interp((a + math.pi) % (2 * math.pi), np.append(turns + math.pi, 2 * math.pi), np.append(wide, wide[0])))

        def point(angle, r, z):
            return (r * math.sin(angle), middle.y - r * math.cos(angle), z)

        waist, hips = outline((BELT[0] + BELT[1]) / 2), outline(0.925)
        torso = self.bone(spine=0.66, hips=0.34)

        # The skirt: from one front edge round behind to the other, in rows down to the hem, each point moving with the
        # leg on its side more the lower it is, and with both behind.
        columns, heights = 19, [HEM, 0.745, 0.840, 0.930, SKIRT_TOP]

        def skirt(inwards, heights):
            rows, on = [], []
            for z in heights:
                down = (SKIRT_TOP - z) / (SKIRT_TOP - HEM)
                row, weights = [], []
                for j in range(columns):
                    start = math.asin(opened(down) / (waist(0.0) if z == SKIRT_TOP else hips(0.0)))
                    angle = start + (2 * math.pi - 2 * start) * j / (columns - 1)
                    t = min(1.0, (SKIRT_TOP - z) / (SKIRT_TOP - 0.925))
                    r = (1 - t) * (waist(angle) + 0.004) + t * (hips(angle) + 0.010)
                    r += FLARE * max(0.0, down - 0.2) / 0.8 * (1.0 - 0.25 * math.cos(angle)) - inwards
                    row.append(point(angle, r, z))
                    x = row[-1][0]
                    legs = float(np.interp(z, [HEM, 0.80, 0.90, 0.96, SKIRT_TOP], [0.97, 0.88, 0.5, 0.15, 0.0]))
                    behind = 0.5 - 0.5 * math.cos(angle)
                    left = float(step(-0.075, 0.075, x)) if behind > 0.5 else float(step(-0.004, 0.004, x))
                    weights.append((1 - legs) * (self.bone(hips=0.75, spine=0.25) if z > 0.95 else self.bone(hips=1.0)) + legs * self.bone(thigh_L=left, thigh_R=1 - left))
                rows.append(row)
                on.append(weights)
            on[-1] = [torso] * columns if heights[-1] == SKIRT_TOP else on[-1]
            return rows, on

        out["skirt"] = sheet("skirt", *skirt(0.0, heights), "skirt")
        # What faces the legs, as each face is drawn from one side alone.
        out["lining"] = sheet("lining", *skirt(0.007, [HEM + 0.001, 0.80, 0.930]), "lining", inside=True)

        # The belt, round the coat.
        sides = 18
        turns = [2 * math.pi * (i + 0.5) / sides for i in range(sides)]
        rows = [[point(a, waist(a) + out_by, z) for a in turns] for z, out_by in ((BELT[0], 0.004), (BELT[0] + 0.004, 0.013), (BELT[1] - 0.004, 0.013), (BELT[1], 0.003))]
        out["belt"] = sheet("belt", rows, np.tile(torso, (4, sides, 1)), "belt", closed=True)

        # The pouches: boxes hung on it, their backs open to the coat, all drawn from the first one's place.
        fine = np.linspace(-math.pi, math.pi, 721)
        path = np.array([point(a, waist(a) + 0.012, 0.0) for a in fine])
        far = np.concatenate([[0.0], np.cumsum(np.linalg.norm(np.diff(path, axis=0), axis=1))])
        front, round_ = far[360], far[-1]
        spots = [front + side * d for d in POUCHES_FRONT for side in (1, -1)] + [side * d % round_ for d in POUCHES_BACK for side in (1, -1)]
        for k, s in enumerate(spots):
            at = np.array([np.interp(s, far, path[:, c]) for c in range(3)])
            ahead = np.array([np.interp((s + 0.01) % round_, far, path[:, c]) for c in range(3)]) - np.array([np.interp((s - 0.01) % round_, far, path[:, c]) for c in range(3)])
            along = ahead / np.linalg.norm(ahead)
            away = np.array((along[1], -along[0], 0.0))
            at[2] = BELT[1] + 0.003
            if k == 0:
                self.pouch = (at, along, away)
            w, h, d = POUCH
            box = [(-w / 2, 0, -0.006), (w / 2, 0, -0.006), (w / 2, -h, -0.006), (-w / 2, -h, -0.006), (-w / 2 + 0.004, -0.004, d - 0.006), (w / 2 - 0.004, -0.004, d - 0.006), (w / 2 - 0.003, -h + 0.004, d), (-w / 2 + 0.003, -h + 0.004, d)]
            points = [at + along * a + np.array((0, 0, b)) + away * c for a, b, c in box]
            faces = [[7, 6, 5, 4], [4, 5, 1, 0], [3, 2, 6, 7], [3, 7, 4, 0], [6, 2, 1, 5]]
            flat = {0: (-w / 2, d), 1: (w / 2, d), 2: (w / 2, -h - d), 3: (-w / 2, -h - d), 4: (-w / 2, 0), 5: (w / 2, 0), 6: (w / 2, -h), 7: (-w / 2, -h)}
            wings = {0: (-w / 2 - d, 0), 3: (-w / 2 - d, -h), 1: (w / 2 + d, 0), 2: (w / 2 + d, -h)}
            uv = [[(wings if n > 2 and v in wings else flat)[v] for v in f] for n, f in enumerate(faces)]
            name = "pouch" if k == 0 else f"pouch{k}"
            out[name] = Piece(name, points, np.tile(torso, (8, 1)), faces, uv, "pouch", twin="pouch" if k else None)

        # The collar, standing on the neckline: its open front bridged.
        edge = shirt.rim(lambda p: abs(p[0]) < 0.14 and p[2] > 1.39)
        neck = np.array((0.0, (edge[:, 1].min() + edge[:, 1].max()) / 2))
        off = edge[:, :2] - neck
        turn = np.arctan2(off[:, 0], -off[:, 1])
        kept = np.abs(turn) > math.radians(36)
        order = np.argsort(turn[kept])
        sides = 14
        turns = [2 * math.pi * (i + 0.5) / sides for i in range(sides)]
        signed = [(a + math.pi) % (2 * math.pi) - math.pi for a in turns]
        r = np.interp(signed, turn[kept][order], np.linalg.norm(off, axis=1)[kept][order], period=2 * math.pi)
        z = np.interp(signed, turn[kept][order], edge[:, 2][kept][order], period=2 * math.pi)
        rows = []
        for grow, up in ((0.014, -0.020), (0.007, 0.004), (-0.003, 0.038), (-0.009, 0.038), (-0.010, 0.012)):
            rows.append([(neck[0] + (q + grow) * math.sin(a), neck[1] - (q + grow) * math.cos(a), h + up) for a, q, h in zip(turns, r, z)])
        out["collar"] = sheet("collar", rows, np.tile(self.bone(neck=0.5, chest=0.5), (5, sides, 1)), "skirt", closed=True)

    def legs(self, out):
        """A gaiter on each shin, over the shoe."""
        sides = 12
        rows = [[(x + p[0], p[1], p[2]) for p in ring(z, y, w, d, sides)] for z, x, y, w, d in GAITER]
        on = [[self.bone(shin_L=1 - share, foot_L=share)] * sides for share in (0.75, 0.3, 0.0, 0.0, 0.0)]
        out["gaiter"] = sheet("gaiter", rows, on, "gaiter", closed=True)
        out["gaiter_R"] = out["gaiter"].mirror("gaiter_R", self.sides)

    def head(self, out, wearer):
        """The helmet with its band, knot, tails and chin strap, and the officers' cap, made on the dummy's head and
        fitted onto this one."""
        on = self.bone(head=1.0)
        made = {}
        y, sides = 0.006, 16
        made["helmet"] = dome("helmet", [(1.598, y, 0.123, 0.150, 0.03), (1.613, y, 0.105, 0.129, 0.02), (1.640, y, 0.101, 0.125), (1.680, y, 0.093, 0.115), (1.716, y, 0.073, 0.091), (1.740, y, 0.040, 0.050), (1.749, y, 0, 0)], on, "helmet", sides)
        made["under"] = sheet("under", [ring(1.598, y, 0.123, 0.150, sides, 0.03), ring(1.610, y, 0.090, 0.114, sides)], np.tile(on, (2, sides, 1)), "strap", closed=True, inside=True)
        band = [(1.612, 0.103, 0.127), (1.617, 0.1090, 0.1335), (1.645, 0.1065, 0.1310), (1.653, 0.096, 0.119)]
        made["band"] = sheet("band", [ring(z, y, w, d, sides) for z, w, d in band], np.tile(on, (4, sides, 1)), "band", closed=True)
        back = y + 0.134
        knot = [(-0.021, back - 0.006, 1.650), (0.021, back - 0.006, 1.650), (0.021, back - 0.006, 1.614), (-0.021, back - 0.006, 1.614), (-0.013, back + 0.015, 1.644), (0.013, back + 0.015, 1.644), (0.013, back + 0.015, 1.620), (-0.013, back + 0.015, 1.620)]
        faces = [[4, 5, 6, 7], [0, 1, 5, 4], [7, 6, 2, 3], [0, 4, 7, 3], [5, 1, 2, 6]]
        flat = [(p[0] * (1.8 if i < 4 else 1.0), p[2] + (0.02 if i < 2 else -0.02 if i < 4 else 0)) for i, p in enumerate(knot)]
        made["knot"] = Piece("knot", knot, np.tile(on, (8, 1)), faces, [[flat[v] for v in f] for f in faces], "band")
        for side, name in ((1, "tail"), (-1, "tail_R")):
            rows = [[(side * (x0 + dx * w), back + dy, z) for dx in (-0.5, 0.5)] for z, x0, w, dy in ((1.440, 0.036, 0.040, 0.000), (1.535, 0.022, 0.034, 0.018), (1.632, 0.008, 0.018, 0.010))]
            rows = rows if side > 0 else [row[::-1] for row in rows]
            made[name] = sheet(name, rows, np.tile(on, (3, 2, 1)), "band", inside=True, twin=None if side > 0 else "tail")
            made[name + "_in"] = sheet(name + "_in", np.array(rows) - (0, 0.0015, 0), np.tile(on, (3, 2, 1)), "band", twin="tail")
            made[name + "_in"].mirrored = True
        # The officers' cap: a crown that rises to the front over a band, a peak and a badge.
        made["crown"] = dome("crown", [(1.628, 0.008, 0.092, 0.115), (1.668, 0.008, 0.112, 0.138, -0.06), (1.690, 0.008, 0.116, 0.142, -0.14), (1.704, 0.008, 0.100, 0.122, -0.16), (1.712, 0.008, 0, 0)], on, "band", sides)
        made["capband"] = sheet("capband", [ring(1.596, y, 0.090, 0.113, sides), ring(1.630, y, 0.0925, 0.1155, sides)], np.tile(on, (2, sides, 1)), "trim", closed=True)
        turns = np.radians(np.linspace(-56, 56, 7))
        peak = [[(w * math.sin(a), y - d * math.cos(a), z - drop * math.cos(a) ** 2) for a in turns] for w, d, z, drop in ((0.093, 0.158, 1.594, 0.014), (0.091, 0.113, 1.602, 0.0))]
        made["peak"] = sheet("peak", peak, np.tile(on, (2, 7, 1)), "peak")
        made["peak_in"] = sheet("peak_in", np.array(peak) - (0, 0, 0.002), np.tile(on, (2, 7, 1)), "peak", inside=True, twin="peak")
        made["peak_in"].mirrored = True
        made["badge"] = dome("badge", [(0.0, 0, 0.014, 0.017), (0.006, 0, 0.010, 0.012), (0.008, 0, 0, 0)], on, "badge", 8)
        made["badge"].at = np.array([(-x, y - 0.114 - z, 1.638 + b) for x, b, z in made["badge"].at])
        for piece in made.values():
            piece.at = np.array([tuple(wearer.head @ Vector(p)) for p in piece.at])
        # The chin strap, on the skin from under the helmet on one side to the other.
        rows = [[], []]
        for turn in np.radians(np.linspace(-112, 112, 9)):
            way = Vector((math.sin(turn), 0, -math.cos(turn)))
            middle = wearer.head @ Vector((0, -0.060 + 0.030 * (1 - math.cos(turn)), 1.565))
            hits = [wearer.face.ray_cast(middle + Vector((0, dy, 0)) + way * 0.3, -way, 0.3)[0] for dy in (0.007, -0.007)]
            for row, dy, hit in zip(rows, (0.007, -0.007), hits):
                hit = hit or middle + Vector((0, dy, 0)) + way * 0.075
                row.append(tuple(hit + way * 0.0035))
        made["strap"] = sheet("strap", rows, np.tile(on, (2, 9, 1)), "strap")
        out.update(made)

    def lay_out(self):
        """Gives every piece its place in the picture: each at the scale of its size times how `FINE` it is, a twin where
        its original is."""
        objects = {name: piece.object(name) for name, piece in self.pieces.items() if not piece.twin}
        for name, obj in objects.items():
            surface.pick(obj, range(len(obj.data.polygons)))
            surface.even(obj, lambda polygon, fine=FINE.get(name, 1.0): fine)
        surface.arrange(list(objects.values()), 2.0 * surface.MARGIN)
        for name, obj in objects.items():
            uv = obj.data.uv_layers["UVMap"].data
            self.pieces[name].uv = [[tuple(uv[k].uv) for k in p.loop_indices] for p in obj.data.polygons]
            bpy.data.objects.remove(obj)
        for piece in self.pieces.values():
            if piece.twin:
                source = self.pieces[piece.twin].uv
                piece.uv = [f[::-1] for f in source] if piece.mirrored else source

    def bake(self, out, keep=None):
        """Bakes the uniform into `<out>.normal.ktx2` and `<out>.surface.ktx2`, and gives the picture of
        its colours, with what is dyed (`DYE`) in its alpha. `keep` is a directory to leave PNGs of them in."""
        if keep:
            os.makedirs(keep, exist_ok=True)
        objects = {name: piece.object(name) for name, piece in self.pieces.items()}
        shown = lambda *names: [objects[name] for name in names]
        pouches = [obj for name, obj in objects.items() if name.startswith("pouch") and name != "pouch"]
        # What moves against another is not shaded by it; nor is the coat by the collar and the belt on it, or the
        # shade would show beside them as it bends.
        groups = [
            (shown("shirt"), []),
            (shown("collar", "skirt", "belt", "pouch"), [objects["shirt"], *pouches]),
            (shown("lining"), shown("skirt")),
            (shown("trousers"), []),
            (shown("gaiter"), []),
            (shown("shoe"), []),
            (shown("helmet", "under", "band", "knot", "tail"), []),
            (shown("strap"), []),
            (shown("crown", "capband", "peak"), []),
            (shown("badge"), []),
        ]
        baked = Folded(groups, [rough for _, _, rough, _, _ in FINISHES.values()], set(), SIDE, size=SIZE)
        drawn = Drawn(baked, self.pouch)
        baked.write(out, drawn.relief, keep=keep)
        picture = baked.coat([colour for colour, *_ in FINISHES.values()], drawn.paint, keep=keep)
        picture.name = "uniform"
        for obj in objects.values():
            bpy.data.objects.remove(obj)
        return picture

    def object(self, name, cap, material, plain=False):
        """The uniform with the officers' `cap` or the helmet, as one skinned mesh drawn in the material of the number
        `material`. `plain` paints it by its finishes in its vertex colours, for a look at
        its shape without the pictures."""
        hats = {"crown", "capband", "peak", "peak_in", "badge"}, {"helmet", "under", "band", "knot", "tail", "tail_in", "tail_R", "tail_R_in", "strap"}
        pieces = [piece for key, piece in self.pieces.items() if key not in hats[0 if not cap else 1]]
        at, on = np.concatenate([p.at for p in pieces]), np.concatenate([p.on for p in pieces])
        starts = np.cumsum([0] + [len(p.at) for p in pieces])
        me = bpy.data.meshes.new(name)
        me.from_pydata([tuple(p) for p in at], [], [[v + start for v in f] for p, start in zip(pieces, starts) for f in p.faces])
        me.uv_layers.new(name="UVMap").data.foreach_set("uv", [c for p in pieces for f in p.uv for corner in f for c in corner])
        colours = me.color_attributes.new("Color", "FLOAT_COLOR", "CORNER")
        finishes = list(FINISHES.values())
        shades = [((*finishes[k][0], MARK) if plain else (1.0, 1.0, 1.0, MARK)) for p in pieces for f, k in zip(p.faces, p.finish) for _ in f]
        colours.data.foreach_set("color", [c for shade in shades for c in shade])
        me.attributes.active_color = colours
        me.polygons.foreach_set("material_index", [material] * len(me.polygons))
        me.polygons.foreach_set("use_smooth", [True] * len(me.polygons))
        me.set_sharp_from_angle(angle=math.radians(60))
        obj = bpy.data.objects.new(name, me)
        bpy.context.scene.collection.objects.link(obj)
        for bone in self.groups:
            obj.vertex_groups.new(name=bone)
        for v, k in zip(*np.nonzero(on)):
            obj.vertex_groups[int(k)].add([int(v)], float(on[v, k]), "REPLACE")
        return obj


#: The mark on the uniform in the alpha of its vertex colours, which tells the clients to dye it (`people.ROLE` has
#: the other marks there).
MARK = 0.75


# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
class Folded(surface.Bake):
    """The vehicles' baker, with the folds of MakeHuman's own normal maps added to the edges it rounds off."""

    def rounded(self, t, of):
        edge = super().rounded(t, of)
        _, _, _, item, strength = list(FINISHES.values())[of]
        if not item:
            return edge
        image = bpy.data.images[f"normal_{item}"]
        picture = t.node("ShaderNodeTexImage", image=image)
        t.feed(picture.inputs["Vector"], t.node("ShaderNodeUVMap", uv_map="folds").outputs["UV"])
        folds = t.node("ShaderNodeNormalMap", uv_map="folds")
        folds.inputs["Strength"].default_value = strength
        t.feed(folds.inputs["Color"], picture.outputs["Color"])
        bent = t.vec("SUBTRACT", folds.outputs["Normal"], t.node("ShaderNodeNewGeometry").outputs["Normal"])
        # Clear outside the cloth, where the map says nothing.
        there = t.math("GREATER_THAN", picture.outputs["Alpha"], 0.99)
        return t.vec("NORMALIZE", t.vec("ADD", edge, t.scale(bent, there)))


class Drawn:
    """The detail drawn on the uniform: at each texel baked, its `height` over the cloth, metres, its `colour`, what
    of it is dyed (`dye`), and how much rougher it is than its finish (`rough`). `pouch` is the drawn pouch's top
    middle, the way along the belt and the way out."""

    FIELDS = ("place", "facing", "height", "colour", "dye", "rough")

    def __init__(self, baked, pouch):
        covered = baked.images["covered"][..., 0] > 0.5
        of, part = (np.rint(baked.images["of"][..., k]).astype(int)[covered] for k in (0, 1))
        self.place, self.facing = baked.images["place"][covered], baked.images["facing"][covered]
        finishes = list(FINISHES.values())
        self.colour = np.array([f[0] for f in finishes], np.float32)[of]
        self.dye = np.array([DYE[f[1]] for f in finishes], np.float32)[of]
        self.height, self.rough = np.zeros(len(of), np.float32), np.zeros(len(of), np.float32)
        self.pouch = pouch
        for name, number in baked.numbers.items():
            draw = getattr(self, "draw_" + name, None)
            if draw:
                self.each(np.nonzero(part == number)[0], draw)

    def each(self, found, draw):
        """Runs `draw` on the texels `found` alone."""
        whole = {field: getattr(self, field) for field in self.FIELDS}
        for field, values in whole.items():
            setattr(self, field, values[found])
        draw(*self.place.T)
        for field, values in whole.items():
            values[found] = getattr(self, field)
            setattr(self, field, values)

    def lay(self, amount, colour=None, dye="painted", high=0.0, rough=0.0, over=False):
        """Lays something on, as much of it as `amount` at each texel: its `colour`, and what of it is dyed; `high`
        metres of height more, or, `over` all that is there, that height alone; and how much rougher it is."""
        amount = np.clip(np.asarray(amount, np.float32), 0.0, 1.0)
        if colour is not None:
            self.colour = self.colour * (1 - amount[:, None]) + np.asarray(colour, np.float32) * amount[:, None]
            self.dye = self.dye * (1 - amount) + DYE[dye] * amount
        if over:
            self.height, self.rough = self.height * (1 - amount), self.rough * (1 - amount)
        self.height = self.height + high * amount
        self.rough = self.rough + rough * amount

    def button(self, away, show=1.0, size=0.0095, colour=BRASS):
        """A domed button where `away`, how far each texel is from its middle, is under `size`."""
        on = show * (1 - step(size - 0.0008, size + 0.0008, away))
        self.lay(show * (1 - step(size, size + 0.004, away)) * 0.5, (0.12, 0.12, 0.12), "coat")
        self.lay(on, colour, rough=-0.45, over=True)
        self.height = self.height + on * 0.0045 * np.sqrt(np.clip(1 - (away / size) ** 2, 0, 1))

    def seam(self, off, show=1.0, deep=0.0012, wide=0.0022):
        """A sewn seam where `off`, the distance from it, is nought, with the stitching beside it."""
        self.height = self.height - show * deep * (1 - step(0.3 * wide, wide, np.abs(off)))
        self.colour = self.colour * (1 - 0.35 * show * (1 - step(0.4 * wide, 1.2 * wide, np.abs(off))))[:, None]

    # ---- the coat ----
    def closing(self, x, z, front):
        """The front's edge, right over left, with its lace and its row of buttons."""
        self.height = self.height + front * 0.0016 * step(LAP + 0.0012, LAP - 0.0012, x) * step(-0.09, -0.02, x)
        self.lay(front * strip(x, LAP - 0.0085, 0.0075), LACE, high=0.0011)
        self.seam(x - LAP, front, deep=0.0018)
        for k in range(5):
            self.button(np.hypot(x - LAP + 0.032, z - (1.372 - 0.075 * k)), front)

    def crossed(self, x, z, front):
        """The two belts crossed over the coat, front and back, the one from the left shoulder on top."""
        (x0, z0), (x1, z1) = CROSS
        way = np.array((x1 - x0, z1 - z0)) / math.hypot(x1 - x0, z1 - z0)
        for side in (-1, 1):
            off = np.abs((side * x - x0) * way[1] - (z - z0) * way[0])
            along = (side * x - x0) * way[0] + (z - z0) * way[1]
            there = (np.abs(x) < 0.185) * (z > BELT[0] + 0.010) * (along > -0.06)
            on = there * (1 - step(CROSS_WIDE / 2 - 0.0008, CROSS_WIDE / 2 + 0.0008, off))
            self.lay(there * (1 - step(CROSS_WIDE / 2, CROSS_WIDE / 2 + 0.007, off)) * 0.45, (0.16, 0.16, 0.16), "coat")
            self.lay(on, BONE, high=0.0036, rough=-0.12, over=True)
            self.height = self.height - on * 0.0011 * strip(off, CROSS_WIDE / 2 - 0.0045, 0.0009)
            self.colour = self.colour * (1 - 0.25 * on * strip(off, CROSS_WIDE / 2 - 0.0045, 0.0009))[:, None]

    def draw_shirt(self, x, y, z):
        front, side = (self.facing[:, 1] < 0).astype(np.float32), np.abs(x)
        trunk = (side < 0.19).astype(np.float32)
        self.closing(x, z, front * trunk)
        # The seams: round the arms' tops, down the back and either side of it, and under the shoulders behind.
        self.seam(side - 0.186 - 0.05 * np.clip(1.40 - z, 0, 0.2), (z > 1.24).astype(np.float32))
        behind = (1 - front) * trunk
        self.seam(x, behind)
        self.seam(side - np.interp(z, [1.0, 1.12, 1.30], [0.055, 0.060, 0.110]), behind * (z < 1.30))
        self.crossed(x, z, front)
        out = ((self.facing[:, 1] * (y + 0.017) + self.facing[:, 2] * (z - 1.353)) > 0).astype(np.float32)
        # The straps on the shoulders, edged with lace, each with a button by the collar.
        top = step(0.35, 0.6, self.facing[:, 2])
        off = np.abs(y + 0.018)
        strap = top * strip(side, 0.150, 0.043) * (1 - step(0.0235, 0.025, off))
        self.lay(strap, LACE, high=0.0028, over=True)
        self.lay(top * strip(side, 0.150, 0.0375) * (1 - step(0.018, 0.0195, off)), CLOTH, "coat")
        self.button(np.hypot(side - 0.121, y + 0.018), top, 0.008)
        # The cuffs: lace along their edge, and three buttons up the back of the arm.
        cuff = out * step(CUFF + 0.001, CUFF + 0.003, side)
        self.lay(cuff * (1 - step(CUFF + 0.011, CUFF + 0.0125, side)), LACE, high=0.001)
        for k in range(3):
            self.button(np.hypot(side - (CUFF + 0.034 + 0.026 * k), y - 0.012), cuff * step(0.3, 0.5, self.facing[:, 2]), 0.0075)
        self.wear(0.08)

    def draw_collar(self, x, y, z):
        middle = (y.min() + y.max()) / 2
        turn = np.degrees(np.abs(np.arctan2(x, -(y - middle))))
        out = (self.facing[:, 0] * x + self.facing[:, 1] * (y - middle)) > 0
        # A patch of lace on either side of the front, with a button, and lace along the top.
        low = np.interp(turn, [0, 180], [z[turn < 20].min(), z[turn > 160].min()]) + 0.016
        self.lay(out * strip(turn, 24, 17) * strip(z, low + 0.0165, 0.012), LACE, high=0.0012)
        self.button(np.hypot((turn - 32) * 0.0013, z - low - 0.0165), out.astype(np.float32), 0.0065)
        self.seam(x, out * (turn < 40), deep=0.002)

    def draw_skirt(self, x, y, z):
        down = np.clip((SKIRT_TOP - z) / (SKIRT_TOP - HEM), 0, 1)
        front, side = (y < -0.02).astype(np.float32), np.abs(x)
        turn = np.arctan2(x, -(y + 0.025))
        # The cloth hanging in soft pleats, deeper towards the hem.
        self.height = self.height + 0.0045 * down * np.sin(turn * 11 + 0.8 * np.sin(turn * 3)) * (1 - 0.8 * front * (side < 0.09))
        edge = opened(down)
        self.lay(1 - step(HEM + 0.0135, HEM + 0.015, z), LACE, high=0.0011)
        self.lay(front * (1 - step(edge + 0.0135, edge + 0.015, side)), LACE, high=0.0011)
        # The vent behind, laced, and the seams that run down to it with a button at the top of each.
        behind = 1 - front
        self.lay(behind * (1 - step(0.0115, 0.013, side)) * (z < 0.90), LACE, high=0.0011)
        self.seam(x, behind, deep=0.0030, wide=0.0030)
        self.seam(side - 0.058 - 0.02 * down, behind)
        self.button(np.hypot(side - 0.058, z - 0.972), behind)
        # A slanted flap over the pocket on either side.
        flank = (np.abs(np.degrees(np.abs(turn)) - 78) < 40).astype(np.float32)
        across, up = (np.degrees(np.abs(turn)) - 78) * 0.0031, z - 0.885
        up = up + 0.18 * across
        flap = flank * strip(across, 0, 0.066) * strip(up, 0, 0.024)
        self.lay(flap, LACE, high=0.0030, over=False)
        self.lay(flank * strip(across, 0, 0.0625) * strip(up, 0.002, 0.0225), CLOTH, "coat")
        for k in (-1, 0, 1):
            self.button(np.hypot(across - 0.044 * k, up + 0.013), flank, 0.0075)
        self.wear(0.10, low=HEM)

    # ---- the belt and what hangs on it ----
    def draw_belt(self, x, y, z):
        middle = (BELT[0] + BELT[1]) / 2
        self.height = self.height - 0.0009 * strip(np.abs(z - middle), 0.0145, 0.0010) - 0.0006 * strip(z, middle, 0.0008)
        self.colour = self.colour * (1 - 0.25 * strip(np.abs(z - middle), 0.0145, 0.0010))[:, None]
        front = (y < 0).astype(np.float32)
        # The buckle: a brass plate with its bar.
        plate = front * strip(x, 0, 0.027) * strip(z, middle, 0.0195)
        self.lay(plate, BRASS, high=0.0032, rough=-0.4, over=True)
        inner = front * strip(x, 0, 0.0195) * strip(z, middle, 0.0125)
        self.lay(inner, WEB, over=True, high=0.0008)
        self.lay(front * strip(x, 0.002, 0.0028) * strip(z, middle, 0.0150), BRASS, high=0.0030, rough=-0.4, over=True)
        self.wear(0.12)

    def draw_pouch(self, x, y, z):
        at, along, away = self.pouch
        off = self.place - np.array(at, np.float32)
        a, up, w = off @ np.array(along, np.float32), off[:, 2], POUCH[0]
        face = step(0.5, 0.7, self.facing @ np.array(away, np.float32))
        # The flap over the upper part, bound at its edge, with a stud on its strap.
        lip = -0.047 + 0.006 * np.cos(a / (w / 2) * math.pi / 2)
        flap = step(lip - 0.0012, lip + 0.0004, up)
        self.lay(face * (1 - step(0.0, 0.008, lip - up)) * (1 - flap) * 0.55, (0.02, 0.022, 0.012))
        self.height = self.height + 0.0034 * flap
        self.colour = self.colour * (1 + 0.12 * flap)[:, None]
        self.height = self.height - 0.0010 * face * strip(up - lip, 0.0055, 0.0009)
        self.lay(face * strip(a, 0, 0.0085) * strip(up, -0.036, 0.024), WEB, high=0.0022)
        self.button(np.hypot(a, up + 0.045), face, 0.0062)
        self.seam(np.abs(a) - w / 2 + 0.006, face * (1 - flap))
        self.wear(0.16)

    # ---- the legs ----
    def draw_trousers(self, x, y, z):
        side = np.where(x > 0, 1.0, -1.0)
        out = step(0.35, 0.6, self.facing[:, 0] * side)
        self.seam(y - 0.020, out)
        # A cargo pocket on the outside of each thigh: its bag, its flap and two studs.
        a, up = y - 0.012, z - 0.560
        bag = out * strip(a, 0, 0.056) * strip(up, 0, 0.058)
        self.lay(bag, np.array(OLIVE) * 1.06, high=0.0052, over=True)
        self.height = self.height - bag * 0.0016 * strip(a, 0, 0.006)
        flap = out * strip(a, 0, 0.0585) * strip(up, 0.042, 0.021)
        self.lay(out * strip(a, 0, 0.058) * strip(up, 0.017, 0.005), np.array(OLIVE) * 0.45)
        self.lay(flap, np.array(OLIVE) * 1.12, high=0.0035)
        for k in (-1, 1):
            self.button(np.hypot(a - 0.036 * k, up - 0.031), out, 0.0055, np.array(WEB) * 0.6)
        # A patch over the knee, sewn on.
        knee = step(0.3, 0.55, -self.facing[:, 1])
        across = np.abs(np.abs(x) - 0.112)
        patch = np.maximum(across - 0.043, np.abs(z - 0.505) - 0.052)
        self.seam(patch, knee, deep=0.0009)
        self.wear(0.16, low=0.40, dusty=0.25)

    def draw_gaiter(self, x, y, z):
        out = step(0.45, 0.7, self.facing[:, 0])
        middle = np.interp(z, [row[0] for row in GAITER], [row[2] for row in GAITER])
        a = y - middle
        # The edge it closes along on the outside, and the straps over it, each with its buckle.
        self.height = self.height + 0.0016 * out * step(0.004, 0.002, a - 0.014)
        self.seam(a - 0.015, out)
        for k in range(6):
            up = np.abs(z - 0.112 - 0.050 * k)
            self.lay(out * strip(a, 0, 0.030) * (1 - step(0.0075, 0.012, up)) * 0.5, np.array(CANVAS) * 0.3)
            self.lay(out * strip(a, 0, 0.028) * (1 - step(0.0062, 0.0074, up)), LEATHER, high=0.0024, rough=-0.2)
            self.lay(out * strip(a, -0.012, 0.0068) * (1 - step(0.0080, 0.0092, up)), BRASS, high=0.0030, rough=-0.4)
            self.lay(out * strip(a, -0.012, 0.0036) * (1 - step(0.0048, 0.0060, up)), LEATHER)
        self.seam(z - GAITER_TOP + 0.014)
        self.seam(z - 0.080)
        self.wear(0.18, low=0.06, dusty=0.55)

    def draw_shoe(self, x, y, z):
        self.lay(1 - step(0.010, 0.013, z), SOLE, rough=0.3)
        self.seam(z - 0.014, deep=0.0016)
        self.wear(0.2, low=0.0, dusty=0.4)

    # ---- the head ----
    def draw_helmet(self, x, y, z):
        spots = painting.lumps(self.place * 22.0, 5)
        self.colour = self.colour * (0.86 + 0.28 * spots)[:, None]
        self.height = self.height + 0.0010 * (painting.lumps(self.place * 60.0, 9) - 0.5)
        self.wear(0.1)

    def draw_band(self, x, y, z):
        # A long cloth wound round: its turns, each lapping the one under it, a little askew.
        turn = np.arctan2(x, -(y - (y.min() + y.max()) / 2))
        turns = (z - z.min()) / 0.0145 + 0.35 * np.sin(turn * 2 + 0.6) + 0.20 * np.sin(turn * 5)
        lap = turns - np.floor(turns)
        self.height = self.height + 0.0030 * lap + 0.0007 * np.sin(turn * 46 + turns * 5)
        self.colour = self.colour * (0.62 + 0.38 * step(0.0, 0.35, lap))[:, None]
        self.wear(0.08)

    def draw_knot(self, x, y, z):
        self.height = self.height + 0.0016 * np.sin(z * 900 + x * 300)
        self.wear(0.1)

    def draw_tail(self, x, y, z):
        self.lay(1 - step(z.min() + 0.0105, z.min() + 0.012, z), LACE, high=0.0008)
        self.height = self.height + 0.0012 * np.sin(x * 620 + z * 40)
        self.wear(0.08)

    def draw_crown(self, x, y, z):
        self.seam(z - np.percentile(z, 62))
        self.wear(0.06)

    def draw_capband(self, x, y, z):
        self.seam(z - z.min() - 0.004)
        self.seam(z - z.max() + 0.004)

    # ---- all of it ----
    def wear(self, much, low=None, dusty=0.0):
        """Uneven, worn cloth: patches a little lighter and darker, and dust towards `low`, a height."""
        at = self.place
        self.colour = self.colour * (1 + much * (1.6 * painting.lumps(at * 14.0, 3) - 0.8) + 0.05 * (painting.noise(at * 420.0, 7) - 0.5))[:, None]
        if low is not None and dusty:
            reach = step(0.30, 0.0, at[:, 2] - low) * dusty * painting.lumps(at * 20.0, 11)
            self.colour = self.colour * (1 - reach[:, None]) + np.array(DUST, np.float32) * reach[:, None]

    def relief(self, r):
        r.height += self.height
        r.rough += self.rough

    def paint(self, coat):
        """Paints it: its colours, darker where the sky is shut out and where a fold turns away. Most of the shade is
        the browser's to draw from the baked surface; this much is for the Quest, which has none, and for afar."""
        shade = (0.60 + 0.40 * coat.sky) * (1.0 - 0.9 * np.clip(coat.edge - 0.01, 0.0, 0.35))
        coat.colour = self.colour * shade[:, None]
        coat.alpha = self.dye


def strip(at, middle, half, soft=0.0008):
    """1 within `half` of `middle`, 0 outside it, over `soft` metres."""
    return 1 - step(half - soft, half + soft, np.abs(at - middle))
