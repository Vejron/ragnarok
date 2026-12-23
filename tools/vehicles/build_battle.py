"""
Builds what a battle's two sides are known by (`battle.glb`, GAME-MODES.md#the-battle): their flags, the pole
they fly from and the emblems on their vehicles.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_battle.py [-- --preview <dir>]

The pictures are cut from the sheet they were drawn on (`battle/flags.jpeg`) into one atlas, `ATLAS` texels, which
is in the file as WebP. The nodes, each about its own origin, in the game's frame (`gameframe.py`):

- `pole`, its foot at the origin, `POLE` metres tall.
- `flag_<side>_<n>`: strip `n` of the `STRIPS` a flag is cut into from its hoist out, standing on its hinge: from
  the origin along +X, its middle at y = 0, and a little in under its neighbours. `client_core::flag` hangs them one
  after another.
- `flag_<side>`: the whole flag as one, for far off, from the hoist along +X.
- `emblem_<side>`: a disc a metre across, facing +Z, its top towards +Y.

Nothing in it is seen through: a flag is as long as its picture and an emblem as round.
"""

import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy
import numpy as np

import common
from common import MATERIALS, arg
from gameframe import HERE, MODELS, Node, colour, fresh

SIDES = ("blue", "red")
# Where each picture is on the sheet: left, top, right, bottom, pixels; a flag from just inside the edge that the
# sheet blends into its ground.
FLAGS = {"red": (280, 965, 1080, 1382), "blue": (1639, 965, 2440, 1382)}
EMBLEMS = {"red": (411, 312, 950, 850), "blue": (1771, 312, 2309, 850)}

# The atlas, texels: the flags one over the other on the left, the emblems on the right, each in the middle of a
# cell whose rest carries on the picture's edge, so that its smaller levels take in nothing else.
ATLAS = (1024, 768)
CELL = 384
FLAG_CELL = 640
FLAG_TEXELS = (624, 328)
EMBLEM_TEXELS = 368

# The flag's length and height, and the pole's height and radii at the foot and the top, metres
# (`client_core::flag` has the same).
LENGTH = 3.0
HEIGHT = 1.575
STRIPS = 8
POLE = 8.0
FOOT, TOP = 0.06, 0.035
# How far each face of the cloth is from its middle, metres: enough to be told apart from the other.
CLOTH = 0.004
# How far a strip runs in under its neighbours, metres, so that no light shows between them.
LAP = 0.006
# The emblem's edge is drawn this share of the picture's radius out, inside the rim the sheet blends into its ground.
RIM = 0.985
ROUND = 32


def sampled(sheet, x, y):
    """The sheet's colours at pixels (`x`, `y`), fractions of a pixel blended."""
    x, y = x - 0.5, y - 0.5
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = (x - x0)[..., None], (y - y0)[..., None]
    h, w = sheet.shape[:2]
    at = lambda i, j: sheet[np.clip(j, 0, h - 1), np.clip(i, 0, w - 1)]
    return (at(x0, y0) * (1 - fx) + at(x0 + 1, y0) * fx) * (1 - fy) + (at(x0, y0 + 1) * (1 - fx) + at(x0 + 1, y0 + 1) * fx) * fy


def cell(sheet, box, size, inside, round_):
    """A cell of the atlas `size` texels, with the sheet's picture `box` over its middle `inside` texels, and its
    edge carried on over the rest: a `round_` picture's along its radius."""
    fine = 4
    left, top, right, bottom = box
    steps = [(np.arange(n * fine) + 0.5) / fine for n in size]
    u, v = np.meshgrid(*[(step - n / 2) / (i / 2) for step, n, i in zip(steps, size, inside)])
    if round_:
        inward = np.minimum(1.0, RIM / np.maximum(np.hypot(u, v), 1e-6))
        u, v = u * inward, v * inward
    else:
        u, v = np.clip(u, -1, 1), np.clip(v, -1, 1)
    colours = sampled(sheet, (left + right) / 2 + u * (right - left) / 2, (top + bottom) / 2 + v * (bottom - top) / 2)
    return colours.reshape(size[1], fine, size[0], fine, 3).mean(axis=(1, 3))


def atlas():
    """The atlas as an image, and the sheet's pictures in it."""
    source = bpy.data.images.load(os.path.join(HERE, "battle", "flags.jpeg"))
    w, h = source.size
    sheet = np.zeros(w * h * 4, dtype=np.float32)
    source.pixels.foreach_get(sheet)
    sheet = sheet.reshape(h, w, 4)[::-1, :, :3]
    out = np.ones((ATLAS[1], ATLAS[0], 4), dtype=np.float32)
    for row, side in enumerate(SIDES):
        rows = slice(row * CELL, (row + 1) * CELL)
        out[rows, :FLAG_CELL, :3] = cell(sheet, FLAGS[side], (FLAG_CELL, CELL), FLAG_TEXELS, False)
        out[rows, FLAG_CELL:, :3] = cell(sheet, EMBLEMS[side], (CELL, CELL), (EMBLEM_TEXELS,) * 2, True)
    image = bpy.data.images.new("battle", *ATLAS, alpha=False)
    image.pixels.foreach_set(out[::-1].ravel())
    image.pack()
    return image


def painted(image):
    """A material painted by `image`, seen from the front alone."""
    m = bpy.data.materials.new("colours")
    m.use_nodes = True
    m.use_backface_culling = True
    tree = m.node_tree
    picture = tree.nodes.new("ShaderNodeTexImage")
    picture.image = image
    bsdf = tree.nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 1.0
    tree.links.new(picture.outputs["Color"], bsdf.inputs["Base Color"])
    return m


def pictured(node, points, texels, outward):
    """A face of `node` through `points`, facing `outward`, each corner showing the atlas at its `texels`."""
    face = node.polygon(points, COLOURS, outward)
    uv = node.bm.loops.layers.uv.verify()
    shown = {tuple(round(c, 6) for c in p): t for p, t in zip(points, texels)}
    for loop in face.loops:
        x, y = shown[tuple(round(c, 6) for c in loop.vert.co)]
        loop[uv].uv = (x / ATLAS[0], 1 - y / ATLAS[1])


def cloth(name, row, start, end):
    """The flag of the atlas's `row` from `start` to `end` of its length, 0 to 1, both faces, and `LAP` more
    at an end that another strip follows on."""
    node = Node(name)
    left, top = (FLAG_CELL - FLAG_TEXELS[0]) / 2, row * CELL + (CELL - FLAG_TEXELS[1]) / 2
    first, last = max(start - LAP / LENGTH, 0), min(end + LAP / LENGTH, 1)
    corners = [(first, 1), (last, 1), (last, 0), (first, 0)]
    texels = [(left + along * FLAG_TEXELS[0], top + down * FLAG_TEXELS[1]) for along, down in corners]
    for way in (1, -1):
        pictured(node, [((along - start) * LENGTH, (0.5 - down) * HEIGHT, way * CLOTH) for along, down in corners], texels, (0, 0, way))
    return node


def emblem(name, row):
    node = Node(name)
    around = [(math.cos(2 * math.pi * k / ROUND), math.sin(2 * math.pi * k / ROUND)) for k in range(ROUND)]
    middle, reach = (FLAG_CELL + CELL / 2, (row + 0.5) * CELL), EMBLEM_TEXELS / 2 * RIM
    pictured(node, [(0.5 * c, 0.5 * s, 0) for c, s in around], [(middle[0] + reach * c, middle[1] - reach * s) for c, s in around], (0, 0, 1))
    return node


fresh()
picture = atlas()
MATERIALS[:] = [colour("pole", 0xE8E9E6), colour("truck", 0xD9A520), painted(picture)]
WHITE, GOLD, COLOURS = range(3)

pole = Node("pole")
pole.cylinder(TOP, FOOT, POLE, 8, WHITE, at=(0, POLE / 2, 0))
pole.sphere(0.09, 8, 6, GOLD, at=(0, POLE + 0.05, 0))
nodes = [pole]
for row, side in enumerate(SIDES):
    nodes += [cloth(f"flag_{side}_{n}", row, n / STRIPS, (n + 1) / STRIPS) for n in range(STRIPS)]
    nodes += [cloth(f"flag_{side}", row, 0, 1), emblem(f"emblem_{side}", row)]
for node in nodes:
    node.build()
out = arg("--out", os.path.join(MODELS, "battle.glb"))
common.export(out)
print("tris:", sum(node.triangles() for node in nodes), "wrote", out, os.path.getsize(out), "bytes")

if arg("--preview"):
    os.makedirs(arg("--preview"), exist_ok=True)
    picture.filepath_raw = os.path.join(arg("--preview"), "battle-atlas.png")
    picture.file_format = "PNG"
    picture.save()
