"""
Builds the guns on carriages of their own: the field mortar (`mortar.glb`), the Pak 38 anti-tank gun
(`pak.glb`) and a pirate ship's long gun (`ship_gun.glb`).

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_guns.py

Shapes are given in the game's frame (`gameframe.py`), the origin at the middle of the kind's collider,
each gun as it stands set up to fire, laid straight ahead and level. Nodes the game looks up by name:
  `turret`   what turns with the gun's traverse, its origin on the pivot (`*_GUN_PIVOT`)
  `gun`      what lifts with its elevation, under `turret`, its origin on the trunnions
  `recoil`   what runs back along the barrel's line when it fires: the barrel (under `gun`), or the
             ship's gun's whole carriage with the gun in it (under `turret`, `gun` under it)
  `wheel_*`  the carriages' wheels, and the ship's gun's trucks `truck_*`, which the browser rolls
  `trail_L`, `trail_R`  the split trails' hinges, which swing them in and out; under each `pitch_*`,
             which raises and lowers it, `tip_*` at its end and `spade_*` on that, which folds
  `pad`      the mortar's firing pad, which the browser lifts as it folds
The browser folds the mortar and the Pak for towing; the Quest draws them set up. The material `paint`
is matt.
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
PI = math.pi


def rot(axis, angle, then=(0.0, 0.0, 0.0)):
    """A cylinder turned about `axis` (its `rotateX` and the like), then moved by `then` (a `translate`)."""
    return Matrix.Translation(then) @ Matrix.Rotation(angle, 4, axis)


def trail(parent, side, hinge, yaw, pitch, length, forward, body, spade_at, spade, spade_turn, eye):
    """One split trail of a carriage: its hinge `trail_*` at `hinge` (x mirrored for `side`), turned `yaw`,
    the trail `pitch_*` pitched `pitch` running `length` metres along `forward` (+1 or -1 in z), and at its
    end `tip_*`, with its spade `spade_*` at `spade_at` turned `spade_turn`. `body` and `spade` draw the
    trail and its spade; `eye` draws the towing eye on the left trail's tip."""
    label = "L" if side < 0 else "R"
    yawed = Node(f"trail_{label}", parent, at=(side * hinge[0], hinge[1], hinge[2]), turned=(0, side * yaw, 0))
    pitched = Node(f"pitch_{label}", yawed, turned=(pitch, 0, 0))
    body(pitched)
    tip = Node(f"tip_{label}", pitched, at=(0, 0, forward * length))
    spade(Node(f"spade_{label}", tip, at=spade_at, turned=(spade_turn, 0, 0)))
    if side < 0:
        eye(tip)


# --------------------------------------------------------------------------------------------------
# The field gun, after the Swedish Haubits 77: a low carriage on tandem wheels, two split trails forward to
# the tow end, and a long barrel in a cradle on a turning upper carriage with its own power unit
# --------------------------------------------------------------------------------------------------
fresh()
MATERIALS[:] = [colour("paint", 0x56653A), colour("steel", 0x3E4244), colour("rubber", 0x1D1F20)]
PAINT, STEEL, RUBBER = range(3)
R = C["MORTAR_WHEEL_RADIUS"]
TRACK = C["MORTAR_TRACK_HALF"]
PIVOT = C["MORTAR_GUN_PIVOT"]
BARREL = C["MORTAR_BARREL_LENGTH"]
AXLE_Z = 0.9  # fore and aft of each axle, as `axles` in `spec.rs`
WHEEL_Y = -0.55  # the wheels' centres under the hull: the hard point less the suspension's rest
GROUND_Y = WHEEL_Y - R
HINGE = (0.3, -0.3, -0.3)  # each trail's hinge on the carriage, its x mirrored for the right trail
TIP = (0.0, -0.1, -1.75)  # where the closed trails meet, at the tow end
LENGTH = math.dist(HINGE, TIP)
OPEN = -0.28  # the left trail's yaw opened out to fire (mirrored for the right)
DOWN = -math.asin((HINGE[1] - (GROUND_Y + 0.05)) / LENGTH)  # its pitch down to dig its spade in
PAD_DOWN = GROUND_Y + 0.04

mortar = Node("mortar")
mortar.box((1.1, 0.4, 2.3), PAINT, at=(0, -0.25, 0))
for side in (-1, 1):
    mortar.box((0.1, 0.14, 1.9), STEEL, at=(side * 0.64, WHEEL_Y, 0))
    mortar.box((0.3, 0.3, 0.35), STEEL, at=(side * 0.55, -0.4, 0))
    mortar.box((0.38, 0.04, 2.1), PAINT, at=(side * TRACK, -0.03, 0))
for name, x, z in (("FL", -TRACK, -AXLE_Z), ("FR", TRACK, -AXLE_Z), ("RL", -TRACK, AXLE_Z), ("RR", TRACK, AXLE_Z)):
    wheel = Node(f"wheel_{name}", mortar, at=(x, WHEEL_Y, z))
    wheel.cylinder(R, R, 0.3, 16, RUBBER, shape=rot("Z", PI / 2))
    # Six-sided, so the hub shows the wheel turning.
    wheel.cylinder(0.2, 0.2, 0.32, 6, STEEL, shape=rot("Z", PI / 2))
# The travel lock the barrel rests in over the rear, its jaws either side of the tube.
mortar.box((0.14, 0.62, 0.14), STEEL, at=(0, 0.26, 1.3))
for side in (-1, 1):
    mortar.box((0.06, 0.22, 0.16), STEEL, at=(side * 0.15, PIVOT[1], 1.3))
pad = Node("pad", mortar, at=(0, PAD_DOWN, 0))
pad.cylinder(0.42, 0.46, 0.08, 14, STEEL)
pad.cylinder(0.08, 0.08, 0.5, 8, STEEL, shape=rot("Y", 0, (0, 0.29, 0)))
for side in (-1, 1):
    trail(
        mortar, side, HINGE, OPEN, DOWN, LENGTH, -1,
        body=lambda node: node.box((0.16, 0.2, LENGTH), PAINT, shift=(0, 0, -LENGTH / 2)),
        spade_at=(0, -0.08, 0.08),
        spade=lambda node: node.box((0.46, 0.42, 0.05), STEEL, shift=(0, -0.21, 0)),
        spade_turn=-DOWN,
        eye=lambda tip: tip.cylinder(0.12, 0.12, 0.06, 12, STEEL, at=(0.08, 0.02, -0.06)),
    )
turret = Node("turret", mortar, at=PIVOT)
turret.cylinder(0.45, 0.5, 0.12, 16, STEEL, at=(0, -0.69, 0))
turret.box((0.8, 0.25, 0.9), PAINT, at=(0, -0.55, 0.1))
for side in (-1, 1):
    turret.box((0.06, 0.55, 0.5), PAINT, at=(side * 0.3, -0.22, 0))
# The power unit that lets an FH77 drive itself into position, on the left of the upper carriage.
turret.box((0.34, 0.36, 0.55), PAINT, at=(-0.62, -0.45, 0.25))
turret.cylinder(0.035, 0.035, 0.3, 6, STEEL, at=(-0.62, -0.15, 0.45))
gun = Node("gun", turret)
gun.box((0.32, 0.28, 1.3), PAINT, at=(0, 0, -0.35))
for y in (0.2, -0.2):
    gun.cylinder(0.06, 0.06, 1.1, 8, STEEL, at=(0, y, -0.55), shape=rot("X", -PI / 2))
barrel = Node("recoil", gun)
barrel.cylinder(0.075, 0.11, BARREL, 12, PAINT, shape=rot("X", -PI / 2, (0, 0, -BARREL / 2)))
barrel.cylinder(0.115, 0.115, 0.32, 12, PAINT, at=(0, 0, -0.6 * BARREL), shape=rot("X", -PI / 2))
barrel.box((0.28, 0.18, 0.34), STEEL, at=(0, 0, -BARREL + 0.15))
barrel.box((0.3, 0.3, 0.4), STEEL, at=(0, 0, 0.25))
export([mortar], os.path.join(MODELS, "mortar.glb"))

# --------------------------------------------------------------------------------------------------
# The Pak 38 anti-tank gun: two disc wheels on one axle, two split trails back to the spades, and a long
# 5 cm barrel with a double-baffle muzzle brake behind a spaced shield
# --------------------------------------------------------------------------------------------------
fresh()
MATERIALS[:] = [colour("paint", 0x8F7D52), colour("steel", 0x3D4042), colour("rubber", 0x1D1F20)]
PAINT, STEEL, RUBBER = range(3)
R = C["PAK_WHEEL_RADIUS"]
TRACK = C["PAK_TRACK_HALF"]
PIVOT = C["PAK_GUN_PIVOT"]
BARREL = C["PAK_BARREL_LENGTH"]
AXLE_Z = C["PAK_AXLES_Z"][0]  # the road wheels' axle; the second is the trails' spades
WHEEL_Y = -0.3
GROUND_Y = WHEEL_Y - R
HINGE = (0.16, -0.28, AXLE_Z + 0.15)
EYE = (0.0, 0.0, C["PAK_TONGUE_Z"])  # the towing eye where the closed trails meet
LENGTH = math.dist(HINGE, EYE)
OPEN = 0.4  # the right trail's yaw spread out to fire (mirrored for the left)
DOWN = -math.asin((HINGE[1] - (GROUND_Y + 0.08)) / LENGTH)

pak = Node("pak")
pak.cylinder(0.05, 0.05, 2 * TRACK, 8, STEEL, at=(0, WHEEL_Y, AXLE_Z), shape=rot("Z", PI / 2))
pak.box((0.5, 0.22, 0.5), PAINT, at=(0, -0.22, AXLE_Z))
for side in (-1, 1):
    wheel = Node("wheel_L" if side < 0 else "wheel_R", pak, at=(side * TRACK, WHEEL_Y, AXLE_Z))
    wheel.cylinder(R, R, 0.14, 18, RUBBER, shape=rot("Z", PI / 2))
    wheel.cylinder(R - 0.07, R - 0.07, 0.16, 18, PAINT, shape=rot("Z", PI / 2))
    wheel.cylinder(0.09, 0.09, 0.22, 6, STEEL, at=(side * 0.03, 0, 0), shape=rot("Z", PI / 2))
    pak.box((0.06, 0.3, 0.3), PAINT, at=(side * (TRACK - 0.14), -0.1, AXLE_Z))
# The lower shield, between the wheels: it does not traverse.
pak.box((1.1, 0.32, 0.02), PAINT, at=(0, -0.42, AXLE_Z - 0.3), turned=(-0.15, 0, 0))
for side in (-1, 1):
    trail(
        pak, side, HINGE, OPEN, -DOWN, LENGTH, 1,
        body=lambda node: node.box((0.11, 0.15, LENGTH), PAINT, shift=(0, 0, LENGTH / 2)),
        spade_at=(0, -0.06, -0.12),
        spade=lambda node: node.box((0.34, 0.3, 0.04), STEEL, shift=(0, -0.15, 0)),
        spade_turn=DOWN,
        eye=lambda tip: tip.cylinder(0.08, 0.08, 0.05, 10, STEEL, at=(0.06, 0, 0.04)),
    )
turret = Node("turret", pak, at=PIVOT)
turret.box((0.34, 0.2, 0.4), PAINT, at=(0, -0.3, 0.05))
# Two plates either side of the barrel's slot, the top plate across, and the spaced plate ahead.
for side in (-1, 1):
    turret.box((0.62, 0.78, 0.02), PAINT, at=(side * 0.43, -0.05, -0.22), turned=(-0.18, side * -0.12, 0))
    turret.box((0.66, 0.72, 0.02), PAINT, at=(side * 0.45, -0.08, -0.3), turned=(-0.18, side * -0.12, 0))
turret.box((1.5, 0.1, 0.02), PAINT, at=(0, 0.32, -0.15), turned=(-0.18, 0, 0))
turret.box((0.06, 0.08, 0.26), STEEL, at=(-0.2, 0.12, 0.2))
gun = Node("gun", turret)
gun.box((0.2, 0.18, 1.1), PAINT, at=(0, -0.04, -0.15))
gun.cylinder(0.05, 0.05, 1.0, 8, STEEL, at=(0, -0.13, -0.3), shape=rot("X", -PI / 2))
barrel = Node("recoil", gun)
barrel.cylinder(0.03, 0.05, BARREL, 12, PAINT, shape=rot("X", -PI / 2, (0, 0, -BARREL / 2)))
# The double-baffle muzzle brake.
for back in (0.05, 0.17):
    barrel.cylinder(0.07, 0.07, 0.08, 10, STEEL, at=(0, 0, -BARREL + back), shape=rot("X", -PI / 2))
barrel.box((0.2, 0.2, 0.32), STEEL, at=(0, 0, 0.4))
export([pak], os.path.join(MODELS, "pak.glb"))

# --------------------------------------------------------------------------------------------------
# A ship's long gun on its truck carriage: two oak cheeks on four small wheels, an iron barrel resting in
# them on its trunnions. The whole carriage traverses on the deck, and runs back on its trucks when fired
# --------------------------------------------------------------------------------------------------
fresh()
MATERIALS[:] = [colour("paint", 0x6B4A2B), colour("steel", 0x26282A), colour("rope", 0xB89D6C)]
OAK, IRON, ROPE = range(3)
PIVOT = C["SHIP_GUN_PIVOT"]
BARREL = C["SHIP_GUN_BARREL_LENGTH"]
FLOOR = -PIVOT[1] - C["SHIP_GUN_HALF_EXTENTS"][1]  # the carriage's floor, from the trunnions
TRUCK = 0.15  # the trucks' radius
CHEEK = 0.95  # the cheeks' length

ship_gun = Node("ship_gun")
turret = Node("turret", ship_gun, at=PIVOT)
# Everything runs back together: the carriage under the gun and the gun in it.
carriage = Node("recoil", turret)
z = 0.18
for side in (-1, 1):
    carriage.box((0.08, 0.4, CHEEK), OAK, at=(side * 0.19, FLOOR + TRUCK + 0.2, z))
    for end, label in ((-0.33, "F"), (0.33, "R")):
        Node(f"truck_{label}{'L' if side < 0 else 'R'}", carriage, at=(side * 0.25, FLOOR + TRUCK, z + end)).cylinder(TRUCK, TRUCK, 0.08, 12, OAK, shape=rot("Z", PI / 2))
carriage.box((0.34, 0.08, CHEEK), OAK, at=(0, FLOOR + TRUCK + 0.04, z))
for end in (-0.33, 0.33):
    carriage.box((0.56, 0.1, 0.12), OAK, at=(0, FLOOR + TRUCK, z + end))
# The quoin under the breech, and the breeching rope across behind it.
carriage.box((0.18, 0.08, 0.3), OAK, at=(0, -0.14, 0.4))
carriage.cylinder(0.02, 0.02, 1.0, 6, ROPE, at=(0, -0.05, 0.38), shape=rot("Z", PI / 2))
gun = Node("gun", carriage)
# A long gun: thick at the breech, tapering to the muzzle, with a swell at the mouth and a knob behind.
gun.cylinder(0.08, 0.13, BARREL, 14, IRON, shape=rot("X", -PI / 2, (0, 0, -BARREL / 2 + 0.25)))
gun.cylinder(0.11, 0.11, 0.1, 14, IRON, at=(0, 0, -BARREL + 0.3), shape=rot("X", -PI / 2))
for at in (0.15, -0.25):
    gun.cylinder(0.14, 0.14, 0.08, 14, IRON, at=(0, 0, at), shape=rot("X", -PI / 2))
gun.sphere(0.07, 10, 8, IRON, at=(0, 0, 0.3))
gun.cylinder(0.05, 0.05, 0.36, 8, IRON, shape=rot("Z", PI / 2))
export([ship_gun], os.path.join(MODELS, "ship_gun.glb"))
