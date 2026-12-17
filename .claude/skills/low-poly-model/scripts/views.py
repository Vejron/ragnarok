"""Renders a source model and ours from the same cameras, to look at them side by side.

    Blender -b -P .claude/skills/low-poly-model/scripts/views.py -- \
        --src tools/vehicles/sources/strv122/scene.gltf --src-map=-x,-y,z --src-offset 0,0.01,-1.18 \
        --ours client/public/models/strv122.glb \
        --centre 0,2,1 --size 4.5 --out $SCRATCH/turret

writes <out>_src_<view>.png and <out>_ours_<view>.png for the views `q` (three-quarter from the front
right, above), `r` (three-quarter from the back left), `low` (front right, low down) and orthographic
`side` (from the right), `front`, `top` and `back`. `--size` is how many metres the orthographic views
show across; the perspective ones are framed to match. Either model may be left out.
"""

import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy  # noqa: E402

from trace_common import add_model, camera, floats, load_model, look_at, parse, remove, render, shaded  # noqa: E402


def add(p):
    add_model(p, "src", required=False)
    add_model(p, "ours", required=False)
    p.add_argument("--centre", type=floats, default=(0.0, 0.0, 0.0))
    p.add_argument("--size", type=float, default=10.0)
    p.add_argument("--out", required=True)
    p.add_argument("--views", default="q,r,low,side,front,top,back")
    p.add_argument("--width", type=int, default=1000)


args = parse(add)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
shaded()
scene.render.resolution_x = args.width
scene.render.resolution_y = int(args.width * 0.7)
cam = camera()
c = args.centre
s = args.size
VIEWS = {
    # name: (direction from the centre, orthographic)
    "q": ((0.45, 0.8, 0.4), False),
    "r": ((-0.5, -0.8, 0.4), False),
    "low": ((0.5, 0.85, 0.1), False),
    "side": ((1, 0, 0), True),
    "front": ((0, 1, 0), True),
    "top": ((0, 0.0001, 1), True),
    "back": ((0, -1, 0), True),
}
for which in ("src", "ours"):
    if not getattr(args, which):
        continue
    objects = load_model(args, which)
    for name in args.views.split(","):
        (dx, dy, dz), ortho = VIEWS[name]
        distance = 3.0 * s if ortho else 1.7 * s
        cam.data.type = "ORTHO" if ortho else "PERSP"
        cam.data.ortho_scale = s
        cam.data.lens = 50
        cam.data.clip_start, cam.data.clip_end = 0.01, 10 * s
        n = (dx * dx + dy * dy + dz * dz) ** 0.5
        look_at(cam, (c[0] + dx / n * distance, c[1] + dy / n * distance, c[2] + dz / n * distance), c)
        render(f"{args.out}_{which}_{name}.png")
    remove(objects)
