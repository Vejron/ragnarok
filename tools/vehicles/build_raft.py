"""
Builds the raft (`raft.glb`): an inflatable river-rafting boat for two, its tubes running round from the
stern to a kicked-up bow, with a big outboard on its transom.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_raft.py

Shapes are given in the game's frame (`gameframe.py`), the origin at the middle of the raft's collider.
Nodes the game looks up by name:
  `motor`  the outboard, its origin on its bracket's pivot (`RAFT_MOTOR_PIVOT`), which the browser swings
           with the helm
  `prop`   its propeller, which both clients spin
The tubes are in the material `paint`, which each raft wears in its colour (`looks`).
"""

import json
import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from mathutils import Matrix, Vector

from common import MATERIALS
from gameframe import HERE, MODELS, Node, colour, consts, export, facing, fresh

C = consts()
PI = math.pi

HX, HY, HZ = C["RAFT_HALF_EXTENTS"]
TUBE = HY - 0.01  # the tubes' radius: their tops are the box's top
SIDE_X = HX - TUBE  # the side tubes' middles, out from the centre line
TUBE_Y = HY - TUBE  # and their height
BOW_Z = -HZ + TUBE + SIDE_X  # the middle of the bow's half circle
KICK = 0.14  # how far the bow's tip kicks up to ride over a wave
STERN_Z = HZ - 0.12  # where the tubes run on past the transom to their cone ends
SIDES = 12  # round each tube
BOW_STEPS = 10  # along the bow's half circle
PIVOT = C["RAFT_MOTOR_PIVOT"]
TILLER = C["RAFT_TILLER"]
PROP_AT = Vector((0, -0.62, 0.28))  # the propeller on the outboard, below its pivot and behind it
TILLER_FROM = Vector((0, 0.28, -0.22))  # the tiller, from the cowling's front over to the driver on the left
TILLER_TO = Vector((-0.3, 0.42, -0.22 - TILLER * 0.92))

with open(os.path.join(HERE, "../../client/src/render/looks.generated.json")) as source:
    RAFT_COAT = next(look for look in json.load(source)["kinds"] if look["kind"] == C["KIND_RAFT"])["paint"]["coats"][0]

fresh()
MATERIALS[:] = [
    colour("paint", RAFT_COAT),
    colour("dark", 0x26282B),
    colour("cowling", 0x1B1C1E),
    colour("leg", 0x3A3D40),
    colour("tank", 0xC9302C),
    colour("paddle", 0xE8E2D0),
]
PAINT, DARK, COWLING, LEG, TANK, PADDLE = range(6)


def tube_path():
    """The tubes' path, from the left stern round the bow to the right stern, rising up the bow's kick."""
    path = [Vector((-SIDE_X, TUBE_Y, STERN_Z)), Vector((-SIDE_X, TUBE_Y, 0.3))]
    for k in range(BOW_STEPS + 1):
        angle = PI - PI * k / BOW_STEPS
        up = KICK * math.sin(PI * k / BOW_STEPS) ** 2
        path.append(Vector((SIDE_X * math.cos(angle), TUBE_Y + up, BOW_Z - SIDE_X * math.sin(angle))))
    path += [Vector((SIDE_X, TUBE_Y, 0.3)), Vector((SIDE_X, TUBE_Y, STERN_Z))]
    return path


def tube(node, path, radius, sides, mat):
    """A tube of `radius` swept along `path`, open at its ends, as the browser's `tubeGeometry` made it."""
    rings = []
    up = Vector((0, 1, 0))
    for i, point in enumerate(path):
        along = (path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]).normalized()
        across = along.cross(up).normalized()
        over = across.cross(along).normalized()
        rings.append([point + (across * math.cos(2 * PI * s / sides) + over * math.sin(2 * PI * s / sides)) * radius for s in range(sides)])
    node.loft(rings, lambda _: mat)


PATH = tube_path()
raft = Node("raft")
tube(raft, PATH, TUBE, SIDES, PAINT)
# The rubbing strake round the tubes' outside, low down, where they meet the water.
strake = []
for i, p in enumerate(PATH):
    out = Vector((math.copysign(1, p.x), 0, 0)) if i in (0, len(PATH) - 1) else Vector((p.x, 0, min(0, p.z - BOW_Z))).normalized()
    strake.append(Vector((p.x + out.x * TUBE * 0.85, p.y - TUBE * 0.45, p.z + out.z * TUBE * 0.85)))
tube(raft, strake, 0.035, 6, DARK)
for side in (-1, 1):
    raft.cylinder(TUBE, TUBE * 0.55, 0.2, SIDES, PAINT, at=(side * SIDE_X, TUBE_Y, STERN_Z + 0.1), shape=Matrix.Rotation(PI / 2, 4, "X"))
    raft.sphere(TUBE * 0.55, 8, 6, PAINT, at=(side * SIDE_X, TUBE_Y, STERN_Z + 0.2))
    # The grab line, from the stern to the bow's shoulder over the tube's outer side.
    raft.cylinder(0.012, 0.012, 1, 4, DARK, at=(side * (SIDE_X + TUBE * 0.6), TUBE_Y + TUBE * 0.75, (STERN_Z - 0.2 + BOW_Z) / 2), turned=(PI / 2, 0, 0), scale=(1, STERN_Z - 0.2 - BOW_Z, 1))
# The floor between the tubes, the transom board across the stern and the thwart across the bow.
raft.box((2 * SIDE_X, 0.08, STERN_Z - BOW_Z + 0.2), DARK, at=(0, -HY + 0.06, (STERN_Z + BOW_Z) / 2))
raft.box((2 * SIDE_X - 0.1, 0.42, 0.05), DARK, at=(0, -0.02, HZ - 0.2))
raft.cylinder(0.13, 0.13, 2 * SIDE_X, 10, PAINT, at=(0, TUBE_Y - 0.05, -0.75), shape=Matrix.Rotation(PI / 2, 4, "Z"))
raft.box((0.3, 0.2, 0.42), TANK, at=(0.3, -HY + 0.2, 1.3))
# Two paddles stowed along the right tube, inside.
for y, z in ((-0.05, 0.2), (0.0, 0.45)):
    raft.cylinder(0.018, 0.018, 1.3, 5, PADDLE, at=(SIDE_X - TUBE - 0.08, y, z), shape=Matrix.Rotation(PI / 2, 4, "X"))
    raft.box((0.18, 0.02, 0.42), PADDLE, at=(SIDE_X - TUBE - 0.08, y, z - 0.75))

# The outboard, turning on its bracket on the transom: its cowling, the leg down into the water, the
# anti-cavitation plate, the gearcase, the propeller and the tiller.
motor = Node("motor", raft, at=PIVOT)
motor.box((0.34, 0.42, 0.52), COWLING, at=(0, 0.38, 0.12))
motor.sphere(0.24, 10, 6, COWLING, at=(0, 0.6, 0.12), shape=Matrix.Diagonal((0.72, 0.4, 1.1, 1)))
motor.box((0.11, 0.62, 0.17), LEG, at=(0, -0.2, 0.12))
motor.box((0.3, 0.02, 0.34), LEG, at=(0, -0.5, 0.16))
motor.cylinder(0.06, 0.05, 0.32, 8, LEG, at=(0, PROP_AT.y, 0.14), shape=Matrix.Rotation(PI / 2, 4, "X"))
prop = Node("prop", motor, at=PROP_AT)
for k in range(3):
    turn = 2 * PI * k / 3
    prop.box((0.06, 0.13, 0.015), LEG, at=(0.075 * math.sin(turn), -0.075 * math.cos(turn), 0), turned=(0, 0.5, turn))
lean = facing(TILLER_TO - TILLER_FROM)
motor.cylinder(0.022, 0.028, TILLER, 6, COWLING, at=(TILLER_FROM + TILLER_TO) / 2, quaternion=lean)
motor.cylinder(0.035, 0.035, 0.14, 6, DARK, at=TILLER_TO, quaternion=lean)

export([raft], os.path.join(MODELS, "raft.glb"))
