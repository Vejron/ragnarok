"""
The heavy machine gun that the RG-32 carries on its ring and the Strv 104 on its cupola: one gun, drawn on whatever
part tips it. Its places are (right, ahead, up) in metres from its own line, the way it fires ahead.
"""

from mathutils import Vector

from common import convex
from surface import Wall

# How far out the muzzle is, and where the hands are on the grips.
MUZZLE, GRIPS = 1.75, 0.18


def machine_gun(part, at, paint, metal, dark, belt):
    """The gun on `part`: its cradle, the receiver with its cover, the grips behind it, the jacketed barrel, and the
    ammunition's box on its left with the belt over into the receiver. `at` gives a place on the gun in the part's own
    frame; the rest are the numbers of its materials."""
    solid = lambda points, mat: convex(part, [at(*p) for p in points], mat)
    rod = lambda a, b, width, mat: part.bar(at(*a), at(*b), width, width, mat)
    tube = lambda y, radius, long, mat, sides: part.cylinder(at(0.0, y, 0.0), radius, long, mat, axis="Y", segments=sides, smooth=True)
    solid([(x, y, up) for x in (-0.075, 0.075) for y, up in ((0.38, -0.12), (0.86, -0.12), (0.86, -0.05), (0.38, -0.05))], paint)
    solid([(x, y, up) for x in (-0.05, 0.05) for y, up in ((0.24, -0.06), (0.9, -0.06), (0.9, 0.035), (0.8, 0.075), (0.24, 0.075))], metal)
    for s in (-1, 1):
        rod((s * 0.07, GRIPS, -0.05), (s * 0.07, GRIPS, 0.08), 0.028, dark)
    solid([(x, y, up) for x in (-0.09, 0.09) for y in (0.17, 0.25) for up in (-0.045, -0.02)], metal)
    tube(1.04, 0.038, 0.3, metal, 8)
    tube(1.42, 0.02, 0.5, metal, 6)
    tube(MUZZLE - 0.06, 0.03, 0.12, dark, 6)
    solid([(x, y, up) for x in (-0.27, -0.09) for y in (0.42, 0.76) for up in (-0.14, 0.06)], paint)
    solid([(x, y, up) for y in (0.54, 0.64) for x, up in ((-0.16, 0.05), (-0.16, 0.075), (-0.045, 0.045), (-0.045, 0.07))], belt)


def machine_gun_detail(r, at):
    """What is on it in the baked surface alone: the cover's seam, its pins and the ribs of the ammunition's box. `at` as
    `machine_gun`'s, but in the vehicle's frame."""
    middle = Vector(at(0.0, 0.5, 0.0))
    for s in (-1, 1):
        flank = Wall(r, lambda y, up: at(s * 0.05, y, up), middle)
        flank.seam((0.26, 0.03), (0.88, 0.03), width=0.018, deep=0.006)
        for y in (0.3, 0.46, 0.62, 0.78):
            flank.bolt(y, -0.02, radius=0.011, high=0.014)
    tin = Wall(r, lambda y, up: at(-0.27, y, up), middle)
    for y in (0.5, 0.59, 0.68):
        tin.rib((y, -0.1), (y, 0.02), width=0.04, high=0.01)
