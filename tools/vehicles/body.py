"""
A vehicle's hollow body drawn from flat walls, with its details as sheets just off them: what the builders of
the Bv 206 and the RG-32 share. Heights are given above the ground, as they are measured off a picture.
"""

import bmesh
from mathutils import Vector

from common import Part, convex
from surface import rounded


class Body(Part):
    """One car's body or a door of it, drawn in the whole vehicle's frame with heights above the ground,
    whatever its `origin`, in that frame. `middle` is how far forward the middle of the car it is of is.
    The builder says how far the ground is below the vehicle's origin (`ride`), and which of its materials are
    the rubber's (`rubber_mat`) and the panes' (`glass_mat`)."""

    ride = 0.0
    rubber_mat = 0
    glass_mat = 0

    def __init__(self, name, middle, origin=(0.0, 0.0, 0.0), parent=None):
        self.origin = Vector(origin)
        super().__init__(name, self.origin - (parent.origin if parent else Vector()), None)
        self.on, self.middle, self.sheets = parent, middle, []

    def build(self):
        self.parent = self.on.obj if self.on else None
        self.obj = super().build()
        # What is flat, one face each, seen from outside: drawn both ways round the panes would tint twice.
        bm = bmesh.new()
        bm.from_mesh(self.obj.data)
        for corners, mat in self.sheets:
            bm.faces.new([bm.verts.new(c) for c in corners]).material_index = mat
        bmesh.ops.remove_doubles(bm, verts=[v for v in bm.verts if v.is_boundary], dist=1e-4)
        bm.to_mesh(self.obj.data)
        bm.free()
        return self.obj

    @classmethod
    def placed(cls, points):
        """`points` given as (x, y, height above the ground), in the vehicle's frame."""
        return [Vector((x, y, h - cls.ride)) for x, y, h in points]

    def at(self, x, y, h):
        return Vector((x, y, h - self.ride)) - self.origin

    def solid(self, points, mat):
        """The convex solid round `points` (x, y, height)."""
        convex(self, [self.at(*p) for p in points], mat)

    def block(self, x, y, h, mat):
        """An upright box, each of `x`, `y` and `h` its (from, to)."""
        self.solid([(a, b, c) for a in x for b in y for c in h], mat)

    def rod(self, a, b, width, mat):
        self.bar(self.at(*a), self.at(*b), width, width, mat)

    def disc(self, centre, radius, depth, mat, axis="Y", segments=12, smooth=True):
        self.cylinder(self.at(*centre), radius, depth, mat, axis=axis, segments=segments, smooth=smooth)

    def slab(self, face, outline, inner, outer):
        """The corners, in the vehicle's frame, of a flat piece from `inner` to `outer` metres out from
        `face`, a function from (across, height) to a point on a flat side of the body; `outline` is its
        corners on it."""
        corners = self.placed([face(u, h) for u, h in outline])
        normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalized()
        # Away from the car's middle, which every face looks away from.
        if normal.dot(corners[0] - self.placed([(0.0, self.middle, 1.5)])[0]) < 0:
            normal.negate()
        return [c + normal * d for d in (inner, outer) for c in corners]

    def panel(self, face, outline, out, mat):
        """A flat piece standing `out` proud of `face`."""
        convex(self, [c - self.origin for c in self.slab(face, outline, -0.01, out)], mat)

    def sheet(self, face, outline, out, mat):
        """A flat face `out` off `face`, seen from outside alone."""
        corners = [c - self.origin for c in self.slab(face, outline, 0.0, out)]
        count = len(corners) // 2
        flat, normal = corners[count:], corners[count] - corners[0]
        if (flat[1] - flat[0]).cross(flat[2] - flat[1]).dot(normal) < 0:
            flat.reverse()
        self.sheets.append((flat, mat))

    def band(self, face, outer, inner, mat=None, out=0.004, closed=True):
        """A flat strip between two outlines, corner for corner: the rubber round a door or a window. Not `closed`,
        it ends at their first and last corners."""
        mat = self.rubber_mat if mat is None else mat
        for i in range(0 if closed else 1, len(outer)):
            self.sheet(face, [outer[i - 1], outer[i], inner[i], inner[i - 1]], out, mat)

    def bent_band(self, face, bend, box, radius, width):
        """The rubber round a door in a wall that bends at the height `bend`, in a piece either side of the bend."""
        for keep in (lambda h: h < bend, lambda h: h >= bend):
            halves = []
            for by in (0.0, width):
                points = rounded(*box, radius, by)
                kept = [p for p in points if keep(p[1])]
                ends = [(p[0], bend + (1e-4 if keep(bend) else 0.0)) for p in (kept[0], kept[-1])]
                halves.append([ends[0], *kept, ends[1]])
            self.band(face, *halves, closed=False)

    def window(self, face, box, radius=0.07, rubber=0.034):
        """The rubber and the glass of a window over the bounds `box`, on this part; the outline of the opening."""
        outer, inner = rounded(*box, radius), rounded(*box, radius, rubber)
        self.band(face, outer, inner, out=0.008)
        self.sheet(face, inner, 0.002, self.glass_mat)
        return inner


def cut(u0, u1, h0, h1, low=0.0, high=0.0):
    """A rectangle's corners, those at the bottom cut off by `low` metres and those at the top by `high`."""
    corners = [(u0 + low, h0), (u1 - low, h0), (u1, h0 + low), (u1, h1 - high), (u1 - high, h1), (u0 + high, h1), (u0, h1 - high), (u0, h0 + low)]
    return list(dict.fromkeys(corners))


def section(half, front, back, corner, h):
    """A level cut through a body at height `h`, its four corners rounded off in two steps over `corner` metres."""
    points = []
    for sx in (-1, 1):
        for y, inward in ((front, -1), (back, 1)):
            for a, b in ((corner, 0.0), (0.3 * corner, 0.3 * corner), (0.0, corner)):
                points.append((sx * (half - a), y + inward * b, h))
    return points


def between(a, b, h0, h1, h):
    return a + (b - a) * (h - h0) / (h1 - h0)
