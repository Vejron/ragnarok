"""Measures a model by casting rays at it, and prints the numbers to build from.

    Blender -b -P .claude/skills/low-poly-model/scripts/heightmap.py -- \
        --model tools/vehicles/sources/strv122/scene.gltf --model-map=-x,-y,z --model-offset 0,0.01,-1.18 \
        --model-hide 26220f7c,f8b9a0b8 --x -1.9:1.9:0.1 --y 3.1:0.4:-0.1 --widths 0.55,0.85,1.1 --bottom

prints, in our frame:
  TOP      for each (x, y) of the grid, the height of the highest surface (a ray cast down from above)
  BOTTOM   with --bottom, the lowest (a ray cast up from below), for undersides and overhangs
  WIDTH    with --widths, for each y, the outermost x on the right (+x) side at each of those heights:
           the plan outline at that height, and where a side bulges or leans
  PROFILE  with --profile-x, for each y, the top and the bottom at that x: a side outline

Ranges are start:stop:step and include the stop. `--from` sets how far out the rays start (metres from
the origin). Narrow `--model-hide` to the piece you are measuring (a turret apart from its hull, say):
whatever stands above it otherwise reads as its top.
"""

import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy  # noqa: E402
from mathutils import Vector  # noqa: E402

from trace_common import add_model, bvh, floats, load_model, parse  # noqa: E402


def span(text):
    a, b, step = (float(v) for v in text.split(":"))
    n = int(round((b - a) / step))
    return [round(a + i * step, 4) for i in range(n + 1)]


def add(p):
    add_model(p, "model")
    p.add_argument("--x", type=span, default=span("-2:2:0.1"))
    p.add_argument("--y", type=span, default=span("4:-4:-0.2"))
    p.add_argument("--bottom", action="store_true")
    p.add_argument("--widths", type=floats)
    p.add_argument("--profile-x", type=floats)
    p.add_argument("--from", dest="far", type=float, default=20.0)


args = parse(add)
bpy.ops.wm.read_factory_settings(use_empty=True)
tree = bvh(load_model(args, "model"))
FAR = args.far


def hit(origin, direction):
    found = tree.ray_cast(Vector(origin), Vector(direction), 2 * FAR)
    return found[0]


def cell(v, axis):
    return f"{v[axis]:6.2f}" if v else "     ."


def grid(title, z0, dz):
    print(f"{title}  (rows y, columns x)")
    print("     y\\x " + "".join(f"{x:6.2f}" for x in args.x))
    for y in args.y:
        print(f"{y:8.2f} " + "".join(cell(hit((x, y, z0), (0, 0, dz)), 2) for x in args.x))
    print()


grid("TOP", FAR, -1)
if args.bottom:
    grid("BOTTOM", -FAR, 1)
if args.widths:
    print("WIDTH  (outermost +x at each height)")
    print("       y\\z " + "".join(f"{z:6.2f}" for z in args.widths))
    for y in args.y:
        print(f"{y:10.2f} " + "".join(cell(hit((FAR, y, z), (-1, 0, 0)), 0) for z in args.widths))
    print()
if args.profile_x:
    for x in args.profile_x:
        print(f"PROFILE at x {x:.2f}  (y: top, bottom)")
        for y in args.y:
            print(f"{y:8.2f} {cell(hit((x, y, FAR), (0, 0, -1)), 2)} {cell(hit((x, y, -FAR), (0, 0, 1)), 2)}")
        print()
