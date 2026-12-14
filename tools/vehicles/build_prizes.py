"""
Builds the prizes a soldier carries on their back and drops when they die: the backpack (`backpack.glb`) and
a delivery's parcel (`parcel.glb`).

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_prizes.py

Each is built as worn, at its size on a soldier's back, its straps' side towards -Z (against the back of a
soldier facing -Z) and its bottom at the origin. Lying on the ground it is drawn larger (`looks::prizes`).
Shapes are given in the game's frame (`gameframe.py`).
"""

import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from common import MATERIALS
from gameframe import MODELS, Node, colour, export, fresh

# --------------------------------------------------------------------------------------------------
# The Intinor Compact Backpack (GAME-MODES.md#the-backpack): a dark grey pack, 0.36 m wide, 0.46 m tall and 0.18 m deep,
# with an orange stripe and six modem antennas on top
# --------------------------------------------------------------------------------------------------
fresh()
MATERIALS[:] = [colour("shell", 0x2B2F36), colour("stripe", 0xFF8C00), colour("antenna", 0x111316)]
SHELL, STRIPE, ANTENNA = range(3)
pack = Node("backpack")
pack.box((0.36, 0.46, 0.18), SHELL, at=(0, 0.23, 0))
pack.box((0.37, 0.05, 0.19), STRIPE, at=(0, 0.3, 0))
# Six 5G modems, an antenna each, in two rows of three.
for i in range(6):
    pack.cylinder(0.012, 0.012, 0.14, 6, ANTENNA, at=(-0.12 + (i % 3) * 0.12, 0.53, -0.04 if i < 3 else 0.04))
export([pack], os.path.join(MODELS, "backpack.glb"))

# --------------------------------------------------------------------------------------------------
# A delivery's parcel (GAME-MODES.md#deliveries): the courier's insulated cube of a bag, 0.42 m wide, 0.44 m tall and
# 0.34 m deep, teal with a white band and a strap over its lid
# --------------------------------------------------------------------------------------------------
fresh()
MATERIALS[:] = [colour("bag", 0x14A38F), colour("trim", 0xF4F1E8), colour("strap", 0x1B2429)]
BAG, TRIM, STRAP = range(3)
parcel = Node("parcel")
parcel.box((0.42, 0.44, 0.34), BAG, at=(0, 0.22, 0))
parcel.box((0.43, 0.07, 0.35), TRIM, at=(0, 0.3, 0))
# The lid's strap, over the top from back to front.
parcel.box((0.06, 0.02, 0.36), STRAP, at=(0, 0.445, 0))
export([parcel], os.path.join(MODELS, "parcel.glb"))
