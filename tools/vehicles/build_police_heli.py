"""
Builds the police helicopter (a UH-1 "Huey" in Swedish police white, blue and yellow, with a heavy
machine gun in its open right-hand door) and exports it to client/public/models/police_heli.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_police_heli.py -- \
        [--out client/public/models/police_heli.glb] [--preview DIR]

Everything is procedural and flat-shaded, with no textures: the lettering and the chequers are flat quads
just off the skin.

Conventions
  * Blender: Z up, the nose points along +Y, the right hand side is +X. The glTF exporter turns that into
    the game's vehicle frame (+X right, +Y up, -Z forward), so a game point (x, y, z) is (x, -z, y) here.
  * Origin is the centre of the hull box (2.5 x 2.3 x 5.4 m). The skids' soles are 1.15 m below it.
  * The cabin is a hollow shell with glass for windows and the right-hand cargo door open, so whoever
    sits in it shows. It has an inner skin, since the game draws only the fronts of faces.
  * Nodes the game looks up by name:
      `hull`        everything fixed to the airframe, with the `cabin` as its child
      `rotor`       origin on the rotor head: the game spins it about Y
      `tail_rotor`  origin on the tail rotor's hub: the game spins it about X
      `turret`      the door gun's cradle, origin on its post: the game turns it about Y (yaw)
      `gun`         the gun, child of `turret`, origin on the same point: the game tips it about X (pitch).
                    It is built pointing at the nose; the game swings it out of the door
      `beacon_L/R`  the blue lenses on the roof, lit in turn while the siren sounds
      `cockpit`     the pilot's stick, collective (`lift_lever`) and dials (`common.cockpit`), drawn only from the
                    pilot's seat in first person
      `seat_0..1`   each seat's head point (POLICE_HELI_SEAT_HEADS)
  * Materials: `glass` is drawn translucent; the others keep their colours.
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
from common import MATERIALS, about_x, about_y, about_z, arg, export, material

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/police_heli.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with POLICE_HELI_* in crates/shared/src/vehicles/police_heli.rs.
# --------------------------------------------------------------------------------------------------
GROUND = -1.15
FLOOR = -0.55
ROTOR_HEAD = Vector((0.0, 0.1, 2.6))  # game [0, 2.6, -0.1]
ROTOR_RADIUS = 7.3
TAIL_HUB = Vector((-0.3, -9.0, 2.0))  # game [-0.3, 2.0, 9.0]
TAIL_RADIUS = 1.3
LAMP = Vector((0.0, 2.4, -0.75))  # game [0, -0.75, -2.4]
GUN_PIVOT = Vector((1.2, -0.1, 0.3))  # game [1.2, 0.3, 0.1]
GUN_LENGTH = 1.1
# The pilot front right, then the door gunner's head with the gun at the nose (the game swings both out).
SEAT_HEADS = [(0.45, 1.5, 0.65), (1.2, -0.75, 0.7)]
# Where the gunner sits while the gun points out of the door: inboard of the post, facing out.
GUNNER = Vector((0.55, -0.1, 0.7))
# The open cargo door's length along the cabin, and where its slid-back panel ends up.
DOOR_FRONT, DOOR_BACK = 0.9, -0.6

# --------------------------------------------------------------------------------------------------
# Scene and materials (linear colours)
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

MATERIALS[:] = [
    material("livery", (0.82, 0.83, 0.82)),
    material("dark", (0.025, 0.027, 0.03)),
    material("steel", (0.46, 0.48, 0.48)),
    material("glass", (0.3, 0.45, 0.52)),
    material("blue", (0.01, 0.04, 0.3)),
    material("yellow", (0.85, 0.62, 0.0)),
    material("lining", (0.2, 0.21, 0.2)),
    material("beacon", (0.08, 0.25, 0.9)),
    material("lamp", (0.95, 0.95, 0.85)),
    material("gun", (0.06, 0.065, 0.06)),
    material("dial", (0.86, 0.85, 0.8)),
    material("needle", (0.95, 0.42, 0.08)),
]
LIVERY, DARK, STEEL, GLASS, BLUE, YELLOW, LINING, BEACON, LAMP_GLASS, GUN, DIAL, NEEDLE = range(12)


class Part(common.Part):
    def box(self, centre, size, mat, rot=None):
        """A box, turned by `rot` (a 4x4 rotation) about its own centre."""
        turn = rot if rot is not None else Matrix.Identity(4)
        m = Matrix.Translation(centre) @ turn @ Matrix.Diagonal((*size, 1.0))
        self._tag(bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"], mat)

    def tube(self, start, end, radius, mat, segments=5):
        """A straight tube from `start` to `end`."""
        start, end = Vector(start), Vector(end)
        axis = end - start
        m = Matrix.Translation((start + end) / 2) @ axis.to_track_quat("Z", "Y").to_matrix().to_4x4()
        verts = bmesh.ops.create_cone(self.bm, cap_ends=True, cap_tris=False, segments=segments, radius1=radius, radius2=radius, depth=axis.length, matrix=m)["verts"]
        self._tag(verts, mat)


class Skin(common.Part):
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
        self.bm.faces.new([self.bm.verts.new(point) for point in corners]).material_index = mat

    def build(self):
        common.bury_covered(self.bm)
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        for m in MATERIALS:
            mesh.materials.append(m)
        obj = bpy.data.objects.new(self.name, mesh)
        obj.parent = self.parent
        scene.collection.objects.link(obj)
        return obj


# --------------------------------------------------------------------------------------------------
# The cabin: rings from the round nose to where the boom leaves it. Each ring is the right half, mirrored.
# --------------------------------------------------------------------------------------------------
# (y, belly, the side's lower edge, the windows' foot, the windows' head, roof, half width)
STATIONS = [
    (2.95, -0.15, -0.1, -0.05, 0.05, 0.15, 0.08),
    (2.8, -0.42, -0.32, -0.2, 0.4, 0.55, 0.62),
    (2.5, -0.6, -0.5, -0.35, 0.72, 0.92, 0.98),
    (2.1, -0.65, -0.55, -0.4, 0.92, 1.1, 1.17),
    (1.75, -0.65, -0.55, 0.1, 0.95, 1.15, 1.2),
    (DOOR_FRONT, -0.65, -0.55, 0.1, 0.95, 1.15, 1.2),
    (DOOR_BACK, -0.65, -0.55, 0.1, 0.95, 1.15, 1.2),
    (-2.05, -0.62, -0.52, 0.12, 0.93, 1.15, 1.18),
    (-2.7, -0.2, -0.1, 0.35, 0.85, 1.1, 0.62),
    (-3.0, 0.4, 0.45, 0.55, 0.8, 1.0, 0.34),
]
# The bands between a ring's points, from the belly's middle round to the roof's.
BELLY, BILGE, SIDE, SILL, WINDOW, HEADER, SHOULDER, ROOF, POST = range(9)
# The bands the open door leaves out on the right.
DOORWAY = (SIDE, SILL, WINDOW)


def ring(station):
    y, belly, low, foot, head, roof, w = station
    tall = head - foot
    return [
        Vector(p)
        for p in (
            (0.0, y, belly),
            (0.7 * w, y, belly),
            (w, y, low),
            (w, y, foot),
            (0.995 * w, y, foot + 0.1 * tall),
            (0.96 * w, y, head - 0.08 * tall),
            (0.94 * w, y, head),
            (0.7 * w, y, roof - 0.1 * (roof - head)),
            (0.06 * w, y, roof),
            (0.0, y, roof),
        )
    ]


def skin_of(band, front, back, side):
    """What the skin is made of in `band` between stations at `front` and `back`, on `side`."""
    y = (front + back) / 2
    if y > 2.8:
        return LIVERY
    if y > 2.1:
        # The nose: chin windows below, the windscreen above, a post up its middle.
        if band in (SIDE, SILL, WINDOW, HEADER, SHOULDER, ROOF):
            return GLASS
        return DARK if band == POST else LIVERY
    if band == SIDE:
        return BLUE if y > -2.7 else LIVERY
    if band == WINDOW:
        if 1.75 < y < 2.1 or DOOR_FRONT < y < 1.75:
            return GLASS  # the cockpit doors' windows
        if DOOR_BACK < y < DOOR_FRONT:
            return GLASS  # the left cargo door's window; the right one is open
        if -2.05 < y < DOOR_BACK:
            return GLASS
    if band == ROOF and 1.75 < y < 2.1:
        return GLASS  # the tinted panes over the pilots
    return LIVERY


def lined(point, station):
    """A point of the skin drawn in to where the lining is."""
    _, belly, _, _, _, roof, _ = station
    middle = (belly + roof) / 2
    return Vector((point.x * 0.96, point.y, middle + (point.z - middle) * 0.96))


cabin = Skin("cabin")
for fore, aft in zip(STATIONS, STATIONS[1:]):
    a, b = ring(fore), ring(aft)
    for band in range(len(a) - 1):
        corners = [a[band], a[band + 1], b[band + 1], b[band]]
        middle = sum(corners, Vector()) / 4
        out = (a[band + 1] - a[band] + b[band + 1] - b[band]).cross(b[band] - a[band] + b[band + 1] - a[band + 1])
        if out.length < 1e-6:
            out = Vector((middle.x, 0.0, middle.z - 0.4))
        for side in (1, -1):
            if side == 1 and band in DOORWAY and fore[0] == DOOR_FRONT:
                continue  # the open door
            mat = skin_of(band, fore[0], aft[0], side)
            flip = Vector((side, 1, 1))
            cabin.face([p * flip for p in corners], mat, out * flip)
            # The lining is only where someone looking in through the glass or the door can see it.
            if mat != GLASS and aft[0] >= -2.05 and fore[0] <= 2.1:
                within = [lined(p, fore) for p in corners[:2]] + [lined(p, aft) for p in corners[2:]]
                cabin.face([p * flip for p in within], LINING, -out * flip)
for station, out in ((STATIONS[0], (0, 1, 0)), (STATIONS[-1], (0, -1, 0))):
    half = ring(station)
    cabin.face(half + [p * Vector((-1, 1, 1)) for p in half[-2:0:-1]], LIVERY, out)
# The bulkhead behind the cabin.
rear = STATIONS[7]
half = [lined(p, rear) for p in ring(rear)]
cabin.face(half + [p * Vector((-1, 1, 1)) for p in half[-2:0:-1]], LINING, (0, 1, 0))
# The doorway's jambs: the skin's edge, faced inwards and outwards, at either end of the opening.
for y, out in ((DOOR_FRONT, (0, -1, 0)), (DOOR_BACK, (0, 1, 0))):
    station = next(s for s in STATIONS if s[0] == y)
    edge = ring(station)[2:6]
    for p, q in zip(edge, edge[1:]):
        cabin.face([p, q, lined(q, station), lined(p, station)], LINING, out)


# --------------------------------------------------------------------------------------------------
# The markings, laid on the skin
# --------------------------------------------------------------------------------------------------
def skin_x(y, z):
    """How far out the cabin's side is at (y, z)."""
    for fore, aft in zip(STATIONS, STATIONS[1:]):
        if aft[0] <= y <= fore[0]:
            t = (fore[0] - y) / (fore[0] - aft[0])
            points = [p.lerp(q, t) for p, q in zip(ring(fore), ring(aft))]
            for p, q in zip(points[1:7], points[2:7]):
                if p.z <= z <= q.z:
                    return p.x + (q.x - p.x) * (z - p.z) / max(q.z - p.z, 1e-6)
    raise ValueError(f"no skin at {y}, {z}")


def marking(points, mat, side, x=None):
    """A flat patch through the (y, z) `points` on `side` of the cabin, or of whatever is `x` out."""
    cabin.face([(side * ((skin_x(y, z) if x is None else x) + 0.012), y, z) for y, z in points], mat, (side, 0, 0))


def stroke(start, end, width):
    """The four corners of a line from `start` to `end`, squared off past its ends."""
    start, end = Vector(start), Vector(end)
    along = (end - start).normalized() * (width / 2)
    across = Vector((-along.y, along.x))
    return [start - along - across, end + along - across, end + along + across, start - along + across]


# Each letter's width over its height, and its strokes in a box one high.
LETTERS = {
    "P": (0.6, [[(0, 0), (0, 1), (0.48, 1), (0.6, 0.86), (0.6, 0.62), (0.48, 0.48), (0, 0.48)]]),
    "O": (0.66, [[(0.16, 0), (0, 0.16), (0, 0.84), (0.16, 1), (0.5, 1), (0.66, 0.84), (0.66, 0.16), (0.5, 0), (0.16, 0)]]),
    "L": (0.54, [[(0, 1), (0, 0), (0.54, 0)]]),
    "I": (0.0, [[(0, 0), (0, 1)]]),
    "S": (0.6, [[(0.6, 1), (0.08, 1), (0, 0.62), (0.6, 0.4), (0.52, 0), (0, 0)]]),
}


def lettering(word, high, middle_y, foot, side, mat, x=None, width=None):
    """`word` in strokes `high` tall, centred on `middle_y`, read from outside on `side`."""
    gap = 0.3
    total = high * (sum(LETTERS[c][0] for c in word) + gap * (len(word) - 1))
    cursor = -total / 2
    for letter in word:
        w, lines = LETTERS[letter]
        for line in lines:
            # Read from outside, the word runs towards the nose on the right and towards the tail on the left.
            placed = [(middle_y + side * (cursor + u * high), foot + v * high) for u, v in line]
            for start, end in zip(placed, placed[1:]):
                marking([tuple(p) for p in stroke(start, end, width or high * 0.2)], mat, side, x)
        cursor += (w + gap) * high


for side in (-1, 1):
    # A yellow chequer along the top of the blue band, the length of the cabin.
    for k in range(16):
        front = 2.05 - k * 0.25
        if side == 1 and DOOR_BACK - 0.05 < front - 0.125 < DOOR_FRONT + 0.05:
            continue
        if k % 2 == 0:
            marking([(front, -0.05), (front - 0.25, -0.05), (front - 0.25, 0.1), (front, 0.1)], YELLOW, side)
    # The window posts between the doors, painted over the glass; none across the open doorway.
    for y in (1.75, DOOR_FRONT, DOOR_BACK):
        if side == 1 and y in (DOOR_FRONT, DOOR_BACK):
            continue
        marking([(y + 0.05, 0.12), (y - 0.05, 0.12), (y - 0.05, 0.93), (y + 0.05, 0.93)], LIVERY, side)
    # POLIS along the boom.
    lettering("POLIS", 0.3, -5.6, 0.7, side, BLUE, x=0.29, width=0.06)

# --------------------------------------------------------------------------------------------------
# The rest of the airframe
# --------------------------------------------------------------------------------------------------
hull = Part("hull")

# The doghouse over the cabin: the engine, the gearbox and the exhaust out of its back.
hull.loft(
    [
        (0.75, 0.0, 1.16, 0.3, 0.05),
        (0.45, 0.0, 1.38, 0.55, 0.26),
        (-1.4, 0.0, 1.47, 0.6, 0.34),
        (-2.4, 0.0, 1.4, 0.52, 0.3),
        (-2.95, 0.0, 1.18, 0.3, 0.14),
    ],
    LIVERY,
    segments=10,
    power=3.0,
)
hull.cylinder((0.0, -2.85, 1.55), 0.2, 0.45, DARK, axis="Y", segments=8, radius2=0.16)  # exhaust
for side in (-1, 1):
    hull.box((side * 0.58, 0.0, 1.42), (0.04, 0.7, 0.18), DARK)  # intake screen
hull.cylinder((0.0, ROTOR_HEAD.y, 2.2), 0.12, 0.8, DARK, segments=6)  # mast

# The boom, tapering back to the fin, the elevators across it, the fin and the tail skid.
hull.loft([(-2.75, 0.0, 0.9, 0.42, 0.38), (-4.0, 0.0, 0.88, 0.32, 0.32), (-8.6, 0.0, 0.92, 0.17, 0.2)], LIVERY, segments=10, power=3.0)
hull.box((0.0, -6.3, 0.9), (2.9, 0.45, 0.05), LIVERY)
hull.prism([(-8.2, 0.95), (-9.1, 2.55), (-9.55, 2.55), (-9.3, 0.8)], -0.08, 0.08, LIVERY)
hull.box((0.0, -9.3, 2.45), (0.2, 0.4, 0.2), LIVERY)  # the tail rotor's gearbox
hull.cylinder((-0.14, TAIL_HUB.y, TAIL_HUB.z), 0.06, 0.28, DARK, axis="X", segments=6)  # its shaft
hull.tube((0.0, -8.6, 0.78), (0.0, -9.2, 0.35), 0.03, STEEL)

# The skids, curling up at the front, on their two cross tubes.
for side in (-1, 1):
    x = side * 1.25
    hull.tube((x, 1.9, GROUND + 0.05), (x, -2.4, GROUND + 0.05), 0.055, STEEL)
    hull.tube((x, 1.9, GROUND + 0.05), (x, 2.3, GROUND + 0.3), 0.055, STEEL)
    for y in (1.15, -1.25):
        hull.tube((side * 0.9, y, -0.62), (side * 1.12, y, -0.75), 0.05, STEEL)
        hull.tube((side * 1.12, y, -0.75), (x, y, GROUND + 0.08), 0.05, STEEL)

# The searchlight under the nose.
hull.cylinder(LAMP, 0.16, 0.24, DARK, axis="Y", segments=8)
hull.cylinder(LAMP + Vector((0.0, 0.125, 0.0)), 0.13, 0.02, LAMP_GLASS, axis="Y", segments=8)
hull.box(LAMP + Vector((0.0, -0.05, 0.13)), (0.06, 0.06, 0.12), DARK)

# Inside: the floor, the panel, two pilots' seats, the bench across the back and the gunner's jump seat.
hull.box((0.0, 0.2, FLOOR - 0.02), (2.3, 4.2, 0.04), LINING)
hull.box((0.0, 2.15, 0.15), (1.9, 0.18, 0.36), DARK)
hull.box((0.0, 2.0, -0.2), (0.3, 0.4, 0.5), DARK)
for x in (0.45, -0.45):
    hull.box((x, 1.55, -0.22), (0.5, 0.5, 0.1), DARK)
    hull.box((x, 1.27, 0.15), (0.5, 0.08, 0.7), DARK)
hull.box((0.0, -1.85, -0.3), (2.0, 0.45, 0.08), DARK)
hull.box((0.0, -2.0, 0.1), (2.0, 0.06, 0.75), DARK)
hull.box((GUNNER.x - 0.05, GUNNER.y, -0.2), (0.4, 0.45, 0.08), DARK)
hull.box((GUNNER.x - 0.28, GUNNER.y, 0.12), (0.06, 0.45, 0.6), DARK)
hull.tube((GUNNER.x - 0.05, GUNNER.y, -0.24), (GUNNER.x - 0.05, GUNNER.y, FLOOR), 0.03, STEEL)
# The door gun's post, from the floor up to its cradle.
hull.tube((GUN_PIVOT.x, GUN_PIVOT.y, FLOOR), (GUN_PIVOT.x, GUN_PIVOT.y, GUN_PIVOT.z - 0.1), 0.04, STEEL)
hull.box((GUN_PIVOT.x - 0.1, GUN_PIVOT.y, FLOOR + 0.02), (0.4, 0.3, 0.04), STEEL)

# The right cargo door, slid back along the cabin's side behind the opening.
door = Part("door")
door.box((1.235, DOOR_BACK - 0.78, 0.2), (0.03, 1.5, 1.45), LIVERY)
door.box((1.255, DOOR_BACK - 0.78, 0.55), (0.02, 1.2, 0.6), GLASS)
door.box((1.255, DOOR_BACK - 0.78, -0.4), (0.02, 1.5, 0.22), BLUE)

hull_obj = hull.build()
cabin.parent = hull_obj
cabin_obj = cabin.build()

# The pilot's cockpit (`common.cockpit`), seen only from the seat: the pilot's eye is POLICE_HELI_SEAT_HEADS[0]. A
# helicopter has no throttle (its rotor is governed), and its lift lever is the collective.
cockpit_objs = common.cockpit(common.Part, hull_obj, (0.45, 0.65, -1.5), {"dark": DARK, "metal": STEEL, "dial": DIAL, "needle": NEEDLE}, throttle=False, lift=True)
door.parent = hull_obj
door_obj = door.build()

# The beacons: a blue lens either side on the roof, ahead of the doghouse.
beacons = []
for tag, sx in (("L", -1), ("R", 1)):
    beacon = Part(f"beacon_{tag}", location=(sx * 0.32, 1.0, 1.22))
    beacon.box((0.0, 0.0, 0.0), (0.26, 0.2, 0.12), BEACON)
    beacons.append(beacon.build())

# --------------------------------------------------------------------------------------------------
# The door gun: its cradle on the post, and the gun with its grips, ammunition box and long barrel.
# --------------------------------------------------------------------------------------------------
turret = Part("turret", location=GUN_PIVOT)
turret.box((0.0, 0.0, -0.06), (0.1, 0.14, 0.12), STEEL)
turret.box((0.0, 0.0, -0.11), (0.14, 0.1, 0.04), STEEL)
turret_obj = turret.build()

gun = Part("gun", parent=turret_obj)
gun.box((0.0, -0.05, 0.03), (0.11, 0.6, 0.13), GUN)  # receiver
gun.tube((0.0, 0.24, 0.03), (0.0, GUN_LENGTH - 0.08, 0.03), 0.03, GUN, segments=6)  # barrel
gun.tube((0.0, 0.24, 0.03), (0.0, 0.5, 0.03), 0.045, GUN, segments=6)  # its jacket
gun.tube((0.0, GUN_LENGTH - 0.09, 0.03), (0.0, GUN_LENGTH, 0.03), 0.04, GUN, segments=6)  # muzzle brake, its back clear of the door's frame
gun.box((-0.15, -0.05, -0.02), (0.18, 0.26, 0.2), DARK)  # ammunition box
for sx in (-1, 1):
    gun.tube((sx * 0.07, -0.38, -0.03), (sx * 0.07, -0.38, 0.12), 0.022, DARK)  # spade grips
gun.box((0.0, -0.36, 0.03), (0.18, 0.04, 0.05), GUN)
gun_obj = gun.build()

# --------------------------------------------------------------------------------------------------
# Main rotor: two long, wide blades and the stabiliser bar across them. Tail rotor: two blades.
# --------------------------------------------------------------------------------------------------
rotor = Part("rotor", location=ROTOR_HEAD)
rotor.cylinder((0, 0, 0.0), 0.2, 0.24, DARK, segments=8)
rotor.box((0, 0, 0.02), (1.2, 0.3, 0.12), DARK)  # the yoke
for k in range(2):
    turn = about_z(k * math.pi) @ about_y(-0.02)
    for start, end, width, thick, mat in ((0.5, ROTOR_RADIUS - 0.4, 0.53, 0.05, DARK), (ROTOR_RADIUS - 0.4, ROTOR_RADIUS, 0.53, 0.05, YELLOW)):
        rotor.box(turn @ Vector(((start + end) / 2, 0, 0)), (end - start, width, thick), mat, rot=turn)
rotor.box((0, 0, 0.25), (0.06, 2.4, 0.04), DARK)  # stabiliser bar
for sy in (-1, 1):
    rotor.box((0, sy * 1.2, 0.25), (0.08, 0.3, 0.06), DARK)
rotor_obj = rotor.build()

fan = Part("tail_rotor", location=TAIL_HUB)
fan.cylinder((0, 0, 0), 0.1, 0.16, DARK, axis="X", segments=8)
for k in range(2):
    turn = about_x(k * math.pi)
    fan.box(turn @ Vector((0.0, 0.0, (0.1 + TAIL_RADIUS) / 2)), (0.03, 0.2, TAIL_RADIUS - 0.1), LIVERY, rot=turn)
    fan.box(turn @ Vector((0.0, 0.0, TAIL_RADIUS - 0.12)), (0.035, 0.2, 0.24), BLUE, rot=turn)
fan_obj = fan.build()

for index, at in enumerate(SEAT_HEADS):
    marker = bpy.data.objects.new(f"seat_{index}", None)
    marker.location = at
    scene.collection.objects.link(marker)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, cabin_obj, door_obj, rotor_obj, fan_obj, turret_obj, gun_obj, *beacons, *cockpit_objs]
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
    # As the game draws it: fronts of faces only, and glass to see through.
    scene.display.shading.show_backface_culling = True
    MATERIALS[GLASS].diffuse_color[3] = 0.35
    scene.render.resolution_x, scene.render.resolution_y = 1280, 720
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    middle = Vector((0.0, -3.3, 0.7))
    # The gun swung out of the door, as it is in play.
    turret_obj.rotation_euler = (0.0, 0.0, -math.pi / 2)
    views = {
        "side": ("ORTHO", Vector((-20, -3.3, 0.7)), middle, 14.5),
        "right": ("ORTHO", Vector((20, -3.3, 0.7)), middle, 14.5),
        "door": ("ORTHO", Vector((8, 0.2, 0.2)), Vector((0, 0.2, 0.2)), 5.2),
        "top": ("ORTHO", Vector((0, -3.3, 16)), middle, 17.5),
        "front": ("ORTHO", Vector((0, 14, 0.7)), Vector((0, 0, 0.7)), 7.0),
        "three": ("PERSP", Vector((9.5, 9.0, 3.6)), Vector((0, -1.8, 0.4)), 0),
        "rear": ("PERSP", Vector((-8.5, -15.5, 4.5)), Vector((0, -3.5, 0.7)), 0),
    }
    for name, (kind, at, target, scale) in views.items():
        cam_data.type = kind
        if kind == "ORTHO":
            cam_data.ortho_scale = scale
        cam.location = at
        cam.rotation_euler = (target - at).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


if PREVIEW:
    preview(PREVIEW)
    common.cockpit_preview(PREVIEW, (0.45, 0.65, -1.5))
