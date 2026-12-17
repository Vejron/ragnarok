"""
Builds the Strv 122 (the Swedish Stridsvagn 122, a Leopard 2 with a wedge of add-on armour on its turret)
and exports it to client/public/models/strv122.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_strv122.py -- \
        [--out client/public/models/strv122.glb] [--preview DIR]

Everything is procedural and flat-shaded, a few thousand triangles in all.

Its outlines are traced from a detailed model, "Stridsvagn 122B+ (War Thunder)" by KojfDiscord, CC-BY-4.0
(https://sketchfab.com/3d-models/stridsvagn-122b-war-thunder-c3d0b95cb14441188690b0d6b74d2431), credited
in client/public/models/CREDITS.md: its hull's side and plan, its turret's sections and roof heights,
the two planes of the wedge, the bustle and its stowage, the gun's profile, and where its hatches, grilles and smoke
dischargers are. That model is not needed to build this one; keep it in tools/vehicles/sources/strv122/,
which git ignores, to trace it again.

Conventions (as build_tank.py)
  * Blender: Z up, the gun points along +Y, the tank's right hand side is +X. The glTF exporter turns
    that into Y up, gun along -Z, which is the game's vehicle frame, so a game point (x, y, z) is
    Blender (x, -z, y).
  * Origin is the centre of the hull's bounding box (STRV122_HALF_EXTENTS). The ground is
    STRV122_RIDE_HEIGHT (1.18 m) below it.
  * The shape is the real one's: a long, shallow glacis to a low nose; a flat deck; side skirts hung over
    seven road wheels a side (the sprocket at the back where the engine is, the idler at the front, both
    high), thick add-on armour on the skirts' front two thirds; and a turret low over the gun, its front a
    wedge of add-on armour split by the barrel's slot, a bustle with two stowage blocks behind, a smoke
    discharger box on each flank, the commander's hatch and sight on the right and the loader's hatch with
    the machine gun on the left.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the hull
      `track_L`, `track_R`  each side's track, its uv's u round the loop in links: the game scrolls its
                        texture as the side rolls (`track` in common.py)
      `wheel_L_<n>`     the left track's seven road wheels (0 to 6, front first), sprocket (7) and idler (8),
                        origin on the axle: the game rolls them about X
      `wheel_R_<n>`     the same on the right
      `wheel_far`       every wheel, plain, for far off (`far_wheels` in common.py)
      `turret`          origin on the turret ring (the game's STRV122_TURRET_PIVOT), level with the gun's
                        bore; the game yaws it
      `gun`             child of `turret`, origin on the ring too; the game pitches it and slides it back in recoil
      `mg`, `mg_gun`    the roof machine gun on the loader's hatch (STRV122_MG_AT): the post turns, the gun on it
                        nods. Each is one material, so the client draws each as one mesh and never merges the
                        gun into its post (`mergeParts` in models.ts).
  * Materials: `paint` is camouflaged per tank at runtime; `dark` (tracks, grilles, glass, rubber),
    `metal` (fittings, the muzzle), `steel` (lamps, shackles) and `wheel` (the running gear) keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from common import MATERIALS, Part, arg, convex, export, fit_sprocket, material, track, track_loops, tracked_preview, tracked_wheels

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/strv122.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with STRV122_* in crates/shared/src/vehicles/strv122.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.18  # the ground below the origin
TURRET_PIVOT = Vector((0.0, 0.3, 0.81))  # game [0, 0.81, -0.3]: +Z in the game is backwards
BARREL_LENGTH = 5.45
MG_AT = Vector((-0.95, -0.365, 0.94))  # game turret frame [-0.95, 0.94, 0.365]
MG_LENGTH = 0.68
BODY_HALF = 1.56  # the upper hull, over the tracks
TUB_HALF = 1.0  # the lower hull, between the tracks
# The upper hull's side outline as (y, z): the glacis from the fenders up to the deck, the deck, the
# engine deck a step higher behind the turret, and the upright tail. Ahead of the fenders only the tub's
# nose goes on.
UPPER = [(3.45, 0.2), (2.3, 0.5), (-1.3, 0.5), (-1.42, 0.62), (-3.9, 0.62), (-3.92, 0.1), (3.45, 0.1)]
# The lower hull's: the nose, the lower front plate down to the belly, the belly, and the rear plate up.
TUB = [(3.86, 0.1), (3.81, -0.14), (2.4, -0.71), (-3.25, -0.71), (-3.8, -0.45), (-3.92, 0.1), (2.3, 0.5)]
GLACIS_SLOPE = (0.5 - 0.1) / (3.86 - 2.3)  # fall per metre forward
GLACIS = math.atan(GLACIS_SLOPE)
TRACK_X = 1.38  # centre line of each track
TRACK_WIDTH = 0.62
TRACK_PITCH = 0.18  # how far apart the pins of the Strv 122's padded links are, metres
WHEEL_RADIUS = 0.4  # as the physics' and both clients' (`STRV122_WHEEL_RADIUS`), which roll them
TRACK_THICKNESS = 0.08
TRACK_Z = WHEEL_RADIUS + TRACK_THICKNESS - RIDE  # height of the road wheels' axles
WHEEL_DEPTH = 0.4  # how wide a road wheel is, metres
# The real road wheels are staggered a fifth of a metre from one side to the other, on torsion bars; both
# sides are drawn alike, halfway between. Front first.
ROAD_WHEELS = (2.43, 1.58, 0.78, 0.01, -0.83, -1.68, -2.52)
# The idler at the front and the sprocket at the back, where the engine is, both high: y, z, radius.
IDLER = (3.2, -0.29, 0.29)
SPROCKET = (-3.18, -0.29, 0.3)


def glacis_z(y):
    """Height of the glacis at `y`."""
    return 0.5 - (y - 2.3) * GLACIS_SLOPE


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
    # The running gear is plain olive, never camouflaged.
    material("wheel", (0.24, 0.28, 0.2)),
]
PAINT, DARK, METAL, STEEL, WHEEL = range(5)


# --------------------------------------------------------------------------------------------------
# Hull
# --------------------------------------------------------------------------------------------------
hull = Part("hull")
hull.prism(UPPER, -BODY_HALF, BODY_HALF, PAINT)
hull.prism(TUB, -TUB_HALF, TUB_HALF, PAINT)
# On the glacis: the driver's hatch front right with his three periscopes ahead of it, two headlamps in
# their guards at the corners, and the towing shackles on the nose.
hull.box((0.55, 2.62, glacis_z(2.62) + 0.02), (0.6, 0.55, 0.04), PAINT, rx=-GLACIS)
for dx in (-0.2, 0.0, 0.2):
    hull.box((0.55 + dx, 2.98, glacis_z(2.98) + 0.04), (0.14, 0.08, 0.08), DARK, rx=-GLACIS)
for x in (-1.22, 1.22):
    hull.box((x, 3.25, glacis_z(3.25) + 0.08), (0.26, 0.2, 0.16), PAINT)
    hull.cylinder((x, 3.36, glacis_z(3.25) + 0.08), 0.07, 0.03, STEEL, axis="Y", segments=8)
for x in (-0.6, 0.6):
    hull.box((x, 3.86, -0.05), (0.14, 0.08, 0.2), STEEL)
# The engine deck: two big round fan grilles at the back, the two smaller air intakes ahead of them, and
# the louvred exhaust grille across the tail.
for x in (-0.51, 0.51):
    hull.cylinder((x, -3.17, 0.64), 0.51, 0.04, PAINT, segments=16)
    hull.cylinder((x, -3.17, 0.665), 0.45, 0.01, DARK, segments=16)
for x in (-0.77, 0.77):
    hull.cylinder((x, -1.65, 0.53), 0.3, 0.06, PAINT, segments=12)
    hull.cylinder((x, -1.65, 0.565), 0.25, 0.01, DARK, segments=12)
hull.box((0.0, -2.4, 0.63), (1.6, 0.5, 0.02), DARK)
hull.box((0.0, -3.93, 0.35), (2.7, 0.04, 0.4), DARK)
for x in (-1.3, 1.3):
    hull.box((x, -3.95, 0.0), (0.18, 0.05, 0.1), STEEL)
hull.box((0.0, -3.95, -0.3), (0.24, 0.12, 0.14), STEEL)
# The turret ring.
hull.cylinder((TURRET_PIVOT.x, TURRET_PIVOT.y, 0.51), 1.25, 0.02, METAL, segments=16)

track_objects = []
# The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
track_wheels, SPROCKET_TEETH, TRACK_LINKS = fit_sprocket([IDLER, *((y, TRACK_Z, WHEEL_RADIUS) for y in ROAD_WHEELS), SPROCKET], len(ROAD_WHEELS) + 1, TRACK_THICKNESS, TRACK_PITCH)
SPROCKET = track_wheels[len(ROAD_WHEELS) + 1]
track_outer, track_inner = track_loops(track_wheels, TRACK_THICKNESS)
top_run = max(z for _, z in track_inner)
for side in (-1, 1):
    x = side * TRACK_X
    track_objects.append(track(f"track_{'L' if side < 0 else 'R'}", track_outer, track_inner, x, TRACK_WIDTH, DARK, TRACK_LINKS))
    # Four return rollers carrying the top run of the track.
    for y in (1.9, 0.6, -0.7, -2.0):
        hull.cylinder((x, y, top_run - 0.11), 0.1, 0.3, WHEEL, axis="X", segments=10, smooth=True)
    # The skirt: thin plates over the back third, and over the front two thirds the thick add-on armour,
    # its top stepped in and its front sloping down to the nose, in panels.
    hull.prism([(-1.2, 0.47), (-3.83, 0.58), (-3.9, 0.12), (-3.5, -0.47), (-3.3, -0.64), (-1.2, -0.64)], *sorted((side * BODY_HALF, side * 1.73)), PAINT)
    hull.prism([(-1.2, 0.47), (1.5, 0.47), (2.0, 0.38), (2.5, 0.31), (3.1, 0.21), (3.6, 0.1), (3.75, -0.02), (3.61, -0.12), (3.41, -0.3), (3.21, -0.42), (3.0, -0.54), (2.49, -0.64), (-1.2, -0.64)], *sorted((side * BODY_HALF, side * 1.82)), PAINT)
    # Its outer layer stops short of the nose, so the front corner is rounded off seen from above.
    hull.prism([(-0.75, 0.36), (1.5, 0.36), (2.0, 0.27), (2.5, 0.2), (3.1, 0.1), (3.45, 0.02), (3.45, -0.3), (3.21, -0.42), (3.0, -0.52), (-0.75, -0.52)], *sorted((side * 1.8, side * 1.97)), PAINT)
    for y in (-0.15, 0.85, 1.85, 2.8):
        hull.box((side * 1.975, y, -0.1 if y < 2 else -0.18), (0.02, 0.03, 0.75 if y < 2 else 0.55), DARK)
    hull.box((side * 1.74, -2.5, 0.0), (0.02, 0.03, 1.0), DARK)
    # The mud flap at the back of each track.
    hull.box((side * 1.4, -3.98, -0.3), (0.5, 0.03, 0.6), DARK)
hull_obj = hull.build()

# --------------------------------------------------------------------------------------------------
# Wheels: road wheels with a tyre on a dished wheel, a toothed sprocket and a spoked idler (`tracked_wheels`).
# --------------------------------------------------------------------------------------------------
wheel_objects = tracked_wheels(TRACK_X, TRACK_Z, WHEEL_RADIUS, WHEEL_DEPTH, ROAD_WHEELS, SPROCKET, IDLER, track_outer, TRACK_LINKS, TRACK_THICKNESS, SPROCKET_TEETH, DARK, WHEEL, METAL)

# --------------------------------------------------------------------------------------------------
# Turret and gun, drawn in the hull's frame and moved onto the ring: `T` turns a hull point into the turret's.
# --------------------------------------------------------------------------------------------------
turret = Part("turret", location=TURRET_PIVOT)


def T(x, y, z):
    return (x - TURRET_PIVOT.x, y - TURRET_PIVOT.y, z - TURRET_PIVOT.z)


BASE = 0.49  # the turret's floor, on the hull's roof
CHANNEL = 0.27  # half the width of the slot the gun lies in between the two halves of the wedge
MANTLET = 1.45  # the slot's back, where the gun leaves the turret


def roof(y):
    """The roof's height at y: it falls gently from the bustle to the front, where the wedge takes over."""
    return 1.30 + (1.188 - 1.30) * (y + 0.9) / 3.19


# The turret is one solid from the bustle to the wedge's point: a half on each side of the gun's slot, and
# the block between them behind it. Each half has a side that bulges out to a crease at the bore's height,
# leaning in above and below it, and its front is the wedge of add-on armour: its top one plane falling
# forward and outward from the roof, its underside one rising from the floor, meeting at a point over the gun.
for s in (-1, 1):
    points = [
        (CHANNEL, -0.9, BASE), (1.52, -0.9, BASE), (1.58, -0.9, 0.85), (1.58, -0.9, 1.1), (1.53, -0.9, 1.22), (1.3, -0.9, 1.27), (CHANNEL, -0.9, roof(-0.9)),
        (1.53, 0.0, BASE), (1.58, 0.0, 0.85), (1.57, 0.0, 1.1), (1.5, 0.0, 1.23),
        (1.35, 1.0, BASE), (1.47, 1.0, 0.85), (1.38, 1.0, 1.1), (1.32, 1.0, 1.21),
        (1.27, 1.5, BASE), (1.4, 1.5, 0.85), (1.29, 1.5, 1.1), (1.22, 1.5, roof(1.5) - 0.03),
        (1.3, 2.0, 0.85), (1.22, 2.27, 0.85),
        (CHANNEL, 2.29, roof(2.29)), (CHANNEL, 2.28, BASE), (CHANNEL, 2.93, 0.89), (CHANNEL, 2.93, 0.81),
    ]
    convex(turret, [T(s * x, y, z) for x, y, z in points], PAINT)
convex(turret, [T(x, y, z) for x in (-CHANNEL, CHANNEL) for y in (-0.9, MANTLET) for z in (BASE, roof(y))], PAINT)
# The raised plate over the middle of the roof that the hatches stand on, sloping down to the roof at its
# front and sides.
convex(turret, [T(s * x, y, z) for s in (-1, 1) for x, y, z in ((0.9, -1.25, 1.5), (0.9, 0.2, 1.5), (0.9, 0.95, 1.2), (1.3, -1.25, 1.25), (1.3, 0.3, 1.25), (0.9, -1.25, 1.2))], PAINT)
# The bustle, higher off the deck, carrying on the turret's sides and roof, and its two stowage blocks
# reaching back over the engine deck.
convex(turret, [T(s * x, y, z) for s in (-1, 1) for y, w, top in ((-0.9, 1.0, 1.3), (-2.05, 1.0, 1.29), (-2.45, 0.73, 1.24)) for x, z in ((1.5 * w, 0.68), (1.58 * w, 0.85), (1.58 * w, 1.1), (1.53 * w, 1.22), (1.3 * w, 1.27), (0.0, top))], PAINT)
for x0, x1 in ((0.08, 1.3), (-1.45, -0.08)):
    turret.box(T((x0 + x1) / 2, -2.85, 1.08), (x1 - x0, 1.0, 0.44), PAINT)
    turret.box(T((x0 + x1) / 2, -3.36, 1.0), (x1 - x0 - 0.2, 0.02, 0.2), DARK)
for s in (-1, 1):
    # The smoke dischargers: a box on each flank with two pairs of tubes looking out.
    turret.box(T(s * 1.73, -1.0, 1.02), (0.3, 0.55, 0.4), PAINT)
    for y in (-1.12, -0.88):
        for z in (0.93, 1.11):
            turret.cylinder(T(s * 1.9, y, z), 0.065, 0.06, DARK, axis="X", segments=8)
# The commander's hatch on the right, with his sight's drum behind it and its head on top; the loader's
# on the left, its ring carrying the machine gun at its outer edge.
for x in (-0.6, 0.6):
    turret.cylinder(T(x, -0.22, 1.53), 0.4, 0.14, PAINT, segments=12)
    turret.cylinder(T(x, -0.22, 1.61), 0.32, 0.04, PAINT, segments=12)
    turret.cylinder(T(x, -0.22, 1.635), 0.18, 0.01, METAL, segments=8)
for k in range(5):
    a = math.pi * (0.15 + 0.175 * k)
    turret.box(T(0.6 + 0.37 * math.cos(a), -0.22 + 0.37 * math.sin(a), 1.62), (0.1, 0.1, 0.06), DARK)
turret.cylinder(T(0.24, -0.66, 1.67), 0.18, 0.38, PAINT, segments=10)
turret.box(T(0.24, -0.66, 1.9), (0.32, 0.3, 0.12), PAINT)
turret.box(T(0.24, -0.5, 1.9), (0.24, 0.02, 0.07), DARK)
turret.cylinder(T(MG_AT.x + TURRET_PIVOT.x, MG_AT.y + TURRET_PIVOT.y, 1.6), 0.12, 0.06, METAL, segments=8)
# The gunner's sight in its box at the front right of the roof.
turret.box(T(0.71, 1.4, 1.31), (0.46, 0.55, 0.24), PAINT)
turret.box(T(0.71, 1.68, 1.35), (0.32, 0.02, 0.09), DARK)
# Two whip aerials at the back of the roof.
for x in (-1.0, 0.95):
    turret.cylinder(T(x, -1.7, 1.31), 0.05, 0.06, METAL, segments=6)
    turret.cylinder(T(x, -1.7, 2.12), 0.012, 1.6, METAL, segments=4)
turret_obj = turret.build()

# The gun, its bore on the ring's middle line: the shroud where it leaves the turret, the barrel, the fume
# extractor and the muzzle.
gun = Part("gun", parent=turret_obj)


def bore(y, r, rz=None, lift=0.0):
    """A station of the gun at hull y: its section, `r` across (and `rz` up and down), `lift` above the bore."""
    return (y - TURRET_PIVOT.y, 0.0, lift, r, r if rz is None else rz)


gun.loft([bore(1.6, 0.26, 0.32, 0.08), bore(2.3, 0.22, 0.27, 0.05), bore(2.75, 0.15)], METAL, segments=12, smooth=True)
# The fume extractor sits a little high on the barrel.
gun.loft([bore(2.74, 0.145), bore(3.17, 0.145), bore(3.18, 0.17, lift=0.035), bore(3.62, 0.17, lift=0.035), bore(3.8, 0.11), bore(5.47, 0.105)], METAL, segments=12, smooth=True)
gun.loft([bore(5.46, 0.09), bore(TURRET_PIVOT.y + BARREL_LENGTH, 0.09)], METAL, segments=12, smooth=True)
gun_obj = gun.build()

# The roof machine gun on its pintle on the loader's hatch: the post turns, the gun on it nods.
mg = Part("mg", location=MG_AT, parent=turret_obj)
mg.cylinder((0.0, 0.0, -0.1), 0.04, 0.2, METAL, segments=6)
mg.box((0.0, 0.0, -0.01), (0.13, 0.13, 0.05), METAL)
mg_obj = mg.build()

mg_gun = Part("mg_gun", parent=mg_obj)
mg_gun.box((0.0, 0.0, 0.05), (0.1, 0.5, 0.11), DARK)  # receiver
mg_gun.box((-0.13, 0.0, 0.04), (0.15, 0.24, 0.18), DARK)  # ammunition box
mg_gun.box((0.0, -0.35, 0.03), (0.06, 0.25, 0.09), DARK)  # stock
mg_gun.cylinder((0.0, (0.25 + MG_LENGTH) / 2, 0.05), 0.026, MG_LENGTH - 0.25, DARK, axis="Y", segments=6)
mg_gun.cylinder((0.0, MG_LENGTH - 0.04, 0.05), 0.035, 0.08, DARK, axis="Y", segments=6)  # flash hider
mg_gun_obj = mg_gun.build()

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *track_objects, turret_obj, gun_obj, mg_obj, mg_gun_obj, *wheel_objects]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("body tris:", sum(len(p.vertices) - 2 for o in (hull_obj, turret_obj, gun_obj, mg_obj, mg_gun_obj) for p in o.data.polygons))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 9.6, RIDE)
