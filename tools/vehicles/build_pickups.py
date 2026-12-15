"""
Builds the guns that lie on the ground to be picked up (`gun_<name>.glb`): the same models the soldiers
hold, from Quaternius' Ultimate Gun Pack as `tools/character/guns.py` fits them.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_pickups.py

Each lies along -Z with its barrel that way and its top up, the top of its grip at the origin, at the
size it is in the hands. A gun's magazine is part of it.
"""

import os
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "../character"))

import guns  # noqa: E402
from common import MATERIALS, material  # noqa: E402
from gameframe import MODELS, Node, export, fresh  # noqa: E402

for name in guns.GUNS:
    fresh()
    gun = guns.fitted(name)
    faces = gun["body"] + gun["mag"]
    colours = sorted({colour for _, colour in faces})
    MATERIALS[:] = [material(f"colour_{i}", colour[:3]) for i, colour in enumerate(colours)]
    node = Node(f"gun_{name}")
    for corners, colour in faces:
        # The builder's gun space (x the gun's left, -y its muzzle, z up) in the game's frame.
        node.polygon([(-x, z, y) for x, y, z in corners], colours.index(colour))
    export([node], os.path.join(MODELS, f"gun_{name}.glb"))
