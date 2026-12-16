"""
What the vehicle builders share. Each is run by Blender with its own directory on `sys.path`.
"""

import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []

# The materials of the model being built, in the order parts name them by index. Each builder fills it.
MATERIALS = []


def arg(name, default=None):
    return argv[argv.index(name) + 1] if name in argv else default


def material(name, rgb):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*rgb, 1.0)
    bsdf.inputs["Roughness"].default_value = 1.0
    m.diffuse_color = (*rgb, 1.0)
    return m


def about_x(angle):
    return Matrix.Rotation(angle, 4, "X")


def about_y(angle):
    return Matrix.Rotation(angle, 4, "Y")


def about_z(angle):
    return Matrix.Rotation(angle, 4, "Z")


def stadium(front, rear, z, radius, steps=8):
    """The (y, z) outline of a track: two arcs joined by straights, going over the top first."""
    loop = []
    for k in range(steps + 1):
        a = math.pi / 2 - math.pi * k / steps
        loop.append((front + radius * math.cos(a), z + radius * math.sin(a)))
    for k in range(steps + 1):
        a = -math.pi / 2 - math.pi * k / steps
        loop.append((rear + radius * math.cos(a), z + radius * math.sin(a)))
    # Drop the duplicated join points at the arcs' ends.
    return [p for i, p in enumerate(loop) if i == 0 or p != loop[i - 1]]


def track_loops(circles, thickness=0.08, steps=16):
    """The (y, z) outline of a track drawn tight round `circles` (y, z, radius): the outer loop and the
    inner one, point for point, for `Part.ring`."""
    samples = []
    for y, z, r in circles:
        for k in range(steps):
            a = 2 * math.pi * k / steps
            samples.append((y + (r + thickness) * math.cos(a), z + (r + thickness) * math.sin(a), y + (r + 0.01) * math.cos(a), z + (r + 0.01) * math.sin(a)))
    samples = sorted(set(samples))

    def cross(o, a, b):
        return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])

    def half(points):
        chain = []
        for p in points:
            while len(chain) >= 2 and cross(chain[-2], chain[-1], p) <= 1e-9:
                chain.pop()
            chain.append(p)
        return chain[:-1]

    around = half(samples) + half(samples[::-1])
    return [(p[0], p[1]) for p in around], [(p[2], p[3]) for p in around]


# Where a track's faces lie across the link texture (`render/tracks.ts` in the client), as its v: the tread
# across the width, the inside across the width, and the links' ends from the tread to the inside.
TRACK_TREAD_V = (0.0, 0.5)
TRACK_INSIDE_V = (0.5, 0.875)
TRACK_ENDS_V = (0.875, 1.0)


def track(name, outer, inner, x, width, mat, pitch, parent=None):
    """One side's track as its own part, `name` (the client finds `track_L` and `track_R`): the band between
    the loops `outer` and `inner` (as `track_loops` gives them), `width` wide about x = `x`. Its uv's u is
    how far round the loop a point is, in links of about `pitch` metres (a whole number of them, so the
    texture meets itself where the loop closes), and its v where the face lies across the link texture
    (`TRACK_TREAD_V` and the others). The inside runs as far round in links as the outside, so a link
    moves round both as one."""
    part = Part(name, parent=parent)
    bm = part.bm
    uv = bm.loops.layers.uv.verify()
    n = len(outer)
    lengths = [math.dist(outer[i], outer[(i + 1) % n]) for i in range(n)]
    links = max(1, round(sum(lengths) / pitch))
    around = [0.0]
    for length in lengths:
        around.append(around[-1] + length * links / sum(lengths))
    x0, x1 = x - width / 2, x + width / 2
    verts = {(name_, at, i): bm.verts.new((at, *loop[i])) for name_, loop in (("o", outer), ("i", inner)) for at in (x0, x1) for i in range(n)}

    def face(corners, uvs):
        f = bm.faces.new(corners)
        f.material_index = mat
        for loop_, coords in zip(f.loops, uvs):
            loop_[uv].uv = coords

    for i in range(n):
        j = (i + 1) % n
        u0, u1 = around[i], around[i + 1]
        (t0, t1), (s0, s1), (e0, e1) = TRACK_TREAD_V, TRACK_INSIDE_V, TRACK_ENDS_V
        # The tread, x0 to x1 across it.
        face((verts["o", x0, i], verts["o", x0, j], verts["o", x1, j], verts["o", x1, i]), ((u0, t0), (u1, t0), (u1, t1), (u0, t1)))
        # The inside, x0 to x1 across it.
        face((verts["i", x0, i], verts["i", x0, j], verts["i", x1, j], verts["i", x1, i]), ((u0, s0), (u1, s0), (u1, s1), (u0, s1)))
        # The links' ends on either side, from the tread to the inside.
        for at in (x0, x1):
            face((verts["o", at, i], verts["o", at, j], verts["i", at, j], verts["i", at, i]), ((u0, e0), (u1, e0), (u1, e1), (u0, e1)))
    return part.build()


def clip_x(outline, lo, hi):
    """The part of a closed (x, y) outline between x = `lo` and x = `hi`, metres, as an outline again; empty
    when none of it is. Used to cut a wing into its centre section and the panels either side."""
    for bound, keep in ((lo, lambda x: x >= lo), (hi, lambda x: x <= hi)):
        clipped = []
        for i, p in enumerate(outline):
            q = outline[(i + 1) % len(outline)]
            if keep(p[0]):
                clipped.append(p)
            if keep(p[0]) != keep(q[0]):
                t = (bound - p[0]) / (q[0] - p[0])
                clipped.append((bound, p[1] + t * (q[1] - p[1])))
        # A corner that lies on the cut comes out twice; once is enough.
        outline = [p for i, p in enumerate(clipped) if p != clipped[i - 1]]
    return outline if len(outline) >= 3 else []


def rebase(obj, at):
    """Moves an object's origin to `at` without moving its geometry: the mesh shifts by -at and the object
    by +at."""
    at = Vector(at)
    obj.data.transform(Matrix.Translation(-at))
    obj.location = obj.location + at


def tracked_preview(directory, length, ride):
    """Renders a tracked vehicle `length` m long, whose ground is `ride` m below its origin, from the
    side, the top, the front, the front left and the rear right into `directory`."""
    scene = bpy.context.scene
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.render.resolution_x, scene.render.resolution_y = 1000, 580
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    middle = 0.9 - ride
    views = {
        "side": ("ORTHO", Vector((14, 1.0, middle)), Vector((0, 1.0, middle)), length + 4.5),
        "top": ("ORTHO", Vector((0, 1.0, 14)), Vector((0, 1.0, 0)), length + 4.5),
        "front": ("ORTHO", Vector((0, 14, middle)), Vector((0, 0, middle)), 6.0),
        "three": ("PERSP", Vector((-10.5, 10.5, 3.0)), Vector((0, 1.2, middle)), 0),
        "rear": ("PERSP", Vector((8.5, -11.0, 5.0)), Vector((0, 0, middle)), 0),
    }
    for name, (kind, pos, target, scale) in views.items():
        cam_data.type = kind
        if kind == "ORTHO":
            cam_data.ortho_scale = scale
        cam.location = pos
        cam.rotation_euler = (target - pos).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


def export(out):
    os.makedirs(os.path.dirname(out), exist_ok=True)
    bpy.ops.object.select_all(action="SELECT")
    kwargs = dict(
        filepath=out,
        export_format="GLB",
        use_selection=True,
        export_yup=True,
        export_apply=True,
        export_animations=False,
        export_skins=False,
        export_cameras=False,
        export_lights=False,
        export_extras=False,
        export_materials="EXPORT",
    )
    valid = bpy.ops.export_scene.gltf.get_rna_type().properties.keys()
    bpy.ops.export_scene.gltf(**{k: v for k, v in kwargs.items() if k in valid})


def _cut_by(poly, by):
    """The pieces of the convex polygon `poly` outside the convex polygon `by` (both 2D, `by`
    anticlockwise), each a convex polygon, or `poly` itself where the two only touch."""

    def side(a, b, p):
        return (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])

    def split(poly, a, b):
        inside, outside = [], []
        for i, p in enumerate(poly):
            q = poly[(i + 1) % len(poly)]
            sp, sq = side(a, b, p), side(a, b, q)
            (inside if sp >= 0 else outside).append(p)
            if (sp >= 0) != (sq >= 0):
                t = sp / (sp - sq)
                cut = (p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1]))
                inside.append(cut)
                outside.append(cut)
        return inside, outside

    pieces, rest = [], poly
    for i in range(len(by)):
        rest, out = split(rest, by[i], by[(i + 1) % len(by)])
        if len(out) >= 3 and abs(_area(out)) > 1e-9:
            pieces.append(out)
        if len(rest) < 3:
            break
    if len(rest) < 3 or abs(_area(rest)) < 1e-9:
        return [poly]
    return pieces


def _area(poly):
    return 0.5 * sum(poly[i - 1][0] * poly[i][1] - poly[i][0] * poly[i - 1][1] for i in range(len(poly)))


def bury_covered(bm, over=()):
    """Cuts away every part of a face that another face of the mesh lies on, facing the same way in the
    same plane, where the two would fight for the same pixels (z-fighting): a solid built flush into
    another, or a plate laid on a surface. The face added later wins, as a detail over what it is laid
    on, so the one added first loses what is under the other; what is left of it stays. Only what lies
    in one plane is touched, so the model looks the same but for the flicker. `over` are faces of
    another part, each a list of points wound to face its way, that win over all of this one's and
    are not kept: a body for the door that closes into it."""
    foreign = bm.faces.layers.int.new("foreign")
    for points in over:
        f = bm.faces.new([bm.verts.new(p) for p in points])
        f[foreign] = 1
    # Each face's rank in the order it was added, which the triangles it is split into keep.
    order = bm.faces.layers.int.new("order")
    for i, f in enumerate(bm.faces):
        f[order] = i
    # A face whose corners are not in one plane is split as the exporter would split it, so that the
    # triangle of it that lies on another face is found.
    bent = []
    for f in bm.faces:
        f.normal_update()
        if len(f.verts) > 3 and any(abs(f.normal.dot(v.co - f.verts[0].co)) > 1e-5 for v in f.verts):
            bent.append(f)
    if bent:
        bmesh.ops.triangulate(bm, faces=bent)
    for f in bm.faces:
        f.normal_update()

    def plane(f):
        n = f.normal
        return n, n.dot(f.verts[0].co)

    # Faces that share a plane and a facing with another, where their bounds meet. The key's grid is
    # offset by an odd amount so that the round numbers models are built with do not fall on its lines.
    groups = {}
    for f in bm.faces:
        n, d = plane(f)
        if n.length < 0.5:
            continue
        key = tuple(math.floor(x * 10 + 0.3183) for x in n) + (math.floor(d * 100 + 0.3183),)
        groups.setdefault(key, []).append(f)

    def bounds(f):
        return [min(v.co[k] for v in f.verts) for k in range(3)], [max(v.co[k] for v in f.verts) for k in range(3)]

    involved = set()
    for faces in groups.values():
        boxes = [bounds(f) for f in faces]
        for a in range(len(faces)):
            for b in range(a + 1, len(faces)):
                fa, fb = faces[a], faces[b]
                if fa.normal.dot(fb.normal) < 0.9999 or abs(plane(fa)[1] - plane(fb)[1]) > 1e-4:
                    continue
                (lo_a, hi_a), (lo_b, hi_b) = boxes[a], boxes[b]
                if all(lo_b[k] < hi_a[k] - 1e-5 and lo_a[k] < hi_b[k] - 1e-5 for k in range(3) if abs(fa.normal[k]) < 0.999):
                    involved.update((fa, fb))
    if not involved:
        _drop_foreign(bm, foreign, order)
        return
    def frame(n):
        u = (Vector((0, 0, 1)).cross(n) if abs(n.z) < 0.9 else Vector((1, 0, 0)).cross(n)).normalized()
        return u, n.cross(u)

    def convex(f):
        u, v = frame(f.normal)
        p = [(c.co.dot(u), c.co.dot(v)) for c in f.verts]
        turns = [(p[i][0] - p[i - 1][0]) * (p[(i + 1) % len(p)][1] - p[i][1]) - (p[i][1] - p[i - 1][1]) * (p[(i + 1) % len(p)][0] - p[i][0]) for i in range(len(p))]
        return all(t > -1e-12 for t in turns) or all(t < 1e-12 for t in turns)

    # Faces are cut as they are, whole, where they are convex (a quad cut by a quad leaves fewer pieces
    # than its triangles cut by triangles would); the others are split into triangles first.
    concave = [f for f in involved if not convex(f)]
    split = bmesh.ops.triangulate(bm, faces=concave)["faces"] if concave else []
    for f in split:
        f.normal_update()

    # Settle each face against those added after it, newest first, cutting it into what they leave.
    alive = [f for f in dict.fromkeys((*involved, *split)) if f.is_valid]  # a split face lives on as one of its triangles
    alive.sort(key=lambda f: -f[order])
    settled = []
    for f in alive:
        n, d = plane(f)
        u, v = frame(n)
        flat = [(c.co.dot(u), c.co.dot(v)) for c in f.verts]
        if _area(flat) < 0:
            flat = flat[::-1]
        pieces = [flat]
        for g in settled:
            if g.normal.dot(n) < 0.9999 or abs(plane(g)[1] - d) > 1e-4:
                continue
            by = [(c.co.dot(u), c.co.dot(v)) for c in g.verts]
            if _area(by) < 0:
                by = by[::-1]
            if abs(_area(by)) < 1e-12:
                continue
            pieces = [p for piece in pieces for p in _cut_by(piece, by)]
        if pieces == [flat]:
            settled.append(f)
            continue
        # Rebuild the face as the pieces left of it, on its own plane and facing its own way.
        mat, rank, lent, smooth = f.material_index, f[order], f[foreign], f.smooth
        for piece in pieces:
            piece = [q for i, q in enumerate(piece) if abs(q[0] - piece[i - 1][0]) + abs(q[1] - piece[i - 1][1]) > 1e-7]
            if len(piece) < 3:
                continue
            new = bm.faces.new([bm.verts.new(u * x + v * y + n * d) for x, y in piece])
            new.material_index, new[order], new[foreign], new.smooth = mat, rank, lent, smooth
            new.normal_update()
            if new.normal.dot(n) < 0:
                new.normal_flip()
            settled.append(new)
        bm.faces.remove(f)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    _drop_foreign(bm, foreign, order)


def _drop_foreign(bm, foreign, order):
    """Removes the faces `bury_covered` was lent, and the corners nothing else uses, and its layers."""
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f[foreign]], context="FACES_ONLY")
    bmesh.ops.delete(bm, geom=[e for e in bm.edges if not e.link_faces], context="EDGES")
    bmesh.ops.delete(bm, geom=[v for v in bm.verts if not v.link_faces], context="VERTS")
    bm.faces.layers.int.remove(order)
    bm.faces.layers.int.remove(foreign)


def bury_object(obj):
    """`bury_covered` on a built object's mesh, for one made of parts joined after they were built."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bury_covered(bm)
    bm.to_mesh(obj.data)
    bm.free()


class Part:
    """A mesh under construction: primitives are added in the part's own frame, each with a material."""

    def __init__(self, name, location=(0.0, 0.0, 0.0), parent=None):
        self.bm = bmesh.new()
        self.name = name
        self.location = Vector(location)
        self.parent = parent

    def _tag(self, verts, mat):
        for face in {f for v in verts for f in v.link_faces}:
            face.material_index = mat

    def box(self, centre, size, mat, rx=0.0):
        m = Matrix.Translation(centre) @ Matrix.Rotation(rx, 4, "X") @ Matrix.Diagonal((*size, 1.0))
        self._tag(bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"], mat)

    def bar(self, a, b, width, depth, mat):
        """A bar from `a` to `b`, `width` by `depth` across."""
        a, b = Vector(a), Vector(b)
        along = b - a
        turn = along.to_track_quat("Z", "Y").to_matrix().to_4x4()
        m = Matrix.Translation((a + b) / 2) @ turn @ Matrix.Diagonal((width, depth, along.length, 1.0))
        self._tag(bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"], mat)

    def cylinder(self, centre, radius, depth, mat, axis="Z", segments=10, radius2=None, squash=(1.0, 1.0), smooth=False):
        """A cylinder or frustum. `squash` stretches the two cross-section axes (a slot or an ellipse).
        With `smooth` its sides are shaded round, a barrel or a roller, while its end caps stay flat and crisp."""
        turn = {"Z": Matrix.Identity(4), "X": Matrix.Rotation(math.pi / 2, 4, "Y"), "Y": Matrix.Rotation(-math.pi / 2, 4, "X")}[axis]
        flat = Matrix.Diagonal((squash[0], squash[1], 1.0, 1.0))
        m = Matrix.Translation(centre) @ turn @ flat
        verts = bmesh.ops.create_cone(
            self.bm,
            cap_ends=True,
            cap_tris=False,
            segments=segments,
            radius1=radius,
            radius2=radius if radius2 is None else radius2,
            depth=depth,
            matrix=m,
        )["verts"]
        self._tag(verts, mat)
        if smooth:
            for face in {f for v in verts for f in v.link_faces if len(f.verts) <= 4}:
                face.smooth = True

    def prism(self, profile, x0, x1, mat):
        """Extrudes a closed (y, z) outline along X, from x0 to x1."""
        a = [self.bm.verts.new((x0, y, z)) for y, z in profile]
        b = [self.bm.verts.new((x1, y, z)) for y, z in profile]
        faces = [self.bm.faces.new(a), self.bm.faces.new(b[::-1])]
        for i in range(len(profile)):
            j = (i + 1) % len(profile)
            faces.append(self.bm.faces.new((a[i], a[j], b[j], b[i])))
        for face in faces:
            face.material_index = mat

    def build(self):
        bmesh.ops.remove_doubles(self.bm, verts=self.bm.verts, dist=1e-4)
        bmesh.ops.recalc_face_normals(self.bm, faces=self.bm.faces)
        bury_covered(self.bm)
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for m in MATERIALS:
            mesh.materials.append(m)
        obj = bpy.data.objects.new(self.name, mesh)
        obj.location = self.location
        bpy.context.scene.collection.objects.link(obj)
        if self.parent:
            obj.parent = self.parent
        return obj

    def dome(self, centre, scale, mat, floor, u=14, v=8):
        """The part of an ellipsoid above the horizontal plane `floor` (relative to its centre)."""
        m = Matrix.Translation(centre) @ Matrix.Diagonal((*scale, 1.0))
        verts = bmesh.ops.create_uvsphere(self.bm, u_segments=u, v_segments=v, radius=1.0, matrix=m)["verts"]
        below = [vert for vert in verts if vert.co.z < centre[2] + floor * scale[2] - 1e-4]
        bmesh.ops.delete(self.bm, geom=below, context="VERTS")
        self._tag([vert for vert in verts if vert.is_valid], mat)

    def loft(self, stations, mat, segments=12, power=2.0, smooth=False):
        """A body along Y through elliptical cross-sections `(y, centre_x, centre_z, radius_x, radius_z)`.
        `power` squares them off: 2 is an ellipse, higher is boxier. With `smooth` its skin is shaded
        as one round surface, while its two end caps stay flat."""
        rings = []
        for y, cx, cz, rx, rz in stations:
            ring = []
            for k in range(segments):
                a = 2 * math.pi * k / segments
                c, s = math.cos(a), math.sin(a)
                x = rx * math.copysign(abs(c) ** (2 / power), c)
                z = rz * math.copysign(abs(s) ** (2 / power), s)
                ring.append(self.bm.verts.new((cx + x, y, cz + z)))
            rings.append(ring)
        faces = [self.bm.faces.new(rings[0]), self.bm.faces.new(rings[-1][::-1])]
        for a, b in zip(rings, rings[1:]):
            for i in range(segments):
                j = (i + 1) % segments
                faces.append(self.bm.faces.new((a[i], a[j], b[j], b[i])))
        for face in faces:
            face.material_index = mat
            face.smooth = smooth and len(face.verts) == 4

    def ring(self, outer, inner, x0, x1, mat):
        """Extrudes the band between two (y, z) loops along X."""
        n = len(outer)
        verts = {
            (name, x, i): self.bm.verts.new((x, *loop[i]))
            for name, loop in (("o", outer), ("i", inner))
            for x in (x0, x1)
            for i in range(n)
        }
        for i in range(n):
            j = (i + 1) % n
            for x in (x0, x1):
                self.bm.faces.new((verts["o", x, i], verts["o", x, j], verts["i", x, j], verts["i", x, i])).material_index = mat
            self.bm.faces.new((verts["o", x0, i], verts["o", x0, j], verts["o", x1, j], verts["o", x1, i])).material_index = mat
            self.bm.faces.new((verts["i", x0, i], verts["i", x0, j], verts["i", x1, j], verts["i", x1, i])).material_index = mat


class Bird(Part):
    """The rounder, turned shapes of the hen and the tupp."""

    def box(self, centre, size, mat, rx=0.0, ry=0.0, rz=0.0):
        m = (
            Matrix.Translation(centre)
            @ Matrix.Rotation(rz, 4, "Z")
            @ Matrix.Rotation(ry, 4, "Y")
            @ Matrix.Rotation(rx, 4, "X")
            @ Matrix.Diagonal((*size, 1.0))
        )
        self._tag(bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"], mat)

    def cylinder(self, centre, radius, depth, mat, axis="Z", segments=10, radius2=None, rx=0.0):
        turn = {"Z": Matrix.Identity(4), "X": Matrix.Rotation(math.pi / 2, 4, "Y"), "Y": Matrix.Rotation(-math.pi / 2, 4, "X")}[axis]
        m = Matrix.Translation(centre) @ Matrix.Rotation(rx, 4, "X") @ turn
        verts = bmesh.ops.create_cone(
            self.bm,
            cap_ends=True,
            cap_tris=False,
            segments=segments,
            radius1=radius,
            radius2=radius if radius2 is None else radius2,
            depth=depth,
            matrix=m,
        )["verts"]
        self._tag(verts, mat)

    def blob(self, centre, scale, mat, u=12, v=8, rx=0.0):
        """A faceted ellipsoid."""
        m = Matrix.Translation(centre) @ Matrix.Rotation(rx, 4, "X") @ Matrix.Diagonal((*scale, 1.0))
        self._tag(bmesh.ops.create_uvsphere(self.bm, u_segments=u, v_segments=v, radius=1.0, matrix=m)["verts"], mat)

    def dome(self, centre, scale, mat, floor, u=12, v=8):
        """The part of an ellipsoid above the horizontal plane `floor` (relative to its centre)."""
        m = Matrix.Translation(centre) @ Matrix.Diagonal((*scale, 1.0))
        verts = bmesh.ops.create_uvsphere(self.bm, u_segments=u, v_segments=v, radius=1.0, matrix=m)["verts"]
        below = [vert for vert in verts if vert.co.z < centre[2] + floor * scale[2] - 1e-4]
        bmesh.ops.delete(self.bm, geom=below, context="VERTS")
        self._tag([vert for vert in verts if vert.is_valid], mat)

    def cone(self, base, tip, radius, mat, segments=6):
        """A cone from a circle of `radius` at `base` to a point at `tip`."""
        base, tip = Vector(base), Vector(tip)
        axis = tip - base
        m = Matrix.Translation((base + tip) / 2) @ axis.to_track_quat("Z", "Y").to_matrix().to_4x4()
        verts = bmesh.ops.create_cone(self.bm, cap_ends=True, cap_tris=False, segments=segments, radius1=radius, radius2=0.0, depth=axis.length, matrix=m)["verts"]
        self._tag(verts, mat)


def preview(directory, middle=-1.5, scale=11.5):
    """Renders a bird's four standard views into `directory`, `middle` being the height to centre on and
    `scale` how much the flat views take in, metres."""
    scene = bpy.context.scene
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.render.resolution_x, scene.render.resolution_y = 900, 700
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    views = {
        "side": ("ORTHO", Vector((16, 0, middle)), Vector((0, 0, middle)), scale),
        "front": ("ORTHO", Vector((0, 16, middle)), Vector((0, 0, middle)), scale),
        "three": ("PERSP", Vector((12, 11, middle + 4)), Vector((0, 0, middle)), 0),
        "rear": ("PERSP", Vector((-9, -12, middle + 4.5)), Vector((0, 0, middle)), 0),
    }
    for name, (kind, pos, target, scale) in views.items():
        cam_data.type = kind
        if kind == "ORTHO":
            cam_data.ortho_scale = scale
        cam.location = pos
        cam.rotation_euler = (target - pos).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


# --------------------------------------------------------------------------------------------------
# A pilot's cockpit: the stick, the throttle and lift levers and the dash with its two dials, laid out from the
# pilot's eye. Keep in step with crates/shared/src/cockpit.rs.
# --------------------------------------------------------------------------------------------------
STICK_FROM_EYE = (0.0, -0.78, -0.30)
STICK_LENGTH = 0.36
THROTTLE_FROM_EYE = (-0.28, -0.72, -0.10)
THROTTLE_LENGTH = 0.28
LIFT_FROM_EYE = (-0.42, -0.66, 0.02)
LIFT_LENGTH = 0.34
LIFT_REST = 0.45
DIALS_FROM_EYE = ((-0.16, -0.36, -0.48), (0.16, -0.36, -0.48))
DIAL_RADIUS = 0.065
DIAL_SWEEP = 3 * math.pi / 2


def cockpit(part_class, parent, eye, mats, throttle=True, lift=False):
    """Builds a pilot's cockpit under `parent` (the hull's object) for a pilot whose eye is at game `eye`: a
    `cockpit` node holding the dash, the dial faces and the lever's slot, and under it the nodes the game moves,
    each with its origin on the point it turns about:
      `stick`         the stick, upright, origin at its foot: the game leans it ahead and to the side
      `throttle`      the throttle lever, upright (half open), origin at its pivot: the game swings it about +x
      `lift_lever`    the lift lever (a helicopter's collective), its arm running ahead from its hinge and
                      raised LIFT_REST, the middle of its travel, origin at the hinge: the game swings it about +x
      `needle_speed`, `needle_height`  the dials' needles, pointing straight up the dash, origin on the dial's
                      middle: the game turns them about the dash's face
      `dial_marks`    the dials' marks, which sit still with the dash
    The game hides them all but in first person from the pilot's seat. `mats` names the materials by role:
    `dark` (the dash and the grips), `metal` (the stick and the lever), `dial` (the dials' faces) and `needle`
    (the needles and the stick's button). Every part is a closed solid seen from outside, from the seat. `throttle`
    and `lift` say which levers the kind flies with: the Ion and the Anvil both, an aeroplane the throttle and a
    helicopter the lift lever."""

    def game(x, y, z):
        return Vector((x, -z, y))

    def at(offset):
        return game(eye[0] + offset[0], eye[1] + offset[1], eye[2] + offset[2])

    # The dash's face looks at the eye: its normal points back up at it and `up` runs up the face, in Blender.
    _, down, ahead = DIALS_FROM_EYE[0]
    length = math.hypot(down, ahead)
    normal = game(0.0, -down / length, -ahead / length)
    up = game(0.0, -ahead / length, down / length)
    right = Vector((1.0, 0.0, 0.0))
    lean = math.atan2(-down, -ahead)

    frame = part_class("cockpit", parent=parent)
    middle = at((0.0, DIALS_FROM_EYE[0][1], DIALS_FROM_EYE[0][2])) - normal * 0.03
    # The dash: a plate leaning back to face the pilot, just behind the dials.
    frame.box(middle, (0.54, 0.04, 0.2), mats["dark"], rx=-lean)

    def disc(centre, radius, depth, mat, segments=12):
        """A round plate on the dash's face, `depth` thick."""
        m = Matrix.Translation(centre) @ normal.to_track_quat("Z", "Y").to_matrix().to_4x4()
        verts = bmesh.ops.create_cone(frame.bm, cap_ends=True, cap_tris=False, segments=segments, radius1=radius, radius2=radius, depth=depth, matrix=m)["verts"]
        frame._tag(verts, mat)

    needles = []
    # The dials' marks, flat faces that a part's build would turn about: a mesh of their own.
    marks = bmesh.new()
    for name, offset in zip(("needle_speed", "needle_height"), DIALS_FROM_EYE):
        centre = at(offset)
        # The face, a disc standing just proud of the dash, its rim and eleven ticks round its scale.
        disc(centre - normal * 0.008, DIAL_RADIUS + 0.008, 0.012, mats["metal"])
        disc(centre - normal * 0.001, DIAL_RADIUS, 0.01, mats["dial"])
        for k in range(11):
            angle = (k / 10 - 0.5) * DIAL_SWEEP
            way = up * math.cos(angle) + right * math.sin(angle)
            # A flat mark on the face, seen only from the seat.
            across = normal.cross(way) * 0.003
            tick = centre + normal * 0.0045
            a, b = tick + way * DIAL_RADIUS * 0.72, tick + way * DIAL_RADIUS * 0.95
            face = marks.faces.new([marks.verts.new(p) for p in (a - across, b - across, b + across, a + across)])
            face.normal_update()
            if face.normal.dot(normal) < 0:
                face.normal_flip()
            face.material_index = mats["dark"]
        needle = part_class(name, location=centre + normal * 0.01)
        needle.bar(-up * 0.012, up * DIAL_RADIUS * 0.85, 0.008, 0.004, mats["needle"])
        needle.bar(-normal * 0.003, normal * 0.004, 0.014, 0.014, mats["dark"])
        needles.append(needle)
    # The throttle's slot: a block at its foot with the pivot on top.
    pivot = at(THROTTLE_FROM_EYE)
    if throttle:
        frame.box(pivot - Vector((0, 0, 0.03)), (0.07, 0.32, 0.06), mats["dark"])
    # The lift lever's hinge: a block it pivots on, its arm's foot between two cheeks.
    hinge = at(LIFT_FROM_EYE)
    if lift:
        frame.box(hinge - Vector((0, 0, 0.04)), (0.08, 0.1, 0.06), mats["dark"])
        for side in (-1, 1):
            frame.box(hinge + Vector((side * 0.03, 0, 0)), (0.015, 0.06, 0.06), mats["metal"])
    cockpit_obj = frame.build()

    # The stick: a column up from a rubber boot to a thicker grip, a red button on its top.
    stick = part_class("stick", location=at(STICK_FROM_EYE))
    stick.cylinder((0, 0, 0.03), 0.05, 0.06, mats["dark"], segments=8, radius2=0.025)
    stick.cylinder((0, 0, STICK_LENGTH * 0.4), 0.014, STICK_LENGTH * 0.8, mats["metal"], segments=8)
    stick.cylinder((0, 0, STICK_LENGTH - 0.06), 0.022, 0.11, mats["dark"], segments=8)
    stick.cylinder((0, -0.008, STICK_LENGTH + 0.002), 0.01, 0.012, mats["needle"], segments=6)
    # The lever: an arm up from the pivot to a knob across it.
    levers = []
    if throttle:
        lever = part_class("throttle", location=pivot)
        lever.bar((0, 0, 0), (0, 0, THROTTLE_LENGTH - 0.02), 0.018, 0.018, mats["metal"])
        lever.box((0.0, 0, THROTTLE_LENGTH), (0.09, 0.04, 0.045), mats["dark"])
        levers.append(lever)
    # The lift lever: an arm ahead from its hinge, raised to the middle of its travel, to a grip along it
    # with a red button at its end.
    if lift:
        way = Vector((0.0, math.cos(LIFT_REST), math.sin(LIFT_REST)))
        lever = part_class("lift_lever", location=hinge)
        lever.bar(Vector((0, 0, 0)), way * (LIFT_LENGTH - 0.06), 0.02, 0.02, mats["metal"])
        lever.bar(way * (LIFT_LENGTH - 0.07), way * (LIFT_LENGTH + 0.05), 0.044, 0.044, mats["dark"])
        lever.bar(way * (LIFT_LENGTH + 0.05), way * (LIFT_LENGTH + 0.062), 0.02, 0.02, mats["needle"])
        levers.append(lever)
    marks_mesh = bpy.data.meshes.new("dial_marks")
    marks.to_mesh(marks_mesh)
    marks.free()
    for m in MATERIALS:
        marks_mesh.materials.append(m)
    marks_obj = bpy.data.objects.new("dial_marks", marks_mesh)
    bpy.context.scene.collection.objects.link(marks_obj)
    marks_obj.parent = cockpit_obj
    marks_obj.location = -cockpit_obj.location
    built = [cockpit_obj, marks_obj]
    for part in (stick, *levers, *needles):
        obj = part.build()
        obj.location = obj.location - cockpit_obj.location
        obj.parent = cockpit_obj
        built.append(obj)
    return built


def cut_well(obj, part_class, centre, size, mat):
    """Cuts a box out of `obj` (a built part, one closed solid: the cut goes wrong through solids run into each
    other) so a cockpit's controls stand in it, seen from the seat: `centre` and `size` are game (x, y, z),
    metres. The walls and floor the cut leaves take `mat`."""
    cutter = part_class("well")
    cutter.box(Vector((centre[0], -centre[2], centre[1])), (size[0], size[2], size[1]), mat)
    cutter_obj = cutter.build()
    cut = obj.modifiers.new("well", "BOOLEAN")
    cut.operation = "DIFFERENCE"
    cut.solver = "EXACT"
    cut.object = cutter_obj
    if hasattr(cut, "material_mode"):
        cut.material_mode = "TRANSFER"
    bpy.context.view_layer.objects.active = obj
    bpy.ops.object.modifier_apply(modifier="well")
    bpy.data.objects.remove(cutter_obj, do_unlink=True)


def cockpit_preview(directory, eye):
    """Renders the cockpit from the pilot's eye at game `eye`, looking ahead and a little down, into
    `directory`/cockpit.png, with faces seen from behind left out as the game leaves them."""
    scene = bpy.context.scene
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.display.shading.show_backface_culling = True
    scene.render.resolution_x, scene.render.resolution_y = 1000, 800
    cam_data = bpy.data.cameras.new("cockpit_cam")
    cam_data.lens = 14
    cam_data.clip_start = 0.05
    cam = bpy.data.objects.new("cockpit_cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    cam.location = Vector((eye[0], -eye[2], eye[1]))
    target = cam.location + Vector((0.0, 1.0, -0.55))
    cam.rotation_euler = (target - cam.location).to_track_quat("-Z", "Y").to_euler()
    scene.render.filepath = os.path.join(directory, "cockpit.png")
    bpy.ops.render.render(write_still=True)
