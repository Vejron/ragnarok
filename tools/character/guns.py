"""
The guns that are not built from parts: models from Quaternius' Ultimate Gun Pack (CC0, `guns/`), read
from their OBJ files and fitted to the hands.

A pack model is one mesh in flat-coloured materials, its barrel along +x, y up, about six times life
size, made of loose pieces (a stock, a barrel, a scope, a magazine) that touch without sharing vertices.
`fitted(name)` reads one, takes pieces out or adds another file's (a scope), widens a scope so an eye in
a headset finds it, and hands the faces back in the builder's gun space: metres from where the right
hand holds it, x the gun's left, -y its muzzle end, z up (`build_parts`).

One gun is not of the pack: the K98, which `k98.py` makes from its measurements in the same space.

No Blender in here: `build_character.py` puts the faces on the right hand, and `build_pickups.py`
writes them as the guns lying on the ground.
"""

import os

import k98

HERE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "guns")

# How much each scope is widened across its tube, from the foot of its rings: half as wide again, as the
# scopes built from parts are, since an eye in a headset has to find the eyepiece.
SCOPE_WIDER = 1.5

# A box in a pack model's own space, (x0, x1, y0, y1): a piece is in it when all of it is.
EVERYWHERE = (-99.0, 99.0, -99.0, 99.0)

# Each gun: its file, how many metres one of the file's units is, the point of the file that the right
# hand's `R` point holds (x, y: the top of the grip, under the receiver), and what is done to its pieces:
# - `drop`: boxes whose pieces are left out;
# - `add`: (file, x, y) another file's pieces, moved by that much;
# - `scope`: the box holding the scope and its rings, widened (`SCOPE_WIDER`);
# - `mag`: the box holding the magazine, which is a mesh of its own (it comes out in a reload).
GUNS = {
    # A bolt-action rifle in a black stock, its scope in rings on a rail.
    "sniper": dict(file="SniperRifle_4", scale=0.18, grip=(0.22, -0.08), scope=(-0.1, 2.2, 0.24, 0.7)),
    # An AR-15. Its rear sight block goes, and the pack's scope sits on the rail there.
    "ak5": dict(
        file="AssaultRifle2_1", scale=0.17, grip=(0.2, 0.42),
        drop=[(-0.15, 0.45, 0.75, 1.0)],
        add=[("Scope_1", 0.55, 0.80)],
        scope=(-0.6, 1.6, 0.76, 1.3),
        mag=(0.6, 1.25, -0.8, 0.4),
    ),
    # A pump shotgun with a wooden stock and pump.
    "shotgun": dict(file="Shotgun_4", scale=0.17, grip=(0.12, -0.08)),
    # A snub-nosed revolver with a wooden grip.
    "revolver": dict(file="Revolver_4", scale=0.16, grip=(0.2, 0.15)),
    # A Mauser K98, made from parts.
    "k98": dict(made=k98.rifle),
}


def read(file):
    """A pack file's vertices, and its faces as (vertex indices, linear rgb)."""
    colours, name = {}, None
    for line in open(os.path.join(HERE, file + ".mtl")):
        p = line.split()
        if p[:1] == ["newmtl"]:
            name = p[1]
        elif p[:1] == ["Kd"]:
            colours[name] = (float(p[1]), float(p[2]), float(p[3]), 1.0)
    verts, faces, colour, glass = [], [], None, False
    for line in open(os.path.join(HERE, file + ".obj")):
        p = line.split()
        if not p:
            continue
        if p[0] == "v":
            verts.append((float(p[1]), float(p[2]), float(p[3])))
        elif p[0] == "usemtl":
            colour, glass = colours[p[1]], p[1] == "Glass"
        elif p[0] == "f":
            faces.append(([int(c.split("/")[0]) - 1 for c in p[1:]], colour, glass))
    return verts, faces


def pieces(verts, faces):
    """The faces grouped into the loose pieces they make: faces that share a place are one piece."""
    at = {}
    place = [at.setdefault(tuple(round(c, 4) for c in v), i) for i, v in enumerate(verts)]
    parent = list(range(len(verts)))

    def root(a):
        while parent[a] != a:
            parent[a] = parent[parent[a]]
            a = parent[a]
        return a

    for corners, _, _ in faces:
        for i in corners[1:]:
            parent[root(place[i])] = root(place[corners[0]])
    out = {}
    for face in faces:
        out.setdefault(root(place[face[0][0]]), []).append(face)
    return list(out.values())


def inside(piece, verts, box):
    x0, x1, y0, y1 = box
    return all(x0 <= verts[i][0] <= x1 and y0 <= verts[i][1] <= y1 for corners, _, _ in piece for i in corners)


def fitted(name):
    """The gun `name` in the builder's gun space: `body` and `mag` (each a list of faces, a face being
    its corners' places and its colour), `muzzle` (where the barrel ends), and `lens` (the middle of the
    scope's eye end and the glass's radius there, or None)."""
    spec = GUNS[name]
    if "made" in spec:
        return spec["made"]()
    verts, faces = read(spec["file"])
    for file, dx, dy in spec.get("add", []):
        more, more_faces = read(file)
        base = len(verts)
        verts += [(x + dx, y + dy, z) for x, y, z in more]
        faces += [([i + base for i in corners], colour, glass) for corners, colour, glass in more_faces]
    kept = [p for p in pieces(verts, faces) if not any(inside(p, verts, box) for box in spec.get("drop", []))]

    lens = None
    if "scope" in spec:
        scope = [p for p in kept if inside(p, verts, spec["scope"])]
        moved = {i for p in scope for corners, _, _ in p for i in corners}
        foot = min(verts[i][1] for i in moved)
        for i in moved:
            x, y, z = verts[i]
            verts[i] = (x, foot + (y - foot) * SCOPE_WIDER, z * SCOPE_WIDER)
        # The eye end: the glass nearest the stock, and the tube's rim just behind it.
        glass = {i for p in scope for corners, _, is_glass in p if is_glass for i in corners}
        back = min(verts[i][0] for i in glass)
        eye = [verts[i] for i in glass if verts[i][0] < back + 0.05]
        cy = (min(v[1] for v in eye) + max(v[1] for v in eye)) / 2
        radius = max(abs(v[2]) for v in eye)
        lens = ((min(verts[i][0] for i in moved), cy, 0.0), radius)

    # The barrel's end: the middle of the foremost vertices.
    front = max(verts[i][0] for p in kept for corners, _, _ in p for i in corners)
    tip = [verts[i] for p in kept for corners, _, _ in p for i in corners if verts[i][0] > front - 0.01]
    muzzle = (front, (min(v[1] for v in tip) + max(v[1] for v in tip)) / 2, 0.0)

    s, (gx, gy) = spec["scale"], spec["grip"]

    def place(v):
        return (-v[2] * s, -(v[0] - gx) * s, (v[1] - gy) * s)

    out = dict(body=[], mag=[], muzzle=place(muzzle), lens=lens and (place(lens[0]), lens[1] * s))
    for piece in kept:
        part = "mag" if "mag" in spec and inside(piece, verts, spec["mag"]) else "body"
        for corners, colour, _ in piece:
            out[part].append(([place(verts[i]) for i in corners], colour))
    return out


if __name__ == "__main__":
    # The numbers the sight table wants (`looks::sights`): each lens from its gun's muzzle.
    for name in GUNS:
        gun = fitted(name)
        m = gun["muzzle"]
        print(f"{name}: muzzle ({m[0]:.3f}, {m[1]:.3f}, {m[2]:.3f}), {sum(len(corners) - 2 for corners, *_ in gun['body'] + gun['mag'])} triangles")
        if gun["lens"]:
            (x, y, z), r = gun["lens"]
            print(f"  lens: back {y - m[1]:.3f}, up {z - m[2]:.3f}, left {x - m[0]:.3f}, radius {r:.4f}")
