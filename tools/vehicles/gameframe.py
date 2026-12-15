"""
Models built in the game's own frame, from the shapes the browser's engine makes.

The browser once built the drones, the missile, the towed guns, the boats and the prizes that lie about
in code, from the engine's boxes, cylinders and spheres (`engine/src/scene/shapes.ts`). Their builders
here make the same shapes, segment for segment, so the models look as they did, and export them as
`.glb` files that both clients read.

Everything is given as the browser gave it: in the game's frame (+X right, +Y up, -Z ahead, metres), each
shape placed by a position, a turn (radians about X, then Y, then Z, as the engine's `rotation` turns) and
a scale. A `Node` is a node of the model, named so the game can find it, with its own place under its
parent. Turned into Blender's frame (Z up) on the way in, the glTF exporter turns it back, so a node's
place in the file is the place given here.

Round sides are smooth, as the engine's are, and flat ends and boxes are flat.
"""

import math
import os
import re

import bmesh
import bpy
from mathutils import Matrix, Vector

from common import MATERIALS, bury_covered, material

HERE = os.path.dirname(os.path.abspath(__file__))
MODELS = os.path.normpath(os.path.join(HERE, "../../client/public/models"))

# The game's frame into Blender's: x stays, the game's y is Blender's z and the game's -z is Blender's y.
TO_BLENDER = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))
FROM_BLENDER = TO_BLENDER.inverted()


def consts():
    """The game's constants, by name, as the client's generated copy of `crates/shared` has them: numbers
    and arrays of numbers. A constant built from something this cannot read is left out."""
    path = os.path.normpath(os.path.join(HERE, "../../client/src/sim/consts.generated.ts"))
    found = {}
    with open(path) as source:
        for line in source:
            match = re.match(r"export const (\w+) = (.+)$", line.strip())
            if not match:
                continue
            value = match.group(2).replace(" as const", "").replace("Math.PI", repr(math.pi))
            try:
                found[match.group(1)] = eval(value, {"__builtins__": {}}, found)
            except Exception:
                pass
    return found


def srgb(hex_colour):
    """The engine's colour of an sRGB hex: each channel made linear, as `Color.setHex` does."""

    def linear(byte):
        c = byte / 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

    return tuple(linear((hex_colour >> shift) & 255) for shift in (16, 8, 0))


def colour(name, hex_colour):
    """A material named `name` in the engine's colour of `hex_colour`."""
    return material(name, srgb(hex_colour))


def turn(x=0.0, y=0.0, z=0.0):
    """The engine's turn of Euler angles (x, y, z), radians: about X, then Y, then Z, in the parent's frame."""
    return Matrix.Rotation(x, 4, "X") @ Matrix.Rotation(y, 4, "Y") @ Matrix.Rotation(z, 4, "Z")


def place(at=(0.0, 0.0, 0.0), turned=(0.0, 0.0, 0.0), scale=1.0, quaternion=None):
    """A place in the game's frame: moved to `at`, turned by `turned` (or `quaternion`), and scaled by `scale`
    (a number, or one along each axis)."""
    s = (scale,) * 3 if isinstance(scale, (int, float)) else scale
    rotation = quaternion.to_matrix().to_4x4() if quaternion is not None else turn(*turned)
    return Matrix.Translation(at) @ rotation @ Matrix.Diagonal((*s, 1.0))


def facing(along):
    """The quaternion that turns +Y onto `along`, as `Quaternion.setFromUnitVectors` does."""
    return Vector((0, 1, 0)).rotation_difference(Vector(along).normalized())


class Node:
    """A node of a model, named, with its place under its parent and the shapes it draws, in the game's frame."""

    def __init__(self, name, parent=None, at=(0.0, 0.0, 0.0), turned=(0.0, 0.0, 0.0), scale=1.0):
        self.name = name
        self.parent = parent
        self.matrix = place(at, turned, scale)
        self.bm = bmesh.new()
        self.children = []
        self.obj = None
        if parent is not None:
            parent.children.append(self)

    def _faces(self, rings, mat, smooth):
        """Faces between consecutive rings of vertices (closed loops), smooth or flat, a ring that has shrunk
        to a point making triangles. Returns them, to be turned out."""
        made = []
        for a, b in zip(rings, rings[1:]):
            n = len(a)
            for i in range(n):
                j = (i + 1) % n
                quad = [a[i], a[j], b[j], b[i]]
                corners = [v for k, v in enumerate(quad) if v not in quad[:k]]
                if len(corners) < 3:
                    continue
                face = self.bm.faces.new(corners)
                face.material_index = mat
                face.smooth = smooth
                made.append(face)
        return made

    @staticmethod
    def _outward(faces, centre):
        """Turns each of `faces` to face away from `centre`: the shapes are convex about it."""
        for face in faces:
            face.normal_update()
            if face.normal.dot(face.calc_center_median() - centre) < 0:
                face.normal_flip()

    def _cap(self, ring, mat, outward):
        """A flat face across a closed ring, wound to face along `outward`, its rim a sharp edge."""
        face = self.bm.faces.new(ring)
        face.normal_update()
        if face.normal.dot(outward) < 0:
            face.normal_flip()
        face.material_index = mat
        face.smooth = False
        for edge in face.edges:
            edge.smooth = False

    def box(self, size, mat, at=(0.0, 0.0, 0.0), turned=(0.0, 0.0, 0.0), scale=1.0, shift=(0.0, 0.0, 0.0), quaternion=None):
        """The engine's `boxGeometry(width, height, depth)` centred on `shift` (a `translate` of the geometry),
        then placed."""
        m = place(at, turned, scale, quaternion) @ Matrix.Translation(shift) @ Matrix.Diagonal((*size, 1.0))
        verts = bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"]
        faces = list({f for v in verts for f in v.link_faces})
        for face in faces:
            face.material_index = mat
            face.smooth = False
        self._outward(faces, m @ Vector((0, 0, 0)))

    def cylinder(self, top, bottom, height, segments, mat, at=(0.0, 0.0, 0.0), turned=(0.0, 0.0, 0.0), scale=1.0, shape=None, quaternion=None):
        """The engine's `cylinderGeometry(radiusTop, radiusBottom, height, segments)`: along Y, a ring's first
        point towards +Z, its sides smooth and its ends flat (an end of no radius a point). `shape` is a matrix
        applied to the geometry first (its `rotateX`, `translate` and the like), then it is placed."""
        m = place(at, turned, scale, quaternion) @ (shape or Matrix.Identity(4))
        rings = []
        for y, r in ((height / 2, top), (-height / 2, bottom)):
            if r <= 0:
                rings.append([self.bm.verts.new(m @ Vector((0, y, 0)))] * segments)
                continue
            rings.append([self.bm.verts.new(m @ Vector((r * math.sin(2 * math.pi * i / segments), y, r * math.cos(2 * math.pi * i / segments)))) for i in range(segments)])
        middle = m @ Vector((0, 0, 0))
        self._outward(self._faces(rings, mat, True), middle)
        for ring, r in zip(rings, (top, bottom)):
            if r > 0:
                self._cap(ring, mat, sum((v.co for v in ring), Vector()) / len(ring) - middle)

    def sphere(self, radius, across, down, mat, at=(0.0, 0.0, 0.0), turned=(0.0, 0.0, 0.0), scale=1.0, shape=None, smooth=True):
        """The engine's `sphereGeometry(radius, widthSegments, heightSegments)`, smooth, placed."""
        m = place(at, turned, scale) @ (shape or Matrix.Identity(4))
        top = self.bm.verts.new(m @ Vector((0, radius, 0)))
        bottom = self.bm.verts.new(m @ Vector((0, -radius, 0)))
        rings = [[top] * across]
        for iy in range(1, down):
            phi = math.pi * iy / down
            rings.append([self.bm.verts.new(m @ Vector((-math.cos(t) * math.sin(phi) * radius, math.cos(phi) * radius, math.sin(t) * math.sin(phi) * radius))) for t in (2 * math.pi * ix / across for ix in range(across))])
        rings.append([bottom] * across)
        self._outward(self._faces(rings, mat, smooth), m @ Vector((0, 0, 0)))

    def polygon(self, points, mat, outward=None, smooth=False):
        """A face through `points` (game frame, in this node's own frame), turned to face along `outward` if
        given, else wound as given."""
        verts = [self.bm.verts.new(p) for p in points]
        face = self.bm.faces.new(verts)
        if outward is not None:
            face.normal_update()
            if face.normal.dot(Vector(outward)) < 0:
                face.normal_flip()
        face.material_index = mat
        face.smooth = smooth
        return face

    def loft(self, rings, mat_of, smooth=True):
        """A skin through `rings` of points (closed loops, each of as many points), strip `k` between point
        `k` and the next in material `mat_of(k)`, each face turned away from the middle of its two rings."""
        verts = [[self.bm.verts.new(p) for p in ring] for ring in rings]
        for a, b in zip(verts, verts[1:]):
            centre = sum((v.co for v in a + b), Vector()) / (len(a) + len(b))
            n = len(a)
            faces = []
            for i in range(n):
                j = (i + 1) % n
                quad = [a[i], a[j], b[j], b[i]]
                if len({tuple(round(c, 7) for c in v.co) for v in quad}) < 3:
                    continue
                face = self.bm.faces.new(quad)
                face.material_index = mat_of(i)
                face.smooth = smooth
                faces.append(face)
            self._outward(faces, centre)
        return verts

    def build(self):
        """Makes this node and everything under it into Blender objects, parented as given."""
        if self.bm.faces:
            bury_covered(self.bm)
            self.bm.transform(TO_BLENDER)
            mesh = bpy.data.meshes.new(self.name)
            self.bm.to_mesh(mesh)
            for m in MATERIALS:
                mesh.materials.append(m)
            obj = bpy.data.objects.new(self.name, mesh)
        else:
            obj = bpy.data.objects.new(self.name, None)
            obj.empty_display_size = 0.1
        self.bm.free()
        bpy.context.scene.collection.objects.link(obj)
        if self.parent is not None:
            obj.parent = self.parent.obj
        obj.matrix_basis = TO_BLENDER @ self.matrix @ FROM_BLENDER
        self.obj = obj
        for child in self.children:
            child.build()
        return obj

    def triangles(self):
        """How many triangles this node and those under it draw, once built."""
        own = sum(len(p.vertices) - 2 for p in self.obj.data.polygons) if self.obj.type == "MESH" else 0
        return own + sum(child.triangles() for child in self.children)


def export(roots, out):
    """Builds the nodes under each of `roots` and writes them to `out`, a `.glb`, saying how many triangles it holds."""
    for root in roots:
        root.build()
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
        export_attributes=False,
    )
    valid = bpy.ops.export_scene.gltf.get_rna_type().properties.keys()
    bpy.ops.export_scene.gltf(**{k: v for k, v in kwargs.items() if k in valid})
    print("tris:", sum(root.triangles() for root in roots), "wrote", out)


def fresh():
    """An empty scene with no materials, for the next model."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    MATERIALS[:] = []
