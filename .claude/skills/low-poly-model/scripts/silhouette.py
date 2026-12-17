"""How closely our model's outline follows the source's, from the side, the top and the front.

    Blender -b -P .claude/skills/low-poly-model/scripts/silhouette.py -- \
        --src tools/vehicles/sources/strv122/scene.gltf --src-map=-x,-y,z --src-offset 0,0.01,-1.18 \
        --src-hide 26220f7c,f8b9a0b8 \
        --ours client/public/models/strv122.glb --ours-hide wheel_,track_ \
        --box -2.1,2.1,-4.2,6,-1.25,1.75 --out $SCRATCH/cmp

`--box` is xmin,xmax,ymin,ymax,zmin,zmax in our frame: what the orthographic masks take in. For each view
it prints the overlap (intersection over union, 1 is a perfect match) and the area only one of them
covers, and writes <out>_<view>.png: grey where both are, blue ours only, red the source's only, with a
line every half metre. Hide on both sides what one of them lacks (wheels, aerials, a gun the other has
longer) or it reads as a difference.
"""

import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy  # noqa: E402
import numpy as np  # noqa: E402

from trace_common import add_model, camera, flat_white, floats, load_model, parse, read_mask, remove, render, save_rgb  # noqa: E402


def add(p):
    add_model(p, "src")
    add_model(p, "ours")
    p.add_argument("--box", type=floats, required=True)
    p.add_argument("--px", type=float, default=0.01, help="metres a pixel")
    p.add_argument("--out", required=True)


args = parse(add)
x0, x1, y0, y1, z0, z1 = args.box
PX = args.px
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
flat_white()
cam = camera()
cam.data.type = "ORTHO"
cam.data.clip_start, cam.data.clip_end = 0.001, 200
VIEWS = {
    # name: (width, height, camera location, rotation); image right and up are named in the comment.
    "side": (y1 - y0, z1 - z0, (50, (y0 + y1) / 2, (z0 + z1) / 2), (math.pi / 2, 0, math.pi / 2)),  # right +y, up +z
    "top": (x1 - x0, y1 - y0, ((x0 + x1) / 2, (y0 + y1) / 2, 50), (0, 0, 0)),  # right +x, up +y
    "front": (x1 - x0, z1 - z0, ((x0 + x1) / 2, 50, (z0 + z1) / 2), (math.pi / 2, 0, math.pi)),  # right -x, up +z
}


def masks(which):
    objects = load_model(args, which)
    out = {}
    for name, (w, h, location, rotation) in VIEWS.items():
        scene.render.resolution_x, scene.render.resolution_y = int(round(w / PX)), int(round(h / PX))
        cam.data.ortho_scale = max(w, h)
        cam.location, cam.rotation_euler = location, rotation
        path = f"{args.out}_mask.png"
        render(path)
        out[name] = read_mask(path)
    remove(objects)
    return out


theirs = masks("src")
ours = masks("ours")
os.remove(f"{args.out}_mask.png")
step = int(round(0.5 / PX))
for name in VIEWS:
    a, b = ours[name], theirs[name]
    iou = (a & b).sum() / max((a | b).sum(), 1)
    print(f"{name:5s}  overlap {iou:.3f}   ours only {(a & ~b).sum() * PX * PX:.2f} m²   source only {(b & ~a).sum() * PX * PX:.2f} m²")
    rgb = np.ones(a.shape + (3,))
    rgb[a & b] = (0.55, 0.55, 0.55)
    rgb[a & ~b] = (0.2, 0.4, 1.0)
    rgb[b & ~a] = (1.0, 0.3, 0.3)
    rgb[:, ::step] *= 0.6
    rgb[::step, :] *= 0.6
    save_rgb(rgb, f"{args.out}_{name}.png")
