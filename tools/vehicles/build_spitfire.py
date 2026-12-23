"""
Builds the Spitfire from a ready-made low-poly model and exports it to client/public/models/spitfire.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_spitfire.py -- \
        [--out client/public/models/spitfire.glb] [--preview DIR]

The source, in tools/vehicles/spitfire/, is "Spitfire P7370"
(https://sketchfab.com/3d-models/spitfire-p7370-59c1b44c30234a41a81acb799dfa252e) by Ramhat
(https://sketchfab.com/Ramhat), licensed under CC-BY-NC-SA-4.0
(http://creativecommons.org/licenses/by-nc-sa/4.0/), as the model built from it therefore is: about 6,000
triangles in one mesh, painted by one picture. Its mesh, its own normals and its picture are used as they are;
what this script changes is:
  * Frame: ours = SCALE * (-x, -y, z) + OFFSET, from the source as Blender imports it (nose along -y, wheels on
    z = 0), at the real one's span. It flies level in this frame: on the ground it sits back on its tail wheel.
  * Parts: the wings, the propeller with its spinner, the wheels with their legs, the cannon and the control
    surfaces come apart from the airframe, the cuts closed. The landing flaps, drawn lowered, are up.
  * Picture: the roundels and the fin flash are painted over with the camouflage round them, and it is half the
    size. The Quest cuts it into four and paints each vertex from one of them, so triangles are cut along those
    lines. The source's normal and roughness pictures are left out.
  * The canopy's panes, painted on the source, are glass over a cockpit of ours.
  * Four bombs of ours hang under the belly.

Conventions
  * Blender: Z up, the nose points along +Y, the right hand side is +X. The glTF exporter turns that into Y up,
    nose along -Z, which is the game's vehicle frame. A game position [x, y, z] is Blender (x, -z, y).
  * Nodes the game looks up by name are the triplane's (build_plane.py), but for its ring gun, and:
      `gear_L`, `gear_R`  a wheel with its leg, origin on the leg's hinge, a child of its side's wing: the game
                          folds it out into the wing (`looks::gear`)
    The guns are children of the wings too.
  * Materials: `camo` is the source's picture; `glass` is drawn translucent; the rest keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
from common import MATERIALS, Part, arg, export, islands, keep_normals, rebase, restore_normals

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/spitfire.glb")))
PREVIEW = arg("--preview")
SOURCE = os.path.join(HERE, "spitfire", "scene.gltf")

# --------------------------------------------------------------------------------------------------
# Dimensions. The source's are in its own units; `at` puts them in our frame, metres.
# --------------------------------------------------------------------------------------------------
SCALE = 1.312  # an 11.24 m span
OFFSET = Vector((0.0, -0.9 * SCALE, -1.5 * SCALE))


def at(x, y, z):
    """A point of the source in our frame."""
    return Vector((-x, -y, z)) * SCALE + OFFSET


def game(p):
    """A point of Blender's in the game's frame."""
    return tuple(round(c, 3) for c in (p[0], p[2], -p[1]))


# Where the wings come off the fuselage (SPITFIRE_WING_ROOT), and the spinner off the cowling.
WING_CUT = 0.44
SPINNER_CUT = -3.255
PROP_HUB = at(0.0, -3.335, 1.553)
MUZZLE = (1.549, -2.791, 1.105)
RUDDER_HINGE = at(0.0, 3.14, 1.8)
ELEVATOR_HINGE = at(0.0, 3.045, 1.778)
# The landing flaps, drawn lowered, are turned up about this line along the wing.
FLAP_HINGE = (-0.5, 1.03)
FLAP_UP = math.radians(36.0)
# A wheel's leg: its hinge in the wing, where the wheel's end of it is when it is down, and where that is
# folded into its well, lying along the wing's slope (its rise for each unit out).
LEG_HINGE = (0.56, -1.515, 0.985)
LEG_DOWN = (0.635, -1.656, 0.21)
LEG_UP = (1.29, -1.255, 1.0)
WING_RISE = 0.115
# The pilot's eye (SPITFIRE_SEAT_HEADS[0]) and the middle of the bomb rack (SPITFIRE_BOMB_PIVOT), game (x, y, z).
EYE = (0.0, 0.58, 0.72)
BOMB_PIVOT = Vector((0.0, -0.1, -0.93))
# The inside of the cockpit: from the front bulkhead to the back one, and its floor, in the source's units.
WELL = (-0.86, -0.02, 1.32)

# Texels across the source's picture, and across ours, which the Quest cuts into tiles of TILE.
SOURCE_SIDE, SIDE, TILE = 4096, 2048, 1024
# The markings painted out, in texels of the source's picture from its top left: the roundels (middle, radius) on
# the wings, the sides and by the canopy, and the fin's flashes (left, top, right, bottom).
ROUNDELS = [(3200, 1086, 238), (3218, 2511, 238), (1337, 1775, 172), (2241, 1145, 172), (1164, 940, 34)]
FLASHES = [(1960, 52, 2200, 260), (1060, 2668, 1296, 2876)]

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

MATERIALS[:] = [
    common.material("camo", (1.0, 1.0, 1.0)),
    common.material("dark", (0.045, 0.05, 0.05)),
    common.material("metal", (0.24, 0.26, 0.23)),
    common.material("glass", (0.62, 0.84, 0.92)),
    common.material("dial", (0.86, 0.85, 0.8)),
    common.material("needle", (0.95, 0.42, 0.08)),
    common.material("cockpit_green", (0.17, 0.23, 0.15)),
]
CAMO, DARK, METAL, GLASS, DIAL, NEEDLE, GREEN = range(7)

bpy.ops.import_scene.gltf(filepath=SOURCE)
source = next(o for o in scene.objects if o.type == "MESH")


# --------------------------------------------------------------------------------------------------
# The picture, without the air force's markings
# --------------------------------------------------------------------------------------------------
def paint_over(rgb, mask):
    """Paints the texels of `rgb` in `mask` over with the two colours of camouflage round them: the edges between
    the two run on through it, as smoothly as they can."""
    rows, columns = np.nonzero(mask)
    pad = 60
    y0, y1 = max(rows.min() - pad, 0), rows.max() + pad
    x0, x1 = max(columns.min() - pad, 0), columns.max() + pad
    view, hidden = rgb[y0:y1, x0:x1], mask[y0:y1, x0:x1]
    light = view @ np.array([0.3, 0.59, 0.11], dtype=np.float32)
    # What is round it that is camouflage: not the lettering, and not bright.
    known = ~hidden & (light < 0.32)
    split = 0.5 * (np.percentile(light[known], 8) + np.percentile(light[known], 92))
    pale = light > split
    # Worked out on every fourth texel: each hidden one the mean of its neighbours, over and over.
    step = 4
    field = np.where(known, pale, 0.5)[::step, ::step].astype(np.float32)
    fixed = known[::step, ::step]
    for _ in range(6000):
        around = np.pad(field, 1, mode="edge")
        mean = 0.25 * (around[:-2, 1:-1] + around[2:, 1:-1] + around[1:-1, :-2] + around[1:-1, 2:])
        field = np.where(fixed, field, mean)
    h, w = light.shape
    rows, columns = np.arange(h) / step, np.arange(w) / step
    r0, c0 = np.minimum(rows.astype(int), field.shape[0] - 2), np.minimum(columns.astype(int), field.shape[1] - 2)
    fr, fc = (rows - r0)[:, None], (columns - c0)[None, :]
    smooth = (field[r0][:, c0] * (1 - fr) + field[r0 + 1][:, c0] * fr) * (1 - fc) + (field[r0][:, c0 + 1] * (1 - fr) + field[r0 + 1][:, c0 + 1] * fr) * fc
    t = np.clip((smooth - 0.47) / 0.06, 0.0, 1.0)[..., None]
    one, other = np.median(view[known & ~pale], axis=0), np.median(view[known & pale], axis=0)
    view[hidden] = (one * (1 - t) + other * t)[hidden]


def grown(mask, by):
    for _ in range(by):
        mask = mask | np.roll(mask, 1, 0) | np.roll(mask, -1, 0) | np.roll(mask, 1, 1) | np.roll(mask, -1, 1)
    return mask


picture = next(i for i in bpy.data.images if "baseColor" in i.name or "baseColor" in i.filepath)
assert tuple(picture.size) == (SOURCE_SIDE, SOURCE_SIDE), f"the source's picture is {tuple(picture.size)}"
texels = np.empty(SOURCE_SIDE * SOURCE_SIDE * 4, dtype=np.float32)
picture.pixels.foreach_get(texels)
texels = texels.reshape(SOURCE_SIDE, SOURCE_SIDE, 4)
# From the top left, as the markings are given.
rgb = texels[::-1, :, :3]
ys, xs = np.mgrid[0:SOURCE_SIDE, 0:SOURCE_SIDE]
for x, y, radius in ROUNDELS:
    disc = (xs - x) ** 2 + (ys - y) ** 2 <= radius**2
    assert np.ptp(rgb[disc], axis=0).max() > 0.3, f"no roundel at {x}, {y}"
    paint_over(rgb, disc)
for x0, y0, x1, y1 in FLASHES:
    box = np.zeros((SOURCE_SIDE, SOURCE_SIDE), bool)
    part = rgb[y0:y1, x0:x1]
    box[y0:y1, x0:x1] = np.ptp(part, axis=2) > 0.2
    box[y0:y1, x0:x1] |= part.min(axis=2) > 0.6
    assert box.sum() > 15_000, f"no flash at {x0}, {y0}"
    paint_over(rgb, grown(box, 6))
picture.pixels.foreach_set(texels.ravel())
picture.scale(SIDE, SIDE)
picture.pack()
picture.name = "camo"
tree = MATERIALS[CAMO].node_tree
image_node = tree.nodes.new("ShaderNodeTexImage")
image_node.image = picture
tree.links.new(image_node.outputs["Color"], tree.nodes["Principled BSDF"].inputs["Base Color"])

# --------------------------------------------------------------------------------------------------
# The mesh in our frame, its corners joined
# --------------------------------------------------------------------------------------------------
world = source.matrix_world.copy()
source.parent = None
source.matrix_world = Matrix.Translation(OFFSET) @ Matrix.Diagonal((-SCALE, -SCALE, SCALE, 1.0)) @ world
for obj in [o for o in scene.objects if o is not source]:
    bpy.data.objects.remove(obj, do_unlink=True)
bpy.context.view_layer.objects.active = source
source.select_set(True)
bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
keep_normals(source)
source.data.materials.clear()
for m in MATERIALS:
    source.data.materials.append(m)

whole = bmesh.new()
whole.from_mesh(source.data)
bmesh.ops.remove_doubles(whole, verts=whole.verts, dist=1e-4)


def is_pane(bm):
    """Which faces of `bm` are painted as the canopy's panes: pale blue, on the hood."""
    uv = bm.loops.layers.uv.active
    side = picture.size[0]
    pixels = np.empty(side * side * 4, dtype=np.float32)
    picture.pixels.foreach_get(pixels)
    pixels = pixels.reshape(side, side, 4)
    low, high = at(0.45, 1.0, 1.75), at(-0.45, -1.2, 2.2)

    def pane(face):
        middle = face.calc_center_median()
        if not all(low[i] < middle[i] < high[i] for i in range(3)):
            return False
        corners = [loop[uv].uv for loop in face.loops]
        seen = 0
        weights = [(a / 8, b / 8, 1 - (a + b) / 8) for a in range(1, 7) for b in range(1, 8 - a)]
        for w in weights:
            u, v = (sum(k * c[i] for k, c in zip(w, corners)) for i in range(2))
            r, g, b, _ = pixels[min(int(v * side), side - 1), min(int(u * side), side - 1)]
            seen += b > r * 1.35 and b > 0.4
        return seen > 0.75 * len(weights)

    return [face for face in bm.faces if pane(face)]


panes = is_pane(whole)
assert len(panes) == 36, f"{len(panes)} faces of the canopy are panes"
for face in panes:
    face.material_index = GLASS
joined = bpy.data.meshes.new("whole")
whole.to_mesh(joined)
whole.faces.ensure_lookup_table()
pieces = []
for faces, low, high in islands(joined):
    # Back in the source's units, for telling them apart.
    a, b = (low - OFFSET) / SCALE, (high - OFFSET) / SCALE
    pieces.append((faces, Vector((min(-a.x, -b.x), -b.y, a.z)), Vector((max(-a.x, -b.x), -a.y, b.z))))
assert len(pieces) == 36, f"the source is in {len(pieces)} pieces"


def picked(count, wanted):
    """The faces of the `count` pieces whose bounds (low, high) in the source `wanted` says yes to."""
    found = [faces for faces, low, high in pieces if wanted(low, high)]
    assert len(found) == count, f"{len(found)} pieces, not {count}"
    return [face for faces in found for face in faces]


def cut_out(faces):
    """A copy of only `faces` of the source."""
    keep = set(faces)
    bm = whole.copy()
    bm.faces.ensure_lookup_table()
    bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.index not in keep], context="FACES")
    return bm


def halve(bm, point, normal, cap=DARK):
    """Cuts away what of `bm` is on the side of the plane through `point` that `normal` points to, and closes the
    cut with `cap`."""
    geometry = [*bm.verts, *bm.edges, *bm.faces]
    cut = bmesh.ops.bisect_plane(bm, geom=geometry, plane_co=point, plane_no=normal, clear_outer=True, dist=1e-5)["geom_cut"]
    edges = [e for e in cut if isinstance(e, bmesh.types.BMEdge) and len(e.link_faces) == 1]
    if not edges:
        return []
    filled = [f for f in bmesh.ops.triangle_fill(bm, edges=edges, use_beauty=True, use_dissolve=False, normal=normal)["geom"] if isinstance(f, bmesh.types.BMFace)]
    shade = bm.loops.layers.float_vector["shade"]
    for face in filled:
        face.normal_update()
        if face.normal.dot(normal) < 0:
            face.normal_flip()
        face.material_index = cap
        for loop in face.loops:
            loop[shade] = normal
    return filled


def add(bm, other):
    """Puts a copy of `other` into `bm`, and gives back its faces there."""
    spare = bpy.data.meshes.new("spare")
    other.to_mesh(spare)
    before = len(bm.faces)
    bm.from_mesh(spare)
    bpy.data.meshes.remove(spare)
    bm.faces.ensure_lookup_table()
    return bm.faces[before:]


def turned(bm, centre, turn):
    """Turns `bm`, and the normals it keeps, about `centre`."""
    bmesh.ops.transform(bm, matrix=Matrix.Translation(centre) @ turn.to_4x4() @ Matrix.Translation(-centre), verts=bm.verts)
    shade = bm.loops.layers.float_vector["shade"]
    for face in bm.faces:
        for loop in face.loops:
            loop[shade] = turn @ loop[shade]


def tile_apart(bm):
    """Cuts the painted faces of `bm` along the lines the Quest cuts the picture by, and draws each one's corners
    in just off the lines."""
    uv, place = bm.loops.layers.uv.active, bm.verts.layers.float_vector.new("place")
    # Only faces apart can be laid out as they are on the picture.
    bmesh.ops.split_edges(bm, edges=bm.edges)
    painted = [f for f in bm.faces if f.material_index == CAMO]
    for vert in bm.verts:
        vert[place] = vert.co
    for face in painted:
        for loop in face.loops:
            loop.vert.co = (*loop[uv].uv, 0.0)
    tiles = SIDE // TILE
    for axis in range(2):
        for line in range(1, tiles):
            faces = [f for f in bm.faces if f.material_index == CAMO]
            geometry = [*{v for f in faces for v in f.verts}, *{e for f in faces for e in f.edges}, *faces]
            normal = Vector((1.0, 0.0, 0.0) if axis == 0 else (0.0, 1.0, 0.0))
            bmesh.ops.bisect_plane(bm, geom=geometry, plane_co=normal * (line / tiles), plane_no=normal, dist=1e-7)
    margin = 0.75 / SIDE
    for face in bm.faces:
        if face.material_index != CAMO:
            continue
        middle = sum((loop[uv].uv for loop in face.loops), Vector((0.0, 0.0))) / len(face.loops)
        tile = [math.floor(min(max(c, 0.0), 0.99999) * tiles) for c in middle]
        for loop in face.loops:
            assert all(tile[i] / tiles - 2e-3 <= loop[uv].uv[i] <= (tile[i] + 1) / tiles + 2e-3 for i in range(2)), "a face across two tiles"
            loop[uv].uv = [min(max(loop[uv].uv[i], tile[i] / tiles + margin), (tile[i] + 1) / tiles - margin) for i in range(2)]
    for vert in bm.verts:
        vert.co = vert[place]
    bm.verts.layers.float_vector.remove(place)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)


def finished(bm, name, origin=(0.0, 0.0, 0.0), parent=None):
    """The object made of `bm`, whose origin is at `origin`, under `parent`."""
    tile_apart(bm)
    bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 3])
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    for m in MATERIALS:
        mesh.materials.append(m)
    obj = bpy.data.objects.new(name, mesh)
    scene.collection.objects.link(obj)
    for face in mesh.polygons:
        face.use_smooth = True
    rebase(obj, origin)
    restore_normals(obj)
    if parent:
        obj.parent = parent
        obj.location = Vector(origin) - parent.matrix_world.translation
    bpy.context.view_layer.update()
    return obj


def wide(low, high):
    return high.x - low.x


airframe = max(pieces, key=lambda piece: len(piece[0]))[0]

# --------------------------------------------------------------------------------------------------
# The fuselage: the airframe without its wings and its spinner, and what is fixed to it
# --------------------------------------------------------------------------------------------------
RIGHT, AHEAD, UP = Vector((1.0, 0.0, 0.0)), Vector((0.0, 1.0, 0.0)), Vector((0.0, 0.0, 1.0))
hull = cut_out(airframe)
halve(hull, at(-WING_CUT, 0.0, 0.0), RIGHT)
halve(hull, at(WING_CUT, 0.0, 0.0), -RIGHT)
halve(hull, at(0.0, SPINNER_CUT, 0.0), AHEAD)

# The cockpit's inside: a copy of the skin round it, cut off by two bulkheads and a floor, seen from inside.
front, back, floor = WELL
inside = hull.copy()
halve(inside, at(0.0, front, 0.0), AHEAD, GREEN)
halve(inside, at(0.0, back, 0.0), -AHEAD, GREEN)
halve(inside, at(0.0, 0.0, floor), -UP, GREEN)
bmesh.ops.delete(inside, geom=[f for f in inside.faces if f.material_index == GLASS], context="FACES")
shade = inside.loops.layers.float_vector["shade"]
inside.normal_update()
drawn_in = {v: v.co - v.normal * 0.012 for v in inside.verts}
for vert, co in drawn_in.items():
    vert.co = co
bmesh.ops.reverse_faces(inside, faces=inside.faces)
inside.normal_update()
sill = at(0.0, 0.0, 1.8).z
for face in inside.faces:
    # The canopy's frames are dark, the rest of it the green of the inside of an aircraft.
    face.material_index = DARK if face.calc_center_median().z > sill else GREEN
    for loop in face.loops:
        loop[shade] = face.normal

fixed = picked(6, lambda low, high: 1.55 < low.z and high.z < 1.7 and high.y < -2.1)  # the exhausts
fixed += picked(1, lambda low, high: wide(low, high) > 2.2 and 2.3 < low.y < 2.5)  # the tailplane
fixed += picked(1, lambda low, high: high.z > 2.55 and high.y < 0.5)  # the aerial mast
fixed += picked(3, lambda low, high: low.y > 2.7 and high.z < 1.45)  # the tail wheel
add(hull, cut_out(fixed))
add(hull, inside)
hull_obj = finished(hull, "hull")

# --------------------------------------------------------------------------------------------------
# The wings, with their cannon, ailerons and wheels
# --------------------------------------------------------------------------------------------------
def frame_of(along, out):
    """The turn whose x runs `along` and whose z is `out` of it, as near as square to it as can be."""
    x = along.normalized()
    z = (out - x * out.dot(x)).normalized()
    return Matrix((x, z.cross(x), z)).transposed()


everything = [hull_obj]
folded = []
for side, letter in ((-1, "L"), (1, "R")):
    # The source's own side: ours is turned half round.
    own = -side

    def here(low, high):
        return (low.x + high.x) * own > 0.5

    wing = cut_out(airframe)
    halve(wing, at(own * WING_CUT, 0.0, 0.0), RIGHT * -side)
    flap = cut_out(picked(1, lambda low, high: here(low, high) and 1.4 < wide(low, high) < 1.6 and low.y > -0.6))
    hinge = at(0.0, *FLAP_HINGE)
    turned(flap, hinge, Matrix.Rotation(-FLAP_UP, 3, "X"))
    add(wing, flap)
    # The second gun beside the cannon, faired over.
    add(wing, cut_out(picked(1, lambda low, high: here(low, high) and 1.6 < abs(low.x + high.x) / 2 < 1.8 and high.y < -2.0)))
    tip = max(abs(v.co.x) for v in wing.verts)
    root = WING_CUT * SCALE
    middle = Vector((side * (root + tip) / 2, at(0, -1.25, 0).y, at(0, 0, 1.1).z))
    wing_obj = finished(wing, f"wing_{letter}", middle, hull_obj)

    muzzle = at(own * MUZZLE[0], *MUZZLE[1:])
    gun = cut_out(picked(1, lambda low, high: here(low, high) and low.y < -2.75 and high.z < 1.2))
    gun_obj = finished(gun, f"gun_{letter}", muzzle, wing_obj)

    aileron = cut_out(picked(1, lambda low, high: here(low, high) and 1.5 < wide(low, high) < 1.65 and low.y < -0.9))
    aileron_obj = finished(aileron, f"aileron_{letter}", at(own * 2.94, -0.83, 1.245), wing_obj)

    leg = cut_out(picked(3, lambda low, high: here(low, high) and high.y < -1.4 and low.z < 0.2))
    hinge = at(own * LEG_HINGE[0], *LEG_HINGE[1:])
    down, up = (at(own * p[0], *p[1:]) - hinge for p in (LEG_DOWN, LEG_UP))
    # Down, the wheel's outer face looks out; folded, it looks up into the well.
    turn = frame_of(up, Vector((-side * WING_RISE, 0.0, 1.0))) @ frame_of(down, RIGHT * side).transposed()
    axis, angle = turn.to_quaternion().to_axis_angle()
    print(f"gear_{letter} folds {angle:.4f} rad about game", tuple(round(c, 4) for c in (axis.x, axis.z, -axis.y)), "hinge", game(hinge))
    gear_obj = finished(leg, f"gear_{letter}", hinge, wing_obj)
    everything += [wing_obj, gun_obj, aileron_obj, gear_obj]
    folded.append((gear_obj, turn))
    print(f"wing_{letter}: origin {game(middle)}, tip {tip:.3f}, muzzle {game(muzzle)}")

# --------------------------------------------------------------------------------------------------
# The propeller with its spinner, and the tail's surfaces
# --------------------------------------------------------------------------------------------------
prop = cut_out(airframe)
halve(prop, at(0.0, SPINNER_CUT, 0.0), -AHEAD)
add(prop, cut_out(picked(8, lambda low, high: high.y < -3.25 and low.y > -3.45)))
prop_obj = finished(prop, "prop", PROP_HUB, hull_obj)
rudder_obj = finished(cut_out(picked(1, lambda low, high: high.y > 3.5)), "rudder", RUDDER_HINGE, hull_obj)
elevator_obj = finished(cut_out(picked(1, lambda low, high: wide(low, high) > 2.2 and 2.8 < low.y)), "elevator", ELEVATOR_HINGE, hull_obj)
everything += [prop_obj, rudder_obj, elevator_obj]

cockpit_objs = common.cockpit(Part, hull_obj, EYE, {"dark": DARK, "metal": METAL, "dial": DIAL, "needle": NEEDLE})
everything += cockpit_objs

# --------------------------------------------------------------------------------------------------
# The bombs: the triplane's, two by two on a rack under the belly
# --------------------------------------------------------------------------------------------------
rack = Part("rack")
rack.box((0.0, BOMB_PIVOT.y, BOMB_PIVOT.z + 0.17), (0.44, 0.8, 0.09), METAL)
rack_obj = rack.build()
for k, (dx, dy) in enumerate(((-0.14, 0.22), (0.14, 0.22), (-0.14, -0.22), (0.14, -0.22))):
    b = Part(f"bomb_{k + 1}", location=BOMB_PIVOT + Vector((dx, dy, 0.05)), parent=hull_obj)
    b.cylinder((0, 0, 0), 0.075, 0.34, DARK, axis="Y", segments=8)
    b.cylinder((0, 0.22, 0), 0.075, 0.1, DARK, axis="Y", segments=8, radius2=0.02)
    b.cylinder((0, -0.22, 0), 0.075, 0.1, DARK, axis="Y", segments=8, radius2=0.03)
    b.box((0, -0.3, 0), (0.18, 0.08, 0.012), METAL)
    b.box((0, -0.3, 0), (0.012, 0.08, 0.18), METAL)
    everything.append(b.build())
rack_obj.parent = hull_obj
everything.append(rack_obj)
bpy.data.objects.remove(source, do_unlink=True)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
bpy.context.view_layer.update()
for obj in everything:
    corners = [obj.matrix_world @ v.co for v in obj.data.vertices]
    print(f"{obj.name:12} origin {game(obj.matrix_world.translation)} low {game([min(c[i] for c in corners) for i in range(3)])} high {game([max(c[i] for c in corners) for i in range(3)])}")
print("wrote", OUT)


# --------------------------------------------------------------------------------------------------
# Preview renders (optional)
# --------------------------------------------------------------------------------------------------
def preview(directory):
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "FLAT"
    scene.display.shading.color_type = "TEXTURE"
    scene.display.shading.show_cavity = True
    scene.display.shading.show_backface_culling = True
    scene.render.resolution_x, scene.render.resolution_y = 1400, 900
    scene.view_settings.exposure = 1.5
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    middle = Vector((0, -1.0, 0.0))
    views = {
        "side": ("ORTHO", Vector((30, -1.0, 0.0)), middle, 11.0),
        "top": ("ORTHO", Vector((0, -1.0, 30)), middle, 15.0),
        "three": ("PERSP", Vector((7, 9, 3.5)), middle, 0),
        "belly": ("PERSP", Vector((4, 5, -3.5)), Vector((0.4, 0.3, -0.6)), 0),
        "canopy": ("PERSP", Vector((1.9, 1.6, 1.7)), Vector((0, -0.7, 0.45)), 0),
        "root": ("PERSP", Vector((3.0, -4.5, 1.6)), Vector((0.8, -0.5, -0.4)), 0),
        "folded": ("PERSP", Vector((3.4, 3.2, -4.2)), Vector((0.9, 0.2, -0.6)), 0),
        "folded_side": ("ORTHO", Vector((0.0, 30, -0.4)), Vector((0.0, 0.0, -0.4)), 6.0),
    }
    for name, (kind, pos, target, scale) in views.items():
        cam_data.type = kind
        if kind == "ORTHO":
            cam_data.ortho_scale = scale
        if name.startswith("folded"):
            for obj, turn in folded:
                obj.rotation_euler = turn.to_euler()
        cam.location = pos
        cam.rotation_euler = (target - pos).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


if PREVIEW:
    preview(PREVIEW)
    common.cockpit_preview(PREVIEW, EYE)
