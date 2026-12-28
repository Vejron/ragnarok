"""
What the people hold: each weapon's parts, its muzzle and its magazine (docs/PEOPLE.md). The AK5, sniper, K98, shotgun
and revolver are guns fitted to the hand by `guns.py`; the others are built here from boxes and tubes. How the hands
hold each is in `holds.py`.
"""

from mathutils import Matrix, Vector

import guns
from parts import MAT_GEAR, srgb

# The weapons' colours (the bodies' are in `bodies.py`).
DARK = srgb(0x2A2C31)
GUN_BODY = srgb(0x3B3F47)
GUN_TRIM = srgb(0xF2A33A)
OLIVE = srgb(0x4F5D2E)
TUBE = srgb(0x55613A)
# The AK5's and the sniper's furniture: a dark green polymer. Blued steel for barrels and bolts.
POLYMER = srgb(0x3D4531)
STEEL = srgb(0x1E2024)
CLOTH = srgb(0xF2F2EE)
CROSS = srgb(0xD93A3A)


def build_parts(B, parts, g, transform, bone):
    """Makes a weapon's `parts` with the builder `B` round its origin `g` (armature space, in the pose it is held in),
    bound to `bone` through `transform`, which un-poses them onto it. A part is one of
    - ("box", centre, size, colour): a box along the gun's axes;
    - ("tilt", centre, size, colour, angle): a box turned `angle` radians about the gun's cross axis, its
      bottom going back for a positive angle (a raked pistol grip, a curved magazine's segments);
    - ("tube", centre, (radius at the back, radius at the front, length), colour[, sides]): a tube along
      the barrel;
    - ("rod", from, to, radius, colour): a thin rod between two points (a bolt handle, a bipod's leg);
    - ("blob", centre, radii, colour);
    - ("gun", offset, name, part): an imported gun's `body` or `mag` (`guns.fitted`).
    Offsets are from `g`: x is the gun's left, -y its muzzle end, z up."""
    for part in parts:
        kind, off = part[0], part[1]
        c = g + Vector(off)
        if kind == "gun":
            B.faces(guns.fitted(part[2])[part[3]], bone, MAT_GEAR, transform=transform @ Matrix.Translation(c))
        elif kind == "box":
            B.box(c, part[2], bone, MAT_GEAR, part[3], transform=transform)
        elif kind == "tilt":
            B.box((0, 0, 0), part[2], bone, MAT_GEAR, part[3], transform=transform @ Matrix.Translation(c) @ Matrix.Rotation(part[4], 4, "X"))
        elif kind == "tube":
            back, front, length = part[2]
            sides = part[4] if len(part) > 4 else 8
            B.prism(c + Vector((0, length / 2, 0)), c - Vector((0, length / 2, 0)), back, front, bone, MAT_GEAR, part[3], sides=sides, transform=transform)
        elif kind == "rod":
            B.prism(c, g + Vector(part[2]), part[3], part[3], bone, MAT_GEAR, part[4], sides=5, transform=transform)
        else:
            B.blob(c, part[2], bone, MAT_GEAR, part[3], transform=transform)


# The pistol grip every rifle shares, raked back, and its trigger guard.
RIFLE_GRIP = [
    ("tilt", (0, 0.012, -0.058), (0.034, 0.046, 0.11), POLYMER, 0.3),
    ("box", (0, -0.045, -0.018), (0.012, 0.06, 0.01), STEEL),
    ("box", (0, -0.072, -0.008), (0.012, 0.01, 0.03), STEEL),
]
# Where a rifle's magazine well is, from the grip: the reload clip's left hand takes the magazine out
# and puts the new one in here, whichever rifle it is.
MAG_WELL = Vector((0.0, -0.135, -0.005))

# (name, stance, parts, muzzle offset from the grip or None, the magazine's parts or None). The magazine
# is a mesh of its own (`weapon_<name>_mag`), hidden while it is out of the gun, and a loose copy rides in
# the left hand through a reload (`mag_<name>`).
WEAPONS = [
    (
        # Ak 5, drawn as an AR-15: the pack's rifle with its rear sight block off and a scope on the rail.
        "ak5",
        "rifle",
        [("gun", (0, 0, 0), "ak5", "body")],
        guns.fitted("ak5")["muzzle"],
        [("gun", (0, 0, 0), "ak5", "mag")],
    ),
    (
        # A bolt-action sniper rifle in a black stock, a long scope in rings on its rail. Its magazine is a
        # steel box under the receiver.
        "sniper",
        "rifle",
        [("gun", (0, 0, 0), "sniper", "body")],
        guns.fitted("sniper")["muzzle"],
        [("box", (0, -0.135, -0.035), (0.03, 0.07, 0.07), STEEL)],
    ),
    (
        # A Mauser K98 in a walnut stock, with a short box magazine of twelve under its receiver (`k98.py`).
        "k98",
        "rifle",
        [("gun", (0, 0, 0), "k98", "body")],
        guns.fitted("k98")["muzzle"],
        [("gun", (0, 0, 0), "k98", "mag")],
    ),
    (
        # A pump shotgun: a wooden stock and pump, the barrel over its tube magazine.
        "shotgun",
        "rifle",
        [("gun", (0, 0, 0), "shotgun", "body")],
        guns.fitted("shotgun")["muzzle"],
        None,
    ),
    (
        # An anti-tank rifle: a long heavy barrel with a slotted muzzle brake, a bipod folded along it, a
        # carrying handle, a long scope and a box magazine.
        "at_rifle",
        "rifle",
        [
            ("box", (0, -0.10, 0.04), (0.06, 0.42, 0.08), GUN_BODY),  # receiver
            ("box", (0, -0.36, 0.035), (0.064, 0.16, 0.07), POLYMER),  # barrel shroud
            ("tube", (0, -0.72, 0.045), (0.02, 0.017, 0.56), STEEL),  # barrel
            ("box", (0, -1.03, 0.045), (0.07, 0.08, 0.045), STEEL),  # muzzle brake
            ("box", (0, -1.03, 0.045), (0.074, 0.012, 0.02), DARK),  # its slots
            ("box", (0, 0.2, 0.03), (0.05, 0.22, 0.085), GUN_BODY),  # stock
            ("box", (0, 0.32, 0.005), (0.06, 0.04, 0.16), DARK),  # recoil pad
            ("box", (0, 0.2, 0.085), (0.04, 0.14, 0.025), POLYMER),  # cheek rest
            ("box", (0, -0.28, 0.115), (0.02, 0.12, 0.02), STEEL),  # carrying handle
            ("box", (0, -0.24, 0.095), (0.016, 0.016, 0.03), STEEL),
            ("box", (0, -0.32, 0.095), (0.016, 0.016, 0.03), STEEL),
            ("tube", (0, -0.03, 0.135), (0.024, 0.024, 0.24), STEEL),  # scope
            ("tube", (0, -0.18, 0.135), (0.026, 0.036, 0.07), STEEL),
            ("box", (0, -0.03, 0.1), (0.03, 0.14, 0.02), STEEL),  # its rail
            ("rod", (0.02, -0.44, 0.0), (0.02, -0.80, 0.01), 0.008, STEEL),  # bipod, folded
            ("rod", (-0.02, -0.44, 0.0), (-0.02, -0.80, 0.01), 0.008, STEEL),
            ("box", (0, -0.44, 0.005), (0.06, 0.03, 0.025), STEEL),  # its yoke
        ] + RIFLE_GRIP,
        (0, -1.08, 0.045),
        [("box", (0, -0.135, -0.05), (0.04, 0.085, 0.1), STEEL)],
    ),
    (
        # A snub-nosed revolver with a wooden grip.
        "revolver",
        "pistol",
        [("gun", (0, 0, 0), "revolver", "body")],
        guns.fitted("revolver")["muzzle"],
        None,
    ),
    (
        "grenade",
        "hold",
        [
            ("blob", (0, -0.03, 0.0), (0.055, 0.055, 0.065), OLIVE),
            ("box", (0, -0.03, 0.065), (0.03, 0.03, 0.03), GUN_BODY),
            ("box", (0.03, -0.03, 0.06), (0.012, 0.02, 0.07), GUN_TRIM),
        ],
        None,
        None,
    ),
    (
        "bandage",
        "hold",
        [
            ("box", (0, -0.03, 0.0), (0.12, 0.07, 0.06), CLOTH),
            ("box", (0, -0.03, 0.0), (0.075, 0.075, 0.02), CROSS),
            ("box", (0, -0.03, 0.0), (0.02, 0.075, 0.065), CROSS),
        ],
        None,
        None,
    ),
    (
        # Carl Gustaf: an olive tube over the shoulder, the venturi flaring out behind, a sight on its left.
        "carl_gustaf",
        "shoulder",
        [
            ("tube", (-0.03, 0.20, 0.20), (0.05, 0.05, 1.0), TUBE),  # barrel
            ("tube", (-0.03, 0.74, 0.20), (0.075, 0.052, 0.10), DARK),  # venturi
            ("tube", (-0.03, -0.31, 0.20), (0.058, 0.058, 0.06), DARK),  # muzzle ring
            ("tube", (-0.03, 0.20, 0.20), (0.058, 0.058, 0.07), DARK),  # shoulder piece band
            ("box", (-0.01, -0.02, 0.07), (0.04, 0.05, 0.15), GUN_TRIM),  # pistol grip
            ("box", (-0.02, -0.20, 0.10), (0.035, 0.04, 0.12), DARK),  # front grip
            ("tube", (0.085, -0.05, 0.25), (0.03, 0.03, 0.16), DARK),  # sight, a tube on its left
            ("box", (0.04, -0.05, 0.235), (0.05, 0.06, 0.03), DARK),  # its mount
            ("box", (-0.03, 0.30, 0.14), (0.05, 0.12, 0.03), DARK),  # shoulder rest
        ],
        (-0.03, -0.34, 0.20),
        None,
    ),
]
