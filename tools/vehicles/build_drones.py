"""
Builds what flies without a crew aboard: the FPV drone (`drone.glb`), the loitering drone (`loiter.glb`),
a submarine's guided missile (`missile.glb`) and a HIMARS's guided rocket (`gmlrs.glb`).

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_drones.py

Shapes are given in the game's frame (`gameframe.py`), the origin at the middle of the kind's collider.
Nodes the game looks up by name:
  * the drone's `prop_FL`, `prop_FR`, `prop_RL` and `prop_RR`, which it spins while the drone is flown, and
    the loitering drone's pusher `prop`, which both clients spin
  * the material `light`, a lamp each drone wears in its pilot's colour
The fire out of a missile's nozzle is drawn by the game.
"""

import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from mathutils import Matrix

from common import MATERIALS
from gameframe import MODELS, Node, colour, consts, export, fresh

C = consts()


def along_z(angle):
    """A cylinder's axis turned from Y onto Z (`rotateX`)."""
    return Matrix.Rotation(angle, 4, "X")


# --------------------------------------------------------------------------------------------------
# The FPV drone: a quad frame with a charge slung under it and a camera at the nose
# --------------------------------------------------------------------------------------------------
fresh()
HX, HY, HZ = C["DRONE_HALF_EXTENTS"]
MATERIALS[:] = [colour("frame", 0x2B2D30), colour("charge", 0x6B6F3A), colour("light", 0xFFFFFF)]
FRAME, CHARGE, LIGHT = range(3)
drone = Node("drone")
drone.box((HX * 0.9, HY * 1.6, HZ * 1.2), FRAME)
drone.cylinder(0.045, 0.045, HZ * 1.6, 10, CHARGE, at=(0, -HY * 1.2, 0), shape=along_z(math.pi / 2))
for angle in (math.pi / 4, -math.pi / 4):
    drone.box((0.03, 0.02, math.hypot(HX, HZ) * 2), FRAME, turned=(0, angle, 0))
# A motor at each corner of the airframe, its propeller on top.
for name, x, z in (("FL", -HX, -HZ), ("FR", HX, -HZ), ("RL", -HX, HZ), ("RR", HX, HZ)):
    drone.cylinder(0.025, 0.025, 0.04, 8, FRAME, at=(x, 0.02, z))
    Node(f"prop_{name}", drone, at=(x, 0.045, z)).box((0.2, 0.004, 0.02), FRAME)
drone.sphere(0.025, 8, 6, LIGHT, at=(0, 0.01, -HZ * 0.65))
export([drone], os.path.join(MODELS, "drone.glb"))

# --------------------------------------------------------------------------------------------------
# The loitering drone: a delta wing with a cylinder body, wingtip fins and a pusher prop at the tail
# --------------------------------------------------------------------------------------------------
fresh()
HX, HY, HZ = C["LOITER_HALF_EXTENTS"]
BODY_R = 0.2
MATERIALS[:] = [colour("skin", 0x8A8D84), colour("trim", 0x55584F), colour("light", 0xFFFFFF)]
SKIN, TRIM, LIGHT = range(3)
loiter = Node("loiter")
# The body, its wider end forward, and the nose cone ahead of it.
loiter.cylinder(BODY_R, BODY_R * 0.8, HZ * 1.8, 12, SKIN, shape=along_z(-math.pi / 2))
loiter.cylinder(0.02, BODY_R, 0.45, 12, SKIN, at=(0, 0, -HZ * 0.9 - 0.22), shape=along_z(-math.pi / 2))
# The delta wing as slabs narrowing towards the nose: span, depth and where along the body.
for span, depth, z in ((HX * 2, 0.6, HZ * 0.7), (HX * 1.45, 0.6, HZ * 0.36), (HX * 0.85, 0.6, 0.0), (BODY_R * 2.6, 0.6, -HZ * 0.34)):
    loiter.box((span, 0.05, depth), SKIN, at=(0, -0.02, z))
for side in (-1, 1):
    loiter.box((0.04, 0.5, 0.55), TRIM, at=(side * (HX - 0.03), 0.2, HZ * 0.72))
prop = Node("prop", loiter, at=(0, 0, HZ * 0.9 + 0.1))
prop.cylinder(0.07, 0.09, 0.18, 10, TRIM, shape=along_z(math.pi / 2))
prop.box((0.9, 0.05, 0.03), TRIM)
loiter.sphere(0.06, 8, 6, LIGHT, at=(0, 0.12, -HZ * 0.75))
export([loiter], os.path.join(MODELS, "loiter.glb"))

# --------------------------------------------------------------------------------------------------
# A submarine's guided missile: a slim grey body with a red pointed nose, four small canards behind it
# and four fins at the tail
# --------------------------------------------------------------------------------------------------
fresh()
_, _, HZ = C["MISSILE_HALF_EXTENTS"]
BODY_R = 0.17
MATERIALS[:] = [colour("skin", 0x9AA0A6), colour("band", 0xC0392B), colour("dark", 0x1B1D20)]
SKIN, BAND, DARK = range(3)
missile = Node("missile")
missile.cylinder(BODY_R, BODY_R, HZ * 1.6, 12, SKIN, shape=along_z(math.pi / 2))
missile.cylinder(0.01, BODY_R, 0.45, 12, BAND, at=(0, 0, -HZ * 0.8 - 0.22), shape=along_z(-math.pi / 2))
missile.cylinder(BODY_R * 0.7, BODY_R * 0.9, 0.2, 10, DARK, at=(0, 0, HZ * 0.8 + 0.1), shape=along_z(math.pi / 2))
for roll in (0, math.pi / 2):
    missile.box((0.03, 0.55, 0.4), DARK, at=(0, 0, HZ * 0.6), turned=(0, 0, roll))
    missile.box((0.03, 0.3, 0.18), DARK, at=(0, 0, -HZ * 0.35), turned=(0, 0, roll))
export([missile], os.path.join(MODELS, "missile.glb"))

# --------------------------------------------------------------------------------------------------
# A HIMARS's guided rocket: a long olive tube with a dark pointed nose, four canards close behind it, a yellow band
# and four folding fins at the very tail
# --------------------------------------------------------------------------------------------------
fresh()
_, _, HZ = C["GMLRS_HALF_EXTENTS"]
BODY_R, NOSE = 0.125, 0.55
MATERIALS[:] = [colour("skin", 0x5F6A4C), colour("band", 0xC9A227), colour("dark", 0x23262A)]
SKIN, BAND, DARK = range(3)
rocket = Node("gmlrs")
rocket.cylinder(BODY_R, BODY_R, 2 * HZ - NOSE - 0.1, 12, SKIN, at=(0, 0, NOSE / 2 - 0.05), shape=along_z(math.pi / 2))
rocket.cylinder(BODY_R + 0.004, BODY_R + 0.004, 0.08, 12, BAND, at=(0, 0, -HZ + NOSE + 0.75), shape=along_z(math.pi / 2))
rocket.cylinder(0.012, BODY_R, NOSE, 12, DARK, at=(0, 0, -HZ + NOSE / 2), shape=along_z(-math.pi / 2))
rocket.cylinder(BODY_R * 0.9, BODY_R * 0.7, 0.1, 10, DARK, at=(0, 0, HZ - 0.05), shape=along_z(math.pi / 2))
for roll in (0, math.pi / 2):
    rocket.box((0.02, 0.62, 0.3), DARK, at=(0, 0, HZ - 0.27), turned=(0, 0, roll))
    rocket.box((0.02, 0.44, 0.1), DARK, at=(0, 0, -HZ + NOSE + 0.12), turned=(0, 0, roll))
export([rocket], os.path.join(MODELS, "gmlrs.glb"))
