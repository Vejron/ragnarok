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


# How many straight pieces a track goes round a whole wheel in.
TRACK_STEPS = 32


def track_loops(circles, thickness=0.08, steps=TRACK_STEPS):
    """The (y, z) outline of a track drawn tight round `circles` (y, z, radius): the outer loop and the
    inner one, point for point, for `Part.ring`. They go round anticlockwise seen from +x."""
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


def track_links(outer, links):
    """How far round a track's outer loop `outer` each of its points is, in links, when `links` of them
    lie round it end to end, with the first point again at the end."""
    n = len(outer)
    lengths = [math.dist(outer[i], outer[(i + 1) % n]) for i in range(n)]
    around = [0.0]
    for length in lengths:
        around.append(around[-1] + length * links / sum(lengths))
    return around


# How far to either side of a road wheel's middle the track lies flat under it, metres, when it bends with the
# wheels (`track_points`; `FLAT` in the browser's `render/tracks.ts`).
TRACK_FLAT = 0.15


def track_points(outer, inner, road):
    """The loops of `track_loops` with points along the run on the ground as well, under each road wheel (at the
    y's `road`) and `TRACK_FLAT` to either side of it, so that the clients can bend the track there as the wheels
    ride up and down. The shape stays what it was."""
    low = min(z for _, z in outer)
    points = []
    for i, (a, b) in enumerate(zip(outer, inner)):
        points.append((a, b))
        j = (i + 1) % len(outer)
        if abs(a[1] - low) > 1e-6 or abs(outer[j][1] - low) > 1e-6:
            continue
        run = outer[j][0] - a[0]
        shares = sorted((y + d - a[0]) / run for y in road for d in (-TRACK_FLAT, 0.0, TRACK_FLAT))
        for t in shares:
            if 0.01 < t < 0.99:
                points.append(tuple(tuple(p + (q - p) * t for p, q in zip(loop[i], loop[j])) for loop in (outer, inner)))
    return [a for a, _ in points], [b for _, b in points]


def fit_sprocket(circles, index, thickness, pitch, steps=TRACK_STEPS):
    """The wheels a track runs round, `circles` (y, z, radius), with the sprocket, the one at `index`,
    resized by a centimetre or so to where a whole number of links lie round a full turn of it; that
    number, its teeth, which then stay between the same links all the way round; and how many links the
    track is, each about `pitch` metres."""
    # How long the track's straight pieces round a whole wheel are together, for each metre of its radius.
    turn = steps * 2 * math.sin(math.pi / steps)

    def length(wheels):
        outer, _ = track_loops(wheels, thickness, steps)
        return sum(math.dist(outer[i], outer[(i + 1) % len(outer)]) for i in range(len(outer)))

    y, z, radius = circles[index]
    links = max(1, round(length(circles) / pitch))
    teeth = round((radius + thickness) * turn * links / length(circles))
    fitted = list(circles)
    for _ in range(16):
        fitted[index] = (y, z, teeth * length(fitted) / (turn * links) - thickness)
    return fitted, teeth, links


def track(name, outer, inner, x, width, mat, links, parent=None):
    """One side's track as its own part, `name` (the client finds `track_L` and `track_R`): the band between
    the loops `outer` and `inner` (as `track_loops` gives them), `width` wide about x = `x`. Its uv's u is
    how far round the loop a point is, in links (`links` of them in all, a whole number, so the texture
    meets itself where the loop closes), and its v where the face lies across the link texture
    (`TRACK_TREAD_V` and the others). The inside runs as far round in links as the outside, so a link
    moves round both as one."""
    part = Part(name, parent=parent)
    bm = part.bm
    uv = bm.loops.layers.uv.verify()
    n = len(outer)
    around = track_links(outer, links)
    x0, x1 = x - width / 2, x + width / 2
    verts = {(name_, at, i): bm.verts.new((at, *loop[i])) for name_, loop in (("o", outer), ("i", inner)) for at in (x0, x1) for i in range(n)}

    def face(corners, uvs, smooth=True):
        f = bm.faces.new(corners)
        f.material_index = mat
        # The tread and the inside bend round the wheels as one surface; the links' ends stay flat.
        f.smooth = smooth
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
            face((verts["o", at, i], verts["o", at, j], verts["i", at, j], verts["i", at, i]), ((u0, e0), (u1, e0), (u1, e1), (u0, e1)), smooth=False)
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


# An imported model's own normals (the gunship's, the Spitfire's) are kept as they are. Blender stores
# them relative to the faces round each corner, which deleting faces, moving points and joining meshes
# scramble, so each corner's is held as a plain vector until the parts are final (`restore_normals`).
def keep_normals(target):
    import numpy as np

    m = target.data
    values = np.zeros(len(m.loops) * 3, dtype=np.float32)
    m.corner_normals.foreach_get("vector", values)
    m.attributes.new("shade", "FLOAT_VECTOR", "CORNER").data.foreach_set("vector", values)


def restore_normals(target):
    import numpy as np

    m = target.data
    values = np.zeros(len(m.loops) * 3, dtype=np.float32)
    m.attributes["shade"].data.foreach_get("vector", values)
    m.attributes.remove(m.attributes["shade"])
    vectors = values.reshape(-1, 3)
    vectors /= np.maximum(np.linalg.norm(vectors, axis=1, keepdims=True), 1e-6)
    m.normals_split_custom_set(vectors.tolist())


def islands(mesh):
    """The faces of `mesh` in groups joined by their corners, and the bounds (low, high) of each."""
    parent = list(range(len(mesh.vertices)))

    def find(v):
        while parent[v] != v:
            parent[v] = parent[parent[v]]
            v = parent[v]
        return v

    for face in mesh.polygons:
        first = find(face.vertices[0])
        for v in face.vertices[1:]:
            parent[find(v)] = first
    groups = {}
    for face in mesh.polygons:
        groups.setdefault(find(face.vertices[0]), []).append(face.index)
    out = []
    for faces in groups.values():
        points = [mesh.vertices[v].co for f in faces for v in mesh.polygons[f].vertices]
        low = Vector([min(p[i] for p in points) for i in range(3)])
        high = Vector([max(p[i] for p in points) for i in range(3)])
        out.append((faces, low, high))
    return out


def tracked_preview(directory, length, ride, back=0.0):
    """Renders a tracked vehicle `length` m long, whose ground is `ride` m below its origin, from the
    side, the top, the front, the front left and the rear right into `directory`. The cameras stand
    `back` m further back, for one whose middle is behind its origin."""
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
        cam.location = pos - Vector((0, back, 0))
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
        # A wheel's `gearing` and `teeth` (`tracked_wheels`), which both clients read.
        export_extras=True,
        export_materials="EXPORT",
        # A model painted by a picture (the gunship's) carries it as WebP, which the Quest reads.
        export_image_format="WEBP",
        export_image_quality=90,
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


def convex(part, points, mat):
    """The smallest convex solid round `points`, its flat sides each one face."""
    verts = [part.bm.verts.new(p) for p in dict.fromkeys(tuple(round(c, 6) + 0.0 for c in p) for p in points)]
    made = bmesh.ops.convex_hull(part.bm, input=verts)
    unused = list({v for v in made["geom_interior"] + made["geom_unused"] if isinstance(v, bmesh.types.BMVert)})
    bmesh.ops.delete(part.bm, geom=unused, context="VERTS")
    faces = [f for f in made["geom"] if isinstance(f, bmesh.types.BMFace) and f.is_valid]
    edges = list({e for f in faces for e in f.edges})
    bmesh.ops.dissolve_limit(part.bm, angle_limit=math.radians(1), verts=[], edges=edges)
    for face in {f for e in edges if e.is_valid for f in e.link_faces}:
        face.material_index = mat


def clipped(points, *keep):
    """The corners of the convex solid round `points`, cut by half-spaces: each of `keep` is a
    (normal, offset) pair, and keeps where normal · p <= offset. Pieces cut from one solid by the same
    plane have the same section on it, so they meet without a seam (`convex` them each)."""
    points = [Vector(p) for p in dict.fromkeys(tuple(round(c, 6) + 0.0 for c in p) for p in points)]
    for normal, offset in keep:
        normal = Vector(normal)
        bm = bmesh.new()
        verts = [bm.verts.new(p) for p in points]
        made = bmesh.ops.convex_hull(bm, input=verts)
        edges = {e for f in made["geom"] if isinstance(f, bmesh.types.BMFace) for e in f.edges}
        side = {v: normal.dot(v.co) - offset for v in bm.verts}
        kept = [v.co.copy() for v in bm.verts if v.link_faces and side[v] <= 1e-6]
        for e in edges:
            a, b = e.verts
            if (side[a] < -1e-6 and side[b] > 1e-6) or (side[a] > 1e-6 and side[b] < -1e-6):
                kept.append(a.co.lerp(b.co, side[a] / (side[a] - side[b])))
        bm.free()
        points = [Vector(p) for p in dict.fromkeys(tuple(round(c, 6) + 0.0 for c in p) for p in kept)]
    return [tuple(p) for p in points]


def solid_object(points, mat):
    """The convex solid round `points` as an object of its own, for a boolean."""
    part = Part("cut")
    convex(part, [tuple(p) for p in points], mat)
    bmesh.ops.recalc_face_normals(part.bm, faces=part.bm.faces)
    mesh = bpy.data.meshes.new("cut")
    part.bm.to_mesh(mesh)
    part.bm.free()
    for m in MATERIALS:
        mesh.materials.append(m)
    obj = bpy.data.objects.new("cut", mesh)
    bpy.context.scene.collection.objects.link(obj)
    return obj


class Shell:
    """A solid cut by others: `points` of a convex solid of `mat`, to which more are joined and from which
    more are cut away, the faces a cut leaves being of the cutting solid's material."""

    def __init__(self, points, mat):
        self.obj = solid_object(points, mat)

    def _apply(self, operation, points, mat):
        other = solid_object(points, mat)
        cut = self.obj.modifiers.new("cut", "BOOLEAN")
        cut.object, cut.operation, cut.solver, cut.material_mode = other, operation, "EXACT", "INDEX"
        made = bpy.data.meshes.new_from_object(self.obj.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        self.obj.modifiers.clear()
        self.obj.data = made
        bpy.data.objects.remove(other)
        return self

    def join(self, points, mat):
        return self._apply("UNION", points, mat)

    def join_all(self, solids, mat):
        """`join` for many solids at once, each a list of points. One join after another rounds the corners a little
        each time, until pieces that share a plane no longer meet and the solver gives up on them."""
        bm = bmesh.new()
        bm.from_mesh(self.obj.data)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bm.to_mesh(self.obj.data)
        bm.free()
        others = bpy.data.collections.new("joined")
        for points in solids:
            others.objects.link(solid_object(points, mat))
        joined = self.obj.modifiers.new("cut", "BOOLEAN")
        joined.operand_type, joined.collection, joined.operation, joined.solver, joined.material_mode = "COLLECTION", others, "UNION", "EXACT", "INDEX"
        made = bpy.data.meshes.new_from_object(self.obj.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        self.obj.modifiers.clear()
        self.obj.data = made
        for other in list(others.objects):
            bpy.data.objects.remove(other)
        bpy.data.collections.remove(others)
        return self

    def cut(self, points, mat):
        return self._apply("DIFFERENCE", points, mat)

    def piece(self, points, mat):
        """What of it is inside the solid round `points`, as a shell of its own."""
        copy = Shell.__new__(Shell)
        copy.obj = self.obj.copy()
        copy.obj.data = self.obj.data.copy()
        bpy.context.scene.collection.objects.link(copy.obj)
        return copy._apply("INTERSECT", points, mat)

    def even(self):
        """Makes its right side the mirror image of its left, corner for corner, as the cuts leave them only nearly
        so: the two then share their place in the baked picture."""
        bm = bmesh.new()
        bm.from_mesh(self.obj.data)
        everything = bm.verts[:] + bm.edges[:] + bm.faces[:]
        bmesh.ops.bisect_plane(bm, geom=everything, plane_co=(0, 0, 0), plane_no=(1, 0, 0), clear_outer=True, dist=1e-5)
        bmesh.ops.mirror(bm, geom=bm.verts[:] + bm.edges[:] + bm.faces[:], axis="X", merge_dist=1e-5)
        bm.to_mesh(self.obj.data)
        bm.free()
        return self

    def into(self, part, origin):
        """Adds it to `part`, whose own origin is at `origin` in the frame it was drawn in, and is done with it."""
        mesh = self.obj.data
        # The faces the cuts left in pieces in one plane, joined again.
        bm = bmesh.new()
        bm.from_mesh(mesh)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
        bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(0.5), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
        bm.to_mesh(mesh)
        bm.free()
        verts = [part.bm.verts.new(v.co - origin) for v in mesh.vertices]
        for polygon in mesh.polygons:
            part.bm.faces.new([verts[i] for i in polygon.vertices]).material_index = polygon.material_index
        bpy.data.objects.remove(self.obj)


def sheet(sheets, wall, outline, out, mat):
    """Adds to `sheets` a flat face `out` metres off `wall` (a `Wall`), seen from outside alone, `outline` its corners on it."""
    normal = wall.facing(*outline[0])
    corners = [wall.spot(*p) + normal * out for p in outline]
    if (corners[1] - corners[0]).cross(corners[2] - corners[1]).dot(normal) < 0:
        corners.reverse()
    sheets.append((corners, mat))


def disc(u, h, radius, sides=8):
    """A round outline."""
    return [(u + radius * math.cos(2 * math.pi * (k + 0.5) / sides), h + radius * math.sin(2 * math.pi * (k + 0.5) / sides)) for k in range(sides)]


def ring(x, y, radius, h, sides):
    """A level circle of `sides` corners round (x, y), by their heights above the ground."""
    return [(x + radius * math.sin(a), y + radius * math.cos(a), h) for a in (2 * math.pi * (k + 0.5) / sides for k in range(sides))]


def between(a, b, t):
    return tuple(p + (q - p) * t for p, q in zip(a, b))


def finish(part, sheets, origin=(0.0, 0.0, 0.0)):
    """Builds `part`, whose origin is at `origin` in the hull's frame, with its flat `sheets`."""
    obj = part.build()
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    for corners, mat in sheets:
        bm.faces.new([bm.verts.new(c - Vector(origin)) for c in corners]).material_index = mat
    bm.to_mesh(obj.data)
    bm.free()
    return obj


def tidy(shell, near=0.012):
    """Draws together the corners of `shell` that its joins left within `near` metres of each other, and takes out the
    slivers between them."""
    bm = bmesh.new()
    bm.from_mesh(shell.obj.data)
    bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(0.5), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=near)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=0.002)
    bmesh.ops.dissolve_limit(bm, angle_limit=math.radians(1.5), verts=bm.verts, edges=bm.edges, delimit={"MATERIAL"})
    bm.to_mesh(shell.obj.data)
    bm.free()
    return shell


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

    def lathe(self, profile, segments=24, closed=False, crease=math.radians(35), at=(0.0, 0.0), smooth=True):
        """A shape turned about the part's X axis, or one parallel to it through `at` (y, z): `profile`
        is its outline as (x, radius, material) points, each naming the material of the band from it to
        the next. An outline that starts or ends on the axis (radius 0) is closed there, by a flat disc
        where the next point is at the same x, and one that ends off it is left open there; `closed`
        joins the last point to the first instead, for a ring. With `smooth` the bands are shaded
        round, and a ring where the outline bends by more than `crease` stays a crisp edge."""
        count = len(profile)
        rings = []
        for x, radius, _ in profile:
            if radius < 1e-6:
                rings.append(None)
                continue
            rings.append([self.bm.verts.new((x, at[0] + radius * math.cos(2 * math.pi * k / segments), at[1] + radius * math.sin(2 * math.pi * k / segments))) for k in range(segments)])
        apex = {}
        for j in range(count if closed else count - 1):
            i = (j + 1) % count
            a, b, mat = rings[j], rings[i], profile[j][2]
            if a is None and b is None:
                continue
            faces = []
            if a is None or b is None:
                ring, tip = (b, j) if a is None else (a, i)
                if abs(profile[j][0] - profile[i][0]) < 1e-6:
                    # A flat end: one face, left flat.
                    self.bm.faces.new(ring).material_index = mat
                    continue
                if tip not in apex:
                    apex[tip] = self.bm.verts.new((profile[tip][0], at[0], at[1]))
                faces = [self.bm.faces.new((ring[k], ring[(k + 1) % segments], apex[tip])) for k in range(segments)]
            else:
                faces = [self.bm.faces.new((a[k], a[(k + 1) % segments], b[(k + 1) % segments], b[k])) for k in range(segments)]
            for face in faces:
                face.material_index = mat
                face.smooth = smooth
        # The rings where the outline turns a corner are edges to see, not to shade over.
        for j in range(count):
            before, after = (j - 1) % count, (j + 1) % count
            if rings[j] is None or (not closed and j in (0, count - 1)):
                continue
            ax, ar = profile[j][0] - profile[before][0], profile[j][1] - profile[before][1]
            bx, br = profile[after][0] - profile[j][0], profile[after][1] - profile[j][1]
            bend = abs(math.atan2(ax * br - ar * bx, ax * bx + ar * br))
            if bend > crease:
                for k in range(segments):
                    edge = self.bm.edges.get((rings[j][k], rings[j][(k + 1) % segments]))
                    if edge:
                        edge.smooth = False

    def toothed(self, x0, x1, inner, root, tip, teeth, phase, mat):
        """A sprocket's ring of teeth, a plate from x0 to x1 about the part's X axis: from `inner` out
        to the bottom of the gaps at `root`, with `teeth` teeth standing to `tip`, each narrowing to
        its end, the first pointing along `phase` (radians from +y towards +z)."""
        pitch = 2 * math.pi / teeth

        def at(x, radius, angle):
            return self.bm.verts.new((x, radius * math.cos(angle), radius * math.sin(angle)))

        # Round each side of the plate: either flank of every tooth at the root and at the tip, and the
        # inner edge under the flanks.
        sides = []
        for x in (x0, x1):
            low, foot, top = [], [], []
            for k in range(teeth):
                a = phase + k * pitch
                for flank in (-1, 1):
                    low.append(at(x, inner, a + flank * 0.27 * pitch))
                    foot.append(at(x, root, a + flank * 0.27 * pitch))
                    top.append(at(x, tip, a + flank * 0.11 * pitch))
            sides.append((low, foot, top))
        faces = []
        n = 2 * teeth
        for low, foot, top in sides:
            for i in range(n):
                j = (i + 1) % n
                faces.append(self.bm.faces.new((low[i], low[j], foot[j], foot[i])))
                if i % 2 == 0:
                    faces.append(self.bm.faces.new((foot[i], foot[j], top[j], top[i])))
        (_, foot0, top0), (_, foot1, top1) = sides
        for i in range(n):
            j = (i + 1) % n
            if i % 2 == 0:
                # A tooth: its two flanks and its end.
                faces.append(self.bm.faces.new((foot0[i], top0[i], top1[i], foot1[i])))
                faces.append(self.bm.faces.new((top0[i], top0[j], top1[j], top1[i])))
                faces.append(self.bm.faces.new((top0[j], foot0[j], foot1[j], top1[j])))
            else:
                # The bottom of the gap to the next tooth.
                faces.append(self.bm.faces.new((foot0[i], foot0[j], foot1[j], foot1[i])))
        for face in faces:
            face.material_index = mat

    def tube(self, points, radius, mat, sides=6, capped=True):
        """A round tube bent through `points`, shaded round; `radius` is one for all of them or one each."""
        points = [Vector(p) for p in points]
        radii = radius if isinstance(radius, (list, tuple)) else [radius] * len(points)
        rings, up = [], None
        for i, (p, r) in enumerate(zip(points, radii)):
            before = (p - points[i - 1]).normalized() if i else None
            after = (points[i + 1] - p).normalized() if i + 1 < len(points) else None
            along = ((before or after) + (after or before)).normalized()
            up = (Vector((0.013, 0.021, 1.0)) if abs(along.z) < 0.9 else Vector((1.0, 0.0, 0.0))) if up is None else up
            u = (up - along * up.dot(along)).normalized()
            up, v = u, along.cross(u)
            rings.append([p + (u * math.cos(a) + v * math.sin(a)) * r for a in (2 * math.pi * (k + 0.5) / sides for k in range(sides))])
        self.rings(rings, mat, caps=(capped, capped))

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

    def turned(self, profile, mat, sides=10, at=(0.0, 0.0, 0.0)):
        """A shape turned about the Y axis through `at`: `profile` its (y, radius) points, one on the axis a tip."""
        at = Vector(at)
        rings = [[at + Vector((r * math.cos(a), y, r * math.sin(a))) for a in (2 * math.pi * (k + 0.5) / sides for k in range(sides))] if r > 1e-5 else at + Vector((0, y, 0)) for y, r in profile]
        for a, b in zip(rings, rings[1:]):
            for i in range(sides):
                j = (i + 1) % sides
                points = [a] if isinstance(a, Vector) else [a[i], a[j]]
                points += [b] if isinstance(b, Vector) else [b[j], b[i]]
                face = self.bm.faces.new([self.bm.verts.new(p) for p in points])
                face.material_index, face.smooth = mat, True


class Skin(Part):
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
        self.bm.faces.new([self.bm.verts.new(point - self.location) for point in corners]).material_index = mat

    def both(self, points, mat, out):
        """The same on the right and, mirrored, on the left."""
        for side in (1, -1):
            flip = Vector((side, 1, 1))
            self.face([Vector(p) * flip for p in points], mat, Vector(out) * flip)

    def strap(self, a, b, out, width, mat, off=0.006):
        """A flat bar from `a` to `b` lying on a surface that looks along `out`, seen from either side of it."""
        a, b, out = Vector(a), Vector(b), Vector(out).normalized()
        aside = (b - a).cross(out).normalized() * width / 2
        for side in (1, -1):
            lift = out * off * side
            self.face([a - aside + lift, a + aside + lift, b + aside + lift, b - aside + lift], mat, out * side)

    def build(self):
        bmesh.ops.remove_doubles(self.bm, verts=self.bm.verts, dist=1e-4)
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for m in MATERIALS:
            mesh.materials.append(m)
        obj = bpy.data.objects.new(self.name, mesh)
        obj.location = self.location
        bpy.context.scene.collection.objects.link(obj)
        return obj


def bolts(part, x, out, ring, size, mat, count=5):
    """A ring of `count` six-sided bolt heads `ring` metres from the part's X axis, standing `out` (-1 or 1)
    from the face at `x`, each `size` metres across its corners."""
    for k in range(count):
        a = 2 * math.pi * k / count
        part.lathe([(x + out * 0.016, 0.0, mat), (x + out * 0.016, size / 2, mat), (x, size / 2, mat)], 6, at=(ring * math.cos(a), ring * math.sin(a)), smooth=False)


def road_wheel(part, radius, depth, out, tyre, paint, metal, small=False):
    """A tracked vehicle's road wheel in `part`, turning about its X axis: a rubber tyre on a dished steel
    wheel, with a hub cap, a ring of bolts and five ribs across the dish, which show it rolling. The
    dish is on the side `out` (-1 or 1, the side away from the hull); the side nobody sees is plain.
    The tyre, whose outline is what is seen, is turned finer than the dish inside it. A `small` wheel
    is its tyre, a disc and a hub: its rims and bolts are left to its baked surface (`surface.py`)."""
    h = depth / 2
    if small:
        part.lathe([(out * h, 0.86 * radius, tyre), (out * h, radius, tyre), (-out * h, radius, tyre), (-out * h, 0.0, tyre)], 16)
        part.lathe([(out * (h + 0.04), 0.0, paint), (out * (h + 0.04), 0.17 * radius, paint), (out * (h - 0.01), 0.22 * radius, paint), (out * (h - 0.01), 0.9 * radius, paint)], 12)
        return
    part.lathe(
        [
            (out * h, 0.78 * radius, tyre),
            (out * h, 0.94 * radius, tyre),
            (out * (h - 0.025), radius, tyre),
            (-out * h, radius, tyre),
            (-out * h, 0.0, tyre),
        ],
        24,
    )
    # The dish's rim ends under the tyre's wall.
    part.lathe(
        [
            (out * (h + 0.035), 0.0, metal),
            (out * (h + 0.035), 0.13 * radius, metal),
            (out * h, 0.22 * radius, paint),
            (out * h, 0.36 * radius, paint),
            (out * (h - 0.05), 0.48 * radius, paint),
            (out * (h - 0.012), 0.84 * radius, paint),
        ],
        12,
    )
    bolts(part, out * h, out, 0.29 * radius, 0.09 * radius, metal)
    for k in range(5):
        a = 2 * math.pi * (k + 0.5) / 5
        m = Matrix.Rotation(a, 4, "X") @ Matrix.Translation((out * (h - 0.02), 0.6 * radius, 0.0)) @ Matrix.Diagonal((0.04, 0.26 * radius, 0.022, 1.0))
        verts = bmesh.ops.create_cube(part.bm, size=1.0, matrix=m)["verts"]
        part._tag(verts, paint)
        # The face of a rib that lies in the dish is never seen.
        hidden = [f for f in {f for v in verts for f in v.link_faces} if all(abs(v.co.x - out * (h - 0.04)) < 1e-6 for v in f.verts)]
        bmesh.ops.delete(part.bm, geom=hidden, context="FACES_ONLY")


def idler_wheel(part, radius, depth, paint, metal):
    """A tracked vehicle's idler in `part`, turning about its X axis: a steel rim the track runs on, on six
    spokes from its hub. The same from either side."""
    h = depth / 2
    part.lathe([(h, radius, metal), (-h, radius, paint), (-h, 0.8 * radius, paint), (h, 0.8 * radius, paint)], 24, closed=True)
    part.lathe(
        [
            (h + 0.03, 0.0, metal),
            (h + 0.03, 0.15 * radius, metal),
            (h, 0.3 * radius, paint),
            (-h, 0.3 * radius, metal),
            (-(h + 0.03), 0.15 * radius, metal),
            (-(h + 0.03), 0.0, metal),
        ],
        12,
    )
    for k in range(6):
        m = Matrix.Rotation(2 * math.pi * k / 6, 4, "X") @ Matrix.Translation((0.0, 0.56 * radius, 0.0)) @ Matrix.Diagonal((depth * 0.55, 0.52 * radius, 0.3 * radius, 1.0))
        part._tag(bmesh.ops.create_cube(part.bm, size=1.0, matrix=m)["verts"], paint)


def sprocket_wheel(part, radius, depth, out, teeth, phase, paint, metal, small=False, cog=None):
    """A tracked vehicle's sprocket in `part`, turning about its X axis: a drum with a ring of `teeth` teeth
    at its end on the side `out` (-1 or 1, the side away from the hull), which stand up through the
    track that lies at `radius`, the first pointing along `phase` (radians from +y towards +z).
    A `small` one's teeth are half as deep, and its bolts are left to its baked surface. The teeth are of `cog`,
    or of `metal` as the hub is."""
    h = depth / 2
    part.lathe(
        [
            (out * (h + 0.03), 0.0, metal),
            (out * (h + 0.03), 0.16 * radius, metal),
            (out * h, 0.26 * radius, paint),
            (out * h, 0.52 * radius, paint),
            (-out * h, 0.52 * radius, paint),
            (-out * h, 0.0, paint),
        ],
        16,
    )
    if not small:
        bolts(part, out * h, out, 0.39 * radius, 0.1 * radius, metal, count=6)
    x0, x1 = sorted((out * (h - 0.05), out * (h - 0.015)))
    part.toothed(x0, x1, 0.45 * radius, radius - (0.02 if small else 0.05), radius + 0.02, teeth, phase, metal if cog is None else cog)


def tracked_wheels(x, axle_z, radius, depth, road, sprocket, idler, outer, links, thickness, teeth, tyre, paint, metal, prefix="", parent=None, small=False, cog=None):
    """The wheels of both tracks of a tracked vehicle, as the clients find them: `wheel_L_<n>` and
    `wheel_R_<n>`, the road wheels first (at the y's `road`, front first, `radius` across and `depth`
    wide, their axles `axle_z` high), then the sprocket and the idler (each y, z, radius), `x` out from
    the middle. `outer` is the track's outer loop (`track_loops`) round wheels fitted by `fit_sprocket`,
    which gave `teeth` and the track's `links`.

    The sprocket's teeth stand in the middle of the track's links (`track`), and stay there as both
    turn: the sprocket and the idler carry how far they turn for each turn of a road wheel as `gearing`,
    since the track goes round them on its own thickness, and the sprocket its `teeth`.

    A vehicle of two cars has a set under each: the second car's is given its `parent` part, in whose
    frame its places are, and a `prefix` for its names. `small` wheels are plainer (`road_wheel`), and
    the idler is one of them. The sprockets' teeth are of `cog`, if given."""
    around = track_links(outer, links)
    per_metre = links / sum(math.dist(outer[i], outer[(i + 1) % len(outer)]) for i in range(len(outer)))
    # A point of the loop on the sprocket with the next one on it too: the links run on round it from there.
    sy, sz, sr = sprocket
    on = [abs(math.dist(p, (sy, sz)) - (sr + thickness)) < 1e-6 for p in outer]
    first = next(i for i in range(len(outer)) if on[i] and on[(i + 1) % len(outer)])
    angle = math.atan2(outer[first][1] - sz, outer[first][0] - sy)
    # The middle of a link is half a link on from where two meet (where its u is whole).
    phase = angle + (0.5 - around[first] % 1.0) * 2 * math.pi / teeth
    objects = []

    def again(name, mesh, location):
        """Another wheel of a mesh already built, which the file then holds once."""
        obj = bpy.data.objects.new(name, mesh)
        obj.location = location
        obj.parent = parent
        bpy.context.scene.collection.objects.link(obj)
        return obj

    iy, iz, ir = idler
    spoked = None
    for side, label in ((-1, "L"), (1, "R")):
        first = None
        for index, y in enumerate(road):
            if first is None:
                wheel = Part(f"{prefix}wheel_{label}_{index}", location=(side * x, y, axle_z), parent=parent)
                road_wheel(wheel, radius, depth, side, tyre, paint, metal, small)
                first = wheel.build()
                objects.append(first)
            else:
                objects.append(again(f"{prefix}wheel_{label}_{index}", first.data, (side * x, y, axle_z)))
        wheel = Part(f"{prefix}wheel_{label}_{len(road)}", location=(side * x, sy, sz), parent=parent)
        sprocket_wheel(wheel, sr, depth, side, teeth, phase, paint, metal, small, cog)
        obj = wheel.build()
        # One tooth for each link that goes by.
        obj["gearing"] = radius * per_metre * 2 * math.pi / teeth
        obj["teeth"] = teeth
        objects.append(obj)
        # A spoked idler is the same from either side, so both sides have the one mesh of it.
        name, location = f"{prefix}wheel_{label}_{len(road) + 1}", (side * x, iy, iz)
        if small:
            wheel = Part(name, location=location, parent=parent)
            road_wheel(wheel, ir, depth, side, tyre, paint, metal, small)
            obj = wheel.build()
        elif spoked is None:
            wheel = Part(name, location=location, parent=parent)
            idler_wheel(wheel, ir, depth, paint, metal)
            spoked = wheel.build()
            obj = spoked
        else:
            obj = again(name, spoked.data, location)
        obj["gearing"] = radius / (ir + thickness)
        objects.append(obj)
    objects.append(far_wheels(x, axle_z, radius, depth, road, sprocket, idler, tyre, paint, metal, prefix, parent))
    return objects


def far_wheels(x, axle_z, radius, depth, road, sprocket, idler, tyre, paint, metal, prefix="", parent=None):
    """Every wheel of both tracks as the clients draw them from far off (`looks::tracks::FAR_WHEELS`
    metres), in place of `wheel_L_<n>` and `wheel_R_<n>`: one part, `wheel_far`, of plain twelve-sided
    discs where the wheels are, which does not turn, as a round wheel looks the same turned. A road
    wheel is its tyre round a flat dish, the sprocket a drum rimmed in steel where its teeth are, and
    the idler its steel rim round a flat middle."""
    part = Part(f"{prefix}wheel_far", parent=parent)
    h = depth / 2
    sy, sz, sr = sprocket
    iy, iz, ir = idler
    wheels = [(y, axle_z, radius, paint, tyre) for y in road] + [(sy, sz, sr, paint, metal), (iy, iz, ir, paint, metal)]
    for side in (-1, 1):
        for y, z, r, middle, rim in wheels:
            out, inside = side * (x + h), side * (x - h)
            part.lathe([(out, 0.0, middle), (out, 0.8 * r, rim), (out, r, rim), (inside, r, rim), (inside, 0.0, rim)], 12, at=(y, z))
    return part.build()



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
# The screen between the dials, wide and high (client_core::instruments::SCREEN_SIZE).
SCREEN_SIZE = (0.15, 0.13)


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
    The dials' faces are plain: their scales, figures and the screen between them are a panel both clients hang
    over the dash (`client_core::instruments`), just proud of the faces and behind the needles. The screen's
    bezel is a dark block between the dials whose face stands just behind that panel.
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

    # The screen's bezel between the dials: its face 3 mm proud of the dials' middles, behind the panel's 5 mm.
    frame.box(at((0.0, DIALS_FROM_EYE[0][1], DIALS_FROM_EYE[0][2])) - normal * 0.003, (SCREEN_SIZE[0] + 0.01, 0.012, SCREEN_SIZE[1] + 0.01), mats["dark"], rx=-lean)
    needles = []
    for name, offset in zip(("needle_speed", "needle_height"), DIALS_FROM_EYE):
        centre = at(offset)
        # The face, a disc standing just proud of the dash, and its rim.
        disc(centre - normal * 0.008, DIAL_RADIUS + 0.008, 0.012, mats["metal"])
        disc(centre - normal * 0.001, DIAL_RADIUS, 0.01, mats["dial"])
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
    built = [cockpit_obj]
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
