"""
Builds the Titan (a giant robot about fifty metres high) and exports it to client/public/models/titan.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_titan.py -- \
        [--out client/public/models/titan.glb] [--plain] [--keep DIR]

Everything is procedural, after a drawing of it from the front, the side and the rear: a blue and off-white
machine over a gunmetal frame, a round light in the middle of a wedge of a chest between two framed intakes,
a missile pod over each shoulder that runs down the back into a thruster, a six-barrelled gun beside the right
forearm, and pods with thrusters of their own on its calves. What is finer than its big shapes, its panels'
gaps, bolts, louvres and lettering, its worn paint and its rounded edges, is baked into three pictures
(`surface.py`): its colours, inside the .glb, and titan.normal.ktx2 and titan.surface.ktx2 beside it. That takes
some minutes; `--plain` leaves it out, for looking at the shapes, and `--keep` leaves the pictures as PNGs.

Conventions
  * Blender: Z up, the chest faces +Y, the Titan's right hand side is +X. The glTF exporter turns that
    into Y up, chest along -Z, which is the game's vehicle frame (body axes +X right, +Y up, -Z forward).
  * Origin is the centre of the hull collider, its torso (a 12 x 16 x 8 m box, TITAN_HALF_EXTENTS).
  * Nodes the game looks up by name. None is the child of another limb: the game places each by IK.
      `torso`               chest, waist, belt and the pods on its back, fixed to the hull
      `missile_1`..`12`     the missiles' noses in the pods' faces, in the order they are fired (TITAN_TUBE_AT)
      `head`                the helmet, origin at the neck it turns on (TITAN_HEAD_PIVOT)
      `shoulder_L/R`        the armour over the shoulder, origin at the joint (TITAN_SHOULDER), which turns part
                            of the way the upper arm does
      `upper_L/R`           upper arm, origin at the shoulder (TITAN_SHOULDER), hanging down UPPER metres
      `fore_L/R`            forearm, origin at the elbow, hanging down FORE metres to the fist's middle
      `fist_L/R`            the hand's block, origin at its middle (a ball of TITAN_FIST_RADIUS in the physics)
      `open_L/R`            child of the fist: its fingers held out
      `closed_L/R`          child of the fist: its fingers curled in; the game shows one of the two
      `gun_R`               child of the right fist: the rotary cannon's housing, GUN_OUT metres outside the
                            forearm's line, with its drum and its belt
      `barrels_R`           child of the right fist: the cannon's six barrels, origin on the gun's own line, out
                            to GUN metres past the fist's middle (TITAN_GUN_LENGTH); the game turns them
                            about that line (their Z here), a sixth of a turn a round
      `thigh_L/R`           origin at the hip (TITAN_HIP), hanging THIGH metres
      `shin_L/R`            origin at the knee, hanging SHIN metres to the ankle
      `foot_L/R`            origin at the ankle; its sole is ANKLE below
    Every limb hangs straight down in the rest pose, and the right one is the left one's mirror image.
  * Materials: `armour` is drawn from the baked pictures; `lamp` (the chest's light), `visor` and `ember` (the
    thrusters' insides) are unlit.
"""

import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector, geometry

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
import skin
import surface
from common import MATERIALS, arg, argv, convex, export, material

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/titan.glb")))

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with TITAN_* in crates/shared/src/vehicles/titan.rs, which
# client_core::titan bends the limbs by.
# --------------------------------------------------------------------------------------------------
GROUND = -33.2  # TITAN_RIDE_HEIGHT below the hull's middle
SHOULDER = Vector((10.0, -0.5, 8.4))  # game TITAN_SHOULDER [10.0, 8.4, 0.5]
NECK = Vector((0.0, 2.0, 10.9))  # game TITAN_HEAD_PIVOT [0.0, 10.9, -2.0]
HIP = Vector((4.0, 1.5, -4.6))  # game TITAN_HIP [4.0, -4.6, -1.5]
UPPER, FORE = 11.5, 11.5  # shoulder to elbow, elbow to the fist's middle: TITAN_REACH in all
THIGH, SHIN = 12.0, 14.2  # longer than it stands high, so that it stands with its knees a little bent
ANKLE = 4.0  # the ankle over the sole
GUN_OUT = 3.9  # the gun's line outside the forearm's: TITAN_GUN_OUT
GUN = 8.0  # from abreast of the right fist's middle to the gun's muzzles: TITAN_GUN_LENGTH
BARRELS, BARREL_OFFSET = 6, 1.05  # TITAN_GUN_BARRELS, TITAN_GUN_BARREL_OFFSET: round the gun's line
# The missiles' noses in the right pod's face, from the top, the outer of each pair first: TITAN_TUBE_AT's x, -z
# and y. The left pod has their mirror images, and the pods take turns, the left one first.
TUBES = [(5.65, -3.25, 15.5), (4.6, -3.25, 15.5), (5.55, -2.9, 14.45), (4.45, -2.9, 14.45), (5.45, -2.55, 13.4), (4.3, -2.55, 13.4)]
TUBE_PITCH = 0.32  # TITAN_TUBE_PITCH: how far up they point, radians

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

# Each material's name, its colour (linear RGB) and how rough it is, 0 a mirror and 1 chalk. The last three are unlit.
FINISHES = [
    ("blue", (0.118, 0.205, 0.36), 0.5),
    ("white", (0.72, 0.7, 0.61), 0.55),
    ("yellow", (0.68, 0.36, 0.06), 0.5),
    ("grey", (0.24, 0.235, 0.215), 0.5),
    ("metal", (0.085, 0.086, 0.082), 0.42),
    ("dark", (0.022, 0.022, 0.024), 0.7),
    ("chrome", (0.5, 0.52, 0.55), 0.2),
    ("copper", (0.24, 0.13, 0.075), 0.4),
    ("red", (0.45, 0.03, 0.022), 0.35),
    ("lamp", (0.3, 0.75, 1.0), 1.0),
    ("visor", (0.78, 0.97, 1.0), 1.0),
    ("ember", (1.0, 0.27, 0.05), 1.0),
]
MATERIALS[:] = [material(name, colour) for name, colour, _ in FINISHES]
BLUE, WHITE, YELLOW, GREY, METAL, DARK, CHROME, COPPER, RED, LAMP, VISOR, EMBER = range(12)
UNLIT = {LAMP, VISOR, EMBER}


def both(points):
    """`points`, each given for +X, with their mirror images in -X."""
    return [(sx * x, y, z) for x, y, z in points for sx in (-1, 1)]


def drawn_in(points, normal, by):
    """The flat convex outline `points`, which looks along `normal`, with every side drawn in by `by` metres."""
    middle = sum(points, Vector()) / len(points)
    out = []
    for k, p in enumerate(points):
        sides = []
        for a, b in ((points[k - 1], p), (p, points[(k + 1) % len(points)])):
            inward = normal.cross(b - a).normalized()
            sides.append(inward if inward.dot(middle - a) > 0 else -inward)
        half = (sides[0] + sides[1]).normalized()
        out.append(p + half * (by / max(half.dot(sides[0]), 0.3)))
    return out


class Part(common.Part):
    def hull(self, points, mat, side=1):
        """The angular solid with these corners. `side` of -1 mirrors it to the left hand side."""
        convex(self, [(side * x, y, z) for x, y, z in points], mat)

    def slab(self, outline, y0, y1, cut, mat):
        """A plate that faces ahead and behind, from `y0` to `y1`, with the flat outline `outline` (x, z), its edges
        before and behind cut back by `cut` metres."""
        ahead = Vector((0.0, 1.0, 0.0))
        points = [Vector((x, 0.0, z)) for x, z in outline]
        small = drawn_in(points, ahead, cut)
        self.hull([(p.x, y, p.z) for loop, ys in ((points, (y0 + cut, y1 - cut)), (small, (y0, y1))) for p in loop for y in ys], mat)

    def rod(self, a, b, radius, mat, radius2=None, segments=12, smooth=True):
        """A round bar from `a` to `b`, or a cone between two radii."""
        a, b = Vector(a), Vector(b)
        turn = (b - a).to_track_quat("Z", "Y").to_matrix().to_4x4()
        made = bmesh.ops.create_cone(self.bm, cap_ends=True, cap_tris=False, segments=segments, radius1=radius, radius2=radius if radius2 is None else radius2, depth=(b - a).length, matrix=Matrix.Translation((a + b) / 2) @ turn)["verts"]
        self._tag(made, mat)
        for face in {f for v in made for f in v.link_faces}:
            face.smooth = smooth and len(face.verts) == 4

    def drum(self, centre, axis, profile, segments=16):
        """A round body about the line through `centre` along `axis`: `profile` is its outline as (along, radius,
        material) points, each naming the material of the band from it to the next, closed by flat ends."""
        turn = Vector(axis).to_track_quat("Z", "X").to_matrix()
        rings = []
        for along, radius, _ in profile:
            rings.append([self.bm.verts.new(Vector(centre) + turn @ Vector((radius * math.cos(2 * math.pi * (k + 0.5) / segments), radius * math.sin(2 * math.pi * (k + 0.5) / segments), along))) for k in range(segments)])
        for ring, (_, _, mat) in ((rings[0], profile[0]), (rings[-1], profile[-1])):
            self.bm.faces.new(ring).material_index = mat
        for (a, b), (_, _, mat) in zip(zip(rings, rings[1:]), profile):
            for k in range(segments):
                face = self.bm.faces.new((a[k], a[(k + 1) % segments], b[(k + 1) % segments], b[k]))
                face.material_index, face.smooth = mat, True
        for before, ring, after, a, b, c in zip(rings, rings[1:], rings[2:], profile, profile[1:], profile[2:]):
            bend = math.atan2(b[1] - a[1], b[0] - a[0]) - math.atan2(c[1] - b[1], c[0] - b[0])
            if abs(math.remainder(bend, 2 * math.pi)) > math.radians(35):
                for k in range(segments):
                    self.bm.edges.get((ring[k], ring[(k + 1) % segments])).smooth = False
        for ring in (rings[0], rings[-1]):
            for k in range(segments):
                self.bm.edges.get((ring[k], ring[(k + 1) % segments])).smooth = False

    def frame(self, outline, normal, width, high, floor, mat, floor_mat, bevel=0.12):
        """A raised rim round the flat convex `outline`, `width` metres wide and `high` over it, its edges cut back by
        `bevel`, round a floor `floor` metres over the outline."""
        points = [Vector(p) for p in outline]
        normal = Vector(normal).normalized()
        inside = lambda by, up: [self.bm.verts.new(p + normal * up) for p in drawn_in(points, normal, by)]
        loops = [inside(0.0, 0.0), inside(bevel, high), inside(width, high), inside(width + 0.4 * bevel, floor)]
        for a, b in zip(loops, loops[1:]):
            for k in range(len(points)):
                j = (k + 1) % len(points)
                self.bm.faces.new((a[k], a[j], b[j], b[k])).material_index = mat
        self.bm.faces.new(loops[-1]).material_index = floor_mat

    def nozzle(self, root, mouth, r0, r1, segments=16):
        """A thruster's bell from `root` out to its open `mouth`, glowing at the bottom."""
        root, mouth = Vector(root), Vector(mouth)
        out = (mouth - root).normalized()
        long = (mouth - root).length
        turn = out.to_track_quat("Z", "X").to_matrix()

        def ring(along, radius):
            return [self.bm.verts.new(root + turn @ Vector((radius * math.cos(2 * math.pi * k / segments), radius * math.sin(2 * math.pi * k / segments), along))) for k in range(segments)]

        rings = [ring(0.0, r0), ring(0.55 * long, r1), ring(long, r1), ring(long, 0.84 * r1), ring(0.4 * long, 0.55 * r1)]
        for a, b, mat, crisp in zip(rings, rings[1:], (METAL, METAL, METAL, DARK), (False, False, True, False)):
            for k in range(segments):
                j = (k + 1) % segments
                face = self.bm.faces.new((a[k], a[j], b[j], b[k]))
                face.material_index, face.smooth = mat, not crisp
        for a in rings[1:4]:
            for k in range(segments):
                self.bm.edges.get((a[k], a[(k + 1) % segments])).smooth = False
        self.bm.faces.new(rings[-1]).material_index = EMBER


def mirrored(obj, name, location, parent=None):
    """`obj`'s mirror image across x as an object of its own."""
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bm.transform(Matrix.Diagonal((-1.0, 1.0, 1.0, 1.0)))
    bmesh.ops.reverse_faces(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for m in MATERIALS:
        mesh.materials.append(m)
    copy = bpy.data.objects.new(name, mesh)
    copy.location = location
    scene.collection.objects.link(copy)
    copy.parent = parent
    return copy


LEFT = Vector((-1.0, 1.0, 1.0))


def shown(obj):
    """`obj` without what of it nobody can see."""
    bpy.context.view_layer.update()
    surface.drop_unseen(obj, [obj], set())
    return obj


def pair(name, at, draw, parents=(None, None)):
    """The left and the right `name`, jointed at `at` and its mirror image. `draw` puts the right one's shapes, in
    its own frame, in the part it is given."""
    part = Part(f"{name}_R", location=at, parent=parents[1])
    draw(part)
    right = shown(part.build())
    return [mirrored(right, f"{name}_L", Vector(at) * LEFT, parents[0]), right]


# --------------------------------------------------------------------------------------------------
# Torso
# --------------------------------------------------------------------------------------------------
torso = Part("torso")

# The chest: a wedge whose top slopes down to the front, its front leaning back under it, with the shoulders'
# joints in its sides.
torso.hull(
    both([
        (3.0, 1.0, 10.9), (6.5, 1.2, 10.5), (6.5, -4.0, 10.5), (2.4, -4.4, 11.4),
        (6.85, 2.6, 9.7), (6.85, -4.0, 9.7), (6.6, 5.3, 8.6), (2.2, 8.0, 7.6), (0.5, 8.0, 7.6),
        (6.75, 4.3, 6.0), (6.75, -4.0, 6.0), (2.5, 6.3, 4.4), (5.6, -4.2, 4.6), (0.5, 6.2, 4.4),
    ]),
    BLUE,
)
# The skirt under it, in to the waist.
for side in (-1, 1):
    torso.hull([(6.95, 4.2, 6.0), (6.95, -3.6, 6.0), (6.95, 4.0, 4.9), (6.95, -3.4, 4.9), (2.9, 6.5, 4.4), (4.6, 4.7, 2.4), (4.6, -3.0, 2.4), (3.0, 5.4, 3.4), (2.6, 4.0, 6.0), (2.6, -3.4, 6.0), (3.2, 3.4, 2.6), (3.2, -2.8, 2.6)], BLUE, side)
    # The intake: its face looks ahead, outwards and a little down.
    face = [Vector((side * x, y, z)) for x, y, z in ((2.3, 8.3, 7.1), (6.35, 5.55, 8.15), (6.5, 5.1, 7.6), (6.5, 4.55, 6.1), (3.0, 6.55, 4.35), (2.25, 7.35, 5.15))]
    normal = (face[1] - face[0]).cross(face[3] - face[0]).normalized()
    normal = normal if normal.y > 0 else -normal
    middle = sum(face, Vector()) / len(face)
    face = [p - normal * (p - middle).dot(normal) for p in face]  # into one plane
    torso.frame(face, normal, 0.42, 0.75, 0.08, YELLOW, DARK, bevel=0.2)
    along = (face[1] - face[0]).normalized()
    down = normal.cross(along) if normal.cross(along).z < 0 else -normal.cross(along)
    for k in range(3):
        # Its slats, leaning in.
        a, b = middle + down * (-0.72 + 0.78 * k) - along * 1.62, middle + down * (-0.72 + 0.78 * k) + along * 1.62
        lean = normal * 0.42 + down * 0.4
        torso.hull([tuple(p) for q in (a, b) for p in (q + normal * 0.08, q + normal * 0.08 + down * 0.16, q + lean, q + lean + down * 0.12)], GREY)

# The breastbone, from the collar out to the lip over the light, and the light's housing.
torso.hull(both([(1.45, 6.5, 10.35), (2.55, 5.9, 9.7), (2.6, 3.4, 9.9), (1.4, 9.55, 7.95), (2.3, 8.75, 7.6), (1.35, 9.25, 7.75), (2.2, 8.1, 7.2), (1.4, 6.0, 7.4)]), BLUE)
torso.hull(both([(1.3, 6.9, 10.75), (1.7, 6.3, 10.9), (1.0, 7.9, 9.55), (1.0, 7.2, 9.4), (1.7, 5.0, 10.6)]), GREY)
LIGHT = Vector((0.0, 9.0, 6.1))
AHEAD = Vector((0.0, 0.953, -0.303))  # the way the light faces
LIGHT_UP = Vector((0.0, 0.303, 0.953))


def facing_light(radius, k, count, out=0.0, turn=0.5):
    a = 2 * math.pi * (k + turn) / count
    return LIGHT + Vector((radius * math.cos(a), 0, 0)) + LIGHT_UP * radius * math.sin(a) + AHEAD * out


torso.hull([tuple(facing_light(2.25, k, 8, -0.5)) for k in range(8)] + [tuple(facing_light(2.45, k, 8, -3.2)) for k in range(8)], BLUE)
torso.frame([facing_light(2.25, k, 8, -0.5) for k in range(8)], AHEAD, 0.42, 0.62, 0.2, BLUE, DARK, bevel=0.16)
torso.drum(LIGHT, AHEAD, [(-0.35, 1.72, METAL), (0.0, 1.68, METAL), (0.0, 1.5, METAL), (-0.12, 1.44, METAL)], segments=24)
for k in range(12):
    # A ring of panes round its bright middle.
    torso.bm.faces.new([torso.bm.verts.new(facing_light(r, k + e, 12, -0.08, turn=0.0)) for r, e in ((1.36, 0.08), (1.36, 0.5), (1.36, 0.92), (0.88, 0.9), (0.88, 0.1))]).material_index = LAMP
torso.bm.faces.new([torso.bm.verts.new(facing_light(0.76, k, 16, -0.02)) for k in range(16)]).material_index = VISOR

# The belly plate under the light.
torso.hull(both([(1.45, 8.45, 4.35), (2.3, 7.7, 4.75), (1.0, 7.15, 2.55), (1.75, 6.6, 2.8), (1.5, 5.0, 4.8), (1.0, 5.0, 2.7)]), BLUE)
for side in (-1, 1):
    # The blocks either side of it, each with a red light.
    torso.hull([(1.6, 7.2, 4.4), (3.7, 5.7, 4.3), (3.6, 5.2, 2.7), (2.6, 5.9, 1.95), (1.5, 6.6, 2.7), (3.2, 3.6, 4.2), (2.6, 3.8, 2.2)], GREY, side)
    a, b = Vector((side * 2.05, 6.98, 3.75)), Vector((side * 2.75, 6.24, 2.95))
    torso.rod(a, b, 0.14, EMBER, segments=6, smooth=False)

# The waist: a dark core behind plates that fold over one another, before and behind.
torso.hull(both([(4.2, 3.8, 3.2), (4.2, -2.8, 3.2), (2.9, 5.0, 3.2), (2.9, -3.4, 3.2), (3.3, 3.6, -2.2), (3.3, -2.4, -2.2), (2.2, 5.0, -2.2), (2.2, -3.0, -2.2)]), DARK)
def rib(y, top, wing, way):
    """One of the waist's plates: a flat middle, its foot standing out over the next, between wings swept back and up."""
    at = lambda x, back, z: (x, y - way * back, z)
    torso.hull(both([at(0.95, 0.35, top), at(1.0, 0.0, top - 1.2), at(0.7, 0.05, top - 1.5), at(0.95, 1.6, top), at(0.7, 1.6, top - 1.5)]), GREY)
    for side in (-1, 1):
        torso.hull([at(0.95, 0.35, top), at(1.0, 0.0, top - 1.2), at(0.7, 0.05, top - 1.5), at(wing, 1.35, top + 0.85), at(wing + 0.1, 1.05, top - 0.15), at(wing - 0.3, 1.1, top - 0.5), at(0.8, 1.6, top), at(0.8, 1.6, top - 1.4), at(wing - 0.2, 2.2, top + 0.7), at(wing - 0.3, 2.0, top - 0.4)], GREY, side)


for k in range(4):
    rib(6.95 - 0.1 * k, 2.8 - 1.22 * k, 3.0 - 0.32 * k, 1)
    rib(-4.2 + 0.02 * k, 3.0 - 1.27 * k, 2.6 - 0.22 * k, -1)
for side in (-1, 1):
    # The flanks' plates, and the rams that hold the chest up.
    torso.hull([(4.5, 3.0, 2.5), (4.5, -2.0, 2.5), (3.9, 2.8, 0.8), (3.9, -1.9, 0.8), (3.6, 3.4, 2.5), (3.4, 3.0, 0.9), (3.4, -2.2, 0.9), (3.6, -2.4, 2.5)], GREY, side)
    torso.hull([(4.1, 2.4, 0.7), (4.1, -1.6, 0.7), (3.8, 2.3, -1.2), (3.8, -1.5, -1.2), (3.2, 2.9, 0.7), (3.2, -2.0, 0.7), (3.1, 2.6, -1.2), (3.1, -1.8, -1.2)], METAL, side)
    for root, foot, size in (((3.75, 5.1, 2.9), (2.55, 5.55, -1.7), 0.34), ((4.35, 4.0, 2.9), (3.3, 4.5, -1.3), 0.3), ((3.3, -3.6, 3.2), (2.5, -3.9, -1.7), 0.34)):
        root, foot = Vector((side * root[0], *root[1:])), Vector((side * foot[0], *foot[1:]))
        torso.rod(root, root.lerp(foot, 0.5), size, COPPER, segments=10)
        torso.rod(root.lerp(foot, 0.46), foot, 0.62 * size, CHROME, segments=10)

# The belt: a bar from the codpiece round each hip to the back.
for side in (-1, 1):
    ahead = [(1.7, 7.35, -2.0), (2.4, 7.3, -3.45), (2.2, 6.2, -2.1), (2.5, 6.2, -3.5), (5.35, 3.0, 0.45), (5.75, 3.1, -0.85), (4.6, 2.5, 0.35), (4.9, 2.5, -1.0)]
    behind = [(5.35, -1.4, 0.45), (5.75, -1.5, -0.85), (4.6, -0.9, 0.35), (4.9, -0.9, -1.0)]
    torso.hull(ahead, BLUE, side)
    torso.hull(ahead[4:] + behind, BLUE, side)
    torso.hull(behind + [(1.7, -4.75, -2.0), (2.4, -4.7, -3.45), (2.0, -3.6, -2.1), (2.4, -3.6, -3.5)], BLUE, side)
# The pelvis between them, down to the codpiece's foot, with a grey plate over it before and behind.
torso.hull(both([(1.4, 7.3, -2.3), (2.45, 6.8, -3.0), (2.5, 6.9, -3.9), (1.25, 7.75, -3.7), (1.1, 6.7, -7.0), (0.85, 5.6, -8.15), (1.5, 1.5, -2.2), (2.2, 1.5, -5.6), (0.85, 1.5, -8.15)]), BLUE)
torso.hull(both([(1.4, -4.6, -2.3), (2.45, -4.2, -3.0), (2.5, -4.3, -4.1), (1.25, -5.0, -3.9), (1.0, -3.9, -7.0), (0.85, -2.8, -8.15), (1.5, 1.5, -2.2), (2.2, 1.5, -5.6), (0.85, 1.5, -8.15)]), BLUE)
torso.hull(both([(0.9, 7.35, -1.95), (1.25, 7.5, -2.6), (0.75, 7.95, -3.45), (0.9, 6.2, -1.9), (1.2, 6.2, -2.6), (0.75, 6.8, -3.5)]), GREY)
torso.hull(both([(0.9, -4.55, -1.95), (1.25, -4.75, -2.6), (0.75, -5.2, -3.45), (0.9, -3.4, -1.9), (1.2, -3.4, -2.6), (0.75, -4.0, -3.5)]), GREY)
torso.rod((-3.4, HIP.y, HIP.z), (3.4, HIP.y, HIP.z), 1.15, DARK, segments=14)

# The collar the head sits in, higher behind.
collar = [(1.5, 6.4), (3.1, 4.4), (3.45, 1.6), (2.9, -0.3), (1.6, -1.4)]
rake = lambda y: 12.85 - 0.33 * y  # how high its rim is
loop = [Vector((x, y, rake(y) - 2.2)) for x, y in collar] + [Vector((-x, y, rake(y) - 2.2)) for x, y in collar[::-1]]
torso.frame(loop, (0.0, 0.33, 1.0), 0.75, 2.1, 0.9, BLUE, DARK, bevel=0.3)

for side in (-1, 1):
    # The shoulder's joint in the chest's side.
    torso.drum((side * 6.6, SHOULDER.y, SHOULDER.z), (side, 0, 0), [(0.0, 2.9, DARK), (0.45, 2.9, METAL), (0.45, 2.45, DARK), (0.9, 2.3, DARK), (1.3, 1.5, DARK)], segments=20)
    # The white housing before the pod, and the roller under its lip.
    torso.hull([(x, y, z) for x in (3.75, 6.05) for y, z in ((4.0, 12.2), (4.2, 11.0), (1.0, 13.0), (0.0, 11.6), (3.3, 10.2), (0.6, 10.2))], WHITE, side)
    torso.rod((side * 4.1, 4.0, 10.55), (side * 5.7, 4.0, 10.55), 0.6, METAL, segments=12)

    # The pod over the shoulder, which runs down the back to its thruster: its section at each height, as its
    # front and back and its inner and outer side.
    rings = [(16.75, -3.85, -4.9, 4.35, 6.3), (15.2, -3.4, -6.45, 3.65, 6.65), (12.6, -2.6, -7.6, 2.95, 6.75), (8.4, -2.5, -8.45, 2.8, 6.6), (6.0, -3.0, -8.45, 2.7, 6.25), (3.3, -4.0, -6.5, 2.55, 5.6)]
    corners = []
    for z, ahead, back, inner, outer in rings:
        cut = 0.55
        corners += [(inner + 0.15, ahead, z), (outer - 0.15, ahead, z), (inner, ahead - cut, z), (outer, ahead - cut, z), (inner, back + cut, z), (outer, back + cut, z), (inner + cut, back, z), (outer - cut, back, z)]
    torso.hull(corners, BLUE, side)
    # Its face, with the missiles' noses in it.
    up = Vector((0.0, -math.sin(TUBE_PITCH), math.cos(TUBE_PITCH)))
    out = Vector((0.0, math.cos(TUBE_PITCH), math.sin(TUBE_PITCH)))
    foot = Vector((0.0, -2.36, 12.6))
    torso.frame([Vector((side * x, *(foot + up * h).yz)) for x, h in ((3.5, 0.0), (6.35, 0.0), (6.75, 0.6), (6.65, 3.2), (6.1, 4.15), (4.55, 4.15), (3.9, 3.2), (3.35, 0.5))], out, 0.36, 0.5, 0.06, BLUE, METAL, bevel=0.16)
    # A louvred box on its back, and the thruster under it.
    slope = (Vector((0.0, -7.6, 12.6)) - Vector((0.0, -8.45, 8.4))).normalized()
    behind = Vector((0.0, -slope.z, slope.y))
    low = Vector((0.0, -8.28, 9.2))
    torso.frame([Vector((side * x, *(low + slope * h).yz)) for x, h in ((3.95, 0.0), (5.55, 0.0), (5.95, 0.45), (5.95, 4.0), (5.55, 4.5), (3.95, 4.5), (3.55, 4.0), (3.55, 0.45))], behind, 0.42, 0.55, 0.1, GREY, DARK, bevel=0.22)
    torso.nozzle((side * 4.2, -7.1, 4.9), (side * 4.2, -8.25, 3.2), 1.15, 1.42)

# The spine's armour between the pods, its louvred sides and the grille at its foot.
torso.hull(both([(1.5, -1.0, 13.7), (1.5, -2.9, 13.5), (2.8, -0.6, 11.9), (2.8, -4.0, 11.6), (1.9, -5.9, 11.4), (2.0, -6.6, 7.6), (2.6, -4.4, 6.8), (1.8, -6.7, 4.7), (0.95, -5.6, 3.1), (2.3, -4.0, 4.2), (0.95, -3.6, 3.1)]), BLUE)
grille = [(1.55, 0.0), (0.95, 1.55), (-0.95, 1.55), (-1.55, 0.0), (-0.95, -1.35), (0.95, -1.35)]
torso.frame([Vector((x, -6.68, 5.95 + h)) for x, h in grille], (0.0, -1.0, 0.0), 0.34, 0.45, 0.08, GREY, DARK, bevel=0.18)
for side in (-1, 1):
    torso.hull([(1.9, -5.3, 11.0), (2.75, -5.0, 10.8), (1.9, -5.3, 7.4), (2.7, -5.1, 7.6), (1.9, -4.0, 11.6), (2.8, -4.0, 11.5), (1.9, -4.0, 7.0), (2.8, -4.0, 7.2)], BLUE, side)
torso_obj = shown(torso.build())

# --------------------------------------------------------------------------------------------------
# The missiles: their red noses, each in its tube
# --------------------------------------------------------------------------------------------------
OUT_OF_TUBE = Vector((0.0, math.cos(TUBE_PITCH), math.sin(TUBE_PITCH)))
nose = Part("missile_1")
nose.drum((0, 0, 0), OUT_OF_TUBE, [(-0.12, 0.46, METAL), (0.1, 0.46, METAL), (0.1, 0.38, RED), (0.3, 0.32, RED), (0.42, 0.16, RED)], segments=10)
missiles = [shown(nose.build())]
for x, y, z in TUBES:
    for side in (-1, 1):
        if len(missiles) > 1 or side > 0:
            again = missiles[0].copy()  # the same mesh, in every tube
            again.name = f"missile_{len(missiles) + 1}"
            scene.collection.objects.link(again)
            missiles.append(again)
        missiles[-1].location = (side * x, y, z)

# --------------------------------------------------------------------------------------------------
# Head: a helmet with a ridge over it, a visor under its brow, a disc over each ear and two aerials
# --------------------------------------------------------------------------------------------------
head = Part("head", location=NECK)
head.rod((0, 0.3, -0.9), (0, 0.6, 1.6), 1.5, DARK, segments=12)
# The skull, and the brow that comes to a point over the visor.
head.hull(
    both([
        (0.8, 2.2, 5.5), (0.8, -0.4, 5.35), (1.55, 2.4, 4.85), (1.6, -0.6, 4.7), (2.05, 1.8, 3.7), (2.1, -0.9, 3.6), (1.3, -1.75, 3.9), (1.35, -1.8, 2.7), (2.05, -0.9, 2.5),
        (0.15, 4.6, 3.05), (0.15, 4.35, 3.6), (1.75, 3.3, 3.75), (1.85, 3.2, 3.25), (2.05, 1.4, 2.9),
    ]),
    BLUE,
)
head.hull(both([(0.5, 3.95, 4.5), (0.45, 4.35, 3.65), (0.2, 4.6, 3.2), (0.55, 2.2, 5.8), (0.5, -0.6, 5.65), (0.5, -1.95, 4.5), (0.45, -2.0, 3.7), (0.5, 2.0, 4.8), (0.5, -0.8, 4.0)]), BLUE)
head.hull(both([(0.2, 4.3, 4.2), (0.28, 4.45, 3.85), (0.05, 4.56, 3.45), (0.2, 4.0, 4.2), (0.28, 4.0, 3.85), (0.05, 4.0, 3.45)]), VISOR)
head.hull(both([(0.28, -2.06, 4.25), (0.28, -2.09, 3.85), (0.28, -1.8, 4.25), (0.28, -1.8, 3.85)]), EMBER)
# The face behind the visor, the cheeks and the chin.
head.hull(both([(1.6, 2.7, 3.4), (0.3, 3.45, 3.3), (0.3, 3.25, 1.2), (1.4, 2.6, 1.0), (1.8, 0.0, 3.0), (1.6, 0.0, 0.9)]), DARK)
for side in (-1, 1):
    head.hull([(2.05, 2.5, 2.45), (1.85, 3.05, 1.7), (1.65, 3.2, 0.9), (0.9, 3.6, 0.35), (0.8, 3.65, 1.05), (1.15, 3.5, 1.75), (2.0, 0.0, 2.4), (1.85, 0.0, 0.8), (0.9, 0.4, 0.2), (1.1, 1.0, 2.0)], BLUE, side)
head.hull(both([(0.3, 3.95, 1.45), (0.75, 3.7, 0.95), (0.55, 3.85, 0.25), (0.3, 2.6, 1.4), (0.7, 2.6, 0.2)]), BLUE)
for side in (-1, 1):
    # The visor: from the middle of the brow down its nose and out along under the brow to the temple.
    def pane(*points):
        head.bm.faces.new([head.bm.verts.new((side * x, y, z)) for x, y, z in points]).material_index = VISOR

    pane((0.0, 3.95, 2.95), (0.0, 3.85, 1.35), (0.42, 3.78, 1.4), (0.8, 3.62, 1.95), (0.7, 3.8, 2.75))
    pane((0.7, 3.8, 2.75), (0.8, 3.62, 1.95), (1.75, 2.98, 2.55), (1.8, 3.05, 3.2))
    pane((1.8, 3.05, 3.2), (1.75, 2.98, 2.55), (2.08, 1.95, 2.6), (2.1, 1.95, 3.1))
    # The ear and the aerial out of it.
    head.drum((side * 1.95, 0.42, 3.1), (side, 0, 0), [(0.0, 1.08, WHITE), (0.38, 1.08, WHITE), (0.5, 0.94, WHITE), (0.5, 0.78, METAL), (0.42, 0.74, WHITE)], segments=20)
    head.hull([(1.95, 0.75, 3.95), (2.35, 0.75, 3.95), (1.95, -0.1, 4.15), (2.35, -0.1, 4.15), (2.1, -1.7, 7.45), (2.25, -1.7, 7.45), (2.1, -2.05, 7.3), (2.25, -2.05, 7.3)], WHITE, side)
head_obj = shown(head.build())


# --------------------------------------------------------------------------------------------------
# The shoulders' armour: a plate before and one behind under a white cap, over the ball of the joint
# --------------------------------------------------------------------------------------------------
def shoulder(part):
    outline = [(3.55, 2.1), (2.6, 3.75), (-2.75, 3.55), (-2.8, 0.1), (-2.2, -0.95), (0.1, -1.15), (1.15, 0.55)]
    middle = Vector((0.3, 1.6))
    inset = [tuple(Vector(p).lerp(middle, 0.13)) for p in outline]
    for y0, y1, y2 in ((2.0, 2.75, 3.2), (-2.5, -3.35, -3.8)):
        part.hull([(x, y, z) for x, z in outline for y in (y0, y1)] + [(x, y2, z) for x, z in inset], BLUE)
    # The band between them round the outside, and the cap.
    part.hull([(3.15, 2.1, 3.5), (3.15, -2.6, 3.5), (3.3, 2.1, 2.1), (3.3, -2.6, 2.1), (-1.0, 2.1, 3.5), (-1.0, -2.6, 3.5), (1.0, 2.1, 2.1), (1.0, -2.6, 2.1)], BLUE)
    part.hull([(-2.85, 2.4, 3.5), (-2.85, -2.9, 3.5), (3.0, 2.4, 3.5), (3.0, -2.9, 3.5), (3.2, 1.6, 3.95), (3.2, -2.1, 3.95), (2.55, 1.2, 4.55), (2.55, -1.7, 4.55), (0.0, 1.5, 5.1), (0.0, -2.0, 5.1), (-2.6, 1.5, 4.8), (-2.6, -2.0, 4.8)], WHITE)
    part.frame([(3.12, 1.25, 2.65), (3.12, -1.75, 2.65), (3.12, -1.45, 4.05), (3.12, 0.95, 4.05)], (1.0, 0.0, 0.0), 0.28, 0.3, 0.06, WHITE, YELLOW, bevel=0.1)
    # The white plate that hangs from its outer edge.
    part.hull([(2.5, 1.45, 2.4), (2.5, -2.45, 2.4), (3.35, 1.35, 2.2), (3.35, -2.35, 2.2), (3.6, 0.35, -1.4), (3.6, -1.35, -1.4), (3.2, 0.5, -1.2), (3.2, -1.5, -1.2)], WHITE)


shoulders = pair("shoulder", SHOULDER, shoulder)


# --------------------------------------------------------------------------------------------------
# Arms
# --------------------------------------------------------------------------------------------------
def slab(z, x0, x1, y0, y1, cut):
    """An octagon at height `z`: a rectangle with its corners cut off."""
    return [(x0 + cut, y0, z), (x1 - cut, y0, z), (x1, y0 + cut, z), (x1, y1 - cut, z), (x1 - cut, y1, z), (x0 + cut, y1, z), (x0, y1 - cut, z), (x0, y0 + cut, z)]


def upper(part):
    part.drum((0, 0, 0), (1, 0, 0), [(-2.4, 1.6, DARK), (-1.9, 2.25, METAL), (1.4, 2.25, METAL), (1.9, 1.6, DARK)], segments=18)
    # The arm's white block, with a blue panel let into its outer side.
    part.drum((0, 0, -1.6), (0, 0, -1), [(0.0, 1.5, DARK), (0.5, 1.5, METAL), (0.5, 1.25, DARK), (1.6, 1.2, DARK)], segments=16)
    part.slab([(-1.3, -2.5), (1.45, -2.5), (1.9, -3.5), (1.85, -8.6), (1.3, -9.8), (-1.15, -9.8), (-1.7, -8.8), (-1.75, -3.5)], -2.15, 2.15, 0.5, WHITE)
    part.hull([(1.7, 1.25, -3.9), (1.7, -1.25, -3.9), (1.7, 1.25, -8.7), (1.7, -1.25, -8.7), (2.2, 0.95, -4.3), (2.2, -0.95, -4.3), (2.2, 0.95, -8.3), (2.2, -0.95, -8.3)], BLUE)
    for x in (-0.85, 0.85):
        part.rod((x, 0, -9.0), (x, 0, -UPPER), 0.42, METAL, segments=10)
    part.hull(slab(-9.6, -1.0, 1.0, -1.1, 1.1, 0.3) + slab(-11.0, -0.6, 0.6, -0.9, 0.9, 0.3), DARK)


def fore(part):
    # The elbow's discs, and a white guard behind it.
    part.drum((0, 0, 0), (1, 0, 0), [(-1.95, 0.95, DARK), (-1.95, 1.2, METAL), (-1.75, 1.4, METAL), (-1.15, 1.4, METAL), (-1.15, 1.05, DARK), (1.15, 1.05, METAL), (1.15, 1.4, METAL), (1.75, 1.4, METAL), (1.95, 1.2, METAL), (1.95, 0.95, DARK)], segments=18)
    part.hull([(-0.95, -1.0, 1.3), (0.95, -1.0, 1.3), (-0.95, -1.7, 1.0), (0.95, -1.7, 1.0), (-1.1, -2.15, -1.2), (1.1, -2.15, -1.2), (-0.9, -1.9, -2.4), (0.9, -1.9, -2.4), (-1.0, -1.0, -2.4), (1.0, -1.0, -2.4)], WHITE)
    # The armour: broad under the elbow, then narrower down to the wrist, with a longer plate outside.
    part.slab([(-1.85, -0.75), (1.9, -0.75), (2.3, -1.5), (2.2, -4.9), (1.8, -5.6), (-1.35, -5.6), (-2.2, -4.2), (-2.25, -1.7)], -2.15, 2.15, 0.55, BLUE)
    part.slab([(-1.3, -4.6), (1.6, -4.6), (1.55, -8.2), (-1.35, -8.2)], -1.6, 1.6, 0.4, BLUE)
    part.hull([(1.5, 1.5, 0.2), (1.5, -1.5, 0.2), (2.45, 1.2, -0.3), (2.45, -1.2, -0.3), (2.6, 1.3, -4.4), (2.6, -1.3, -4.4), (2.2, 1.2, -8.9), (2.2, -1.2, -8.9), (1.5, 1.45, -9.1), (1.5, -1.45, -9.1)], BLUE)
    part.hull(slab(-6.85, -1.6, 1.6, -1.8, 1.8, 0.5) + slab(-8.1, -1.6, 1.6, -1.8, 1.8, 0.5), YELLOW)
    part.drum((0, 0, -8.0), (0, 0, -1), [(0.0, 1.25, DARK), (0.35, 1.25, METAL), (0.35, 1.0, DARK), (1.4, 0.95, DARK)], segments=14)


uppers = pair("upper", SHOULDER, upper)
fores = pair("fore", SHOULDER - Vector((0, 0, UPPER)), fore)


def fist(part):
    # The palm, its back to the outside, under a blue plate.
    part.hull(slab(2.3, -0.8, 0.95, -1.15, 1.15, 0.3) + slab(1.3, -0.95, 1.0, -1.55, 1.6, 0.35) + slab(-0.7, -0.75, 0.9, -1.6, 1.65, 0.3), METAL)
    part.hull([(0.8, 1.1, 2.5), (0.8, -1.1, 2.5), (1.5, 1.0, 2.0), (1.5, -1.0, 2.0), (1.7, 1.45, -0.2), (1.7, -1.4, -0.2), (0.9, 1.7, -0.7), (0.9, -1.65, -0.7), (1.3, 1.45, -0.9), (1.3, -1.4, -0.9)], BLUE)


def finger(part, joints, size):
    """A finger along its `joints`, each piece a little thinner than the one before."""
    for k, (a, b) in enumerate(zip(joints, joints[1:])):
        wide = size * (1.0 - 0.1 * k)
        part.bar(a, b, wide, wide, METAL if k % 2 else GREY)


def open_hand(part):
    for k in range(4):
        y = 1.25 - 0.82 * k
        spread = 0.1 * (1.5 - k)
        finger(part, [(0.35, y, -0.5), (0.3, y + spread, -1.75), (-0.05, y + 1.6 * spread, -2.7), (-0.6, y + 2 * spread, -3.4)], 0.66)
    finger(part, [(-0.5, 1.4, 0.9), (-1.3, 2.1, -0.2), (-1.55, 2.2, -1.5)], 0.72)


def closed_hand(part):
    for k in range(4):
        y = 1.25 - 0.82 * k
        finger(part, [(0.45, y, -0.5), (0.2, y, -1.65), (-1.15, y, -1.6), (-1.35, y, -0.35)], 0.74)
    finger(part, [(-0.5, 1.4, 0.9), (-1.5, 1.7, -0.1), (-1.75, 0.6, -0.9)], 0.72)


FIST_AT = SHOULDER - Vector((0, 0, UPPER + FORE))
fists = pair("fist", FIST_AT, fist)
opens = pair("open", (0, 0, 0), open_hand, parents=fists)
closeds = pair("closed", (0, 0, 0), closed_hand, parents=fists)

# --------------------------------------------------------------------------------------------------
# The gun beside the right forearm: about its own line, x = GUN_OUT and y = 0 in the fist's frame
# --------------------------------------------------------------------------------------------------
gun = Part("gun_R", parent=fists[1])


def housing(rings, mat):
    """An eight-sided piece of the housing through `rings`, each (z, half its width, half its depth)."""
    gun.hull([(GUN_OUT + x, y, z) for ring in rings for x, y, z in slab(ring[0], -ring[1], ring[1], -ring[2], ring[2], 0.35)], mat)


gun.drum((GUN_OUT, 0, 11.6), (0, 0, -1), [(0.0, 0.7, METAL), (0.2, 0.85, METAL), (1.3, 0.85, METAL)], segments=16)
housing([(10.8, 1.1, 1.15), (10.4, 1.3, 1.35), (8.5, 1.3, 1.35)], GREY)
housing([(8.7, 1.5, 1.6), (8.3, 1.65, 1.75), (3.6, 1.65, 1.75), (3.2, 1.5, 1.6)], METAL)
housing([(3.4, 1.35, 1.45), (1.6, 1.35, 1.45)], GREY)
gun.drum((GUN_OUT, 0, 1.9), (0, 0, -1), [(0.0, 1.25, METAL), (0.7, 1.25, METAL), (0.7, 1.62, GREY), (0.85, 1.72, GREY), (1.75, 1.72, GREY), (1.9, 1.6, DARK)], segments=20)
# Boxes on its sides: a long one outside, the sight ahead of it, a gas tube under it and the arms that hold it.
gun.hull([(GUN_OUT + x, y, z) for x, y, z in ((1.5, 0.9, 7.6), (1.5, -0.9, 7.6), (2.2, 0.7, 7.2), (2.2, -0.7, 7.2), (2.2, 0.7, 3.0), (2.2, -0.7, 3.0), (1.5, 0.9, 2.5), (1.5, -0.9, 2.5))], METAL)
gun.hull([(GUN_OUT + x, y, z) for x, y, z in ((-0.6, 1.6, 7.9), (0.9, 1.6, 7.9), (-0.5, 2.35, 7.5), (0.8, 2.35, 7.5), (-0.5, 2.35, 5.0), (0.8, 2.35, 5.0), (-0.6, 1.6, 4.4), (0.9, 1.6, 4.4))], GREY)
gun.rod((GUN_OUT + 0.9, 1.75, 4.6), (GUN_OUT + 0.9, 1.75, 1.0), 0.32, GREY, segments=10)
gun.hull([(GUN_OUT + x, y, z) for x, y, z in ((-0.3, 2.3, 7.0), (0.6, 2.3, 7.0), (-0.3, 2.42, 7.0), (0.6, 2.42, 7.0), (-0.3, 2.3, 6.3), (0.6, 2.3, 6.3), (-0.3, 2.42, 6.3), (0.6, 2.42, 6.3))], EMBER)
for z in (8.0, 4.6):
    gun.hull([(x, y, z + h) for x in (1.6, GUN_OUT - 1.4) for y in (-0.7, 0.7) for h in (-0.5, 0.5)], DARK)
# The drum behind it, and the belt that loops out of the housing and back into the drum.
gun.drum((GUN_OUT - 0.35, -2.75, 5.5), (0, 0, -1), [(0.0, 1.35, METAL), (0.2, 1.6, METAL), (2.9, 1.6, METAL), (3.1, 1.35, METAL)], segments=18)
gun.hull([(GUN_OUT + x, y, z) for x in (-0.9, 0.3) for y, z in ((-1.5, 7.4), (-2.4, 7.0), (-2.9, 5.6), (-1.5, 5.0))], GREY)
loop = [(-1.2, 6.6), (-2.6, 6.9), (-3.9, 6.6), (-4.9, 5.7), (-5.4, 4.4), (-5.3, 3.1), (-4.6, 2.0), (-3.5, 1.5), (-2.3, 1.7), (-1.2, 2.3)]
thick = []
for k, p in enumerate(loop):
    a, b = Vector(loop[max(k - 1, 0)]), Vector(loop[min(k + 1, len(loop) - 1)])
    n = Vector(((b - a).y, -(b - a).x)).normalized() * 0.2
    thick.append((Vector(p) + n, Vector(p) - n))
for (a0, a1), (b0, b1) in zip(thick, thick[1:]):
    x0, x1 = GUN_OUT + 0.45, GUN_OUT + 1.65
    quads = [((x0, a0), (x1, a0), (x1, b0), (x0, b0)), ((x0, a1), (x0, b1), (x1, b1), (x1, a1)), ((x0, a0), (x0, b0), (x0, b1), (x0, a1)), ((x1, a0), (x1, a1), (x1, b1), (x1, b0))]
    for quad in quads:
        gun.bm.faces.new([gun.bm.verts.new((x, *p)) for x, p in quad]).material_index = COPPER
gun_obj = shown(gun.build())

barrels = Part("barrels_R", location=(GUN_OUT, 0, 0), parent=fists[1])
for k in range(BARRELS):
    a = 2 * math.pi * k / BARRELS
    x, y = BARREL_OFFSET * math.cos(a), BARREL_OFFSET * math.sin(a)
    barrels.drum((x, y, 0.2), (0, 0, -1), [(0.0, 0.4, METAL), (GUN + 0.2, 0.4, METAL), (GUN + 0.2, 0.26, DARK), (GUN - 0.4, 0.24, DARK)], segments=10)
barrels.rod((0, 0, 0.1), (0, 0, -GUN + 1.2), 0.3, DARK, segments=8)
for z in (-0.3, -3.9, -6.6):
    barrels.drum((0, 0, z + 0.3), (0, 0, -1), [(0.0, 1.45, METAL), (0.0, 1.6, GREY), (0.6, 1.6, GREY), (0.6, 1.45, METAL)], segments=20)
barrels_obj = shown(barrels.build())


# --------------------------------------------------------------------------------------------------
# Legs
# --------------------------------------------------------------------------------------------------
def thigh(part):
    # The hip: a ribbed drum with a boss each side.
    part.drum((0, 0, 0), (1, 0, 0), [(-1.75, 0.9, DARK), (-1.75, 1.6, METAL), (-1.35, 2.05, METAL), (-0.75, 2.05, METAL), (-0.75, 1.9, DARK), (0.75, 1.9, METAL), (0.75, 2.05, METAL), (1.35, 2.05, METAL), (1.75, 1.6, METAL), (1.75, 0.9, DARK)], segments=22)
    part.hull(slab(-0.6, -1.0, 1.3, -1.0, 1.4, 0.4) + slab(-3.0, -1.0, 1.4, -1.4, 1.8, 0.4), DARK)
    # The white armour, widest above its middle, open over the knee.
    part.slab([(-1.2, -1.3), (1.95, -1.3), (2.75, -3.0), (3.05, -5.4), (2.7, -8.4), (2.1, -9.5), (-1.7, -9.5), (-2.5, -8.3), (-3.0, -5.0), (-2.4, -2.9)], -2.7, 3.7, 0.95, WHITE)
    for side, low in ((-1, -10.5), (1, -10.0)):
        part.hull([(side * x, y, z) for x, y, z in ((2.35, 2.2, -8.2), (2.35, -1.6, -8.2), (1.75, 2.9, -8.4), (1.75, -2.0, -8.4), (2.15, 1.3, low), (2.15, -0.9, low), (1.6, 1.4, low), (1.6, -1.0, low))], WHITE)
    part.hull([(-1.2, 2.9, -1.2), (1.8, 2.9, -1.2), (-0.85, 3.7, -1.75), (1.5, 3.7, -1.75), (-0.6, 3.95, -3.3), (1.2, 3.95, -3.3), (-0.6, 3.2, -3.4), (1.2, 3.2, -3.4)], GREY)
    # A red warning plate low on its back.
    part.hull([(x, y, z) for x in (-0.85, 1.05) for y in (-2.6, -2.76) for z in (-7.95, -7.4)], RED)
    # The blue plate outside the hip.
    part.hull([(2.3, 2.6, 1.9), (2.3, -1.2, 1.9), (2.9, 2.2, 2.2), (2.9, -0.8, 2.2), (3.4, 2.9, -1.4), (3.4, -2.1, -1.4), (3.75, 2.2, -3.4), (3.75, -1.6, -3.4), (3.3, 1.8, -4.9), (3.3, -1.2, -4.9), (2.7, 2.6, -1.4), (2.7, -1.8, -1.4), (2.8, 1.8, -4.9), (2.8, -1.2, -4.9)], BLUE)
    # The knee's frame, and the rams behind it.
    part.hull(slab(-8.6, -1.2, 1.2, -1.0, 2.0, 0.3) + slab(-THIGH, -0.95, 0.95, -0.8, 0.9, 0.3), DARK)
    for x in (-0.75, 0.75):
        part.rod((x, -1.7, -8.2), (x, -1.75, -10.2), 0.42, COPPER, segments=10)
        part.rod((x, -1.75, -10.1), (x, -1.35, -THIGH - 0.1), 0.27, CHROME, segments=10)


# The cap before the knee, in the shin's frame. The leg stands with its knee a little bent, and the cap upright on it.
KNEECAP = [
    tuple(Matrix.Rotation(math.radians(13), 3, "X") @ Vector(p))
    for p in both([(1.1, 3.8, 1.7), (1.3, 4.45, 1.4), (1.5, 4.5, -1.7), (1.0, 3.3, -4.5), (2.0, 3.1, -1.2), (1.5, 2.4, -4.1), (1.4, 2.7, 1.65), (2.0, 1.4, -0.8), (1.5, 1.2, -3.2)])
]


def shin(part):
    # The knee: a disc each side, and the cap before it.
    part.drum((0, 0, 0), (1, 0, 0), [(-2.65, 1.0, METAL), (-2.65, 1.3, METAL), (-2.45, 1.55, METAL), (-1.5, 1.55, METAL), (-1.5, 1.2, DARK), (1.5, 1.2, METAL), (1.5, 1.55, METAL), (2.45, 1.55, METAL), (2.65, 1.3, METAL), (2.65, 1.0, METAL)], segments=20)
    part.hull(KNEECAP, BLUE)
    part.hull(slab(-0.8, -1.3, 1.3, -1.2, 2.6, 0.4) + slab(-3.4, -1.5, 1.5, -1.6, 2.6, 0.4), DARK)
    # The greave: it sweeps in under the knee and out again over the foot.
    ring = lambda z, wide, back, ahead, flat: both([(flat, ahead, z), (wide, ahead - 1.1, z), (wide, back, z)])
    part.hull(both([(1.1, 4.3, -4.8), (2.0, 2.6, -2.2), (2.0, 0.0, -2.2), (1.88, -0.8, -5.0)]) + ring(-8.0, 1.75, -0.9, 3.7, 1.05), BLUE)
    part.hull(ring(-8.0, 1.75, -0.9, 3.7, 1.05) + ring(-9.8, 1.9, -1.0, 3.85, 1.2), BLUE)
    part.hull(ring(-9.8, 1.9, -1.0, 3.85, 1.2) + both([(1.4, 4.5, -11.7), (2.1, 3.1, -12.1), (2.15, 1.3, -12.7), (2.06, -0.8, -11.6)]), BLUE)
    # White plates behind it either side of the frame, and the frame.
    for side in (-1, 1):
        part.hull([(side * x, y, z) for x, y, z in ((1.3, -0.6, -7.6), (1.95, -0.4, -7.6), (1.3, -2.3, -7.4), (1.8, -2.2, -7.4), (1.4, -2.7, -10.4), (2.0, -2.6, -10.4), (1.4, -1.7, -12.2), (2.05, -1.6, -12.2), (1.4, -0.4, -12.0), (2.1, -0.3, -12.0))], WHITE)
    part.hull(slab(-3.0, -1.2, 1.2, -2.2, 1.0, 0.3) + slab(-12.6, -1.15, 1.15, -1.4, 2.4, 0.3), DARK)
    for x in (-0.7, 0.7):
        part.rod((x, -2.6, -7.2), (x, -2.95, -10.0), 0.42, COPPER, segments=10)
        part.rod((x, -2.95, -9.9), (x, -3.15, -12.5), 0.27, CHROME, segments=10)
    # The lever they pull, out from the ankle.
    part.hull([(x, y, z - SHIN) for x in (-1.25, 1.25) for y, z in ((0.9, 0.9), (-2.9, 2.0), (-3.6, 1.7), (-3.6, 1.0), (-1.2, -0.9), (0.8, -0.9))], METAL)
    part.rod((-1.5, -3.15, 1.5 - SHIN), (1.5, -3.15, 1.5 - SHIN), 0.55, METAL, segments=12)
    # The pods either side of the calf, the plate behind and the thruster under it.
    for side in (-1, 1):
        low = [(1.3, -2.2), (-1.7, -1.2), (-3.9, -3.3), (-4.1, -6.1), (-1.0, -8.8), (1.4, -6.2)]
        high = [(0.7, -2.7), (-1.5, -2.0), (-3.2, -3.8), (-3.4, -5.8), (-1.0, -7.9), (0.7, -5.9)]
        part.hull([(side * 1.7, y, z) for y, z in low] + [(side * 2.75, y, z) for y, z in low] + [(side * 3.4, y, z) for y, z in high], BLUE)
    part.hull(both([(1.1, -3.6, -2.0), (1.2, -4.3, -2.5), (1.75, -4.9, -5.6), (1.4, -4.6, -6.6), (1.8, -3.0, -2.6), (2.1, -3.0, -6.0), (1.5, -2.4, -7.0)]), BLUE)
    part.nozzle((0, -3.2, -6.3), (0, -4.75, -7.75), 1.0, 1.25)


def foot(part):
    # The ankle's discs on a dark frame, and the blue guard over the instep.
    part.drum((0, 0, 0), (1, 0, 0), [(-2.7, 1.0, METAL), (-2.7, 1.3, METAL), (-2.5, 1.55, METAL), (-1.6, 1.55, METAL), (-1.6, 1.2, DARK), (1.6, 1.2, METAL), (1.6, 1.55, METAL), (2.5, 1.55, METAL), (2.7, 1.3, METAL), (2.7, 1.0, METAL)], segments=20)
    part.hull(slab(-1.0, -1.9, 1.9, -2.6, 3.0, 0.5) + slab(-3.5, -2.2, 2.2, -2.8, 4.0, 0.5), DARK)
    part.drum((0, 1.9, -2.5), (1, 0, 0), [(-2.9, 0.75, METAL), (2.9, 0.75, METAL)], segments=12)
    part.hull(both([(1.6, 3.9, 1.45), (2.0, 3.3, 1.35), (1.75, 6.5, 0.1), (2.45, 5.7, 0.0), (1.8, 6.3, -0.75), (2.7, 5.5, -0.9), (2.75, 1.5, -1.6), (2.6, 1.2, -0.4), (2.2, 2.4, 0.9), (1.5, 2.4, 0.9)]), BLUE)
    part.hull(both([(1.4, 4.4, 0.0), (1.55, 6.6, -0.5), (2.2, 5.2, -0.8), (2.5, 7.9, -2.3), (2.6, 4.0, -2.4), (2.5, 7.9, -3.7), (2.6, 3.6, -3.7)]), GREY)
    # Two broad toes and a shorter one outside each.
    for side in (-1, 1):
        part.hull([(side * x, y, z) for x, y, z in ((0.25, 5.8, -4.0), (3.05, 5.8, -4.0), (0.3, 9.85, -4.0), (2.8, 9.6, -4.0), (0.4, 9.7, -3.2), (2.55, 9.45, -3.2), (0.5, 7.5, -1.75), (2.4, 7.4, -1.85), (0.4, 6.2, -1.6), (2.8, 5.9, -1.9))], GREY)
        part.hull([(side * x, y, z) for x, y, z in ((2.3, 1.9, -4.0), (4.0, 2.1, -4.0), (2.3, 6.3, -4.0), (3.85, 6.0, -4.0), (3.8, 5.8, -3.2), (3.3, 5.0, -2.1), (3.5, 2.5, -2.2), (2.3, 6.1, -2.4), (2.3, 2.2, -2.0))], GREY)
    # The heel.
    part.hull(both([(1.5, -2.2, -0.8), (1.6, -3.2, -0.9), (2.2, -1.5, -2.1), (2.0, -3.9, -1.9), (2.6, -1.0, -4.0), (2.5, -4.8, -3.2), (2.6, -5.1, -4.0), (1.4, -1.4, -2.2)]), BLUE)


thighs = pair("thigh", HIP, thigh)
shins = pair("shin", HIP - Vector((0, 0, THIGH)), shin)
feet = pair("foot", HIP - Vector((0, 0, THIGH + SHIN)), foot)

objects = [torso_obj, *missiles, head_obj, *shoulders, *uppers, *fores, *fists, *opens, *closeds, gun_obj, barrels_obj, *thighs, *shins, *feet]
bpy.context.view_layer.update()

# --------------------------------------------------------------------------------------------------
# Its surface: what is drawn on its faces, worked in its own metres by where it is on the right limbs, whose
# mirror images the left ones are. The detail on it is some ten times a car's
# --------------------------------------------------------------------------------------------------
SCALE = 10.0
SIDE = 2048  # the colours' and the normals' picture; the shade's is half of it
UP = Vector((0, 0, 1))


class Face(surface.Wall):
    """The flat face of `obj` that a ray from `start` along `way` meets first, both in the object's own frame, to draw
    on by (across, up) from where it meets it. Across is to the right as one looks at it, or along `across`."""

    def __init__(self, r, obj, start, way, across=None):
        hit, at, normal, _ = obj.ray_cast(Vector(start), Vector(way).normalized())
        assert hit, f"no face of {obj.name} from {start} along {way}"
        turned = obj.matrix_world.to_3x3()
        self.at, self.normal = obj.matrix_world @ at, (turned @ normal).normalized()
        if across is None:
            self.right = UP.cross(self.normal).normalized()
        else:
            across = turned @ Vector(across)
            self.right = (across - self.normal * across.dot(self.normal)).normalized()
        self.top = self.normal.cross(self.right)
        super().__init__(r, lambda u, h: self.at + self.right * u + self.top * h, self.at - self.normal)


def plates(obj, smallest):
    """The large flat faces of `obj`: the outline of each and the way it looks, in the model's frame, and its material. Faces cut up by
    what stands on them are taken as one where they fill their outline."""
    mesh, world = obj.data, obj.matrix_world
    turned = world.to_3x3()
    planes = []
    for polygon in mesh.polygons:
        if polygon.use_smooth or polygon.material_index not in (BLUE, WHITE, GREY):
            continue
        normal, middle = (turned @ polygon.normal).normalized(), world @ polygon.center
        for of, way, at, found in planes:
            if of == polygon.material_index and way.dot(normal) > 0.9995 and abs((middle - at).dot(way)) < 0.02:
                found.append(polygon)
                break
        else:
            planes.append((polygon.material_index, normal, middle, [polygon]))
    for of, normal, middle, found in planes:
        # Those that share a corner lie together.
        groups = []
        for polygon in found:
            corners = {tuple(round(c, 2) for c in mesh.vertices[v].co) for v in polygon.vertices}
            touching = [g for g in groups if g[0] & corners]
            groups = [g for g in groups if g not in touching] + [(corners.union(*(g[0] for g in touching)), sum((g[1] for g in touching), []) + [polygon])]
        for _, group in groups:
            area = sum(p.area for p in group)
            if area < smallest:
                continue
            right = normal.orthogonal().normalized()
            top = normal.cross(right)
            points = [world @ mesh.vertices[v].co for p in group for v in p.vertices]
            flat = [((p - middle).dot(right), (p - middle).dot(top)) for p in points]
            round_it = [flat[k] for k in geometry.convex_hull_2d(flat)]
            whole = abs(sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(round_it, round_it[1:] + round_it[:1]))) / 2
            if area > 0.93 * whole:
                yield [middle + right * u + top * v for u, v in round_it], normal, of, area


def tidy(outline, least=0.5):
    """`outline` without the corners that lie closer than `least` metres to the one before."""
    out = []
    for p in outline:
        if not out or (p - out[-1]).length > least:
            out.append(p)
    return out


def panelled(r, obj, skip=lambda middle: False):
    """What every plate has: a seam drawn in from its edges and bolts in the corners on the blue ones, slots in the
    corners of the white ones and bolts on the grey ones."""
    for outline, normal, of, area in plates(obj, 2.2):
        outline = tidy(outline)
        middle = sum(outline, Vector()) / len(outline)
        if len(outline) < 3 or skip(middle):
            continue
        near = drawn_in(outline, normal, 0.32)
        far = drawn_in(outline, normal, 0.72)
        # A plate too narrow for it is left plain.
        if any((q - p).dot(b - a) <= 0.3 for a, b, p, q in zip(outline, outline[1:] + outline[:1], far, far[1:] + far[:1])):
            continue
        if of == BLUE:
            for a, b in zip(near, near[1:] + near[:1]):
                r.seam(a, b, normal, width=0.11, deep=0.05)
            for p in far:
                r.bolt(p, normal, radius=0.12, high=0.06)
        elif of == WHITE:
            # Those of a small plate would run into one another.
            spaced = [p for k, p in enumerate(far) if all((p - q).length > 1.5 for q in far[:k])] if area > 4.0 else []
            for p in spaced:
                way = (middle - p).normalized()
                r.rib(p, p + way * 0.42, normal, width=0.17, high=-0.06)
        else:
            for p in far:
                r.bolt(p, normal, radius=0.11, high=0.06)


def outline_of(u0, u1, h0, h1, cut=0.0):
    """A rectangle's corners on a face, cut off by `cut` metres."""
    if not cut:
        return [(u0, h0), (u1, h0), (u1, h1), (u0, h1)]
    return [(u0 + cut, h0), (u1 - cut, h0), (u1, h0 + cut), (u1, h1 - cut), (u1 - cut, h1), (u0 + cut, h1), (u0, h1 - cut), (u0, h0 + cut)]


def vent(face, u0, u1, h0, h1, pitch=0.36):
    """A louvred opening let into a face."""
    face.plate(outline_of(u0 - 0.16, u1 + 0.16, h0 - 0.16, h1 + 0.16, 0.2), high=0.05, edge=0.08)
    face.plate(outline_of(u0, u1, h0, h1), high=-0.1, edge=0.05)
    face.louvres(outline_of(u0, u1, h0, h1), pitch=pitch, deep=0.16)


def hatch(face, outline, high=0.03):
    """A lid shut flush in a face."""
    face.round("seam", outline, width=0.1, deep=0.05)
    face.plate(outline, high=high, edge=0.1)


def disc(face, radius):
    """The slotted end of a joint's pin."""
    face.r.ringed(face.at, face.normal, 0.74 * radius, width=0.14, high=-0.05)
    face.seam((-0.5 * radius, -0.42 * radius), (0.5 * radius, 0.42 * radius), width=0.3, deep=0.08)


def NUMBERED(p):
    """Whether a place on the chest is on the slopes over its intakes, one of which bears its number."""
    return p.z > 7.5 and p.y > 1.0 and 2.2 < abs(p.x) < 7.0 and p.z < 11.0


def detail(r):
    """The fine detail on it, a `surface.Relief`."""
    n = baked.numbers
    with r.on(n["torso"]) as t:
        panelled(t, torso_obj, skip=lambda p: p.z > 11.0 and abs(p.x) < 3.4 and p.y > -1.0 or abs(p.x) < 2.0 and p.y > 6.0 and p.z > 4.0 or abs(p.x) > 2.2 and p.y > 3.5 and p.z > 2.0 or NUMBERED(p))
        # The packs: a louvred box on each back, a hatch in each side and the seams where their paint changes.
        box = Face(t, torso_obj, (-4.75, -20, 11.4), (0, 1, 0.05))
        box.louvres(outline_of(-0.72, 0.72, -1.75, 1.75), pitch=0.5, deep=0.2)
        side = Face(t, torso_obj, (-20, -5.6, 10.6), (1, 0, 0))
        hatch(side, outline_of(-0.8, 0.8, -1.5, 1.5, 0.35), high=0.1)
        side.plate(outline_of(-0.45, 0.45, -0.3, 1.1, 0.15), high=0.08, edge=0.1)
        for k in range(3):
            side.seam((-0.45, -0.6 - 0.25 * k), (0.45, -0.6 - 0.25 * k), width=0.12, deep=0.05)
        for z, tall in ((8.3, 0.12), (14.8, 0.1)):
            at = np.abs(t.place[:, 2] - z) / tall
            pack = (t.place[:, 1] < -2.0) & (np.abs(t.place[:, 0]) > 2.85)
            t.height[pack] -= 0.05 * (1.0 - surface.step(0.4, 1.0, at[pack]))
        # The grille at the spine's foot and the vents either side of it.
        Face(t, torso_obj, (0.02, -20, 6.05), (0, 1, 0)).louvres([(-1.0, -1.1), (1.0, -1.1), (1.25, 0.0), (0.8, 1.2), (-0.8, 1.2), (-1.25, 0.0)], pitch=0.42, deep=0.2)
        for x in (-1.6, 1.6):
            vent(Face(t, torso_obj, (x, -20, 8.75), (0, 1, 0)), -0.2, 0.2, -0.85, 0.85, pitch=0.3)
        # The spine's own plate, and the hatches in the chest's skirt.
        spine = Face(t, torso_obj, (0, -20, 9.9), (0, 1, 0))
        hatch(spine, [(-1.0, 1.35), (1.0, 1.35), (1.3, 0.3), (0.75, -1.3), (-0.75, -1.3), (-1.3, 0.3)])
        for x in (-0.6, 0.6):
            spine.rib((x, -1.9), (x, -2.5), width=0.2, high=-0.06)
        skirt = Face(t, torso_obj, (-5.2, 20, 4.4), (0, -1, 0))
        hatch(skirt, outline_of(-0.8, 0.8, -0.5, 0.5, 0.2), high=0.07)
        skirt.round("seam", outline_of(-0.45, 0.45, -0.22, 0.22), width=0.09, deep=0.05)
        # The tubes in the pods' faces, each a ring round its hole.
        for x, y, z in TUBES:
            t.ringed((-x, y, z), OUT_OF_TUBE, 0.47, width=0.12, high=0.05)
        # The light's housing.
        for k in range(8):
            t.bolt(facing_light(2.05, k, 8, 0.12, turn=0.5), AHEAD, radius=0.1, high=0.06)
    with r.on(n["head"]) as t:
        panelled(t, head_obj, skip=lambda p: p.y > 4.5)
        ear = Face(t, head_obj, (-9, 0.42, 3.1), (1, 0, 0))
        t.ringed(ear.at, ear.normal, 0.55, width=0.08, high=-0.04)
        ear.rib((-0.36, -0.16), (0.36, 0.16), width=0.2, high=-0.06)
        # The slots in its cheeks, and its skull's seams.
        for z in (12.0, 12.25, 12.5):
            cheek = Face(t, head_obj, (-9, 2.6, z - NECK.z), (1, 0, 0))
            cheek.rib((-0.22, 0), (0.22, 0), width=0.12, high=-0.05)
        for y in (0.9, 2.6):
            band = np.abs(t.place[:, 1] - NECK.y - y) / 0.05
            skull = (t.place[:, 2] > NECK.z + 3.7) & (np.abs(t.place[:, 0]) < 1.95)
            t.height[skull] -= 0.035 * (1.0 - surface.step(0.5, 1.1, band[skull]))
    with r.on(n["shoulder_R"]) as t:
        for way in (1, -1):
            # The plates before and behind: seams that part the lower inner piece from the rest, a slot and bolts.
            face = Face(t, shoulders[1], (0.3, 20 * way, 1.6), (0, -way, 0))
            f = lambda x, z: (-way * (x - 0.3), z - 1.6)
            inner = [(2.95, 2.1), (2.35, 3.35), (-2.35, 3.2), (-2.4, 0.3), (-1.95, -0.6), (0.0, -0.75), (0.95, 0.85)]
            face.round("seam", [f(*p) for p in inner], width=0.1, deep=0.045)
            for a, b in (((-2.4, 1.2), (-0.35, 1.35)), ((-0.35, 1.35), (0.95, 0.85)), ((-0.35, 1.35), (-0.6, 2.2)), ((-0.6, 2.2), (0.1, 3.27))):
                face.seam(f(*a), f(*b), width=0.1, deep=0.045)
            face.rib(f(0.9, 2.65), f(0.9, 3.1), width=0.2, high=-0.06)
            for p in ((2.1, 2.75), (-2.0, 2.8), (-1.8, -0.2), (0.1, -0.4)):
                face.bolt(*f(*p), radius=0.16, high=0.07)
        panelled(t, shoulders[1], skip=lambda p: abs(p.y - SHOULDER.y) > 2.2 and p.z < SHOULDER.z + 3.4)
        Face(t, shoulders[1], (20, -0.25, 3.35), (-1, 0, 0)).louvres(outline_of(-0.95, 0.95, -0.38, 0.4), pitch=0.26, deep=0.14)
    with r.on(n["upper_R"]) as t:
        panelled(t, uppers[1])
        for way in (1, -1):
            face = Face(t, uppers[1], (0.05, 20 * way, -6.0), (0, -way, 0))
            hatch(face, [(-0.85, 2.9), (0.85, 2.9), (0.5, 1.9), (-0.5, 1.9)])
            face.seam((-1.2, -2.4), (1.2, -2.4), width=0.1, deep=0.045)
    with r.on(n["fore_R"]) as t:
        panelled(t, fores[1])
        front = Face(t, fores[1], (0.1, 20, -2.8), (0, -1, 0))
        for a, b in (((-1.4, -0.1), (-0.3, -0.1)), ((-0.3, -0.1), (0.5, -0.9)), ((0.5, -0.9), (1.5, -0.9))):
            front.seam(a, b, width=0.1, deep=0.045)
        back = Face(t, fores[1], (0.0, -20, -3.8), (0, 1, 0))
        hatch(back, outline_of(-0.95, 0.95, -0.8, 0.75, 0.2))
        for side in (-1, 1):
            disc(Face(t, fores[1], (20 * side, 0, 0), (-side, 0, 0)), 0.95)
        strap = Face(t, fores[1], (0, 20, -7.5), (0, -1, 0))
        for x in (-0.8, 0.8):
            strap.bolt(x, 0, radius=0.13, high=0.07)
    with r.on(n["fist_R"]) as t:
        panelled(t, fists[1])
    with r.on(n["gun_R"]) as t:
        panelled(t, gun_obj)
        for z in (3.0, 2.5, 2.0):
            Face(t, gun_obj, (GUN_OUT + 0.0, 20, z), (0, -1, 0)).rib((-0.5, 0), (0.5, 0), width=0.2, high=-0.08)
        # The belt's rounds, side by side along it.
        a, belt = belt_angle(t.place, gun_obj)
        t.height[belt] += 0.09 * np.sqrt(np.clip(1.0 - (2.0 * (a[belt] % 1.0) - 1.0) ** 2, 0.0, 1.0))
        # The drum's hoops.
        for z in (5.1, 2.6):
            hoop = gun_obj.matrix_world @ Vector((GUN_OUT - 0.35, -2.75, z))
            t.height -= 0.05 * (1.0 - surface.step(0.04, 0.09, np.abs(t.place[:, 2] - hoop.z))) * (np.hypot(t.place[:, 0] - hoop.x, t.place[:, 1] - hoop.y) < 1.7)
    with r.on(n["thigh_R"]) as t:
        panelled(t, thighs[1], skip=lambda p: p.y < HIP.y - 2.65)
        front = Face(t, thighs[1], (0.1, 20, -6.0), (0, -1, 0))
        front.seam((-1.6, -2.3), (1.6, -2.3), width=0.1, deep=0.045)
        back = Face(t, thighs[1], (0.1, -20, -5.0), (0, 1, 0))
        for x in (-1.2, 1.2):
            back.rib((x, 1.7), (x, 1.1), width=0.17, high=-0.06)
            back.rib((x, -2.35), (x, -2.85), width=0.17, high=-0.06)
        back.round("seam", [(-0.7, -3.3), (0.7, -3.3), (0.95, -4.0), (-0.95, -4.0)], width=0.1, deep=0.045)
        # The hip drum's ribs.
        x, y, z = (t.place - np.array(HIP, dtype=np.float32)).T
        drum = (np.abs(x) < 0.76) & (np.abs(np.hypot(y, z) - 1.9) < 0.06)
        t.height[drum] += 0.09 * ((np.arctan2(z[drum], y[drum]) * 11 / math.pi) % 1.0 < 0.5)
    with r.on(n["shin_R"]) as t:
        cap = lambda p: p.y > HIP.y + 3.2 and p.z > HIP.z - THIGH - 5.2
        panelled(t, shins[1], skip=cap)
        for side in (-1, 1):
            disc(Face(t, shins[1], (20 * side, 0, 0), (-side, 0, 0)), 1.35)
        knee = Face(t, shins[1], (0, 20, -0.4), (0, -1, 0))
        hatch(knee, [(-0.75, 1.9), (0.75, 1.9), (0.6, 1.5), (-0.6, 1.5)], high=-0.02)
        low = Face(t, shins[1], (0, 20, -3.2), (0, -1, 0))
        hatch(low, [(-0.7, -1.0), (0.7, -1.0), (0.45, 0.45), (-0.45, 0.45)])
        toe = Face(t, shins[1], (0, 20, -10.9), (0, -1, 0))
        hatch(toe, [(-0.75, -0.6), (0.75, -0.6), (0.5, 0.55), (-0.5, 0.55)])
        # The louvres in the pods' lower front edge.
        a, b, c, d = (Vector(p) for p in ((-2.75, -1.0, -8.8), (-2.75, 1.4, -6.2), (-3.4, 0.7, -5.9), (-3.4, -1.0, -7.9)))
        middle = (a + b + c + d) / 4
        way = (b - a).cross(c - b).normalized()
        way = way if way.x < 0 else -way
        pod = Face(t, shins[1], middle + way * 3, -way, across=b - a)
        pod.plate(outline_of(-1.15, 1.15, -0.36, 0.36), high=-0.1, edge=0.05)
        pod.louvres([(1.15, -0.36), (1.15, 0.36), (-1.15, 0.36), (-1.15, -0.36)], pitch=0.3, deep=0.16)
        behind = Face(t, shins[1], (0, -20, -4.2), (0, 1, 0))
        hatch(behind, [(-0.75, 1.1), (0.75, 1.1), (0.6, 0.7), (-0.6, 0.7)], high=-0.02)
    with r.on(n["foot_R"]) as t:
        panelled(t, feet[1])
        for side in (-1, 1):
            disc(Face(t, feet[1], (20 * side, 0, 0), (-side, 0, 0)), 1.35)
        # Notches along the soles' edges.
        ankle = feet[1].matrix_world.translation
        x, y, z = (t.place - np.array(ankle, dtype=np.float32)).T
        along = np.where(np.abs(t.facing[:, 0]) > 0.7, y, x)
        notch = (z < -ANKLE + 0.42) & (np.abs(t.facing[:, 2]) < 0.6) & ((along / 0.95) % 1.0 < 0.34)
        t.height[notch] -= 0.1


def belt_angle(place, obj):
    """How far round the gun's ammunition belt each place is, in rounds, and which places are on it."""
    at = obj.matrix_world.translation
    x, y, z = (place - np.array(at, dtype=np.float32)).T
    out = np.hypot(y + 3.3, z - 4.2)
    belt = (x > GUN_OUT + 0.44) & (x < GUN_OUT + 1.66) & (y < -1.7) & (out > 1.7)
    return np.arctan2(z - 4.2, y + 3.3) * 14 / math.pi + 100.0, belt


def within(points, place):
    """Which of the places lie in or on the solid that `points` are the corners of."""
    bm = bmesh.new()
    bmesh.ops.convex_hull(bm, input=[bm.verts.new(p) for p in points])
    bm.normal_update()
    middle = sum((Vector(p) for p in points), Vector()) / len(points)
    inside = np.ones(len(place), dtype=bool)
    for face in bm.faces:
        out = face.normal if face.normal.dot(face.calc_center_median() - middle) > 0 else -face.normal
        inside &= (place - np.array(face.verts[0].co, dtype=np.float32)) @ np.array(out, dtype=np.float32) < 0.02
    bm.free()
    return inside


INK_YELLOW, INK_WHITE, INK_RED = (0.86, 0.62, 0.18), (0.88, 0.88, 0.84), (0.72, 0.13, 0.1)


def lettered(text, rgb):
    return skin.smoothed(skin.words(text, rgb))


def stripes(count):
    """Yellow stripes slanting across a strip, clear between them."""
    x, y = np.meshgrid(np.arange(count * 24), np.arange(24))
    return skin.paint((((x + y) // 12) % 2 == 0).astype(np.float32), INK_YELLOW)


def triangle(hollow):
    """A yellow triangle on its point, solid or drawn as a line."""
    x, y = np.meshgrid(np.linspace(-1, 1, 64), np.linspace(0, 1, 64))
    inside = np.minimum(y, (1.0 - y - np.abs(x)) / math.sqrt(2) + 0.0)
    ink = (inside > 0) & ((inside < 0.13) if hollow else True)
    return skin.paint(ink.astype(np.float32), INK_YELLOW)


def small_print(rows, seed):
    """Lines of lettering too small to read."""
    made = np.random.default_rng(seed).random((rows * 6, 60)) < 0.55
    made[4::6], made[5::6] = False, False
    made[:, 5::6] = False
    return skin.paint(made.astype(np.float32), INK_YELLOW)


def colours(coat):
    """The paint on it, a `skin.Coat`: first what is painted another colour, then the markings, then the wear."""
    n = baked.numbers
    of_colour = lambda index: np.array(FINISHES[index][1], dtype=np.float32)

    def repaint(c, where, index):
        c.colour[where] = of_colour(index)

    with coat.on(n["torso"]) as c:
        x, y, z = c.place.T
        repaint(c, (c.behind > 0) & (c.of == DARK), GREY)
        pack = (np.abs(x) > 2.4) & (y < -1.8) & (c.of == BLUE)
        # The packs' feet are white, cut in a step, and their tops grey behind the missiles.
        foot = 8.3 - 0.9 * np.clip((y + 6.4) / 1.6, 0.0, 1.0)
        repaint(c, pack & (z < foot) & (z > 2.0) & (y < -4.0), WHITE)
        repaint(c, pack & (z > 14.8) & (c.facing[:, 1] < 0.8), GREY)
        side = Face(None, torso_obj, (-20, -5.6, 10.6), (1, 0, 0))
        lid = (np.abs(y - side.at.y) < 0.8) & (np.abs(z - side.at.z) < 1.5) & (np.abs(c.facing[:, 0]) > 0.9) & pack
        repaint(c, lid, GREY)
        # The tubes' holes, seen when their missiles are gone.
        for tx, ty, tz in TUBES:
            hole = np.linalg.norm(c.place - np.array((-tx, ty, tz), dtype=np.float32), axis=1) < 0.42
            c.colour[hole] = 0.004
        # The spine: a pale plate with a yellow mark at its top.
        spine = Face(None, torso_obj, (0, -20, 9.9), (0, 1, 0))
        h = (c.place - np.array(spine.at, dtype=np.float32)) @ np.array(spine.top, dtype=np.float32)
        flat = (c.facing @ np.array(spine.normal, dtype=np.float32) > 0.97) & (np.abs(x) < 1.4) & (y < -5)
        wide = np.where(h > 0.3, 1.3 - 0.3 * (h - 0.3) / 1.05, 1.3 - 0.55 * (0.3 - h) / 1.6)
        repaint(c, flat & (h < 1.35) & (h > -1.3) & (np.abs(x) < wide), WHITE)
        repaint(c, flat & (h < 1.15) & (h > 0.6) & (np.abs(x) < 0.45 + 0.6 * (h - 0.6)), YELLOW)
        # Yellow stripes over the intakes, and its number on its left breast.
        for side in (-1, 1):
            edge = Vector((side * 2.2, 8.0, 7.6)) - Vector((side * 6.6, 5.3, 8.6))
            breast = Face(None, torso_obj, (side * 4.4, 20, 8.45), (0, -1, 0), across=edge * side)
            c.mark(breast, 0.0, 0.0, 3.4, 0.46, stripes(6)[:, ::-side])
            if side < 0:
                c.mark(breast, -0.1, 1.05, 2.6, 1.05, lettered("J-O8", INK_WHITE), 0.95)  # an O, as the figure has a stroke through it
            # Stripes on the belt, and red marks beside the codpiece.
            belt = Face(None, torso_obj, (side * 3.7, 20, -1.35), (0, -1, 0))
            c.mark(belt, 0.0, -0.15, 1.5, 0.85, stripes(2)[:, ::-side])
        c.mark(Face(None, torso_obj, (0, 20, 8.6), (0, -1, -0.6)), 0.0, 0.3, 0.7, 0.3, small_print(2, 4))
        c.mark(Face(None, torso_obj, (0, -20, -4.6), (0, 1, 0)), 0.0, 0.0, 1.1, 0.4, small_print(2, 5))
    with coat.on(n["head"]) as c:
        side = Face(None, head_obj, (-9, 1.9, 4.2), (1, 0, 0))
        c.mark(side, 0.0, 0.05, 0.9, 0.3, small_print(2, 7), 0.8)
        ear = Face(None, head_obj, (-9, 0.42, 3.1), (1, 0, 0))
        off = c.place - np.array(ear.at, dtype=np.float32)
        u, h = off @ np.array(ear.right, dtype=np.float32), off @ np.array(ear.top, dtype=np.float32)
        c.colour[(np.abs(u) < 0.4) & (np.abs(h - 0.44 * u) < 0.09)] = of_colour(RED)
    with coat.on(n["shoulder_R"]) as c:
        for way in (1, -1):
            # Stripes along the plates' lower outer edge.
            a, b = Vector((3.55, 0, 2.1)), Vector((1.15, 0, 0.55))
            face = Face(None, shoulders[1], (2.2, 20 * way, 2.0), (0, -way, 0), across=a - b)
            inward = 1.0 if (Vector((0, 0, 1.6)) - a).dot(face.top) > 0 else -1.0
            mid = (shoulders[1].matrix_world @ ((a + b) / 2) - face.at)
            c.mark(face, mid.dot(face.right) - 0.05, mid.dot(face.top) + inward * 0.72, 2.1, 0.5, stripes(4))
        x, _, z = (c.place - np.array(SHOULDER, dtype=np.float32)).T
        c.colour[(np.abs(x - 1.75) < 0.07) & (z > 3.55) & (c.of == WHITE)] = of_colour(RED)
        c.mark(Face(None, shoulders[1], (20, -0.5, 0.75), (-1, 0, 0)), 0.0, 0.0, 2.0, 0.42, lettered("CAUTION", INK_RED))
    with coat.on(n["fore_R"]) as c:
        front = Face(None, fores[1], (0.1, 20, -2.8), (0, -1, 0))
        c.mark(front, 0.0, 1.0, 1.2, 0.16, skin.paint(np.ones((1, 1)), INK_YELLOW))
        c.mark(front, 0.0, 1.3, 1.2, 0.26, small_print(1, 9))
    with coat.on(n["gun_R"]) as c:
        a, belt = belt_angle(c.place, gun_obj)
        x = c.place[:, 0] - gun_obj.matrix_world.translation.x - GUN_OUT
        turn = a[belt] % 1.0
        brass = np.where((x[belt] < 0.72)[:, None], np.array((0.3, 0.12, 0.05)), np.array((0.46, 0.29, 0.08)))
        c.colour[belt] = np.where((np.abs(x[belt] - 1.05) < 0.1)[:, None] | (np.abs(turn - 0.5) > 0.42)[:, None], 0.02, brass)
    with coat.on(n["thigh_R"]) as c:
        c.mark(Face(None, thighs[1], (0.1, -20, -7.68), (0, 1, 0)), 0.0, 0.0, 1.6, 0.34, lettered("DANGER", INK_WHITE))
    with coat.on(n["shin_R"]) as c:
        knee = shins[1].matrix_world.translation
        x, y, z = (c.place - np.array(knee, dtype=np.float32)).T
        out = np.abs(c.facing[:, 0])
        greave = (c.of == BLUE) & ~within(KNEECAP, np.stack((x, y, z), axis=1)) & (np.abs(x) < 2.03) & (y > -0.9) & (z > -8.0) & (z < -1.9)
        # The yellow V under the kneecap, down either side of the greave's front.
        along = np.clip((np.abs(x) - 1.08) / 0.9, 0.0, 1.0)
        chamfer = (out > 0.25) & (out < 0.93) & (c.facing[:, 1] > 0.2)
        repaint(c, greave & chamfer & (z > -7.1 + 3.4 * along), YELLOW)
        repaint(c, greave & (out >= 0.93) & (z > -3.7 + 1.5 * (2.6 - y)), YELLOW)
        repaint(c, greave & (out <= 0.25) & (c.facing[:, 1] > 0.5) & (z > -5.15), YELLOW)
        c.mark(Face(None, shins[1], (0, 20, -0.4), (0, -1, 0)), 0.0, 0.75, 1.0, 0.85, triangle(True))
        c.mark(Face(None, shins[1], (0, 20, -6.2), (0, -1, 0)), 0.0, 0.2, 1.1, 0.9, triangle(False))
        c.mark(Face(None, shins[1], (0, -20, -4.6), (0, 1, 0)), 0.0, 0.0, 1.0, 0.7, triangle(False))
        c.mark(Face(None, shins[1], (-20, -1.7, -5.9), (1, 0, 0)), 0.0, 0.0, 1.7, 0.6, small_print(2, 12))

    # The wear, over everything alike.
    at = coat.place
    ramp = surface.step
    painted = np.isin(coat.of, (BLUE, WHITE, YELLOW, RED))
    coat.colour *= (0.8 + 0.4 * skin.lumps(at * 0.4, 1))[:, None] * (0.9 + 0.2 * skin.noise(at * np.array((5.0, 5.0, 1.6), dtype=np.float32), 5))[:, None]
    # Dirt run down it, and scuffs.
    runs = ramp(0.56, 0.78, skin.lumps(at * np.array((1.3, 1.3, 0.22), dtype=np.float32), 11))
    coat.lay(0.38 * runs, (0.05, 0.042, 0.034))
    # Its edges are rubbed pale, and chipped to the metal here and there.
    rubbed = ramp(0.004, 0.05, coat.edge)
    coat.lay(0.55 * rubbed, np.minimum(coat.colour * 1.9 + 0.07, 0.85))
    chipped = ramp(0.47, 0.54, skin.lumps(at * 1.5, 21))
    coat.lay(0.85 * rubbed * chipped * painted, (0.27, 0.25, 0.22))
    # Rust, in patches of chips, more of it by its edges and in its nooks.
    patches = ramp(0.55, 0.75, skin.lumps(at * 0.45, 31))
    flecks = ramp(0.6, 0.66, skin.lumps(at * 2.6, 41, octaves=4))
    coat.lay(0.75 * patches * flecks * np.where(painted, 1.0, 0.4), (0.13, 0.066, 0.032))
    # The ground's dirt on its feet.
    feet_up = coat.place[:, 2] - (HIP.z - THIGH - SHIN - ANKLE)
    on_foot = coat.part == n["foot_R"]
    coat.lay(on_foot * 0.6 * ramp(2.2, 0.0, feet_up) * (0.4 + 0.8 * skin.lumps(at * 0.9, 51)), (0.085, 0.066, 0.045))
    # Seams, slots and louvres are dark, and what is shut in from the light is grimy.
    coat.colour *= (1.0 - 0.88 * np.where(coat.behind > 0, coat.behind, ramp(0.012, 0.04, -coat.height)))[:, None]
    coat.colour *= (0.42 + 0.58 * np.clip(coat.sky, 0.0, 1.0) ** 0.7)[:, None]


def readable(copy, middle_at, across):
    """Turns the lettering on the face of `copy`, a mirror image of the part it is laid out as, the right way round again: the
    face whose middle is nearest `middle_at` (the right part's frame) shows the picture mirrored along `across` (0 x, 1 y)."""
    mesh = copy.data
    at = Vector(middle_at) * LEFT
    face = min((p for p in mesh.polygons), key=lambda p: (p.center - at).length)
    uv = mesh.uv_layers.active.data
    corners = {k: mesh.vertices[mesh.loops[k].vertex_index].co for k in face.loop_indices}
    theirs = {}
    for k, p in corners.items():
        other = p.copy()
        other[across] = 2 * at[across] - p[across]
        twin = min(corners, key=lambda j: (corners[j] - other).length)
        assert (corners[twin] - other).length < 0.02, f"{copy.name}: the lettered face is not alike on both sides"
        theirs[k] = uv[twin].uv.copy()
    for k, found in theirs.items():
        uv[k].uv = found


if "--plain" not in argv:
    left = [pair[0] for pair in (shoulders, uppers, fores, fists, opens, closeds, thighs, shins, feet)]
    right = [pair[1] for pair in (shoulders, uppers, fores, fists, opens, closeds, thighs, shins, feet)]
    drawn = [torso_obj, missiles[0], head_obj, *right, gun_obj, barrels_obj]
    fine = lambda of: 0.45 if of.name in ("barrels_R", "open_R", "closed_R") else 1.0
    surface.unwrap(
        drawn,
        {o.name: [o] for o in drawn},
        UNLIT,
        apart=NUMBERED,
        # The grilles on its back lie in frames that keep the light off them, but are seen as plainly as the rest.
        coarse=lambda p, normal: 2.0 if normal.y < -0.9 and p.y < -5.0 and (3.9 < abs(p.x) < 5.6 and 9.5 < p.z < 13.3 or abs(p.x) < 1.3 and 4.8 < p.z < 7.3) else 1.0,
        quarters=True,
    )
    for copy, source in zip(left, right):
        assert surface.copy_uvs(source, copy), copy.name
    readable(shoulders[0], (3.475, -0.5, 0.4), 1)
    readable(thighs[0], (0.1, -2.76, -7.675), 0)
    baked = surface.Bake([([o], []) for o in drawn], [rough for _, _, rough in FINISHES], UNLIT, SIDE, size=SCALE)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))
    picture = baked.coat([colour for _, colour, _ in FINISHES], colours, keep=arg("--keep"))
    skin.dress(objects, [m for k, m in enumerate(MATERIALS) if k not in UNLIT], picture)

# --------------------------------------------------------------------------------------------------
# Its large plates, cut up so that a shell's dent has corners to press in; what is flat stays flat. It comes after
# the pictures are laid out, which keeps each plate in one piece of them.
# --------------------------------------------------------------------------------------------------
DENT_GRID = 1.8  # metres between the corners, a little under a shell dent's breadth
PLATE_AREA = 6.0  # square metres; smaller faces are left as they are


def cut_up(obj):
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    large = {face for face in bm.faces if face.calc_area() >= PLATE_AREA}
    while True:
        long = {edge for face in large if face.is_valid for edge in face.edges if edge.calc_length() > DENT_GRID}
        if not long:
            break
        bmesh.ops.subdivide_edges(bm, edges=list(long), cuts=1, use_grid_fill=True)
        large = {face for face in bm.faces if face.calc_area() >= 0.5 * DENT_GRID**2 and any(edge.calc_length() > DENT_GRID for edge in face.edges)}
    bmesh.ops.triangulate(bm, faces=[face for face in bm.faces if len(face.verts) > 4])
    bm.to_mesh(obj.data)
    bm.free()


for obj in objects:
    cut_up(obj)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
triangles = lambda o: sum(len(p.vertices) - 2 for p in o.data.polygons)
print("tris:", sum(map(triangles, objects)), ", ".join(f"{o.name} {triangles(o)}" for o in objects if not o.name.startswith("missile")))
print("wrote", OUT)
