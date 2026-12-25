"""
Where a model's triangles are, and where the room in its baked picture goes.

    python3 texels.py client/public/models/bv206.glb [side of the normal picture, 1024] [u,v ...]

First the triangles of each node by material. Then, for each part, material and facing, the share of the picture
it takes and how many millimetres a texel is there: what is large in the picture and seldom seen is room wasted.
Each `u,v` (from the picture's top left, 0 to 1) is a spot to name, as a speckled patch seen in the picture.
"""

import json
import math
import struct
import sys
from array import array
from collections import defaultdict

path, *rest = sys.argv[1:]
side = int(rest.pop(0)) if rest and "," not in rest[0] else 1024
spots = [tuple(map(float, spot.split(","))) for spot in rest]
data = open(path, "rb").read()
size = struct.unpack("<I", data[12:16])[0]
gltf, start = json.loads(data[20 : 20 + size]), 28 + size


def read(index):
    accessor = gltf["accessors"][index]
    view = gltf["bufferViews"][accessor["bufferView"]]
    wide = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[accessor["type"]]
    values = array({5126: "f", 5125: "I", 5123: "H", 5121: "B"}[accessor["componentType"]])
    at = start + view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
    values.frombytes(data[at : at + accessor["count"] * wide * values.itemsize])
    return values if wide == 1 else [tuple(values[i : i + wide]) for i in range(0, len(values), wide)]


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


FACING = {(0, 1): "right", (0, -1): "left", (1, 1): "up", (1, -1): "down", (2, 1): "back", (2, -1): "front"}
rows, taken, near, far = [], set(), 0, 0
room = defaultdict(lambda: [0.0, 0.0])
for node in gltf["nodes"]:
    if "mesh" not in node:
        continue
    count = {}
    for part in gltf["meshes"][node["mesh"]]["primitives"]:
        material = gltf["materials"][part["material"]]["name"]
        corners = read(part["indices"])
        count[material] = len(corners) // 3
        if "TEXCOORD_0" not in part["attributes"] or "track_" in node["name"]:
            continue
        places, uvs = read(part["attributes"]["POSITION"]), read(part["attributes"]["TEXCOORD_0"])
        for i in range(0, len(corners), 3):
            (a, b, c), (p, q, r) = ([these[corners[i + k]] for k in range(3)] for these in (places, uvs))
            normal = cross([y - x for x, y in zip(a, b)], [y - x for x, y in zip(a, c)])
            area = math.hypot(*normal) / 2
            drawn = ((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])) / 2
            if abs(drawn) < 1e-9 or area < 1e-9:
                continue
            axis = max(range(3), key=lambda k: abs(normal[k]))
            for u, v in spots:
                edges = [((t[0] - s[0]) * (v - s[1]) - (t[1] - s[1]) * (u - s[0])) / drawn for s, t in ((p, q), (q, r), (r, p))]
                if min(edges) >= 0:
                    middle = [sum(x) / 3 for x in zip(a, b, c)]
                    print(f"{u},{v} is {node['name']}, {material}, {FACING[axis, 1 if normal[axis] > 0 else -1]}, at x {middle[0]:.2f}, y {-middle[2]:.2f}, z {middle[1]:.2f} from its origin, as the builder has it")
            # Parts and faces that share a place are counted once.
            key = frozenset(tuple(round(x, 5) for x in s) for s in (p, q, r))
            if key in taken:
                continue
            taken.add(key)
            entry = room[node["name"], material, FACING[axis, 1 if normal[axis] > 0 else -1]]
            entry[0] += abs(drawn)
            entry[1] += area
    total = sum(count.values())
    if node["name"].endswith("far"):
        far += total
    else:
        near += total
    rows.append((total, node["name"], count))

print("triangles")
alike = defaultdict(list)
for total, name, count in rows:
    alike[total, ", ".join(f"{m} {n}" for m, n in sorted(count.items(), key=lambda c: -c[1]))].append(name)
for (total, told), names in sorted(alike.items(), key=lambda row: -row[0][0] * len(row[1])):
    print(f"  {total:6} {names[0] + (f' and {len(names) - 1} like it' if len(names) > 1 else ''):30}", told)
body = sum(total for total, name, _ in rows if "wheel" not in name and "track" not in name)
print(f"  {near:6} drawn up close, {body} of them its body; {far} in the parts for far off")
if room:
    print(f"the picture, {100 * sum(drawn for drawn, _ in room.values()):.0f}% of it used")
    for (name, material, way), (drawn, area) in sorted(room.items(), key=lambda row: -row[1][0])[:30]:
        print(f"  {100 * drawn:5.1f}%  {name:14} {material:8} {way:6} {area:6.2f} m2  {1000 * math.sqrt(area / drawn) / side:5.1f} mm a texel")
