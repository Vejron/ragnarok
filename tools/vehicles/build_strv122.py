"""
Builds the Strv 122 (the Swedish Stridsvagn 122, a Leopard 2 with a wedge of add-on armour on its turret)
and exports it to client/public/models/strv122.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_strv122.py -- \
        [--out client/public/models/strv122.glb] [--preview DIR]

Everything is procedural and flat-shaded, a few thousand triangles in all.

Conventions (as build_tank.py)
  * Blender: Z up, the gun points along +Y, the tank's right hand side is +X. The glTF exporter turns
    that into Y up, gun along -Z, which is the game's vehicle frame, so a game point (x, y, z) is
    Blender (x, -z, y).
  * Origin is the centre of the hull's bounding box (3.54 x 1.35 x 7.72 m, the real tank's size,
    STRV122_HALF_EXTENTS). The ground is STRV122_RIDE_HEIGHT (1.18 m) below it.
  * The shape is the real one's: a long flat glacis from a low nose, a full-width hull with the side
    skirts hung over seven road wheels a side (sprocket at the back where the engine is, idler at the
    front, four return rollers), and a wedge turret: a narrow front flaring through angled add-on cheeks
    to the full width, a deep bustle behind with a stowage bin, the commander's cupola and machine gun on
    the right at the back of the roof, a periscope block behind the gunner's sight, and a 120 mm
    smoothbore with a thermal sleeve, a fume extractor and a muzzle reference sensor.
  * `PROFILE` is the hull's side outline the game drives on and shoots at (`PROFILE` in
    crates/shared/src/vehicles/strv122.rs): the hull is drawn to it exactly.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the hull
      `track_L`, `track_R`  each side's track, its uv's u round the loop in links: the game scrolls its
                        texture as the side rolls (`track` in common.py)
      `wheel_L_<n>`     the left track's seven road wheels (0 to 6, front first), sprocket (7) and idler (8),
                        origin on the axle: the game rolls them about X
      `wheel_R_<n>`     the same on the right
      `turret`          origin on the turret ring (the game's STRV122_TURRET_PIVOT); the game yaws it
      `gun`             child of `turret`, origin on the ring too; the game pitches it and slides it back in recoil
      `mg`, `mg_gun`    the roof machine gun on its pintle (STRV122_MG_AT): the post turns, the gun on it nods
  * Materials: `paint` is camouflaged per tank at runtime; `dark` (tracks, tyres, glass, grilles),
    `metal` (barrel, fittings) and `steel` (lamps, shackles) keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from common import MATERIALS, Part, arg, export, material, track, track_loops, tracked_preview

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/strv122.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with STRV122_* in crates/shared/src/vehicles/strv122.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.18  # the ground below the origin
TURRET_PIVOT = Vector((0.0, 0.3, 1.075))  # game [0, 1.075, -0.3]: +Z in the game is backwards
BARREL_LENGTH = 5.8
MG_AT = Vector((0.55, -0.45, 0.55))  # game turret frame [0.55, 0.55, 0.45]
MG_LENGTH = 1.0
# The hull's side outline as (y, z): the game's `[z, y]` corners with the nose turned to +Y.
PROFILE = [(3.86, 0.0), (2.7, 0.675), (-3.55, 0.675), (-3.86, 0.2), (-3.86, -0.2), (-3.45, -0.675), (3.4, -0.675)]
NOSE_Y, NOSE_Z = PROFILE[0]
GLACIS_TOP_Y, ROOF_Z = PROFILE[1]
DECK_END_Y = PROFILE[2][0]
TAIL_Y = PROFILE[3][0]
HALF_WIDTH = 1.77  # over the skirts: the collider's
BODY_HALF = 1.69  # the upper hull, which overhangs the tracks
SKIRT_X = 1.73  # centre line of the side skirts
TRACK_X = 1.38  # centre line of each track
TRACK_WIDTH = 0.62
TRACK_PITCH = 0.18  # how far apart the pins of the Strv 122's padded links are, metres
WHEEL_RADIUS = 0.4
TRACK_THICKNESS = 0.08
TRACK_Z = WHEEL_RADIUS + TRACK_THICKNESS - RIDE  # height of the road wheels' axles
ROAD_WHEELS = tuple(2.45 - 0.82 * k for k in range(7))  # front first, close together as the real tank's are
# The idler is at the front and the sprocket drives from the back, where the engine is; both sit higher than the road wheels.
IDLER = (3.25, -0.55, 0.34)  # y, z, radius
SPROCKET = (-3.2, -0.5, 0.4)
TUB_HALF = TRACK_X - TRACK_WIDTH / 2  # the lower hull's side plates meet the inner faces of the tracks

GLACIS_SLOPE = (ROOF_Z - NOSE_Z) / (NOSE_Y - GLACIS_TOP_Y)  # rise per metre going back
GLACIS = math.atan(GLACIS_SLOPE)


def glacis_z(y):
    """Height of the glacis at `y`."""
    return NOSE_Z + (NOSE_Y - y) * GLACIS_SLOPE


# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

MATERIALS[:] = [
    material("paint", (0.3, 0.36, 0.24)),
    material("dark", (0.1, 0.1, 0.1)),
    material("metal", (0.2, 0.22, 0.19)),
    material("steel", (0.6, 0.6, 0.56)),
]
PAINT, DARK, METAL, STEEL = range(4)


def plan(part, bottom, top, z0, z1, mat):
    """A solid with the plan outline `bottom` (x, y) at height z0 and `top` at z1, point for point: a
    leaning side where they differ."""
    a = [part.bm.verts.new((x, y, z0)) for x, y in bottom]
    b = [part.bm.verts.new((x, y, z1)) for x, y in top]
    faces = [part.bm.faces.new(a), part.bm.faces.new(b[::-1])]
    for i in range(len(a)):
        j = (i + 1) % len(a)
        faces.append(part.bm.faces.new((a[i], a[j], b[j], b[i])))
    for face in faces:
        face.material_index = mat


# --------------------------------------------------------------------------------------------------
# Hull
# --------------------------------------------------------------------------------------------------
hull = Part("hull")
# The lower hull between the tracks, to the game's outline.
hull.prism(PROFILE, -TUB_HALF, TUB_HALF, PAINT)
# The upper hull over the tracks: the glacis, the long flat roof and the bevel down to the tail.
hull.prism([PROFILE[0], PROFILE[1], PROFILE[2], PROFILE[3], (TAIL_Y, NOSE_Z)], -BODY_HALF, BODY_HALF, PAINT)
# On the glacis: the add-on armour's rail, a bundle of tow cables, two headlamps and the driver's periscopes.
hull.box((0.0, 3.5, glacis_z(3.5) + 0.04), (2.9, 0.12, 0.08), PAINT, rx=-GLACIS)
for x in (-0.7, 0.7):
    hull.box((x, 3.0, glacis_z(3.0) + 0.05), (1.0, 0.07, 0.06), DARK, rx=-GLACIS)
for x in (-1.3, 1.3):
    hull.box((x, 3.3, glacis_z(3.3) + 0.1), (0.3, 0.22, 0.22), PAINT)
    hull.cylinder((x, 3.42, glacis_z(3.3) + 0.11), 0.08, 0.04, STEEL, axis="Y", segments=8)
for dx in (-0.2, 0.0, 0.2):
    hull.box((0.5 + dx * 1.2, 3.12, glacis_z(3.12) + 0.05), (0.16, 0.12, 0.1), PAINT, rx=-GLACIS)
    hull.box((0.5 + dx * 1.2, 3.19, glacis_z(3.19) + 0.06), (0.12, 0.02, 0.06), DARK, rx=-GLACIS)
# Towing shackles and the lamp guard on the nose.
for x in (-0.9, 0.9):
    hull.box((x, NOSE_Y + 0.02, NOSE_Z - 0.1), (0.14, 0.07, 0.24), STEEL)
# The driver's hatch front right of the roof, its lid open a crack, and the left hatch of the hull's ammunition.
hull.cylinder((0.5, 2.25, ROOF_Z + 0.04), 0.3, 0.08, PAINT, segments=8)
hull.cylinder((0.5, 2.25, ROOF_Z + 0.09), 0.22, 0.03, DARK, segments=8)
hull.box((-0.9, 2.2, ROOF_Z + 0.02), (0.5, 0.5, 0.04), PAINT)
# The turret ring.
hull.cylinder((TURRET_PIVOT.x, TURRET_PIVOT.y, ROOF_Z + 0.02), 1.38, 0.04, METAL, segments=16)
# The engine deck: two round grilles over the cooling fans at the back, and louvred panels between them
# and the turret.
for x in (-0.62, 0.62):
    hull.cylinder((x, -2.85, ROOF_Z + 0.025), 0.56, 0.05, PAINT, segments=12)
    hull.cylinder((x, -2.85, ROOF_Z + 0.055), 0.47, 0.02, DARK, segments=12)
    for k in range(3):
        hull.box((x, -2.85 + (k - 1) * 0.22, ROOF_Z + 0.07), (0.86, 0.04, 0.02), METAL)
    hull.box((x, -1.85, ROOF_Z + 0.03), (0.95, 0.9, 0.03), DARK)
hull.box((0.0, -3.5, ROOF_Z + 0.02), (1.8, 0.2, 0.05), PAINT)
# The rear plate: a towing hook, the tail lamps and the exhaust grille across the bevel.
hull.box((0.0, TAIL_Y - 0.06, -0.15), (0.24, 0.14, 0.14), STEEL)
for x in (-1.3, 1.3):
    hull.box((x, TAIL_Y - 0.02, 0.05), (0.18, 0.05, 0.1), STEEL)
hull.box((0.0, -3.7, 0.37), (2.4, 0.26, 0.14), DARK, rx=0.55)

track_objects = []
track_outer, track_inner = track_loops([IDLER, *((y, TRACK_Z, WHEEL_RADIUS) for y in ROAD_WHEELS), SPROCKET], TRACK_THICKNESS)
for side in (-1, 1):
    x = side * TRACK_X
    track_objects.append(track(f"track_{'L' if side < 0 else 'R'}", track_outer, track_inner, x, TRACK_WIDTH, DARK, TRACK_PITCH))
    # Four return rollers carrying the top run of the track.
    for y in (1.8, 0.4, -1.0, -2.2):
        hull.cylinder((x, y, -0.3), 0.1, 0.36, METAL, axis="X", segments=6)
    # The side skirt in six hinged panels, each with its hinge along the top, and the angled one at the front.
    for k, y in enumerate((2.55, 1.55, 0.55, -0.45, -1.45, -2.45)):
        hull.box((side * SKIRT_X, y, -0.1), (0.08, 0.98, 0.84), PAINT)
        hull.box((side * (SKIRT_X + 0.045), y, 0.3), (0.03, 0.9, 0.06), DARK)
        hull.box((side * (SKIRT_X + 0.045), y - 0.38, -0.12), (0.03, 0.05, 0.05), STEEL)
    hull.box((side * SKIRT_X, 3.4, -0.18), (0.08, 0.7, 0.7), PAINT, rx=-0.35)
    # The mud flap behind the last panel and the sprocket's guard.
    hull.box((side * TRACK_X, -3.6, -0.55), (TRACK_WIDTH + 0.1, 0.04, 0.6), DARK)
    # The fender over the front of each track and a stowage box on the rear deck beside the fan grilles.
    hull.box((side * (BODY_HALF + 0.02), 3.35, 0.33), (0.14, 1.0, 0.04), PAINT, rx=-0.3)
    hull.box((side * 1.46, -2.9, ROOF_Z + 0.16), (0.46, 0.9, 0.3), PAINT)
hull_obj = hull.build()

# --------------------------------------------------------------------------------------------------
# Wheels: a tyre, a painted dish and a bar across the hub, so that rolling can be seen.
# --------------------------------------------------------------------------------------------------
wheel_objects = []
for side, label in ((-1, "L"), (1, "R")):
    for index, y in enumerate(ROAD_WHEELS):
        wheel = Part(f"wheel_{label}_{index}", location=(side * TRACK_X, y, TRACK_Z))
        wheel.cylinder((0, 0, 0), WHEEL_RADIUS, 0.46, DARK, axis="X", segments=10)
        wheel.cylinder((0, 0, 0), WHEEL_RADIUS * 0.78, 0.52, PAINT, axis="X", segments=6)
        wheel.box((0, 0, 0), (0.55, WHEEL_RADIUS * 1.2, 0.07), METAL)
        wheel_objects.append(wheel.build())
    # The sprocket is a toothed ring, and the idler a plain small wheel.
    y, z, radius = SPROCKET
    # A little narrower than the road wheels, which it overlaps, so that their sides do not lie in one plane;
    # its bars end inside the mud flap behind it.
    wheel = Part(f"wheel_{label}_7", location=(side * TRACK_X, y, z))
    wheel.cylinder((0, 0, 0), radius, 0.44, METAL, axis="X", segments=9)
    wheel.cylinder((0, 0, 0), radius * 0.55, 0.54, PAINT, axis="X", segments=8)
    for k in range(2):
        m = Matrix.Rotation(k * math.pi / 2, 4, "X") @ Matrix.Diagonal((0.5, radius * 2.04, 0.07, 1.0))
        wheel._tag(bmesh.ops.create_cube(wheel.bm, size=1.0, matrix=m)["verts"], METAL)
    wheel_objects.append(wheel.build())
    y, z, radius = IDLER
    wheel = Part(f"wheel_{label}_8", location=(side * TRACK_X, y, z))
    wheel.cylinder((0, 0, 0), radius, 0.46, METAL, axis="X", segments=10)
    wheel.cylinder((0, 0, 0), radius * 0.6, 0.52, PAINT, axis="X", segments=8)
    wheel.box((0, 0, 0), (0.55, radius * 1.3, 0.07), METAL)
    wheel_objects.append(wheel.build())

# --------------------------------------------------------------------------------------------------
# Turret and gun. A wedge: a narrow front, add-on cheeks angled out to the full width, vertical sides,
# a sloping roof at the front and a deep bustle behind.
# --------------------------------------------------------------------------------------------------
turret = Part("turret", location=TURRET_PIVOT)
BASE, ROOF = -0.4, 0.37
base = [(-0.55, 1.42), (0.55, 1.42), (1.28, 0.62), (1.30, -0.9), (-1.30, -0.9), (-1.28, 0.62)]
top = [(-0.48, 1.12), (0.48, 1.12), (1.14, 0.5), (1.16, -0.85), (-1.16, -0.85), (-1.14, 0.5)]
plan(turret, base, top, BASE, ROOF, PAINT)
for side in (-1, 1):
    # The add-on armour: a slab laid over each of the front cheeks, stepped out from them.
    slab_base = [(side * 0.5, 1.5), (side * 0.7, 1.5), (side * 1.46, 0.64), (side * 1.3, 0.54)]
    slab_top = [(side * 0.46, 1.26), (side * 0.62, 1.26), (side * 1.26, 0.56), (side * 1.14, 0.48)]
    plan(turret, slab_base[::side], slab_top[::side], BASE + 0.03, ROOF - 0.06, PAINT)
    # The bank of four smoke dischargers on each flank, angled out.
    for k in range(4):
        turret.cylinder((side * (1.35 + 0.015 * k), 0.12 - 0.14 * k, 0.12), 0.035, 0.22, METAL, axis="X", segments=5)
    turret.box((side * 1.34, -0.15, 0.05), (0.08, 0.7, 0.22), PAINT)
# The bustle: a deep box behind the turret with a sloping top, and the stowage bin on its back.
turret.prism([(-0.85, 0.26), (-1.8, 0.2), (-1.85, -0.3), (-0.85, -0.35)], -1.08, 1.08, PAINT)
turret.box((0.0, -2.0, -0.08), (1.9, 0.2, 0.46), METAL)
turret.box((0.0, -2.12, 0.18), (1.9, 0.05, 0.05), DARK)
# The commander's cupola on the right at the back: a ring of periscopes, a hatch lid, and a ring mount
# for the roof machine gun ahead of it. The loader's hatch on the left.
turret.cylinder((0.55, -0.95, ROOF + 0.08), 0.36, 0.16, PAINT, segments=10)
turret.cylinder((0.55, -0.95, ROOF + 0.14), 0.37, 0.05, DARK, segments=10)
turret.cylinder((0.55, -0.95, ROOF + 0.19), 0.26, 0.03, METAL, segments=10)
turret.cylinder((MG_AT.x, MG_AT.y, ROOF + 0.025), 0.2, 0.05, DARK, segments=8)
turret.box((-0.55, -0.1, ROOF + 0.02), (0.6, 0.6, 0.04), PAINT)
turret.box((-0.55, -0.1, ROOF + 0.05), (0.5, 0.5, 0.02), DARK)
# The gunner's sight in its box on the front of the roof, and the commander's tall periscope block behind
# it on the left.
turret.box((0.55, 0.95, ROOF + 0.02), (0.36, 0.36, 0.2), PAINT)
turret.box((0.55, 1.13, ROOF + 0.05), (0.26, 0.02, 0.1), DARK)
turret.box((-0.45, -0.75, ROOF + 0.18), (0.5, 0.5, 0.4), PAINT)
turret.box((-0.45, -0.5, ROOF + 0.2), (0.4, 0.02, 0.18), DARK)
# The meteorological mast base and two whip aerials at the back of the roof.
for x in (-0.85, 0.9):
    turret.cylinder((x, -1.55, ROOF + 0.03), 0.04, 0.1, METAL, segments=5)
    turret.cylinder((x, -1.55, ROOF + 0.9), 0.012, 1.6, METAL, segments=4)
turret_obj = turret.build()

gun = Part("gun", parent=turret_obj)
gun.box((0.0, 1.52, 0.0), (0.75, 0.26, 0.55), PAINT)  # the mantlet
gun.cylinder((0.0, 1.68, 0.0), 0.26, 0.12, DARK, axis="Y", segments=16, smooth=True)  # the rubber cover round the barrel
sleeve_end = 4.7
gun.cylinder((0.0, (1.74 + sleeve_end) / 2, 0.0), 0.13, sleeve_end - 1.74, PAINT, axis="Y", segments=16, radius2=0.115, smooth=True)  # the thermal sleeve
gun.cylinder((0.0, 3.4, 0.0), 0.17, 0.7, METAL, axis="Y", segments=16, smooth=True)  # the fume extractor
gun.cylinder((0.0, (sleeve_end + BARREL_LENGTH) / 2, 0.0), 0.09, BARREL_LENGTH - sleeve_end, METAL, axis="Y", segments=16, radius2=0.085, smooth=True)
gun.cylinder((0.0, BARREL_LENGTH - 0.06, 0.0), 0.1, 0.12, METAL, axis="Y", segments=16, smooth=True)  # the muzzle
gun.box((0.0, BARREL_LENGTH - 0.3, 0.11), (0.1, 0.22, 0.1), DARK)  # the muzzle reference sensor
gun_obj = gun.build()

# The roof machine gun on its pintle ahead of the cupola: the post turns, the gun on it nods.
mg = Part("mg", location=MG_AT, parent=turret_obj)
mg.cylinder((0.0, 0.0, -0.1), 0.04, 0.2, METAL, segments=6)
mg.box((0.0, 0.0, -0.01), (0.13, 0.13, 0.05), METAL)
mg_obj = mg.build()

mg_gun = Part("mg_gun", parent=mg_obj)
mg_gun.box((0.0, 0.06, 0.05), (0.1, 0.5, 0.11), DARK)  # receiver
mg_gun.box((-0.13, 0.06, 0.04), (0.15, 0.26, 0.18), METAL)  # ammunition box
mg_gun.box((0.0, -0.22, 0.04), (0.18, 0.05, 0.05), DARK)  # spade grips
mg_gun.cylinder((0.0, (0.31 + MG_LENGTH) / 2, 0.05), 0.026, MG_LENGTH - 0.31, DARK, axis="Y", segments=6)
mg_gun.cylinder((0.0, MG_LENGTH - 0.05, 0.05), 0.04, 0.1, METAL, axis="Y", segments=6)  # flash hider
mg_gun_obj = mg_gun.build()

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *track_objects, turret_obj, gun_obj, mg_obj, mg_gun_obj, *wheel_objects]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 9.97, RIDE)
