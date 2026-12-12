"""
Builds the Ion (a one-seat space fighter: a ball cockpit on short pylons between two dagger-shaped wings, each
a tall brace at the back with an upper and a lower blade that lean in over the ball and run forward to points, a blaster
at each point) and exports it to client/public/models/ion.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_ion.py -- \
        [--out client/public/models/ion.glb] [--preview DIR]

Everything is procedural and flat-shaded, well under the triangle budget, like the other vehicles.

Conventions
  * Blender: Z up, the nose points along +Y, the fighter's right hand side is +X. The glTF exporter turns that
    into Y up, nose along -Z, which is the game's vehicle frame (body axes +X right, +Y up, -Z forward). A
    game position [x, y, z] is Blender (x, -z, y).
  * Origin is the middle of the ball (ION_HALF_EXTENTS, a 1.9 m box; the ball as rounds meet it is
    ION_BALL_RADIUS). Each wing meets its pylon ION_WING_X out to the side and leans in by ION_WING_SPLAY a
    metre up or down; its feet are ION_PANEL_HALF[1] below the origin, so landed the ball's middle stands that
    high over the ground.
  * Nodes the game looks up by name (`client/src/render/ion.ts`, through `plane.ts`):
      `hull`        everything fixed: the ball, its window and the pylons
      `wing_L`, `wing_R`  the wings, origin where each meets its pylon
      `gun_L`, `gun_R`, `gun_L2`, `gun_R2`  the blasters at the upper and lower points, origin on each muzzle,
                                            children of their wing
                    (ION_GUN_PIVOTS, in that order): the game slides them back in recoil and fires from there
      `cockpit`     the pilot's stick, throttle lever and dials (`common.cockpit`), drawn only from the pilot's
                    seat in first person, a child of `hull`, with `stick`, `throttle`, `lift_lever`, `needle_speed` and
                    `needle_height` under it, which the game moves
    It has no propeller, control surfaces, ring gun or bombs: `PlaneModel` leaves them out.
  * Every face is seen from outside only (the materials are one-sided): from the pilot's seat inside the ball,
    the ball and the window's dark face vanish and only the window's frame and what is outside show.
  * Materials: `paint` is tinted per fighter at runtime; `dark` (the wings'
    solar cells, the cockpit seen through the window, the engine ports), `metal` (the guns, the window's
    frame, the hatch), `dial` (the dials' faces) and `needle` (the needles) keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
from common import MATERIALS, export

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = common.arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/ion.glb")))
PREVIEW = common.arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with ION_* in crates/shared/src/vehicles/ion.rs.
# --------------------------------------------------------------------------------------------------
BALL = 0.97
WING_X = 3.1
SPLAY = 0.35
FOOT = 2.1  # ION_PANEL_HALF[1]: the wing's feet below the origin
PYLON_X = 2.05
PYLON_HALF = (1.05, 0.22, 0.22)
# Each wing's upper half as an outline of game (z, y), aft first: the brace's foot at the pylon, its top, the
# front of the flat top, the point, and the notch between the points. The lower half is the same upside down.
BLADE = [(1.0, 0.03), (1.0, FOOT), (-0.4, FOOT), (-2.8, 0.5), (-1.3, 0.03)]
THICK = 0.04  # half the wing's thickness
# The muzzles in Blender's frame, game [x, y, z] = ION_GUN_PIVOTS: upper left, upper right, lower left, lower right.
GUN_PIVOTS = [Vector((-2.925, 3.0, 0.5)), Vector((2.925, 3.0, 0.5)), Vector((-2.925, 3.0, -0.5)), Vector((2.925, 3.0, -0.5))]
WINDOW = 0.52  # the window's radius, metres

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


def material(name, rgb, alpha=1.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*rgb, alpha)
    bsdf.inputs["Roughness"].default_value = 1.0
    bsdf.inputs["Alpha"].default_value = alpha
    m.diffuse_color = (*rgb, alpha)
    # One-sided, so the pilot sees out of the ball from inside it in first person.
    m.use_backface_culling = True
    return m


MATERIALS[:] = [
    material("paint", (0.55, 0.57, 0.6)),
    material("dark", (0.06, 0.07, 0.08)),
    material("metal", (0.3, 0.31, 0.32)),
    material("dial", (0.86, 0.85, 0.8)),
    material("needle", (0.95, 0.42, 0.08)),
]
PAINT, DARK, METAL, DIAL, NEEDLE = range(5)


class Part(common.Part):
    def bar(self, a, b, width, depth, mat):
        """A bar from `a` to `b`, `width` by `depth` across."""
        a, b = Vector(a), Vector(b)
        along = b - a
        turn = along.to_track_quat("Z", "Y").to_matrix().to_4x4()
        m = Matrix.Translation((a + b) / 2) @ turn @ Matrix.Diagonal((width, depth, along.length, 1.0))
        self._tag(bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"], mat)

    def ball(self, centre, radius, mat, u=16, v=10):
        m = Matrix.Translation(centre) @ Matrix.Diagonal((radius, radius, radius, 1.0))
        self._tag(bmesh.ops.create_uvsphere(self.bm, u_segments=u, v_segments=v, radius=1.0, matrix=m)["verts"], mat)


def slab(part, points, normal, half, mat):
    """A flat plate through the convex outline `points` (Blender vectors), `half` either side along `normal`."""
    a = [part.bm.verts.new(p - normal * half) for p in points]
    b = [part.bm.verts.new(p + normal * half) for p in points]
    faces = [part.bm.faces.new(a), part.bm.faces.new(b[::-1])]
    for i in range(len(points)):
        j = (i + 1) % len(points)
        faces.append(part.bm.faces.new((a[i], a[j], b[j], b[i])))
    for face in faces:
        face.material_index = mat


def shrink(points, by):
    """The outline drawn in towards its middle, as a share of the way."""
    middle = sum(points, Vector()) / len(points)
    return [middle + (p - middle) * (1 - by) for p in points]


# --------------------------------------------------------------------------------------------------
# Hull: the ball with its window, hatch and engine ports, and the two pylons out to the panels.
# --------------------------------------------------------------------------------------------------
hull = Part("hull")
hull.ball((0, 0, 0), BALL, PAINT)

# The window on the nose: the dark inside of the cockpit, with no pale glass over it, behind a thin eight-sided
# frame, an eight-sided ring in its middle and eight thin spokes between them, all standing a little proud.
# The window is a flat face standing out of the ball, from where its rim meets the ball to just over its crown.
rim = math.sqrt(BALL * BALL - WINDOW * WINDOW)
front = BALL - 0.07
hull_window = (rim, BALL + 0.01)


def octagon(radius):
    return [(radius * math.cos(2 * math.pi * k / 8 + math.pi / 8), radius * math.sin(2 * math.pi * k / 8 + math.pi / 8)) for k in range(8)]


for ring, width in ((WINDOW, 0.05), (0.17, 0.03)):
    points = octagon(ring)
    for k in range(8):
        (xa, za), (xb, zb) = points[k], points[(k + 1) % 8]
        hull.bar((xa, front + 0.1, za), (xb, front + 0.1, zb), width, 0.05, METAL)
for (xa, za), (xb, zb) in zip(octagon(0.17), octagon(WINDOW)):
    hull.bar((xa, front + 0.1, za), (xb, front + 0.1, zb), 0.025, 0.04, METAL)

# The hatch on top and the two engine ports at the back, where the engines glow (`render/ion.ts`).
hull.cylinder((0, -0.05, BALL - 0.02), 0.32, 0.1, METAL, segments=10)
for x in (-0.26, 0.26):
    hull.cylinder((x, -BALL + 0.08, 0.0), 0.17, 0.14, DARK, axis="Y", segments=10)

# The pylons, thickening into collars where they meet the ball and the wings.
for side in (-1, 1):
    hull.box((side * PYLON_X, 0, 0), (PYLON_HALF[0] * 2, PYLON_HALF[2] * 2, PYLON_HALF[1] * 2), PAINT)
    hull.cylinder((side * (BALL - 0.02), 0, 0), 0.36, 0.22, PAINT, axis="X", segments=10)
    hull.cylinder((side * (WING_X - 0.2), 0, 0), 0.3, 0.3, PAINT, axis="X", segments=10, radius2=0.4)
hull_obj = hull.build()


class Shell(Part):
    """Faces seen from one side only, which `build` leaves facing the way they were made."""

    def face(self, points, outward, mat):
        face = self.bm.faces.new([self.bm.verts.new(p) for p in points])
        face.normal_update()
        if face.normal.dot(outward) < 0:
            face.normal_flip()
        face.material_index = mat

    def build(self):
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for m in MATERIALS:
            mesh.materials.append(m)
        obj = bpy.data.objects.new(self.name, mesh)
        obj.location = self.location
        bpy.context.scene.collection.objects.link(obj)
        return obj


# The window's face and the rim it stands out on, seen only from outside: dark from out there, while the pilot
# inside looks straight through them and sees only the frame.
shell = Shell("window")
back, face_y = hull_window
ring = [(WINDOW * math.cos(2 * math.pi * k / 16), WINDOW * math.sin(2 * math.pi * k / 16)) for k in range(16)]
shell.face([Vector((x, face_y, z)) for x, z in ring], Vector((0, 1, 0)), DARK)
for k in range(16):
    (xa, za), (xb, zb) = ring[k], ring[(k + 1) % 16]
    shell.face([Vector((xa, back, za)), Vector((xb, back, zb)), Vector((xb, face_y, zb)), Vector((xa, face_y, za))], Vector(((xa + xb) / 2, 0, (za + zb) / 2)), PAINT)
window_obj = shell.build()
window_obj.parent = hull_obj

# The pilot's cockpit (`common.cockpit`), seen only from the seat: the pilot's eye is ION_SEAT_HEADS[0].
cockpit_objs = common.cockpit(Part, hull_obj, (0.0, 0.0, -0.2), {"dark": DARK, "metal": METAL, "dial": DIAL, "needle": NEEDLE}, lift=True)

# --------------------------------------------------------------------------------------------------
# The wings: each half a thin plate leaning in from the pylon over or under the ball, dark solar cells on both faces split by ribs
# fanning out from the root, a heavy brace up its back and along its flat foot.
# --------------------------------------------------------------------------------------------------
wing_objs = {}
for name, side in (("wing_L", -1), ("wing_R", 1)):
    wing = Part(name, location=(side * WING_X, 0, 0))
    for up in (1, -1):
        # A game (z, y) on this half in the wing's own Blender frame: leaning in by SPLAY a metre up or down.
        at = lambda z, y: Vector((-side * abs(y) * SPLAY, -z, up * y))
        normal = Vector((side, 0, up * SPLAY)).normalized()
        outline = [at(z, y) for z, y in BLADE]
        slab(wing, outline, normal, THICK, PAINT)
        cells = shrink(outline, 0.12)
        slab(wing, cells, normal, THICK + 0.015, DARK)
        root = at(0.6, 0.25)
        face = normal * (THICK + 0.03)
        for z, y in ((0.6, FOOT), (-0.4, FOOT), (-1.6, 1.3), (-2.6, 0.6), (-1.5, 0.2)):
            tip = root + (at(z, y) - root) * 0.94
            for sign in (-1, 1):
                wing.bar(root + face * sign, tip + face * sign, 0.05, 0.03, PAINT)
        # The brace up the back and the foot along the bottom (or the top), standing proud of the plate.
        wing.bar(at(1.0, 0.0), at(1.0, FOOT - 0.06), 0.22, 0.16, PAINT)
        wing.bar(at(1.05, FOOT - 0.06), at(-0.45, FOOT - 0.06), 0.16, 0.12, PAINT)
    wing.cylinder((side * 0.05, 0, 0), 0.34, 0.2, PAINT, axis="X", segments=10)
    wing_objs[side] = wing.build()
    wing_objs[side].parent = hull_obj

# --------------------------------------------------------------------------------------------------
# The blasters at the wing points, each a housing on the blade and a barrel out to its muzzle. Each is a
# child of its wing, placed in the wing's frame, so it comes off with it.
# --------------------------------------------------------------------------------------------------
fixed_guns = []
for name, pivot in zip(("gun_L", "gun_R", "gun_L2", "gun_R2"), GUN_PIVOTS):
    wing_obj = wing_objs[-1 if pivot[0] < 0 else 1]
    gun = Part(name, location=Vector(pivot) - wing_obj.location)
    gun.cylinder((0, -0.55, 0), 0.06, 1.1, METAL, axis="Y", segments=8)
    gun.box((0, -0.95, 0), (0.2, 0.5, 0.2), METAL)
    gun.cylinder((0, -0.02, 0), 0.04, 0.06, DARK, axis="Y", segments=8)
    fixed_guns.append(gun.build())
    fixed_guns[-1].parent = wing_obj


# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *cockpit_objs, window_obj, *wing_objs.values(), *fixed_guns]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("wrote", OUT)


# --------------------------------------------------------------------------------------------------
# Preview renders (optional)
# --------------------------------------------------------------------------------------------------
def preview(directory):
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.render.resolution_x, scene.render.resolution_y = 900, 520
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    mid = Vector((0, 0.0, 0.0))
    views = {
        "side": ("ORTHO", Vector((14, 0.0, 0.0)), mid, 7.5),
        "top": ("ORTHO", Vector((0, 0.0, 14)), mid, 8.5),
        "front": ("ORTHO", Vector((0, 14, 0.0)), mid, 8.5),
        "three": ("PERSP", Vector((7.5, 9.0, 3.5)), mid, 0),
        "rear": ("PERSP", Vector((-6.5, -9.0, 3.0)), mid, 0),
    }
    for name, (kind, pos, target, scale) in views.items():
        cam_data.type = kind
        if kind == "ORTHO":
            cam_data.ortho_scale = scale
        cam.location = pos
        cam.rotation_euler = (target - pos).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


if PREVIEW:
    preview(PREVIEW)
    common.cockpit_preview(PREVIEW, (0.0, 0.0, -0.2))
