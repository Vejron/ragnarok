"""
Builds the tank (a Strv 104, the Swedish Centurion with its reactive armour) and exports it to
client/public/models/tank.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_tank.py -- \
        [--out client/public/models/tank.glb] [--preview DIR] [--plain] [--keep DIR]

Its surface (bolts, seams, hinges, louvres, rounded edges, ambient occlusion and roughness) is baked beside it
into tank.normal.ktx2 and tank.surface.ktx2 (`surface.py`), which takes about a minute; `--plain` leaves that
out, for a quick look at the shape, and `--keep` leaves the pictures as PNGs in a directory.

Everything is procedural. Its shape is measured off five pictures of the real one's likeness, whose cameras were
worked out from its road wheels and skirts, scaled so that its first and last wheels are 4.55 m apart.

Conventions
  * Blender: Z up, the gun points along +Y, the tank's right hand side is +X. The glTF exporter turns
    that into Y up, gun along -Z, which is the game's vehicle frame, so a game point (x, y, z) is Blender (x, -z, y).
  * Origin is the centre of the hull's bounding box (3.4 x 1.25 x 7.6 m), `RIDE` above the ground. Heights here
    are given above the ground, as they were measured, and `at` turns them into the hull's frame.
  * The shape is the real one's: a long hull with a glacis under slabs of reactive armour, track guards carrying
    stowage bins, long skirts over the top of six road wheels, the sprocket at the back under a long engine deck
    of grilles; and a tall cast turret on a round neck, with bins hung on its flanks, blocks of armour either side
    of the gun, a broad cupola on its right and a long gun with a fume extractor half way along.
  * `PROFILE` in crates/shared/src/vehicles/tank.rs is what the game drives on and shoots at. The hull is drawn to
    it but for its deck, which stands a hand's breadth higher behind the turret, and its nose, a little shorter.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the hull
      `track_L`, `track_R`  each side's track, its uv's u round the loop in links: the game scrolls its
                        texture as the side rolls (`track` in common.py)
      `wheel_L_<n>`     the left track's six road wheels (0 to 5, front first), sprocket (6) and idler (7),
                        origin on the axle: the game rolls them about X
      `wheel_R_<n>`     the same on the right
      `wheel_far`       every wheel, plain, for far off (`far_wheels` in common.py)
      `turret`          origin on the turret ring (the game's TANK_TURRET_PIVOT, the middle of the turret's
                        solid), level with the gun's bore; the game yaws it
      `gun`             child of `turret`, origin on the ring too; the game pitches it and slides it back in recoil
      `mg`              child of `turret`, origin where the roof gun turns (the game's TANK_MG_AT); the game yaws it
      `mg_gun`          child of `mg`, same origin; the game pitches it. It is the RG-32's gun (`mg.py`)
  * Only what is seen from its edge or casts a shadow is a solid. A change of colour on a flat wall (a grille, a
    lamp, a warning stripe) is a `sheet` just off it, with nothing behind; and hinges, bolts, louvres, seams,
    latches, handles and the tow cables are in the baked surface alone (`detail`).
  * Materials: `paint` is given its camouflage per tank at runtime, the gun's barrel too; `dark` (tracks, tyres,
    grilles), `metal` (fittings, spare links), `steel` (lamps), `wheel` (the running gear), `red` (lamps and
    reflectors), `yellow` (the warning stripes and its number), `wood` and `belt` keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import surface
from common import MATERIALS, Part, Shell, arg, argv, convex, export, fit_sprocket, material, track, track_loops, tracked_preview, tracked_wheels
from mg import MUZZLE, machine_gun, machine_gun_detail
from surface import Wall, box_of, rounded

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/tank.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with TANK_* in crates/shared/src/vehicles/tank.rs.
# --------------------------------------------------------------------------------------------------
RIDE = 1.13  # the ground below the origin
TURRET_PIVOT = Vector((0.0, 0.4, 1.125))  # game [0, 1.125, -0.4]: +Z in the game is backwards
BARREL_LENGTH = 5.7
MG_AT = Vector((0.46, -0.1, 0.9))  # game turret frame [0.46, 0.9, 0.1]
MG_LENGTH = 1.33
HALF_WIDTH = 1.7  # over the skirts: the collider's

# Heights above the ground.
BELLY, GUARD, ROOF = 0.505, 1.55, 1.755
GLACIS = ((2.72, ROOF), (3.62, 1.315))  # its top and its foot, y and height
NOSE = (3.66, 1.2)
DECK = ((-0.62, 1.88), (-2.45, 1.93), (-3.7, 1.91))  # the engine deck's front, the ridge across it and its tail
REAR = ((-3.7, 1.91), (-3.65, 1.34), (-3.52, 0.85), (-3.38, BELLY))  # down the rear plates
LOW_FRONT = (2.95, BELLY)

TRACK_X = 1.36  # centre line of each track
TRACK_WIDTH = 0.58
TRACK_PITCH = 0.16  # how far apart the pins of the Centurion's cast links are, metres
WHEEL_RADIUS = 0.38
TRACK_THICKNESS = 0.08
TRACK_Z = WHEEL_RADIUS + TRACK_THICKNESS - RIDE  # height of the road wheels' axles
WHEEL_DEPTH = 0.4  # how wide a road wheel is, metres
ROAD_WHEELS = (2.275, 1.405, 0.41, -0.465, -1.395, -2.275)  # front first
# The idler is at the front and the sprocket drives from the back; both sit higher than the road wheels.
IDLER = (3.27, 0.9 - RIDE, 0.36)  # y, z, radius
SPROCKET = (-3.155, 0.885 - RIDE, 0.38)


def half_at(h):
    """How wide the hull is either side at the height `h`: it leans in to the belly like a boat."""
    return 0.68 + (h - BELLY) * 0.348 if h < 0.85 else 0.8 + (h - 0.85) * 0.238


def rear_y(h):
    """Where the upper rear plate stands at the height `h`."""
    return REAR[0][0] + (REAR[0][1] - h) * (REAR[1][0] - REAR[0][0]) / (REAR[0][1] - REAR[1][1])


def deck_h(y):
    """The height of the engine deck at `y`."""
    (y0, h0), (y1, h1) = DECK[:2] if y > DECK[1][0] else DECK[1:]
    return h0 + (h1 - h0) * (y - y0) / (y1 - y0)


def glacis_h(y):
    (y0, h0), (y1, h1) = GLACIS
    return h0 + (h1 - h0) * (y - y0) / (y1 - y0)


def at(x, y, h):
    """A point by its height above the ground, in the hull's frame."""
    return (x, y, h - RIDE)


# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


MATERIALS[:] = [
    # What the Quest paints it, which has no camouflage: its four colours' mean.
    material("paint", (0.127, 0.13, 0.09)),
    material("dark", (0.04, 0.04, 0.038)),
    material("metal", (0.1, 0.1, 0.09)),
    material("steel", (0.6, 0.6, 0.56)),
    # The running gear is plain olive, never camouflaged.
    material("wheel", (0.13, 0.135, 0.09)),
    material("red", (0.45, 0.03, 0.02)),
    material("yellow", (0.62, 0.44, 0.03)),
    material("wood", (0.3, 0.15, 0.06)),
    material("belt", (0.3, 0.31, 0.25)),
]
PAINT, DARK, METAL, STEEL, WHEEL, RED, YELLOW, WOOD, BELT = range(9)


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


# The strokes of the stencilled figures, each a corner to corner box in a figure 1 wide and 2 tall.
STROKES = {
    "top": (0.12, 0.88, 1.78, 2.0), "middle": (0.12, 0.88, 0.89, 1.11), "foot": (0.12, 0.88, 0.0, 0.22),
    "left up": (0.0, 0.24, 1.08, 1.92), "right up": (0.76, 1.0, 1.08, 1.92), "left down": (0.0, 0.24, 0.08, 0.92), "right down": (0.76, 1.0, 0.08, 0.92),
}
FIGURES = {
    "0": ("top", "foot", "left up", "right up", "left down", "right down"),
    "2": ("top", "middle", "foot", "right up", "left down"),
    "3": ("top", "middle", "foot", "right up", "right down"),
    "4": ("middle", "left up", "right up", "right down"),
    "8": tuple(STROKES),
}
NUMBER = "80342"


def number(sheets, wall, u, h, tall):
    """The tank's number in yellow on a dark ground, `tall` metres high, its middle at (u, h) on `wall`, read along `u`."""
    step, scale = 0.62 * tall, tall / 2 * 0.86
    wide = step * len(NUMBER)
    sheet(sheets, wall, box_of(u - wide / 2 - 0.02, u + wide / 2 + 0.02, h - tall / 2 - 0.02, h + tall / 2 + 0.02), 0.004, DARK)
    for i, figure in enumerate(NUMBER):
        left = -wide / 2 + i * step + (step - scale) / 2
        for stroke in FIGURES[figure]:
            a, b, c, d = STROKES[stroke]
            sheet(sheets, wall, box_of(u + left + a * scale, u + left + b * scale, h - tall / 2 + c * tall / 2, h - tall / 2 + d * tall / 2), 0.008, YELLOW)


# --------------------------------------------------------------------------------------------------
# The hull's flat sides, for the sheets on them and the detail (`detail`): each by (across, height) or, on top,
# (across, forward). `s` is the side, -1 the left and 1 the right.
# --------------------------------------------------------------------------------------------------
MIDDLE, UNDER = (0.0, 0.0, 0.0), (0.0, 0.0, -3.0)
SKIRT = [(-3.26, GUARD), (3.28, GUARD), (3.69, 1.44), (3.6, 1.26), (3.02, 0.69), (-1.02, 0.69), (-3.26, 1.41)]
BIN_X, BIN_TOP, BINS_Y, BIN_SPLIT = (1.0, 1.57), 1.785, (-0.32, 2.39), 1.285
ENGINE_BIN, ENGINE_BIN_TOP = (-1.81, -0.74), 1.88
FENDER = [(3.28, GUARD), (3.69, 1.47), (3.87, 1.31)]
TAIL_FENDER = [(-3.25, GUARD), (-3.74, 1.5), (-3.76, 1.34)]
SLAB_HIGH = 0.045
SLAB_Y, SLAB_HALF, OUTER_SLAB_Y, OUTER_SLAB = (2.79, 3.6), 0.66, (2.79, 3.1), (0.69, 0.98)


def skirt_wall(s):
    return lambda y, h: at(s * HALF_WIDTH, y, h)


def bin_wall(s):
    return lambda y, h: at(s * BIN_X[1], y, h)


def level(h):
    return lambda x, y: at(x, y, h)


def deck_wall(lift=0.0):
    return lambda x, y: at(x, y, deck_h(y) + lift)


def slab_wall(x, y):
    """The top of the slabs on the glacis."""
    return at(x, y, glacis_h(y) + SLAB_HIGH)


def along(line, k):
    """The flat between two corners of a side outline `line`, from its `k`th, by (across, how far down it from 0 to 1)."""
    return lambda x, t: at(x, *between(line[k], line[k + 1], t))


def rear_wall(out=0.0):
    """The upper rear plate."""
    return lambda x, h: at(x, rear_y(h) - out, h)


# --------------------------------------------------------------------------------------------------
# Hull: one solid, joined of its pieces, so that nothing of it is hidden inside.
# --------------------------------------------------------------------------------------------------
hull, on_hull = Part("hull"), []


def mirrored(points):
    """`points` given for the right side, and their mirror images."""
    return [at(s * x, y, h) for s in (-1, 1) for x, y, h in points]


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


pieces = []


def both(points):
    """Adds the convex solid round `points`, given for the right side, and its mirror image."""
    for s in (-1, 1):
        pieces.append([at(s * x, y, h) for x, y, h in points])


# From the glacis to the tail under the roof, and the engine deck standing over that behind the turret.
body = Shell(mirrored([(half_at(h), y, h) for y, h in (*GLACIS, NOSE, LOW_FRONT, *REAR[1:], (DECK[0][0] - 0.1, ROOF))]), PAINT)
# It is a hair proud of the hull under it, which ends out of sight under the guards and at the bend of the rear plate.
pieces.append(mirrored([(half_at(h) + 0.003, y, h) for y, h in ((DECK[0][0], 1.4), *DECK, (REAR[1][0] - 0.003, REAR[1][1]), (-3.5, 1.32), (DECK[0][0], 1.32))]))
# The track guards, turned down ahead of the tracks and over their tails.
both([(x, y, h) for x in (0.95, 1.68) for y in (-3.25, 3.28) for h in (GUARD - 0.045, GUARD)])
both([(1.68, y, h) for y, h in (*FENDER, (3.85, 1.27), (3.28, 1.505))] + [(0.9, y - 0.1 * (y > 3.4), h) for y, h in (*FENDER, (3.85, 1.27), (3.28, 1.505))])
both([(x, y, h) for x in (0.95, 1.68) for y, h in (*TAIL_FENDER, (-3.25, 1.505), (-3.72, 1.33))])
# The skirts.
both([(x, y, h) for x in (1.665, HALF_WIDTH) for y, h in SKIRT])
# The bins along the guards: two long ones beside the turret, a small one, and the engine's behind.
both([(x, y, h) for x in BIN_X for y in BINS_Y for h in (GUARD - 0.02, BIN_TOP)])
both([(x, y, h) for x in (1.2, 1.5) for y in (-0.68, -0.4) for h in (GUARD - 0.02, 1.72)])
both([(x, y, h) for x, top in ((1.02, ENGINE_BIN_TOP + 0.02), (1.565, ENGINE_BIN_TOP)) for y in ENGINE_BIN for h in (GUARD - 0.02, top)])
# The reactive armour on the glacis: a broad slab with a short one either side, wedges behind the lamps, and blocks
# rising to the turret's foot.
pieces.append(mirrored([(SLAB_HALF, y, glacis_h(y) + lift) for y in SLAB_Y for lift in (-0.02, SLAB_HIGH)]))
both([(x, y, glacis_h(y) + lift) for x in OUTER_SLAB for y in OUTER_SLAB_Y for lift in (-0.02, SLAB_HIGH)])
WEDGE = [(2.62, 1.78), (2.97, 1.57), (2.97, 1.52), (2.62, 1.52)]
BLOCK = [(1.88, 1.93), (2.32, 1.77), (2.32, 1.7), (1.88, 1.7)]
both([(x, y, h) for x in (0.99, 1.32) for y, h in WEDGE])
both([(x, y, h) for x in (0.72, 1.06) for y, h in BLOCK])
# The ridge across the deck ahead of the rear grille.
pieces.append(mirrored([(1.06, y, h) for y, h in ((-2.42, 1.9), (-2.45, 2.0), (-2.6, 2.03), (-2.64, 1.9))]))
tidy(body.join_all(pieces, PAINT)).even()
# The boxes on the rear plate: the infantry's telephone and the number's.
TELEPHONE, NUMBER_BOX, REAR_BOX = ((-0.65, -0.37), (1.47, 1.87)), ((0.25, 0.78), (1.6, 1.86)), 0.1
body.join_all([[at(x, y, h) for x in across for y in (-3.62, -3.69 - REAR_BOX) for h in up] for across, up in (TELEPHONE, NUMBER_BOX)], PAINT)
body.into(hull, Vector())
# The turret ring, whose top is seen only once the turret has been shot off.
RING_TOP = ROOF + 0.03
convex(hull, [at(*p) for h in (ROOF - 0.01, RING_TOP) for p in ring(TURRET_PIVOT.x, TURRET_PIVOT.y, 0.98, h, 16)], METAL)

# The driver's hatches, at the front left (the real one's are on its right, but the game's driver sits where the hull's
# module and visor are), under two periscopes in their hoods; and a round one's dome on the right.
for x in (-0.3, -0.68):
    hull.prism([(2.36, ROOF - RIDE - 0.01), (2.36, 1.83 - RIDE), (2.54, 1.86 - RIDE), (2.52, ROOF - RIDE - 0.01)], x - 0.13, x + 0.13, PAINT)
    sheet(on_hull, Wall(None, lambda x, h: at(x, 2.533, h), MIDDLE), box_of(x - 0.11, x + 0.11, 1.77, 1.84), 0.004, DARK)
hull.cylinder(at(0.3, 2.42, 1.79), 0.17, 0.08, PAINT, segments=8, radius2=0.09)
# The spare links across the nose, under the slabs.
convex(hull, [at(x, y, h) for x in (-0.62, 0.62) for y, h in ((3.6, 1.33), (3.69, 1.31), (3.71, 1.2), (3.6, 1.2))], METAL)

REAR_FACE, REAR_BOXES = Wall(None, rear_wall(), MIDDLE), Wall(None, lambda x, h: at(x, -3.69 - REAR_BOX, h), MIDDLE)
number(on_hull, REAR_BOXES, 0.515, 1.76, 0.115)
# More spare links on the rear plate.
LINKS = [((-0.32, 0.18), (1.68, 1.86)), ((-0.27, 0.3), (1.41, 1.6))]
for across, up in LINKS:
    convex(hull, [Vector(rear_wall(d)(x, h)) for x in across for h in up for d in (-0.01, 0.06)], METAL)

# The grilles: one either side of the engine's cover, which widens to the rear, and one across the tail in five.
COVER = [(-0.36, -0.8), (0.36, -0.8), (0.84, -2.4), (-0.84, -2.4)]
SIDE_GRILLE = [(1.0, -0.74), (0.42, -0.74), (0.9, -2.38), (1.0, -2.38)]
TAIL_GRILLE = ((-0.8, 0.8), (-3.4, -2.68))
for s in (-1, 1):
    sheet(on_hull, Wall(None, deck_wall(), UNDER), [(s * x, y) for x, y in SIDE_GRILLE], 0.004, DARK)
sheet(on_hull, Wall(None, deck_wall(), UNDER), box_of(*TAIL_GRILLE[0], *TAIL_GRILLE[1]), 0.004, DARK)

# The holes in the skirts to the return rollers, which differ from side to side; by the middle of their feet.
HOLES = {1: ((2.7, 0.79), (3.074, 1.14), (-0.727, 1.17), (-1.115, 0.8)), -1: ((2.73, 0.79), (2.39, 1.12), (-1.535, 1.14), (-1.106, 0.8))}
STRIPES = Wall(None, along(TAIL_FENDER, 0), UNDER)
for s in (-1, 1):
    skirt = Wall(None, skirt_wall(s), MIDDLE)
    for y, h in HOLES[s]:
        sheet(on_hull, skirt, [(y + 0.085 * math.cos(a), h + 0.12 * math.sin(a)) for a in (math.pi * k / 4 for k in range(5))], 0.004, DARK)
    # A lamp at the front of the bins and one behind the wedge, and the tail lamp in its hood.
    hull.cylinder(at(s * 1.48, 2.45, 1.69), 0.085, 0.16, PAINT, axis="Y", segments=8, smooth=True)
    sheet(on_hull, Wall(None, lambda x, h: at(x, 2.53, h), MIDDLE), disc(s * 1.48, 1.69, 0.07), 0.004, STEEL)
    hull.cylinder(at(s * 1.02, 3.3, 1.6), 0.07, 0.1, PAINT, axis="Y", segments=6, smooth=True)
    sheet(on_hull, Wall(None, lambda x, h: at(x, 3.35, h), MIDDLE), disc(s * 1.02, 1.6, 0.055, 6), 0.004, STEEL)
    hull.cylinder(at(s * 1.57, -3.2, 1.64), 0.085, 0.14, PAINT, axis="Y", segments=8, smooth=True)
    sheet(on_hull, Wall(None, lambda x, h: at(x, -3.27, h), MIDDLE), disc(s * 1.57, 1.64, 0.062), 0.004, RED)
    # The warning stripes on the tail of the guard, and its reflector.
    sheet(on_hull, STRIPES, box_of(*sorted((s * 1.3, s * 1.52)), 0.36, 0.72), 0.004, YELLOW)
    for k in range(4):
        x = 1.05 + k * 0.155
        sheet(on_hull, STRIPES, [(s * x, 0.82), (s * (x + 0.075), 0.82), (s * (x + 0.045), 0.98), (s * (x - 0.03), 0.98)], 0.004, YELLOW)
    for k in range(2):
        t = 0.28 + k * 0.3
        sheet(on_hull, STRIPES, [(s * 1.57, t), (s * 1.65, t + 0.1), (s * 1.65, t + 0.24), (s * 1.57, t + 0.14)], 0.004, YELLOW)
    sheet(on_hull, Wall(None, along(TAIL_FENDER, 1), MIDDLE), box_of(*sorted((s * 1.22, s * 1.36)), 0.32, 0.78), 0.004, RED)
    # The brace from the deck out to the engine's bin.
    hull.bar(at(s * 1.0, -2.42, 1.93), at(s * 1.54, -1.86, 1.84), 0.05, 0.07, PAINT)
# Two shovels lying on the right guard.
for x in (1.2, 1.4):
    guard = Wall(None, level(GUARD), UNDER)
    sheet(on_hull, guard, box_of(x - 0.018, x + 0.018, -2.72, -2.2), 0.02, WOOD)
    sheet(on_hull, guard, box_of(x - 0.05, x + 0.05, -2.2, -2.12), 0.02, STEEL)
    sheet(on_hull, guard, [(x - 0.09, -2.72), (x + 0.09, -2.72), (x + 0.085, -2.95), (x, -3.02), (x - 0.085, -2.95)], 0.02, METAL)

track_objects = []
# The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
track_wheels, SPROCKET_TEETH, TRACK_LINKS = fit_sprocket([IDLER, *((y, TRACK_Z, WHEEL_RADIUS) for y in ROAD_WHEELS), SPROCKET], len(ROAD_WHEELS) + 1, TRACK_THICKNESS, TRACK_PITCH)
SPROCKET = track_wheels[len(ROAD_WHEELS) + 1]
track_outer, track_inner = track_loops(track_wheels, TRACK_THICKNESS)
for s in (-1, 1):
    track_objects.append(track(f"track_{'L' if s < 0 else 'R'}", track_outer, track_inner, s * TRACK_X, TRACK_WIDTH, DARK, TRACK_LINKS))
hull_obj = finish(hull, on_hull)

# --------------------------------------------------------------------------------------------------
# Wheels: a tyre round a plain disc with a hub, and a toothed sprocket (`tracked_wheels`); their rims, bolts
# and the idler's spokes are in the baked surface.
# --------------------------------------------------------------------------------------------------
wheel_objects = tracked_wheels(TRACK_X, TRACK_Z, WHEEL_RADIUS, WHEEL_DEPTH, ROAD_WHEELS, SPROCKET, IDLER, track_outer, TRACK_LINKS, TRACK_THICKNESS, SPROCKET_TEETH, DARK, WHEEL, METAL, small=True)

# --------------------------------------------------------------------------------------------------
# Turret and gun. They are given by how far they are ahead of the ring's middle and their height above the ground;
# `on_ring` puts them in the hull's frame, and `T` in the turret's.
# --------------------------------------------------------------------------------------------------
turret, on_turret = Part("turret", location=TURRET_PIVOT), []
BORE = TURRET_PIVOT.z + RIDE  # the gun's height


def on_ring(x, y, h):
    return Vector((x, TURRET_PIVOT.y + y, h - RIDE))


def T(x, y, h):
    return on_ring(x, y, h) - TURRET_PIVOT


CREST = 2.55  # where the walls turn in to the roof
TOP = 2.765
# The cast body: a round neck, its walls leaning in from there to the crest and over to the roof, and its front falling
# from the roof to the gun; and the bustle behind, which overhangs the deck.
CREST_LINE = [(-0.72, 1.05, 2.52), (-1.03, 0.68, CREST), (-1.09, 0.28, CREST), (-0.95, -0.95, CREST), (1.06, -0.95, CREST), (1.14, 0.2, CREST), (1.05, 0.65, CREST), (0.72, 1.05, 2.52)]
ROOF_LINE = [(-0.62, 0.4, TOP), (-0.72, 0.3, TOP), (-0.72, -0.75, TOP), (0.86, -1.1, TOP), (1.02, -0.62, TOP), (0.92, 0.0, TOP), (0.62, 0.4, TOP)]
NECK = ring(0, 0, 1.3, BIN_TOP + 0.006, 20) + ring(0, 0, 1.27, 2.12, 20)
REAR_WALL = [(-0.88, -1.42, CREST), (-0.62, -1.82, CREST), (0.46, -1.85, CREST), (1.06, -1.33, CREST), (-0.6, -1.76, TOP - 0.02), (0.46, -1.78, TOP - 0.03), (0.88, -1.4, TOP), (-0.68, -0.4, TOP), (0.8, -0.4, TOP)]
REAR_FOOT = [(-0.82, -1.35, 2.13), (-0.6, -1.72, 2.13), (0.46, -1.75, 2.13), (0.98, -1.28, 2.13), (-0.72, -1.2, 2.05), (0.5, -1.6, 2.05), (-0.5, -1.6, 2.05), (0.86, -1.15, 2.05), (-0.8, -0.4, 2.05), (0.8, -0.4, 2.05)]
CHEEKS = [(s * x, y, h) for s in (-1, 1) for x, y, h in ((0.72, 1.18, 2.36), (0.72, 1.18, 2.0))]
armour = Shell([on_ring(*p) for p in NECK + CREST_LINE + ROOF_LINE + CHEEKS], PAINT)
plates = []
plates.append([on_ring(*p) for p in REAR_WALL + REAR_FOOT + [(-0.95, -0.95, CREST), (1.06, -0.95, CREST), (-0.95, -0.7, 2.2), (0.98, -0.7, 2.2)]])
# The slabs over its sloping front.
FRONT = ((0.36, TOP + 0.012), (1.06, 2.525))  # their rear edge and their front one


def front_h(y, lift=0.0):
    (y0, h0), (y1, h1) = FRONT
    return h0 + (h1 - h0) * (y - y0) / (y1 - y0) + lift


plates.append([on_ring(x * (1.0 if y < 0.5 else 1.14), y, front_h(y, lift)) for x in (-0.36, 0.6) for y in (0.38, 1.1) for lift in (-0.05, 0.03)])
# The bins hung on its flanks: two on the left, and a long one on the right.
BIN_FOOT, BIN_RIM, BIN_LID = 2.12, 2.41, 2.555
LEFT_BIN = [(-1.24, 0.6), (-1.5, 0.22), (-1.49, -0.2)]  # their outer edges, x and y, front first
REAR_BIN = [(-1.39, -0.76), (-1.24, -1.12)]
RIGHT_BIN = [(1.22, 0.62), (1.44, 0.25), (1.37, -1.1)]
BIN_ROOTS = {"left": [(-0.94, 0.74), (-1.05, -0.17)], "rear": [(-1.0, -0.63), (-0.86, -1.46)], "right": [(0.9, 0.66), (1.0, -1.33)]}
for outer, roots in ((LEFT_BIN, "left"), (REAR_BIN, "rear"), (RIGHT_BIN, "right")):
    plates.append([on_ring(x, y, h) for x, y in outer for h in (BIN_FOOT, BIN_RIM)] + [on_ring(x, y, h) for x, y in BIN_ROOTS[roots] for h in (BIN_FOOT, BIN_LID)])
# The cupola on the right: a broad low drum, the ring of its vision blocks and its domed lid.
CUPOLA, SIDES = (0.46, -0.63), 12
plates.append([on_ring(*p) for p in ring(*CUPOLA, 0.57, TOP - 0.06, SIDES) + ring(*CUPOLA, 0.55, 2.88, SIDES)])
plates.append([on_ring(*p) for p in ring(*CUPOLA, 0.4, 2.87, 12) + ring(*CUPOLA, 0.38, 2.96, 12)])
plates.append([on_ring(*p) for p in ring(*CUPOLA, 0.27, 2.95, 10) + ring(*CUPOLA, 0.24, 3.01, 10) + ring(*CUPOLA, 0.12, 3.055, 10)])
BLOCKS = 6
for k in range(BLOCKS * 2):
    # Every other side of the ring but the two at the back, behind the lid's hinge.
    if k % 2 or k == 6:
        continue
    a = 2 * math.pi * k / 12
    corners = [on_ring(CUPOLA[0] + r * math.sin(a + by), CUPOLA[1] + r * math.cos(a + by), h) for r, h, by in ((0.392, 2.887, -0.2), (0.392, 2.887, 0.2), (0.378, 2.95, 0.2), (0.378, 2.95, -0.2))]
    out = Vector((math.sin(a), math.cos(a), 0.0))
    if (corners[1] - corners[0]).cross(corners[2] - corners[1]).dot(out) < 0:
        corners.reverse()
    on_turret.append((corners, DARK))
# The gunner's sight on the roof's front, under its hood.
SIGHT = ((0.42, 0.74), (0.1, 0.58))
plates.append([on_ring(x, y, h) for x in SIGHT[0] for y, h in ((SIGHT[1][0], 2.7), (SIGHT[1][0], 2.93), (0.18, 2.98), (0.68, 2.98), (0.46, 2.7))])
tidy(armour.join_all(plates, PAINT), 0.03).into(turret, TURRET_PIVOT)
SIGHT_FRONT = Wall(None, lambda x, h: on_ring(x, 0.68 - (2.98 - h) * 0.22 / 0.28, h), (0.5, 0.2, 1.7))
sheet(on_turret, SIGHT_FRONT, box_of(SIGHT[0][0] + 0.03, SIGHT[0][1] - 0.03, 2.8, 2.955), 0.004, DARK)

# The loader's hatch on the left, a flat lid; two spare barrels' tubes behind it.
turret.box(T(-0.37, -0.48, TOP + 0.02), (0.5, 0.62, 0.05), PAINT)
for x in (-0.46, -0.29):
    turret.cylinder(T(x, -1.32, TOP + 0.055), 0.055, 0.8, PAINT, axis="Y", segments=7, smooth=True)
    turret.box(T(x, -1.72, TOP + 0.02), (0.1, 0.12, 0.12), METAL)
# The periscope on the left of the front, on its boss.
turret.box(T(-0.56, 0.68, front_h(0.68) + 0.05), (0.16, 0.12, 0.11), PAINT)

# The spare links on the bustle's left, and the rack of smoke shells on its right corner.
def rear_face(x, h, out=0.0):
    """The bustle's rear wall."""
    return on_ring(x, -1.835 - 0.02 * x + (CREST - h) * 0.24 - out, h)


for up in ((2.47, 2.61), (2.32, 2.455), (2.17, 2.305)):
    convex(turret, [rear_face(x, h, d) - TURRET_PIVOT for x in (-0.62, -0.16) for h in up for d in (-0.02, 0.07)], METAL)
RACK = [Vector((0.44, -1.9, 0.0)), Vector((1.0, -1.42, 0.0))]  # its outer foot, from its left end to its right
rack_along = (RACK[1] - RACK[0]).normalized()
rack_in = Vector((-rack_along.y, rack_along.x, 0.0))
convex(turret, [T(*(end + rack_in * d).xy, h) for end in RACK for d in (0.0, 0.17) for h in (2.36, 2.63)], PAINT)
for k in range(4):
    spot = RACK[0].lerp(RACK[1], (k + 0.5) / 4) + rack_in * 0.075
    turret.cylinder(T(*spot.xy, 2.69), 0.055, 0.14, METAL, segments=6, smooth=True)
# The smoke dischargers on the cheeks, six tubes a side on a bracket, looking forward, out and up; and the wedge of
# reactive armour ahead of them.
AIM = Vector((0.2, 0.86, 0.42)).normalized()
for s in (-1, 1):
    convex(turret, [T(s * x, y, h) for x, y in ((1.02, 0.74), (1.34, 0.74), (1.34, 0.84), (1.02, 0.84)) for h in (2.1, 2.5)], PAINT)
    aim = Vector((s * AIM.x, AIM.y, AIM.z))
    turn = aim.to_track_quat("Z", "Y")
    for row in range(3):
        for col in range(2):
            a = T(s * (1.12 + 0.13 * col), 0.82, 2.17 + 0.13 * row)
            b = a + aim * (0.2 + 0.06 * row)
            rings = [[turret.bm.verts.new(end + turn @ Vector((0.052 * math.cos(t), 0.052 * math.sin(t), 0.0))) for t in (2 * math.pi * k / 5 for k in range(5))] for end in (a, b)]
            for k in range(5):
                face = turret.bm.faces.new((rings[0][k], rings[0][(k + 1) % 5], rings[1][(k + 1) % 5], rings[1][k]))
                face.smooth, face.material_index = True, PAINT
            on_turret.append(([TURRET_PIVOT + b - aim * 0.012 + turn @ Vector((0.052 * math.cos(t), 0.052 * math.sin(t), 0.0)) for t in (2 * math.pi * k / 5 for k in range(5))], DARK))
    convex(turret, [T(s * x, y, h) for x in (0.84, 1.15) for y, h in ((1.0, 2.42), (1.2, 2.42), (1.5, 2.22), (1.2, 2.01), (1.0, 2.01))], PAINT)
# Two whip aerials.
for x, y in ((-0.76, 0.04), (0.32, -1.46)):
    turret.cylinder(T(x, y, TOP + 0.05), 0.06, 0.12, METAL, segments=6, radius2=0.03)
    turret.cylinder(T(x, y, TOP + 0.88), 0.009, 1.6, METAL, segments=3)
turret_obj = finish(turret, on_turret, TURRET_PIVOT)

# The gun, its bore on the ring's middle line: the mantlet, the blocks of reactive armour either side of the barrel,
# and the barrel in its sleeve, with the fume extractor round it.
gun, on_gun = Part("gun", parent=turret_obj), []


def bore(y, r):
    """A station of the gun `y` ahead of the ring, `r` round."""
    return (y, 0.0, 0.0, r, r)


convex(gun, [T(s * x, y, h) for s in (-1, 1) for x, y, h in ((0.66, 1.0, 2.42), (0.66, 1.3, 2.4), (0.66, 1.36, 2.3), (0.66, 1.36, 2.08), (0.62, 1.0, 2.03))], PAINT)
for s in (-1, 1):
    convex(gun, [T(s * x, y, h) for x in (0.115, 0.8) for y, h in ((1.34, 2.47), (1.76, 2.38), (1.76, 2.23), (1.34, 2.02))], PAINT)
SLEEVE, FUME, LAST = (1.3, 2.74), (2.78, 3.32), 5.45
gun.loft([bore(SLEEVE[0], 0.115), bore(SLEEVE[1], 0.1)], PAINT, segments=12, smooth=True)
gun.loft([bore(FUME[0], 0.128), bore(FUME[1], 0.128)], PAINT, segments=12, smooth=True)
gun.loft([bore(SLEEVE[1], 0.088), bore(LAST, 0.08)], PAINT, segments=12, smooth=True)
gun.loft([bore(LAST - 0.02, 0.066), bore(BARREL_LENGTH, 0.066)], METAL, segments=8, smooth=True)
gun.cylinder((0.0, BARREL_LENGTH + 0.001, 0.0), 0.05, 0.004, DARK, axis="Y", segments=8)
# Its number, on a plate on the extractor's right.
number(on_gun, Wall(None, lambda y, h: on_ring(0.128, y, BORE + h), on_ring(0.0, 3.05, BORE)), sum(FUME) / 2, 0.0, 0.1)
gun_obj = finish(gun, on_gun, TURRET_PIVOT)

# The roof machine gun on the front of the cupola: the post turns, the gun on it nods.
mg = Part("mg", location=MG_AT, parent=turret_obj)
MG_FOOT = 2.88 - BORE - MG_AT.z  # the drum's top below it
mg.cylinder((0.0, 0.0, (MG_FOOT - 0.12) / 2), 0.045, -0.12 - MG_FOOT, METAL, segments=6, smooth=True)
mg.box((0.0, 0.0, MG_FOOT + 0.02), (0.2, 0.16, 0.05), METAL)
mg_obj = mg.build()

mg_gun = Part("mg_gun", parent=mg_obj)
# The post stands under the middle of the gun's cradle.
MG_BACK = MUZZLE - MG_LENGTH
machine_gun(mg_gun, lambda x, y, up: Vector((x, y - MG_BACK, up)), PAINT, METAL, DARK, BELT)
mg_gun_obj = mg_gun.build()

# --------------------------------------------------------------------------------------------------
# What of it is seen
# --------------------------------------------------------------------------------------------------
bpy.context.view_layer.update()
# Each is looked at by itself: the turret turns and can be shot off, and the guns lift.
for o in (hull_obj, turret_obj, gun_obj, mg_obj, mg_gun_obj):
    surface.drop_unseen(o, [o], set())
# The turret is one casting, whose walls run round into each other.
surface.shade_round(turret_obj, math.radians(38))

# --------------------------------------------------------------------------------------------------
# Its surface
# --------------------------------------------------------------------------------------------------
# How rough each material is, 0 a mirror and 1 chalk, in their order: worn satin paint, rubber and grilles, bare
# fittings, polished lamps, the running gear's paint, reflectors, the stripes' paint, varnished wood and the belt.
ROUGHNESS = [0.5, 0.75, 0.42, 0.2, 0.52, 0.3, 0.5, 0.55, 0.4]
MID_TURRET = tuple(on_ring(0.0, -0.2, 2.35))


def tilted(a, b, c):
    """The plane through three points round the turret ring, by (x, y)."""
    a, b, c = (on_ring(*p) for p in (a, b, c))
    n = (b - a).cross(c - a)
    return lambda x, y: (x, TURRET_PIVOT.y + y, a.z - (n.x * (x - a.x) + n.y * (TURRET_PIVOT.y + y - a.y)) / n.z)


def upright(a, b):
    """The wall that stands on the line from `a` to `b` round the turret ring, by (how far along it from 0 to 1, height)."""
    return lambda u, h: on_ring(*between(a, b, u), h)


def detail(r):
    """The fine detail on it, a `surface.Relief`. What is on the hull's left side is on its right too, which shows the
    same place (`surface.mirror_faces`)."""

    def on(face, away=MIDDLE):
        return Wall(r, face, away)

    def eye(wall, u, h, wide=0.1):
        """A handle: a short bar on a plate."""
        wall.plate(box_of(u - wide / 2 - 0.012, u + wide / 2 + 0.012, h - 0.024, h + 0.024), high=0.006, edge=0.008)
        wall.rib((u - wide / 2, h), (u + wide / 2, h), width=0.03, high=0.022)

    def clasp(wall, u, h):
        """A lid's latch over its joint at `h`."""
        wall.plate(box_of(u - 0.03, u + 0.03, h - 0.075, h + 0.03), high=0.018, edge=0.01)
        wall.rib((u, h - 0.06), (u, h + 0.02), width=0.03, high=0.016)

    def links(wall, u0, u1, h0, h1, count):
        """Spare track links side by side: the joints between them, their pins' ends and the horn on each."""
        for k in range(1, count):
            u = u0 + (u1 - u0) * k / count
            wall.seam((u, h0), (u, h1), width=0.03, deep=0.02)
        for k in range(count):
            u, half = u0 + (u1 - u0) * (k + 0.5) / count, (u1 - u0) / count / 2
            wall.plate(box_of(u - 0.35 * half, u + 0.35 * half, h0 + 0.25 * (h1 - h0), h1 - 0.25 * (h1 - h0)), high=-0.025, edge=0.014)
            for h in (h0 + 0.02, h1 - 0.02):
                wall.rib((u - 0.7 * half, h), (u + 0.7 * half, h), width=0.03, high=0.012)

    up = Vector((0, 0, 1))
    for s in (-1, 1):
        # The skirt: its three plates' joints, the straps it hangs by, and the handles they are lifted off with.
        skirt = on(skirt_wall(s))
        for y in (1.035, -0.91):
            skirt.seam((y, 0.69), (y, GUARD), width=0.024, deep=0.01)
        for y in (3.05, 2.15, 1.25, 0.82, -0.02, -0.7, -1.12, -1.9, -2.7):
            skirt.plate(box_of(y - 0.03, y + 0.03, GUARD - 0.085, GUARD), high=0.014, edge=0.008)
            skirt.bolt(y, GUARD - 0.055, radius=0.015, high=0.03)
        for y, h in ((2.6, 0.95), (1.4, 0.79), (0.45, 1.32), (-0.1, 0.92), (-1.4, 1.32), (-2.2, 1.3)):
            eye(skirt, y, h, 0.13)
        for a, b in (((3.0, 0.72), (-1.0, 0.72)), ((-1.05, 0.725), (-3.2, 1.42))):
            skirt.rib(a, b, width=0.03, high=0.006)
        # The long bins: a lid along the top edge with clasps and hinges, and the joint between the two.
        flank, lid = on(bin_wall(s)), on(level(BIN_TOP), UNDER)
        flank.seam((BINS_Y[0], 1.735), (BINS_Y[1], 1.735), width=0.022, deep=0.009)
        flank.seam((BIN_SPLIT, GUARD), (BIN_SPLIT, BIN_TOP), width=0.026, deep=0.012)
        lid.seam((s * 1.0, BIN_SPLIT), (s * BIN_X[1], BIN_SPLIT), width=0.026, deep=0.012)
        for y in (2.2, 1.84, 1.45, 1.08, 0.5, -0.12):
            clasp(flank, y, 1.735)
        for y in (2.05, 1.6, 0.8, 0.2):
            eye(lid, s * 1.44, y, 0.09)
        lid.seam((s * 1.36, BINS_Y[0]), (s * 1.36, BINS_Y[1]), width=0.02, deep=0.007)
        # The engine's bin: a pressed panel, clasps under its lid and a joint along that.
        engine = on(lambda y, h: at(s * 1.565, y, h))
        engine.seam((ENGINE_BIN[0], 1.83), (ENGINE_BIN[1], 1.83), width=0.022, deep=0.009)
        engine.round("rib", box_of(-1.7, -0.86, 1.61, 1.76), width=0.034, high=0.01)
        for y in (-1.6, -1.27, -0.94):
            clasp(engine, y, 1.83)
        back = on(lambda x, h: at(s * x, ENGINE_BIN[0], h))
        for x in (1.15, 1.3, 1.45):
            r.ringed(back.spot(x, 1.7), back.facing(x, 1.7), 0.045, width=0.024, high=-0.016)
        engine_lid = on(lambda x, y: at(s * x, y, ENGINE_BIN_TOP + 0.02 * (1.565 - x) / 0.545), UNDER)
        engine_lid.round("seam", box_of(1.13, 1.5, -1.74, -0.81), width=0.022, deep=0.008)
        for y in (-1.5, -1.05):
            eye(engine_lid, 1.44, y)
        # The guards: the front one's panels and bolts, the tread to climb by, and the tail's lifting plates.
        slope, lip = on(along(FENDER, 0), UNDER), on(along(FENDER, 1), MIDDLE)
        slope.round("seam", [(s * 1.05, 0.12), (s * 1.6, 0.12), (s * 1.6, 0.88), (s * 1.05, 0.88)], width=0.02, deep=0.007)
        for x in (1.0, 1.3, 1.64):
            slope.bolt(s * x, 0.05, radius=0.017, high=0.016)
            slope.bolt(s * x, 0.95, radius=0.017, high=0.016)
        slope.rib((s * 1.32, 0.2), (s * 1.32, 0.8), width=0.03, high=0.012)
        eye(slope, s * 1.45, 0.5, 0.14)
        lip.bolts((s * 1.0, 0.5), (s * 1.6, 0.5), pitch=0.15, radius=0.017, high=0.016)
        ahead_guard = on(level(GUARD), UNDER)
        ahead_guard.seam((s * 1.36, 2.42), (s * 1.36, 3.26), width=0.02, deep=0.007)
        ahead_guard.rib((s * 1.02, 3.1), (s * 1.64, 3.1), width=0.05, high=0.022)
        r.tread(at(min(s * 1.4, s * 1.62), 2.5, GUARD - 0.03), at(max(s * 1.4, s * 1.62), 3.0, GUARD + 0.004), up)
        ahead_guard.seam((s * 1.1, -2.6), (s * 1.66, -2.6), width=0.02, deep=0.007)
        for x in (1.12, 1.62):
            ahead_guard.bolts((s * x, -1.95), (s * x, -3.15), pitch=0.24, radius=0.015, high=0.014)
        foot = on(along(TAIL_FENDER, 1), MIDDLE)
        foot.rib((s * 1.0, 0.12), (s * 1.66, 0.12), width=0.024, high=0.01)
        foot.plate([(s * 1.42, 0.3), (s * 1.6, 0.3), (s * 1.56, 0.75), (s * 1.46, 0.75)], high=-0.012)
        # The reactive armour: the short slabs, the wedges and the blocks, with a bolt at each corner and a handle.
        outer = on(lambda x, y: slab_wall(s * x, y), UNDER)
        for x in (0.74, 0.93):
            for y in (2.85, 3.05):
                outer.bolt(x, y, radius=0.017, high=0.016)
        for shape, x0, x1 in ((WEDGE, 0.99, 1.32), (BLOCK, 0.72, 1.06)):
            top = on(lambda x, t: at(s * x, *between(shape[0], shape[1], t)), UNDER)
            for x in (x0 + 0.05, x1 - 0.05):
                for t in (0.14, 0.86):
                    top.bolt(x, t, radius=0.017, high=0.016)
            eye(top, (x0 + x1) / 2, 0.5, 0.12)
        # The deck's side grilles in their frames.
        side_grille = on(deck_wall(0.004), UNDER)
        outline = [(s * x, y) for x, y in SIDE_GRILLE]
        side_grille.louvres(outline, pitch=0.045, deep=0.018)
        plain_deck = on(deck_wall(), UNDER)
        plain_deck.round("rib", outline, width=0.036, high=0.014)
        plain_deck.bolts((s * 1.03, -2.7), (s * 1.03, -3.6), pitch=0.18, radius=0.017, high=0.016)

    # The broad slab on the glacis: the joints of its five, their bolts and their handles.
    slab = on(slab_wall, UNDER)
    joints = (-0.36, -0.03, 0.3)
    for x in joints:
        slab.seam((x, SLAB_Y[0]), (x, SLAB_Y[1]), width=0.03, deep=0.016)
    for x0, x1 in zip((-SLAB_HALF, *joints), (*joints, SLAB_HALF)):
        for x in (x0 + 0.055, x1 - 0.055):
            for y in (SLAB_Y[0] + 0.06, 3.2, SLAB_Y[1] - 0.06):
                slab.bolt(x, y, radius=0.017, high=0.016)
        eye(slab, (x0 + x1) / 2, 3.05, 0.11)
        eye(slab, (x0 + x1) / 2, 3.4, 0.11)
    # The spare links across the nose, and the towing eyes under them.
    links(on(lambda x, t: at(x, *between((3.69, 1.31), (3.71, 1.2), t))), -0.62, 0.62, 0.0, 1.0, 7)
    nose = on(lambda x, t: at(x, *between(NOSE, LOW_FRONT, t)), (0.0, 0.0, 0.5))
    for x in (-0.6, 0.6):
        nose.plate(box_of(x - 0.08, x + 0.08, 0.06, 0.24), high=0.018)
        nose.rib((x, 0.08), (x, 0.22), width=0.05, high=0.03)
    nose.bolts((-0.75, 0.04), (0.75, 0.04), pitch=0.15, radius=0.018, high=0.016)

    # The roof ahead of the turret: the two halves of the driver's hatch, their hinges, and the blanked gunner's port.
    roof = on(level(ROOF), UNDER)
    for x0, x1 in ((-0.48, -0.1), (-0.88, -0.5)):
        roof.round("seam", rounded(x0, x1, 1.98, 2.34, 0.06), width=0.026, deep=0.01)
        eye(roof, (x0 + x1) / 2, 2.16, 0.13)
    for x in (-0.14, -0.84):
        for y in (2.05, 2.27):
            roof.rib((x - 0.05, y), (x + 0.05, y), width=0.045, high=0.024)
    r.ringed(at(0.3, 2.42, ROOF), up, 0.23, width=0.03, high=0.014)
    for k in range(8):
        a = math.pi * k / 4
        r.bolt(at(0.3 + 0.23 * math.sin(a), 2.42 + 0.23 * math.cos(a), ROOF), up, radius=0.016, high=0.024)
    roof.seam((-0.02, 2.02), (0.95, 2.02), width=0.022, deep=0.009)
    roof.bolts((-0.9, 2.68), (0.9, 2.68), pitch=0.15, radius=0.016, high=0.014)

    # The engine deck: the cover between the grilles in two halves, hinged down its sides, with its handles; the ridge's
    # bolts; and the grille across the tail in five frames.
    deck = on(deck_wall(), UNDER)
    deck.round("seam", COVER, width=0.026, deep=0.011)
    deck.seam((0.0, -0.8), (0.0, -2.4), width=0.022, deep=0.009)
    for t in (0.2, 0.5, 0.8):
        for s in (-1, 1):
            x, y = between((0.36, -0.8), (0.84, -2.4), t)
            deck.plate(box_of(s * x - 0.06, s * x + 0.06, y - 0.04, y + 0.04), high=0.018, edge=0.01)
            deck.rib((s * x, y - 0.05), (s * x, y + 0.05), width=0.034, high=0.02)
    for s in (-1, 1):
        eye(deck, s * 0.16, -1.3, 0.13)
        eye(deck, s * 0.3, -2.2, 0.13)
    ridge = on(lambda x, y: at(x, y, 2.0 + 0.03 * (-2.45 - y) / 0.15), UNDER)
    ridge.bolts((-1.0, -2.525), (1.0, -2.525), pitch=0.2, radius=0.02, high=0.018)
    (gx0, gx1), (gy0, gy1) = TAIL_GRILLE
    tail_grille = on(deck_wall(0.004), UNDER)
    for k in range(5):
        x0, x1 = (gx0 + (gx1 - gx0) * i / 5 for i in (k, k + 1))
        tail_grille.louvres(box_of(x0 + 0.022, x1 - 0.022, gy0 + 0.02, gy1 - 0.02), pitch=0.045, deep=0.02)
        tail_grille.rib((x0, gy0), (x0, gy1), width=0.044, high=0.012)
        deck.rib(((x0 + x1) / 2 - 0.05, gy0 - 0.04), ((x0 + x1) / 2 + 0.05, gy0 - 0.04), width=0.045, high=0.026)
    deck.round("rib", box_of(gx0 - 0.02, gx1 + 0.02, gy0 - 0.02, gy1 + 0.02), width=0.04, high=0.014)
    deck.bolts((-0.95, -3.62), (0.95, -3.62), pitch=0.19, radius=0.018, high=0.016)
    r.ringed(deck.spot(0.8, -3.52), up, 0.075, width=0.03, high=0.02)

    # The rear plates: the shackles and the towing eyes, the spare links, the lids of the two boxes with their clasps,
    # and the tow cable slung below them.
    rear, boxes = on(rear_wall()), on(REAR_BOXES.face)
    for (across, high), count in zip(LINKS, (3, 3)):
        links(on(rear_wall(0.06)), *across, *high, count)
    for s in (-1, 1):
        rear.plate(box_of(s * 0.9 - 0.055, s * 0.9 + 0.055, 1.71, 1.87), high=0.02)
        r.ringed(rear.spot(s * 0.9, 1.7), rear.facing(s * 0.9, 1.7), 0.06, width=0.04, high=0.03)
        rear.bolts((s * 0.8, 1.38), (s * 0.8, 1.6), pitch=0.11, radius=0.018, high=0.016)
    rear.bolts((-0.72, 1.375), (0.72, 1.375), pitch=0.16, radius=0.018, high=0.016)
    (x0, x1), (h0, h1) = TELEPHONE
    boxes.round("seam", box_of(x0 + 0.03, x1 - 0.03, h0 + 0.03, h1 - 0.03), width=0.022, deep=0.008)
    boxes.latch((x0 + x1) / 2, 1.58, 0.12)
    r.ringed(boxes.spot((x0 + x1) / 2, 1.75), Vector((0, -1, 0)), 0.045, width=0.024, high=0.012)
    (x0, x1), (h0, h1) = NUMBER_BOX
    boxes.round("rib", box_of(x0 + 0.02, x1 - 0.02, h0 + 0.02, h1 - 0.02), width=0.024, high=0.008)
    cable = [(-0.86, 1.62), (-0.8, 1.45), (-0.55, 1.385), (-0.3, 1.37), (0.3, 1.37), (0.6, 1.41), (0.84, 1.5), (0.9, 1.66)]
    for a, b in zip(cable, cable[1:]):
        rear.rib(a, b, width=0.05, high=0.03)
    lower = on(lambda x, t: at(x, *between(REAR[1], REAR[2], t)))
    for s in (-1, 1):
        lower.plate(box_of(s * 0.66 - 0.06, s * 0.66 + 0.06, 0.4, 0.85), high=0.018)
        lower.rib((s * 0.66, 0.42), (s * 0.66, 0.82), width=0.05, high=0.034)
    lower.plate([(-0.14, 0.36), (0.14, 0.36), (0.07, 0.6), (-0.07, 0.6)], high=0.014)
    lower.bolts((-0.72, 0.05), (0.72, 0.05), pitch=0.16, radius=0.018, high=0.016)
    lower.seam((-0.78, 0.13), (0.78, 0.13), width=0.02, deep=0.007)

    # The turret. The bins on its flanks: their lids' joints, clasps and handles.
    for outer, roots in ((LEFT_BIN, "left"), (REAR_BIN, "rear"), (RIGHT_BIN, "right")):
        inner = BIN_ROOTS[roots]
        top = on(tilted((*outer[-2], BIN_RIM), (*outer[-1], BIN_RIM), (*inner[1], BIN_LID)), MID_TURRET)
        middle = lambda t, near: between(between(outer[-2], outer[-1], t), between(inner[0], inner[1], t), near)
        top.seam(middle(0.0, 0.14), middle(1.0, 0.14), width=0.022, deep=0.009)
        top.seam(middle(0.03, 0.86), middle(0.97, 0.86), width=0.022, deep=0.008)
        for a, b in zip(outer, outer[1:]):
            long = math.dist(a, b)
            wall = on(upright(a, b), MID_TURRET)
            wall.seam((0.0, 2.365), (1.0, 2.365), width=0.02, deep=0.008)
            wall.rib((0.0, BIN_FOOT + 0.03), (1.0, BIN_FOOT + 0.03), width=0.03, high=0.008)
            for k in range(max(1, round(long / 0.42))):
                u = (k + 0.5) / max(1, round(long / 0.42))
                k_half = 0.03 / long
                wall.plate(box_of(u - k_half, u + k_half, 2.29, 2.39), high=0.018, edge=0.01)
                wall.rib((u, 2.3), (u, 2.38), width=0.03, high=0.016)
                wall.rib((u - 2 * k_half, 2.21), (u + 2 * k_half, 2.21), width=0.03, high=0.02)
        for t in (0.25, 0.75) if roots == "right" else (0.5,):
            x, y = middle(t, 0.45)
            top.rib((x, y - 0.06), (x, y + 0.06), width=0.03, high=0.022)
    # The slabs over its front: their joints, bolts and handles.
    front = on(lambda x, y: on_ring(x, y, front_h(y, 0.03)), MID_TURRET)
    for x in (-0.06, 0.28):
        front.seam((x, 0.38), (x, 1.1), width=0.028, deep=0.014)
    for x in (-0.31, -0.11, -0.01, 0.23, 0.33, 0.55):
        for y in (0.45, 0.74, 1.02):
            front.bolt(x, y, radius=0.017, high=0.016)
    for x in (-0.2, 0.11, 0.44):
        eye(front, x, 0.9, 0.11)
    # The roof: the loader's two lids with their hinges, handles and catch, a round vent, and the welds of its plates.
    lids, crown = on(lambda x, y: on_ring(x, y, TOP + 0.045), MID_TURRET), on(lambda x, y: on_ring(x, y, TOP), MID_TURRET)
    lids.seam((-0.37, -0.79), (-0.37, -0.17), width=0.026, deep=0.012)
    lids.round("seam", box_of(-0.59, -0.15, -0.76, -0.2), width=0.02, deep=0.007)
    for x in (-0.48, -0.26):
        eye(lids, x, -0.4, 0.09)
        lids.rib((x, -0.68), (x, -0.56), width=0.045, high=0.024)
    r.ringed(on_ring(0.0, 0.1, TOP), up, 0.1, width=0.03, high=0.014)
    for k in range(6):
        a = math.pi * k / 3
        r.bolt(on_ring(0.1 * math.sin(a), 0.1 + 0.1 * math.cos(a), TOP), up, radius=0.015, high=0.026)
    crown.seam((-0.7, -0.08), (0.0, -0.08), width=0.02, deep=0.006)
    for x, y in ((-0.55, 0.2), (0.3, 0.25), (-0.08, -0.95), (0.1, -1.4)):
        eye(crown, x, y, 0.12)
    # The cupola: the bolts round its drum, the ring it turns on, and the hinge and handle of its lid.
    drum = on_ring(*CUPOLA, 2.88)
    r.ringed(drum, up, 0.43, width=0.03, high=-0.012)
    for k in range(12):
        a = 2 * math.pi * (k + 0.5) / 12
        r.bolt(drum + Vector((0.49 * math.sin(a), 0.49 * math.cos(a), 0.0)), up, radius=0.018, high=0.02)
    r.ringed(on_ring(*CUPOLA, 2.96), up, 0.325, width=0.03, high=0.012)
    cap = on(lambda x, y: on_ring(CUPOLA[0] + x, CUPOLA[1] + y, 3.055), MID_TURRET)
    cap.rib((-0.05, 0.0), (0.05, 0.0), width=0.034, high=0.024)
    # The bustle's spare links.
    for low, high in ((2.47, 2.61), (2.32, 2.455), (2.17, 2.305)):
        links(on(lambda x, h: rear_face(x, h, 0.07), MID_TURRET), -0.62, -0.16, low, high, 3)
    behind = on(rear_face, MID_TURRET)
    behind.seam((-0.05, 2.18), (0.44, 2.18), width=0.022, deep=0.007)
    eye(behind, 0.2, 2.42, 0.16)
    rack = on(lambda u, h: on_ring(*RACK[0].lerp(RACK[1], u).xy, h), MID_TURRET)
    for u in (0.25, 0.5, 0.75):
        rack.seam((u, 2.36), (u, 2.63), width=0.026, deep=0.014)
    rack.rib((0.02, 2.5), (0.98, 2.5), width=0.035, high=0.014)
    # The sight's window in its frame.
    on(SIGHT_FRONT.face, SIGHT_FRONT.away).round("rib", box_of(SIGHT[0][0] + 0.02, SIGHT[0][1] - 0.02, 2.79, 2.965), width=0.024, high=0.01)

    # The gun: the blocks either side of the barrel, bolted at their corners; the sleeve's and the barrel's bands; and
    # the rims of the extractor.
    for s in (-1, 1):
        block = on(lambda x, y: on_ring(s * x, y, 2.47 - 0.09 * (y - 1.34) / 0.42), MID_TURRET)
        for x in (0.18, 0.73):
            for y in (1.4, 1.69):
                block.bolt(x, y, radius=0.018, high=0.018)
        eye(block, 0.455, 1.55, 0.14)
        flank = on(lambda y, h: on_ring(s * 0.8, y, h), MID_TURRET)
        flank.bolts((1.42, 2.4), (1.68, 2.34), pitch=0.13, radius=0.018, high=0.018)
        flank.bolt(1.44, 2.12, radius=0.018, high=0.018)
        wedge = on(lambda x, y: on_ring(s * x, y, 2.42 - 0.2 * (y - 1.2) / 0.3), MID_TURRET)
        for x in (0.9, 1.09):
            for y in (1.25, 1.43):
                wedge.bolt(x, y, radius=0.017, high=0.016)
    y, out = r.place[:, 1] - TURRET_PIVOT.y, np.hypot(r.place[:, 0], r.place[:, 2] - (BORE - RIDE))
    for ring, wide in ((1.9, 0.03), (2.7, 0.045), (FUME[0] + 0.03, 0.03), (FUME[1] - 0.03, 0.03), (3.4, 0.045), (4.15, 0.03), (4.8, 0.03), (LAST - 0.05, 0.05)):
        band = (np.abs(y - ring) < wide) & (out < 0.14) & (y < BARREL_LENGTH)
        r.height[band] += 0.014 * (1.0 - surface.step(0.5 * wide, 0.8 * wide, np.abs(y[band] - ring)))

    machine_gun_detail(r, lambda x, y, up: TURRET_PIVOT + MG_AT + Vector((x, y - MG_BACK, up)))
    surface.wheel_relief(r, KINDS, WHEEL_DEPTH, bolts=8, size=0.016)


def seldom_seen(p, normal):
    """How finely a face whose middle is at `p` is laid out: the skirts' insides, the hull behind the wheels and the
    belly are glimpsed at most, the roof is under the turret, and the deck is seen from further off than the sides."""
    if (abs(p.x) > 1.6 and normal.x * p.x < -0.5) or (abs(p.x) < 1.1 and p.z < 0.42 and abs(normal.x) > 0.8) or normal.z < -0.6:
        return 0.35
    if normal.z > 0.9 and p.z < BIN_TOP - RIDE - 0.02 and math.hypot(p.x, p.y - TURRET_PIVOT.y) < 1.25:
        return 0.3
    return 0.85 if normal.z > 0.9 else 1.0


if "--plain" not in argv:
    KINDS, copies = surface.wheel_kinds([o for o in wheel_objects if not o.name.endswith("far")])
    near_hull = [hull_obj, *track_objects, *(o for o in wheel_objects if not o.name.endswith("far"))]
    turning = [turret_obj, gun_obj, mg_obj, mg_gun_obj]
    around = {o.name: near_hull for o in [hull_obj, *KINDS]} | {o.name: [o] for o in turning}
    surface.unwrap(
        [hull_obj, *turning, *KINDS],
        around,
        set(),
        # The boxes on the rear plate and the hatches ahead of the turret are on one side only; so is much of the turret,
        # and the machine gun's belt.
        apart=lambda p: (abs(p.x) < 1.0 and (p.y < -3.6 or 1.2 < p.y < 2.75)) or p.z > BIN_TOP - RIDE + 0.12,
        coarse=seldom_seen,
    )
    surface.lay_as(copies, KINDS)
    for o in wheel_objects:
        if o.name.endswith("far"):
            surface.lay_flat(o)
    # What shades the hull in the turret's place, whichever way it points.
    disc_over = Part("over")
    disc_over.cylinder((TURRET_PIVOT.x, TURRET_PIVOT.y, 1.3), 1.3, 0.6, PAINT, segments=32)
    over = disc_over.build()
    bpy.context.view_layer.update()
    baked = surface.Bake([([hull_obj], [*near_hull, over])] + [([o], []) for o in [*turning, *KINDS]], ROUGHNESS, set(), 1024)
    bpy.data.objects.remove(over)
    baked.write(OUT.removesuffix(".glb"), detail, keep=arg("--keep"))

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, *track_objects, turret_obj, gun_obj, mg_obj, mg_gun_obj, *wheel_objects]
print("tris:", sum(len(p.vertices) - 2 for o in everything if not o.name.endswith("far") for p in o.data.polygons))
print("body tris:", ", ".join(f"{o.name} {sum(len(p.vertices) - 2 for p in o.data.polygons)}" for o in (hull_obj, turret_obj, gun_obj, mg_obj, mg_gun_obj)))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 7.6, RIDE)
