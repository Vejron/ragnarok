"""
Bakes a procedural model's surface into two pictures without its colours, which stay the game's to
choose: how each point is shaped and how it takes the light. Written beside the `.glb` as KTX2
(`<name>.normal.ktx2` and `<name>.surface.ktx2`), which the browser turns into BC5 on the GPU:

  * normal: the tangent-space normal's x and y (its z is the rest of a unit vector), from edges rounded
    off by a bevel and the fine detail given as heights (`Relief`): bolts, plates, louvres, seams, tread.
  * surface: how open to the sky each point is (ambient occlusion), and how rough.

A builder calls `unwrap` and then `Bake` after its parts are built and before it exports, since the uvs
go into the `.glb`. Detail is placed by where it is on the vehicle, not by hand on the picture: the
place, the facing and the material of every texel are baked first, and each bolt or seam is worked out
from those. So it runs on across parts and stays sharp whatever the picture's size.

A kind painted one way for good can have a third picture, of its colours (`Bake.coat`, `skin.Coat`), painted
from the same bake over the same uvs. It goes into the `.glb`, and both clients draw it.

Needs `basisu` on the PATH (`brew install basis_universal`).
"""

import contextlib
import math
import os
import struct
import subprocess
import sys
import zlib

import bmesh
import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

import skin

# Faces that meet at less than this are laid out as one piece, radians.
FLAT = math.radians(30.0)
# How far round a point its surroundings shut out the sky, metres.
AO_REACH = 1.2
# How wide an edge is rounded off, metres.
ROUND = 0.014
# How far off a texel's neighbour is at most, metres: one further off is another piece's.
GAP = 0.04
# How far off its plane a point still counts as on a face, metres (`Relief.near`).
DEEP = 0.03
# These, and how deep a nook is, are for a car or a tank: `Bake` takes how many times larger the detail on a model is.
# The room kept round each piece in the picture, as a share of its side.
MARGIN = 0.0013
# Marks the faces that show another's place in the picture (`mirror_faces`): they shade the rest and are not baked.
MIRRORED = "mirrored"
# How far round a point the relief on it shuts out the light, texels of the finer picture; and how much.
NOOK = 5
NOOK_SHUT = 150.0
# How far a normal leans that is taken for none: one step of the picture's 256.
LEVEL = 0.008
# How many times finer than the normal picture everything is baked, to be averaged down.
FINER = 2


def objects_mesh(obj, leave_out):
    """`obj`'s mesh in the vehicle's frame, without its faces in the materials `leave_out`."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.material_index in leave_out], context="FACES")
    bm.transform(obj.matrix_world)
    return bm


def outlook(obj, around, leave_out):
    """For each face of `obj`, how much of the outside it looks out on: the share of the ways out of it that
    get clear of the parts it stands among, `around`, taken over the whole face. None for one nothing can be
    seen of: every way out runs into the inside of a solid, or into a wall right against it."""
    joined = bmesh.new()
    for other in around:
        bm = objects_mesh(other, leave_out)
        mesh = bpy.data.meshes.new("around")
        bm.to_mesh(mesh)
        bm.free()
        joined.from_mesh(mesh)
        bpy.data.meshes.remove(mesh)
    tree = BVHTree.FromBMesh(joined)
    joined.free()
    # Ways out of a face, spread evenly over the half ball on it.
    ways = []
    for k in range(20):
        z = (k + 0.5) / 20
        turn = k * math.pi * (3.0 - math.sqrt(5.0))
        ways.append(Vector((math.sqrt(1 - z * z) * math.cos(turn), math.sqrt(1 - z * z) * math.sin(turn), z)))
    turned = obj.matrix_world.to_3x3()
    out = {}
    for polygon in obj.data.polygons:
        if polygon.material_index in leave_out:
            continue
        corners = [obj.matrix_world @ obj.data.vertices[v].co for v in polygon.vertices]
        normal = (turned @ polygon.normal).normalized()
        frame = normal.to_track_quat("Z", "Y").to_matrix()
        # Spread over the face: rings round its middle, those nearer its edge taking more of its area.
        middle = sum(corners, Vector()) / len(corners)
        points = [middle] + [middle.lerp(c, t) for c in corners for t in (0.5, 0.93)]
        clear, seen = 0, False
        for point in points:
            for way in ways:
                along = frame @ way
                _, face, _, distance = tree.ray_cast(point + normal * 2e-3, along)
                if face is None:
                    clear += 1
                elif face.dot(along) < 0 and distance > 0.05:
                    seen = True
        out[polygon.index] = clear / (len(points) * len(ways)) if clear or seen else None
    return out


def drop_unseen(obj, around, leave_out):
    """Takes away the faces of `obj` that nothing can be seen of among `around` (`outlook`): the feet of what stands
    on it, and what is shut inside. `around` leaves out whatever moves, as a door that opens."""
    looks = outlook(obj, around, leave_out)
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.faces.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[bm.faces[k] for k, share in looks.items() if share is None], context="FACES")
    bm.to_mesh(obj.data)
    bm.free()


def shade_round(obj, crease=math.radians(50)):
    """Shades `obj` as one round surface across every edge that bends by less than `crease`, its large faces kept
    flat and the narrow ones between them taking up the bend: a body moulded with soft corners, for no more faces."""
    mesh = obj.data
    mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
    mesh.set_sharp_from_angle(angle=crease)
    weighted = obj.modifiers.new("weighted", "WEIGHTED_NORMAL")
    weighted.mode, weighted.weight, weighted.keep_sharp = "FACE_AREA", 100, True
    obj.data = bpy.data.meshes.new_from_object(obj.evaluated_get(bpy.context.evaluated_depsgraph_get()))
    obj.modifiers.clear()


def mirror_faces(obj, apart):
    """The faces of `obj` on its right (+x) that are the mirror image of one on its left, by that one's number, but
    those whose middle `apart` picks out: they show the same piece of the picture."""
    mesh = obj.data
    key = lambda polygon, side: (polygon.material_index, frozenset((round(side * v.x, 3) + 0.0, round(v.y, 3) + 0.0, round(v.z, 3) + 0.0) for v in (mesh.vertices[k].co for k in polygon.vertices)))
    left = {key(polygon, 1): polygon.index for polygon in mesh.polygons if polygon.center.x < -1e-4}
    found = {}
    for polygon in mesh.polygons:
        if polygon.center.x > 1e-4 and not apart(obj.matrix_world @ polygon.center):
            twin = left.get(key(polygon, -1))
            if twin is not None:
                found[polygon.index] = twin
    return found


def fineness(share, down):
    """How fine a face that looks out on `share` of the outside is laid out, 1 for the outside itself: what is in
    a cavity, in a cab or under the belly is seen little of, and from further off."""
    fine = 1.0 if share > 0.35 else 0.45 if share > 0.12 else 0.2
    return min(fine, 0.3) if down else fine


def unwrap(objects, around, leave_out, apart=lambda middle: False, coarse=lambda middle, normal: 1.0, cut=lambda middle: False, quarters=False):
    """Lays every face of `objects` that can be seen out in one picture, the outside finest (`fineness`).
    `around` gives for each object, by name, the parts it stands among; a face none can see is put at a
    spare point in the corner. Faces in the materials `leave_out` are not laid out. A face on the right that
    mirrors one on the left shows the left's place (`mirror_faces`), unless `apart` says of its middle, in the
    vehicle's frame, that it is to have its own. `coarse` says, of a face's middle and normal there, how much of
    its fineness to keep: less for what is only seen from afar. No piece runs on from where `cut` says no of a face's
    middle to where it says yes: a long body cut in two does not hold all the rest to its scale. With `quarters` no piece crosses from one quarter of
    the picture into another, as the Quest needs of a coloured picture larger than its layers."""
    looks = {obj.name: outlook(obj, around[obj.name], leave_out) for obj in objects}
    mirrors = {obj.name: mirror_faces(obj, apart) for obj in objects}
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        pick(obj, [p.index for p in obj.data.polygons if looks[obj.name].get(p.index) is not None and p.index not in mirrors[obj.name]])
    bpy.context.scene.tool_settings.mesh_select_mode = (False, False, True)
    skin.edit(objects)
    bpy.ops.uv.smart_project(angle_limit=FLAT, island_margin=MARGIN, area_weight=0.0, correct_aspect=True, scale_to_bounds=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    pieces = []
    for obj in objects:
        turned = obj.matrix_world.to_3x3()
        uv = obj.data.uv_layers.active.data
        for polygon in obj.data.polygons:
            if cut(obj.matrix_world @ polygon.center):
                for k in polygon.loop_indices:
                    uv[k].uv.x += 2.0
        laid = even(obj, lambda polygon: fineness(looks[obj.name][polygon.index], (turned @ polygon.normal).z < -0.8) * coarse(obj.matrix_world @ polygon.center, turned @ polygon.normal))
        pieces += [(size, obj, faces) for size, faces in laid]
    if quarters:
        pack_quarters(objects, pieces)
    else:
        arrange(objects, MARGIN)
    for obj in objects:
        uv = obj.data.uv_layers.active.data
        for polygon in obj.data.polygons:
            if looks[obj.name].get(polygon.index) is None or polygon.index in mirrors[obj.name]:
                for k in polygon.loop_indices:
                    uv[k].uv = (0.0005, 0.0005)
        place = lambda k, side: tuple(round(c, 3) + 0.0 for c in (side * obj.data.vertices[k].co.x, *obj.data.vertices[k].co.yz))
        again = obj.data.attributes.new(MIRRORED, "BOOLEAN", "FACE").data
        for index, twin in mirrors[obj.name].items():
            again[index].value = True
            theirs = {place(obj.data.loops[k].vertex_index, 1): uv[k].uv.copy() for k in obj.data.polygons[twin].loop_indices}
            for k in obj.data.polygons[index].loop_indices:
                uv[k].uv = theirs[place(obj.data.loops[k].vertex_index, -1)]
    hidden = sum(share is None for look in looks.values() for share in look.values())
    shared = sum(map(len, mirrors.values()))
    print(f"surface: of {sum(map(len, looks.values()))} faces {shared} are drawn as their mirror image, and {hidden} are never seen")


def pick(obj, faces):
    """Selects those of `obj`'s faces, and nothing else of it: an edge or a corner left selected would bring its faces."""
    mesh = obj.data
    for of in (mesh.vertices, mesh.edges, mesh.polygons):
        of.foreach_set("select", [False] * len(of))
    for k in faces:
        mesh.polygons[k].select = True


def arrange(objects, margin, shape="CONCAVE"):
    """Packs the pieces the selected faces of `objects` are laid out in into the picture, by their outlines or, much
    sooner, by the boxes round them (a `shape` of "AABB")."""
    # In step with the mesh's, selecting every corner of the layout would select every face with it.
    bpy.context.scene.tool_settings.use_uv_select_sync = False
    skin.edit(objects)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(rotate=True, rotate_method="CARDINAL", scale=True, margin_method="FRACTION", margin=margin, shape_method=shape)
    bpy.ops.object.mode_set(mode="OBJECT")


def pack_quarters(objects, pieces):
    """Packs `pieces`, each (its size laid out, its object, the numbers of its faces), into the picture's four quarters,
    about as much in each, all at one scale."""
    shares = [[] for _ in range(4)]
    for piece in sorted(pieces, key=lambda piece: piece[0], reverse=True):
        min(shares, key=lambda share: sum(size for size, *_ in share)).append(piece)
    scales = []
    for share in shares:
        # About the size they will be packed to, which the packing starts from.
        start = math.sqrt(0.6 / sum(size for size, *_ in share))
        for obj in objects:
            uv = obj.data.uv_layers.active.data
            mine = [k for _, of, faces in share if of is obj for k in faces]
            pick(obj, mine)
            for k in mine:
                for loop in obj.data.polygons[k].loop_indices:
                    uv[loop].uv = uv[loop].uv * start
        arrange(objects, 2.0 * MARGIN, shape="AABB")
        laid = sum(skin.uv_area(obj, obj.data.polygons[k]) for _, obj, faces in share for k in faces)
        scales.append(math.sqrt(laid / sum(size for size, *_ in share)))
    # Each was packed to fill the picture: shrunk into its own corner, to the scale of the most crowded.
    for k, (share, scale) in enumerate(zip(shares, scales)):
        corner = Vector((0.5 * (k % 2), 0.5 * (k // 2)))
        for _, obj, faces in share:
            uv = obj.data.uv_layers.active.data
            for face in faces:
                for loop in obj.data.polygons[face].loop_indices:
                    uv[loop].uv = corner + uv[loop].uv * (0.5 * min(scales) / scale)


def even(obj, scale_of):
    """Brings each piece `obj` is laid out in to the same scale, times the most `scale_of` gives a face of it, and
    gives each piece's size laid out and the numbers of its faces."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.faces.ensure_lookup_table()
    uv = bm.loops.layers.uv.active
    todo = {f for f in bm.faces if f.select}
    pieces = []

    def together(loop):
        """Whether the faces either side of `loop`'s edge are one piece there."""
        other = loop.link_loop_radial_next
        if other is loop:
            return False
        ends = (loop[uv].uv, loop.link_loop_next[uv].uv)
        theirs = (other[uv].uv, other.link_loop_next[uv].uv)
        return any((ends[0] - a).length < 1e-6 and (ends[1] - b).length < 1e-6 for a, b in (theirs, theirs[::-1]))

    while todo:
        piece, edge = [], [todo.pop()]
        while edge:
            face = edge.pop()
            piece.append(face)
            for loop in face.loops:
                other = loop.link_loop_radial_next.face
                if other in todo and together(loop):
                    todo.discard(other)
                    edge.append(other)
        laid = 0.0
        for face in piece:
            points = [loop[uv].uv for loop in face.loops]
            laid += abs(sum(a.x * b.y - b.x * a.y for a, b in zip(points, points[1:] + points[:1]))) / 2
        area = sum(f.calc_area() for f in piece)
        wanted = max(scale_of(obj.data.polygons[f.index]) for f in piece)
        factor = wanted * math.sqrt(area / max(laid, 1e-12)) * 0.05
        pieces.append((laid * factor**2, [f.index for f in piece]))
        for face in piece:
            for loop in face.loops:
                loop[uv].uv = loop[uv].uv * factor
    bm.to_mesh(obj.data)
    bm.free()
    return pieces


def twins(source, to):
    """The corner of `source` each corner of `to` is the same as, when they are parts of one shape or mirror
    images across x; None when they are not."""
    def corners_of(mesh, polygon, side):
        return [tuple(round(c, 3) + 0.0 for c in (side * v.x, v.y, v.z)) for v in (mesh.vertices[k].co for k in polygon.vertices)]

    if len(source.data.loops) != len(to.data.loops):
        return None
    for side in (1, -1):
        faces = {}
        for polygon in source.data.polygons:
            points = corners_of(source.data, polygon, side)
            faces[frozenset(points)] = dict(zip(points, polygon.loop_indices))
        found = {}
        for polygon in to.data.polygons:
            points = corners_of(to.data, polygon, 1)
            face = faces.get(frozenset(points))
            if face is None:
                break
            found.update((k, face[p]) for k, p in zip(polygon.loop_indices, points))
        else:
            return found
    return None


def copy_uvs(source, to):
    """Lays `to` out as its twin `source`, so both are drawn from one piece of the picture. Whether it is one."""
    found = twins(source, to)
    if found is None:
        return False
    layer = source.data.uv_layers.active.data
    uv = (to.data.uv_layers.active or to.data.uv_layers.new(name="UVMap")).data
    for k, theirs in found.items():
        uv[k].uv = layer[theirs].uv
    return True


def lay_flat(obj):
    """Puts all of `obj` at the spare point in the picture's corner, which is plain: for what is only drawn from far off."""
    uv = (obj.data.uv_layers.active or obj.data.uv_layers.new(name="UVMap")).data
    for loop in uv:
        loop.uv = (0.0005, 0.0005)


class Relief:
    """Fine detail as heights over the model's faces, metres, worked out for the texels at `place` (n × 3, in
    the vehicle's frame) that face along `facing`, each on the object of the number `part`. `size` is how many times
    larger than a car's the detail is."""

    def __init__(self, place, facing, part, size=1.0):
        self.place, self.facing, self.part, self.size = place, facing, part, size
        self.height = np.zeros(len(place), dtype=np.float32)
        # Added to the roughness.
        self.rough = np.zeros(len(place), dtype=np.float32)
        # How far in under the slat above it a place among louvres is, 0 to 1, and nought elsewhere.
        self.behind = np.zeros(len(place), dtype=np.float32)

    @contextlib.contextmanager
    def on(self, part):
        """The relief of the object of the number `part` alone."""
        found = np.nonzero(self.part == part)[0]
        own = Relief(self.place[found], self.facing[found], self.part[found], self.size)
        yield own
        self.height[found] += own.height
        self.rough[found] += own.rough
        self.behind[found] = np.maximum(self.behind[found], own.behind)

    def near(self, points, normal, reach, deep=None):
        """The texels on a face looking along `normal`, within `reach` of the box round `points`."""
        deep = DEEP * self.size if deep is None else deep
        points = np.array([tuple(p) for p in points], dtype=np.float32)
        n = np.array(tuple(normal), dtype=np.float32)
        # As thick as it looks for them, for a box round points on a face square to the axes has no thickness.
        low, high = points.min(axis=0) - reach - np.abs(n) * deep, points.max(axis=0) + reach + np.abs(n) * deep
        inside = np.all((self.place >= low) & (self.place <= high), axis=1)
        found = np.nonzero(inside)[0]
        found = found[self.facing[found] @ n > 0.94]
        return found[np.abs((self.place[found] - points[0]) @ n) < deep]

    def bolt(self, at, normal, radius=0.02, high=0.009):
        """A bolt's low round head on its washer."""
        k = self.near([at], normal, 2 * radius)
        out = np.linalg.norm(np.cross(self.place[k] - np.array(tuple(at)), np.array(tuple(normal))), axis=1) / radius
        head = high * np.sqrt(np.clip(1.0 - out**2, 0.0, 1.0)) ** 0.7
        washer = 0.3 * high * (1.0 - step(1.35, 1.6, out))
        self.height[k] = np.maximum(self.height[k], np.maximum(head, washer))

    def bolts(self, a, b, normal, pitch, **shape):
        """A row of bolts from `a` to `b`, about `pitch` metres apart."""
        a, b = Vector(a), Vector(b)
        count = max(1, round((b - a).length / pitch))
        for i in range(count + 1):
            self.bolt(a.lerp(b, i / count), normal, **shape)

    def along(self, a, b, normal, reach):
        """The texels within `reach` of the line from `a` to `b`, and how far from it each is."""
        k = self.near([a, b], normal, reach)
        a, b = np.array(tuple(a), dtype=np.float32), np.array(tuple(b), dtype=np.float32)
        t = np.clip((self.place[k] - a) @ (b - a) / max(float((b - a) @ (b - a)), 1e-9), 0.0, 1.0)
        off = self.place[k] - (a + t[:, None] * (b - a))
        n = np.array(tuple(normal), dtype=np.float32)
        return k, np.linalg.norm(off - (off @ n)[:, None] * n, axis=1)

    def seam(self, a, b, normal, width=0.014, deep=0.005):
        """A gap between two panels, along the line from `a` to `b`."""
        k, off = self.along(a, b, normal, width)
        self.height[k] -= deep * (1.0 - step(0.25 * width, 0.75 * width, off))

    def rib(self, a, b, normal, width=0.05, high=0.008):
        """A round-shouldered ridge pressed into the sheet; a groove with `high` under nought."""
        k, off = self.along(a, b, normal, width)
        self.height[k] += high * (1.0 - step(0.3 * width, 0.62 * width, off))

    def ringed(self, at, normal, radius, width=0.03, high=0.008):
        """A round-shouldered ring `radius` metres round `at`; a groove with `high` under nought."""
        k = self.near([at], normal, radius + width)
        out = np.linalg.norm(np.cross(self.place[k] - np.array(tuple(at)), np.array(tuple(normal))), axis=1)
        self.height[k] += high * (1.0 - step(0.3 * width, 0.62 * width, np.abs(out - radius)))

    def within(self, corners, normal, reach=0.0):
        """The texels in the convex outline `corners` or within `reach` of it, and how far inside its edge each is."""
        k = self.near(corners, normal, reach)
        points = np.array([tuple(c) for c in corners], dtype=np.float32)
        n = np.array(tuple(normal), dtype=np.float32)
        middle = points.mean(axis=0)
        inside = np.full(len(k), np.inf, dtype=np.float32)
        for a, b in zip(points, np.roll(points, -1, axis=0)):
            inward = np.cross(n, b - a)
            inward /= max(np.linalg.norm(inward), 1e-9)
            inward *= np.sign((middle - a) @ inward)
            inside = np.minimum(inside, (self.place[k] - a) @ inward)
        return k[inside > -reach], inside[inside > -reach]

    def plate(self, corners, normal, high=0.008, edge=0.012):
        """A plate laid on the surface, its rim rounded over `edge` metres; a pocket with `high` under nought."""
        k, inside = self.within(corners, normal)
        self.height[k] += high * step(0.0, edge, inside)

    def louvres(self, corners, normal, pitch=0.05, deep=0.014):
        """Slats across the outline from its first corner to its second, each leaning in under the one above it."""
        k, inside = self.within(corners, normal)
        a, b = (np.array(tuple(corners[i]), dtype=np.float32) for i in (0, 1))
        along = (b - a) / np.linalg.norm(b - a)
        up = np.cross(np.array(tuple(normal), dtype=np.float32), along)
        t = ((self.place[k] - a) @ up / pitch) % 1.0
        self.height[k] -= deep * np.where(t < 0.75, t / 0.75, (1.0 - t) / 0.25) * step(0.0, 0.012, inside)
        self.behind[k] = np.maximum(self.behind[k], np.where(t < 0.75, 0.05 + 0.95 * step(0.3, 0.6, t), (1.0 - t) / 0.25) * (inside > 0))

    def tread(self, low, high, normal, pitch=0.045, up=0.004):
        """A non-slip pattern of raised dashes, every other one turned, over the faces that look along `normal`
        in the box from `low` to `high`."""
        k = self.near([low, high], normal, 0.0, deep=10.0)
        a, b = self.place[k, 0] / pitch, self.place[k, 1] / pitch
        i, j = np.floor(a), np.floor(b)
        u, v = a - i - 0.5, b - j - 0.5
        turned = (i + j) % 2 == 0
        s, t = np.where(turned, u + v, u - v) / math.sqrt(2), np.where(turned, u - v, u + v) / math.sqrt(2)
        self.height[k] += up * (1.0 - step(0.6, 1.0, np.hypot(s / 0.42, t / 0.13)))
        self.rough[k] += 0.12


def step(low, high, x):
    t = np.clip((x - low) / (high - low), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def rounded(u0, u1, h0, h1, radius, by=0.0, steps=2):
    """A rectangle's outline with its corners rounded off, `by` metres inside its bounds, from its lower left corner
    along the bottom, up and back along the top."""
    u0, u1, h0, h1, radius = u0 + by, u1 - by, h0 + by, h1 - by, max(radius - by, 0.01)
    points = []
    for u, h, first in ((u0 + radius, h0 + radius, 180), (u1 - radius, h0 + radius, 270), (u1 - radius, h1 - radius, 0), (u0 + radius, h1 - radius, 90)):
        for k in range(steps + 1):
            a = math.radians(first + 90 * k / steps)
            points.append((u + radius * math.cos(a), h + radius * math.sin(a)))
    return points


def box_of(u0, u1, h0, h1, by=0.0):
    """A rectangle's corners, `by` metres inside its bounds."""
    return [(u0 + by, h0 + by), (u1 - by, h0 + by), (u1 - by, h1 - by), (u0 + by, h1 - by)]


class Wall:
    """Draws the detail of one flat side of a body on the relief `r`, by (across, up) on it: `face` gives the point
    in the vehicle's frame there, and the side looks away from the point `away`."""

    def __init__(self, r, face, away):
        self.r, self.face, self.away = r, face, Vector(away)

    def spot(self, u, h):
        """The point there, in the vehicle's frame."""
        return Vector(self.face(u, h))

    def facing(self, u, h):
        """Which way the side looks there."""
        a, b, c = (self.spot(*p) for p in ((u, h), (u + 0.01, h), (u, h + 0.01)))
        normal = (b - a).cross(c - a).normalized()
        return normal if normal.dot(a - self.away) > 0 else -normal

    def __getattr__(self, name):
        """A `Relief` method given points on this wall: `seam`, `rib` and `bolts` from one to another,
        `plate` and `louvres` in an outline."""
        draw = getattr(self.r, name)

        def drawn(*points, **shape):
            if len(points) == 1:
                first = points[0][0]
                draw([self.spot(*p) for p in points[0]], self.facing(*first), **shape)
            else:
                draw(*(self.spot(*p) for p in points), self.facing(*points[0]), **shape)

        return drawn

    def bolt(self, u, h, **shape):
        self.r.bolt(self.spot(u, h), self.facing(u, h), **shape)

    def round(self, draw, outline, **shape):
        """`draw`, by name, round a closed outline."""
        for i, corner in enumerate(outline):
            getattr(self, draw)(outline[i - 1], corner, **shape)

    def rubber(self, u0, u1, h0, h1, radius, width):
        """The rubber drawn round an opening by a `band`, standing out round and shutting in the light either side."""
        self.round("rib", rounded(u0, u1, h0, h1, radius, width / 2), width=0.95 * width, high=0.007)
        self.round("seam", rounded(u0, u1, h0, h1, radius, -0.004), width=0.016, deep=0.004)

    def hinge(self, u, h, side):
        """A hinge over the edge of a door at `u`, whose leaf lies `side` (-1 or 1) of it."""
        self.plate(box_of(*sorted((u + side * 0.012, u + side * 0.095)), h - 0.045, h + 0.045), high=0.012, edge=0.008)
        self.plate(box_of(*sorted((u - side * 0.012, u - side * 0.05)), h - 0.045, h + 0.045), high=0.012, edge=0.008)
        self.rib((u, h - 0.055), (u, h + 0.055), width=0.034, high=0.024)
        for up in (-0.024, 0.024):
            self.bolt(u + side * 0.067, h + up, radius=0.014, high=0.02)

    def latch(self, u, h, tall=0.2):
        """An upright handle standing in its shallow pocket."""
        self.plate(box_of(u - 0.034, u + 0.034, h - tall / 2 - 0.03, h + tall / 2 + 0.03), high=-0.009)
        self.rib((u, h - tall / 2), (u, h + tall / 2), width=0.036, high=0.02)

    def bracket(self, u, h):
        """A bolted-on holder for a stretcher or a tool: a plate with its lower corners cut off, under a lip."""
        self.plate([(u - 0.1, h + 0.08), (u - 0.1, h - 0.015), (u - 0.045, h - 0.08), (u + 0.045, h - 0.08), (u + 0.1, h - 0.015), (u + 0.1, h + 0.08)], high=0.014, edge=0.008)
        self.rib((u - 0.1, h + 0.075), (u + 0.1, h + 0.075), width=0.028, high=0.014)
        for a, b in ((-0.06, 0.03), (0.06, 0.03), (0.0, -0.045)):
            self.bolt(u + a, h + b, radius=0.016, high=0.024)


def wheel_kinds(wheels):
    """The wheels of `wheels` to bake, one of each shape, and one of every other mesh, which is laid out as one of
    those (`lay_as`): a mesh that several wheels share is there once."""
    kinds, copies = [], []
    for wheel in list({wheel.data: wheel for wheel in reversed(wheels)}.values())[::-1]:
        (copies if any(twins(other, wheel) for other in kinds) else kinds).append(wheel)
    return kinds, copies


def lay_as(copies, kinds):
    """Lays each of `copies` out as the one of `kinds` it is a copy or a mirror image of."""
    for copy in copies:
        if not any(copy_uvs(kind, copy) for kind in kinds):
            raise ValueError(f"{copy.name} is like no other part")


def wheel_relief(r, wheels, depth, bolts=5, size=0.014):
    """The detail of a tracked vehicle's plain wheels on their left side, `depth` metres wide, whose `bolts` show them
    rolling: a raised rim on a road wheel's disc and a ring of bolts round its hub, and a sprocket's own bolts."""
    out = Vector((-1, 0, 0))
    for wheel in wheels:
        axle = wheel.matrix_world.translation
        radius = max(math.hypot(v.co.y, v.co.z) for v in wheel.data.vertices)
        if "teeth" in wheel:
            at, ring, count = axle + out * (depth / 2), 0.4 * radius, 6
        else:
            at, ring, count = axle + out * (depth / 2 - 0.01), 0.35 * radius, bolts
            r.ringed(at, out, 0.74 * radius, width=0.03, high=0.01)
            r.ringed(at, out, 0.5 * radius, width=0.03, high=-0.008)
        for k in range(count):
            a = 2 * math.pi * k / count
            r.bolt(at + Vector((0, ring * math.cos(a), ring * math.sin(a))), out, radius=size, high=0.01)


class Bake:
    """What Cycles bakes of a model laid out by `unwrap`. `groups` are (the parts baked, the parts that
    shade them besides) each, baked apart from the other groups; `rough` is each material's roughness, by its number.
    `size` is how many times larger than a car's the detail on it is."""

    def __init__(self, groups, rough, leave_out, side, samples=64, size=1.0):
        self.side = side * FINER
        self.size = size
        self.leave_out = leave_out
        scene = bpy.context.scene
        scene.render.engine = "CYCLES"
        scene.cycles.device = "CPU"
        scene.cycles.seed = 0
        scene.cycles.use_adaptive_sampling = False
        scene.render.bake.margin = 0
        scene.render.bake.use_clear = False
        hidden = {obj: obj.hide_render for obj in bpy.data.objects}
        for obj in bpy.data.objects:
            obj.hide_render = True
        self.images = {}
        self.rough_of = rough
        # The number each baked object is known by (`Relief.on`, `skin.Coat.on`).
        self.numbers = {}
        made = []
        for parts, shading in groups:
            copies = {obj: self.stand_in(obj) for obj in dict.fromkeys(parts + shading)}
            for part in parts:
                copies[part].pass_index = self.numbers[part.name] = len(self.numbers) + 1
            made.append(([copies[o] for o in parts], list(copies.values())))
        wide = [copy for _, copies in made for copy in copies]
        self.each(made, wide, "covered", lambda t, of: 1.0, 1)
        self.each(made, wide, "place", lambda t, of: t.node("ShaderNodeNewGeometry").outputs["Position"], 1)
        self.each(made, wide, "facing", lambda t, of: t.node("ShaderNodeNewGeometry").outputs["True Normal"], 1)
        self.each(made, wide, "of", lambda t, of: t.vec("ADD", (float(of), 0.0, 0.0), t.vec("MULTIPLY", t.node("ShaderNodeObjectInfo").outputs["Object Index"], (0.0, 1.0, 0.0))), 1)
        self.each(made, wide, "open", self.open_to_sky, samples // 4)
        self.each(made, wide, "shading", lambda t, of: t.node("ShaderNodeNewGeometry").outputs["Normal"], 1)
        self.each(made, wide, "bend", self.rounded, samples // 4)
        for copy in wide:
            bpy.data.objects.remove(copy)
        for obj, was in hidden.items():
            obj.hide_render = was

    def stand_in(self, obj):
        """A copy of `obj` in the vehicle's frame, without the panes, each slot with a material of its own to bake."""
        bm = objects_mesh(obj, self.leave_out)
        again, uv = bm.faces.layers.bool.get(MIRRORED), bm.loops.layers.uv.active
        for face in bm.faces if again and uv else ():
            if face[again]:
                # Off the picture, where nothing is baked.
                for loop in face.loops:
                    loop[uv].uv += Vector((8.0, 8.0))
        mesh = bpy.data.meshes.new("bake")
        bm.to_mesh(mesh)
        bm.free()
        copy = bpy.data.objects.new("bake", mesh)
        bpy.context.scene.collection.objects.link(copy)
        return copy

    def open_to_sky(self, t, of):
        ao = t.node("ShaderNodeAmbientOcclusion", samples=16)
        ao.inputs["Distance"].default_value = AO_REACH * self.size
        return ao.outputs["AO"]

    def rounded(self, t, of):
        bevel = t.node("ShaderNodeBevel", samples=16)
        bevel.inputs["Radius"].default_value = ROUND * self.size
        return bevel.outputs["Normal"]

    def each(self, groups, every, name, shade, samples):
        """Bakes `shade` (the socket or number a texel of material `of` holds) of every group into the picture `name`."""
        image = bpy.data.images.new(name, self.side, self.side, alpha=False, float_buffer=True, is_data=True)
        image.colorspace_settings.name = "Non-Color"
        slots = []
        for of in range(len(self.rough_of)):
            m = bpy.data.materials.new(f"bake {name} {of}")
            m.use_nodes = True
            t = skin.Nodes(m)
            out = t.node("ShaderNodeOutputMaterial")
            light = t.node("ShaderNodeEmission")
            value = shade(t, of)
            if isinstance(value, float):
                value = (value, value, value, 1.0)
            t.feed(light.inputs["Color"], value)
            t.tree.links.new(light.outputs[0], out.inputs["Surface"])
            t.tree.nodes.active = t.node("ShaderNodeTexImage", image=image)
            slots.append(m)
        for copy in every:
            # Slot by slot: clearing them all would put every face in the first.
            for k, m in enumerate(slots):
                if k < len(copy.data.materials):
                    copy.data.materials[k] = m
                else:
                    copy.data.materials.append(m)
            copy.hide_render = True
        bpy.context.scene.cycles.samples = samples
        for parts, shading in groups:
            for copy in shading:
                copy.hide_render = False
            bpy.ops.object.select_all(action="DESELECT")
            for copy in parts:
                copy.select_set(True)
            bpy.context.view_layer.objects.active = parts[0]
            bpy.ops.object.bake(type="EMIT", use_clear=False, margin=0)
            for copy in shading:
                copy.hide_render = True
        pixels = np.empty(self.side * self.side * 4, dtype=np.float32)
        image.pixels.foreach_get(pixels)
        self.images[name] = pixels.reshape(self.side, self.side, 4)[..., :3].copy()
        bpy.data.images.remove(image)
        for m in slots:
            bpy.data.materials.remove(m)

    def write(self, out, relief, quality=(75, 75), keep=None):
        """Works the detail `relief(Relief)` adds into what was baked and writes both pictures as
        `<out>.normal.ktx2`, a side as asked for, and `<out>.surface.ktx2`, half of it, each at its
        `quality` (1 to 100). `keep` is a directory to leave the PNGs they are made of in."""
        covered = self.images["covered"][..., 0] > 0.5
        place, facing = self.images["place"], self.images["facing"]
        of, part = (np.rint(self.images["of"][..., k]).astype(int) for k in (0, 1))
        detail = Relief(place[covered], facing[covered], part[covered], self.size)
        relief(detail)
        height = np.zeros(covered.shape, dtype=np.float32)
        height[covered] = detail.height
        # The way the picture's own axes run over the model at each texel, square to the normal it is shaded by:
        # what a tangent-space normal is given in. Worked out from the places, as Blender's own tangents go
        # astray on a face with a hole cut in it.
        shading = unit(self.images["shading"])
        bend = unit(self.images["bend"])
        bend = np.where((bend * shading).sum(axis=-1, keepdims=True) > 0.1, bend, shading)
        tilt, axes = [], []
        for axis in (1, 0):
            rise, run, way = slope(height, place, covered, axis, GAP * self.size)
            tilt.append(np.clip(np.where(run > 1e-7, rise / np.maximum(run, 1e-7), 0.0), -1.5, 1.5))
            axes.append(unit(way - shading * (way * shading).sum(axis=-1, keepdims=True)))
        up = np.maximum((bend * shading).sum(axis=-1), 0.2)
        x, y = ((bend * way).sum(axis=-1) / up - rise for way, rise in zip(axes, tilt))
        length = np.sqrt(x * x + y * y + 1.0)
        # Green along the texture's own v, which glTF counts down the picture and Blender up it.
        normal = np.stack([x / length, -y / length], axis=-1)
        normal[~covered] = 0.0
        rough = np.array(self.rough_of, dtype=np.float32)[np.clip(of, 0, len(self.rough_of) - 1)]
        rough[covered] += detail.rough
        # The foot of a bolt and the bottom of a seam are out of the light too: what lies under the mean height round it.
        sky = np.clip(self.images["open"][..., 0], 0.0, 1.0)
        sunk = np.maximum(around(height, covered, NOOK) - height, 0.0) / self.size
        sky = sky * np.clip(1.0 - NOOK_SHUT * sunk, 0.12, 1.0)
        self.sky, self.height, self.behind, self.edge = sky[covered], detail.height, detail.behind, 1.0 - np.clip((bend * shading).sum(axis=-1), 0.0, 1.0)[covered]
        surface = np.stack([sky, np.clip(rough, 0.0, 1.0)], axis=-1)
        filled = {}
        for name, picture, times in (("normal", normal, FINER), ("surface", surface, 2 * FINER)):
            small, there = shrink(picture, covered, times)
            if name == "normal":
                # What is all but flat is flat: a plate whose texels waver by one step shows as blocks in the sun's glare.
                small[np.abs(small) < LEVEL] = 0.0
            filled[name] = spread(small, there, blank=(0.0, 0.0) if name == "normal" else (1.0, 0.7))
        print(f"surface: {100 * covered.mean():.0f}% of the picture is used, a texel is {1000 * texel(place, covered, GAP * self.size) * FINER:.1f} mm on the outside")
        sizes = {}
        for (name, picture), at in zip(filled.items(), quality):
            values = picture * 0.5 + 0.5 if name == "normal" else picture
            png = os.path.join(keep or bpy.app.tempdir, f"{os.path.basename(out)}.{name}.png")
            write_png(png, values)
            path = f"{out}.{name}.ktx2"
            pack(png, path, at, name == "normal")
            sizes[name] = os.path.getsize(path)
        print("surface:", ", ".join(f"{name} {size / 1000:.0f} KB" for name, size in sizes.items()))

    def coat(self, colours, paint, keep=None):
        """The model's colours as an image over the same uvs, as large as the normals: each material's own of `colours`
        (linear RGB, by its number), as `paint(skin.Coat)` leaves them, over what `write` worked out."""
        covered = self.images["covered"][..., 0] > 0.5
        of, part = (np.rint(self.images["of"][..., k]).astype(int)[covered] for k in (0, 1))
        base = np.array(colours, dtype=np.float32)[np.clip(of, 0, len(colours) - 1)]
        coat = skin.Coat(base, of, part, self.images["place"][covered], self.images["facing"][covered], self.sky, self.height, self.behind, self.edge)
        paint(coat)
        picture = np.zeros((*covered.shape, 4), dtype=np.float32)
        picture[covered] = np.clip(np.column_stack([coat.colour, coat.alpha]), 0.0, 1.0)
        small, there = shrink(picture, covered, FINER)
        small = spread(small, there, blank=tuple(small[there].mean(axis=0)), rounds=16)
        side = small.shape[0]
        image = bpy.data.images.new("skin", side, side, alpha=bool((coat.alpha < 1.0).any()))
        # The colours beside the alpha, not multiplied by it: they are drawn whatever it says.
        image.alpha_mode = "CHANNEL_PACKED"
        # The picture's bytes are sRGB.
        pixels = small.copy()
        pixels[..., :3] = np.where(small <= 0.0031308, 12.92 * small, 1.055 * np.maximum(small, 1e-6) ** (1 / 2.4) - 0.055)[..., :3]
        image.pixels.foreach_set(pixels.ravel())
        if keep:
            image.filepath_raw, image.file_format = os.path.join(keep, "skin.png"), "PNG"
            image.save()
        image.pack()
        return image


def pack(png, out, quality, normals):
    """`png`'s red and green as an ETC1S KTX2 file with its smaller levels, green in the alpha."""
    kind = ["-normal_map"] if normals else ["-linear"]
    run = subprocess.run(["basisu", "-etc1s", "-quality", str(quality), "-effort", "8", *kind, "-separate_rg_to_color_alpha", "-mipmap", "-file", png, "-output_file", out], capture_output=True, text=True)
    if run.returncode:
        sys.exit(f"basisu failed: {run.stdout}{run.stderr}")


def slope(height, place, covered, axis, gap):
    """How much `height` rises from texel to texel along `axis`, and how far apart they are on the model, metres;
    and the way from one to the other; taken between the texels on either side where both are the same piece, or with the one that is."""
    def shift(a, by):
        return np.roll(a, by, axis=axis)

    before, after = shift(covered, 1), shift(covered, -1)
    # A neighbour further off than `gap` metres is another piece's.
    gap_before = np.linalg.norm(place - shift(place, 1), axis=-1)
    gap_after = np.linalg.norm(shift(place, -1) - place, axis=-1)
    before &= gap_before < gap
    after &= gap_after < gap
    rise = np.where(after, shift(height, -1) - height, 0.0) + np.where(before, height - shift(height, 1), 0.0)
    run = np.where(after, gap_after, 0.0) + np.where(before, gap_before, 0.0)
    way = np.where(after[..., None], shift(place, -1) - place, 0.0) + np.where(before[..., None], place - shift(place, 1), 0.0)
    rise[~covered] = 0.0
    run[~covered] = 0.0
    return rise, run, way


def around(height, covered, reach):
    """The mean height within `reach` texels of each, a square of them, of what is covered."""
    def total(a):
        for axis in (0, 1):
            run = np.cumsum(np.pad(a, [(reach + 1, reach) if k == axis else (0, 0) for k in (0, 1)]), axis=axis, dtype=np.float64)
            ends = [slice(None), slice(None)]
            ends[axis] = slice(2 * reach + 1, None)
            starts = [slice(None), slice(None)]
            starts[axis] = slice(None, -(2 * reach + 1))
            a = run[tuple(ends)] - run[tuple(starts)]
        return a

    there = covered.astype(np.float64)
    return (total(height * there) / np.maximum(total(there), 1.0)).astype(np.float32)


def unit(vectors):
    return vectors / np.maximum(np.linalg.norm(vectors, axis=-1, keepdims=True), 1e-9)


def texel(place, covered, gap):
    """How far apart the texels of the finest pieces are, metres."""
    _, run, _ = slope(np.zeros(covered.shape, dtype=np.float32), place, covered, 1, gap)
    runs = run[covered & (run > 0)] / 2
    return float(np.percentile(runs, 40))


def shrink(picture, covered, times):
    """The picture `times` smaller each way, each texel the average of what is covered in it, and which are."""
    side = picture.shape[0] // times
    blocks = lambda a: a.reshape(side, times, side, times, *a.shape[2:]).sum(axis=(1, 3))
    weight = blocks(covered.astype(np.float32))
    total = blocks(picture * covered[..., None])
    return total / np.maximum(weight, 1.0)[..., None], weight > 0


def spread(picture, there, blank, rounds=8):
    """Carries each piece's edge out over the texels round it, so its smaller levels take in little of the gap
    between, fading to `blank`, which fills the rest: what is plain costs the file next to nothing."""
    picture, there = picture.copy(), there.copy()
    for k in range(rounds):
        total, count = np.zeros_like(picture), np.zeros(there.shape, dtype=np.float32)
        for axis, by in ((0, 1), (0, -1), (1, 1), (1, -1)):
            near = np.roll(there, by, axis=axis)
            total += np.roll(picture, by, axis=axis) * near[..., None]
            count += near
        fresh = ~there & (count > 0)
        fade = 0.0 if k < 2 else 0.35
        picture[fresh] = total[fresh] / count[fresh][:, None] * (1.0 - fade) + np.array(blank) * fade
        there |= fresh
    picture[~there] = blank
    return picture


def write_png(path, values):
    """Two channels (0 to 1, rows from the bottom) as an 8-bit RGB PNG, its blue nought."""
    rows = np.zeros((*values.shape[:2], 3), dtype=np.uint8)
    rows[..., :2] = np.rint(np.clip(values[::-1], 0.0, 1.0) * 255.0)
    height, width = rows.shape[:2]
    lines = np.concatenate([np.zeros((height, 1), dtype=np.uint8), rows.reshape(height, -1)], axis=1).tobytes()

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(lines, 6)) + chunk(b"IEND", b""))
