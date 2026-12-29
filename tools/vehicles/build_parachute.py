"""
Builds the parachute a soldier hangs from (`parachute.glb`, SOLDIER.md#falling-and-the-parachute): a ram-air
wing of nine cells on its lines, as the sport and special forces jump.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_parachute.py [-- --preview DIR]

Shapes are given in the game's frame (`gameframe.py`), about where the risers leave the shoulders
(`CHUTE_HARNESS` over the feet), facing -Z. A canopy cannot be bent in the game, so it is built in the
stages it fills through, and shown one at a time (`client_core::figure::canopy`):

  * `stage_0`: just out of its pack, a bundle of cloth streaming over its lines;
  * `stage_1` and `stage_2`: the middle cells full, then all but the ends;
  * `stage_3`: the whole wing, 7.3 m wide and 2.7 m deep, 5 m over the shoulders;
  * `heap`: the cloth lying on the ground, about its middle there.

Each stage's lines are a node of their own (`lines_0` ... `lines_3`), left out far off: the lines in their
groups down to four risers, the slider, and the brake lines down to the toggles the hands are closed on
(`CHUTE_GRIP`). The `paint` cells take the soldier's colour.
"""

import math
import os
import random
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy
from common import MATERIALS, arg
from gameframe import MODELS, Node, colour, consts, export, fresh
from mathutils import Vector

C = consts()
GRIP = Vector((C["CHUTE_GRIP"][0], C["CHUTE_GRIP"][1], -C["CHUTE_GRIP"][2]))

fresh()
# `cloth` is the cells between the coloured ones, `inside` what shows in the open mouths.
MATERIALS[:] = [colour("paint", 0x6B7F4A), colour("cloth", 0xE4E1D6), colour("inside", 0x23262A), colour("line", 0xCFCBBE), colour("strap", 0x2E3329), colour("toggle", 0xD9A521)]
PAINT, CLOTH, INSIDE, LINE, STRAP, TOGGLE = range(6)

CELLS = 9
RIBS = CELLS + 1
# The wing is bent round a point this far under the shoulders, metres, at this distance.
BOW_UNDER = 0.55
BOW = 5.55
CHORD = 2.7
# The wing's section, `(how far back along the chord, how high)` as shares of the chord: the top skin from the
# upper lip to the trailing edge, and the bottom skin from the lower lip.
TOP = [(0.03, 0.10), (0.10, 0.152), (0.24, 0.176), (0.42, 0.158), (0.68, 0.092), (1.0, 0.0)]
BOTTOM = [(0.0, 0.0), (0.12, -0.012), (0.55, -0.004), (1.0, 0.0)]
# How far along the chord the lines are sewn on, from the front, and the ribs that have them, on the right.
ROWS = [0.09, 0.34, 0.6, 0.84]
LINED = [5, 7, 9]
# Where the lines meet the risers, to each side, up and (front, rear) along, and where the slider rides.
LINK = Vector((0.26, 0.74, 0.0))
LINK_APART = 0.09
SLIDER = 0.95
# The stages' `(half the angle the wing spans round its bow, how much of the chord, how full the cells, how far
# the ends hang back and down, metres, how many strips a cell's skin is made of across, to billow between its ribs)`.
STAGES = [None, (0.27, 0.80, 0.55, 0.0, 2), (0.52, 0.95, 0.85, 0.55, 2), (0.72, 1.0, 1.0, 0.0, 4)]


class Wing:
    """The wing at one stage of filling."""

    def __init__(self, half, chord, full, droop, strips):
        self.half, self.chord, self.full, self.droop, self.strips = half, CHORD * chord, full, droop, strips

    def at(self, across, along, high, billow=0.0):
        """The point `across` the span (-1 the left end, 1 the right), `along` the chord from its front and `high`
        over it, both as shares of it, moved out from the bow by `billow` metres."""
        angle = across * self.half
        # A wing not yet full is thicker for its size, its cells round.
        out = BOW + high * CHORD * (0.75 + 0.25 * self.full) + billow
        end = max(0.0, abs(across) - 0.55) / 0.45
        # A little of the chord lies ahead of the shoulders: the wing flies ahead of who hangs from it.
        z = -0.42 * self.chord + along * self.chord + self.droop * end * end
        return Vector((math.sin(angle) * out, math.cos(angle) * out - BOW_UNDER - self.droop * end * end, z))

    def fullness(self, up, along):
        """How far a skin stands out between its ribs, metres: most over the front, pulled flat at the trailing edge."""
        return (0.115 if up > 0 else 0.05) * (1.0 - along) ** 0.6 * (1.5 - 0.5 * self.full)

    def rib(self, index):
        return -1.0 + 2.0 * index / CELLS


def skin(node, wing, section, up):
    """One skin of the wing, `up` (1 the top, -1 the bottom), each cell billowing between its ribs, creased at them."""
    width = 2.0 / CELLS
    for cell in range(CELLS):
        mat = PAINT if cell % 2 == 0 else CLOTH
        grid = []
        for strip in range(wing.strips + 1):
            share = strip / wing.strips
            round_ = 4.0 * share * (1.0 - share)
            row = []
            for along, high in section:
                row.append(node.bm.verts.new(wing.at(wing.rib(cell) + width * share, along, high, up * wing.fullness(up, along) * round_)))
            grid.append(row)
        for a, b in zip(grid, grid[1:]):
            for i in range(len(section) - 1):
                face = node.bm.faces.new([a[i], b[i], b[i + 1], a[i + 1]] if up > 0 else [a[i], a[i + 1], b[i + 1], b[i]])
                face.normal_update()
                if face.normal.y * up < 0:
                    face.normal_flip()
                face.material_index = mat
                face.smooth = True


def mouths(node, wing):
    """The open mouths of the cells at the front: the dark inside, from lip to lip."""
    lip_top, lip_bottom = TOP[0], BOTTOM[0]
    width = 2.0 / CELLS
    for cell in range(CELLS):
        for strip in range(wing.strips):
            points = []
            for share, (along, high), up in ((strip, lip_top, 1), (strip + 1, lip_top, 1), (strip + 1, lip_bottom, -1), (strip, lip_bottom, -1)):
                share /= wing.strips
                round_ = 4.0 * share * (1.0 - share)
                points.append(wing.at(wing.rib(cell) + width * share, along, high, up * wing.fullness(up, along) * round_))
            node.polygon(points, INSIDE, outward=(0, 0, -1), smooth=True)


def both(node, points, mat):
    """A sheet of cloth seen from both its sides, a few millimetres apart so that the two stay two."""
    normal = (points[1] - points[0]).cross(points[-1] - points[0]).normalized() * 0.003
    node.polygon([p + normal for p in points], mat, outward=normal)
    node.polygon([p - normal for p in points], mat, outward=-normal)


def ends(node, wing):
    """The ribs that close the wing's ends, and the stabilisers hanging from them."""
    for side in (-1.0, 1.0):
        rib = [wing.at(side, *p) for p in TOP] + [wing.at(side, *p) for p in BOTTOM[::-1][1:]]
        node.polygon(rib, PAINT, outward=(side, 0, 0))
        out = 0.46 * wing.full
        low = [wing.at(side, along, 0.0, -drop) for along, drop in ((0.06, out * 0.75), (0.3, out), (0.62, out * 0.7))]
        both(node, [wing.at(side, 0.02, 0.0), *low, wing.at(side, 0.95, 0.0)], PAINT)


def strung(node, p, q, mat, wide=0.013, thick=None):
    """A line from `p` to `q`, three-sided, or with `thick` a flat strap `wide` across, lying along the shoulders."""
    p, q = Vector(p), Vector(q)
    along = (q - p).normalized()
    across = along.cross(Vector((0, 0, 1))).normalized()
    if thick is None:
        up = along.cross(across)
        ring = [across * (wide * 0.58), (across * -0.5 + up * 0.87) * (wide * 0.58), (across * -0.5 - up * 0.87) * (wide * 0.58)]
    else:
        up = along.cross(across) * (wide / 2)
        across = across * (thick / 2)
        ring = [across + up, up - across, -across - up, across - up]
    node.loft([[p + c for c in ring], [q + c for c in ring]], lambda _: mat, smooth=thick is None)


def rigging(node, wing):
    """The lines from the wing down to the risers, the slider, the risers and the toggles."""
    for side in (-1.0, 1.0):
        links = [Vector((side * LINK.x, LINK.y, z)) for z in (-LINK_APART, LINK_APART)]
        for rib in LINED:
            across = side * wing.rib(rib)
            sewn = [wing.at(across, along, -0.004) for along in ROWS]
            # Two lines run into one a quarter of the way down: the front pair to the front riser, the rest to the rear.
            for pair, link in zip((sewn[:2], sewn[2:]), links):
                joined = (pair[0] + pair[1]) / 2
                joined += (link - joined) * 0.26
                for top in pair:
                    strung(node, top, joined, LINE)
                strung(node, joined, link, LINE)
        # The brake line, from the trailing edge into one that runs by the rear riser to the toggle in the fist.
        grip = Vector((side * GRIP.x, GRIP.y, GRIP.z))
        trailing = [wing.at(side * a, 1.0, 0.0) for a in (0.62, 0.8, 0.97)]
        joined = sum(trailing, Vector()) / 3
        joined += (links[1] - joined) * 0.34
        for top in trailing:
            strung(node, top, joined, LINE)
        strung(node, joined, links[1], LINE)
        strung(node, links[1], grip, LINE, wide=0.009)
        strung(node, grip - Vector((0.055, 0, 0)), grip + Vector((0.055, 0, 0)), TOGGLE, wide=0.02)
        for link in links:
            strung(node, (side * 0.155, 0.0, link.z * 0.45), link, STRAP, wide=0.042, thick=0.009)
    node.box((0.66, 0.012, 0.36), PAINT, at=(0, SLIDER, 0))


def bundle(node, lines):
    """Just out of its pack: the cloth a long bundle streaming up over its lines, which run up side by side."""
    draw = random.Random(4)
    around = 9
    rings = []
    for y, radius in ((3.55, 0.05), (3.8, 0.2), (4.2, 0.3), (4.7, 0.27), (5.2, 0.36), (5.6, 0.24), (5.85, 0.06)):
        lean = 0.12 * math.sin(y * 2.3)
        rings.append([Vector((lean + math.sin(a) * r, y + draw.uniform(-0.06, 0.06), 0.1 * math.cos(y * 3.1) + math.cos(a) * r)) for a, r in ((2 * math.pi * k / around, radius * draw.uniform(0.72, 1.2)) for k in range(around))])
    node.loft(rings, lambda k: PAINT if k % 2 == 0 else CLOTH, smooth=False)
    for side in (-1.0, 1.0):
        for z in (-LINK_APART, LINK_APART):
            link = Vector((side * LINK.x * 0.8, LINK.y, z))
            strung(lines, (side * 0.155, 0.0, z * 0.45), link, STRAP, wide=0.042, thick=0.009)
            for spread in (0.3, 0.8):
                strung(lines, link, (side * 0.14 * spread, 3.7, z * spread), LINE)
        grip = Vector((side * GRIP.x, GRIP.y, GRIP.z))
        strung(lines, (side * LINK.x * 0.8, LINK.y, LINK_APART), grip, LINE, wide=0.009)
        strung(lines, grip - Vector((0.055, 0, 0)), grip + Vector((0.055, 0, 0)), TOGGLE, wide=0.02)
    lines.box((0.3, 0.012, 0.2), PAINT, at=(0, 2.6, 0))


def heap(node):
    """The cloth on the ground, in folds that run along the cells, a few of its lines lying off it towards -Z."""
    draw = random.Random(11)
    across, along = 14, 6
    grid = []
    for i in range(across + 1):
        x = i / across * 2 - 1
        row = []
        for j in range(along + 1):
            z = j / along * 2 - 1
            edge = max(0.0, 1.0 - (abs(x) ** 2.4 + abs(z) ** 2.4))
            fold = 0.5 + 0.5 * math.cos(i * math.pi)
            high = edge ** 0.5 * (0.1 + 0.26 * fold * draw.uniform(0.55, 1.15) + 0.07 * draw.random())
            shape = 1.0 - 0.22 * abs(z) ** 2
            row.append(node.bm.verts.new((x * 2.3 * shape + draw.uniform(-0.09, 0.09), high - 0.03, z * 1.05 * (1.0 - 0.3 * abs(x) ** 3) + draw.uniform(-0.1, 0.1))))
        grid.append(row)
    for i, (a, b) in enumerate(zip(grid, grid[1:])):
        for j in range(along):
            for corners in ([a[j], b[j], b[j + 1]], [a[j], b[j + 1], a[j + 1]]):
                face = node.bm.faces.new(corners)
                face.normal_update()
                if face.normal.y < 0:
                    face.normal_flip()
                face.material_index = PAINT if (i // 2) % 2 == 0 else CLOTH
                face.smooth = False
    for side in (-1.0, 1.0):
        for n in range(3):
            bend = Vector((side * (0.35 + 0.35 * n), 0.02, -1.9 - 0.2 * n))
            strung(node, (side * (0.5 + 0.5 * n), 0.1, -0.7), bend, LINE)
            strung(node, bend, (side * 0.25, 0.02, -3.1), LINE)


roots = []
for stage, shape in enumerate(STAGES):
    cloth, lines = Node(f"stage_{stage}"), Node(f"lines_{stage}")
    if shape is None:
        bundle(cloth, lines)
    else:
        wing = Wing(*shape)
        skin(cloth, wing, TOP, 1)
        skin(cloth, wing, BOTTOM, -1)
        mouths(cloth, wing)
        ends(cloth, wing)
        rigging(lines, wing)
    roots += [cloth, lines]
lying = Node("heap")
heap(lying)
roots.append(lying)
export(roots, arg("--out", os.path.join(MODELS, "parachute.glb")))
for root in roots:
    print(f"{root.name}: {root.triangles()} triangles")


def preview(directory):
    """Each stage from below, ahead and behind, and the heap, a sheet a view: `<node>_<view>.png`."""
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.display.shading.show_backface_culling = True
    scene.render.resolution_x, scene.render.resolution_y = 640, 560
    camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
    scene.collection.objects.link(camera)
    scene.camera = camera
    # From Blender's frame: x right, y ahead, z up. `(from, at, how wide, metres)`.
    over = Vector((0, 0, 2.9))
    views = {
        "front": (over + Vector((0, 20, 0)), over, 8.6), "side": (over + Vector((20, 0, 0)), over, 8.6),
        "chase": (Vector((1.2, -9.5, 2.4)), Vector((0, 0, 2.6)), None), "under": (Vector((0.6, -1.6, -0.6)), Vector((0, 0.4, 4.0)), None),
        "ahead": (Vector((-7.5, 11, 5.5)), Vector((0, 0, 3.2)), None), "above": (Vector((6, -8, 11)), Vector((0, 0, 3.5)), None),
    }
    for stage in range(len(STAGES)):
        for root in roots:
            root.obj.hide_render = root.name not in (f"stage_{stage}", f"lines_{stage}")
        for view, (at, to, wide) in views.items():
            camera.data.type = "ORTHO" if wide else "PERSP"
            if wide:
                camera.data.ortho_scale = wide
            camera.data.lens = 24 if view != "under" else 18
            camera.location = at
            camera.rotation_euler = (to - at).to_track_quat("-Z", "Y").to_euler()
            scene.render.filepath = os.path.join(directory, f"stage_{stage}_{view}.png")
            bpy.ops.render.render(write_still=True)
    for root in roots:
        root.obj.hide_render = root.name != "heap"
    camera.data.type, camera.data.lens = "PERSP", 30
    at = Vector((3.5, -5.5, 3.2))
    camera.location, camera.rotation_euler = at, (-at).to_track_quat("-Z", "Y").to_euler()
    scene.render.filepath = os.path.join(directory, "heap.png")
    bpy.ops.render.render(write_still=True)


if arg("--preview"):
    preview(arg("--preview"))
