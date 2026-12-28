"""
Paints a procedural model from one picture: lays its parts out side by side in the picture, bakes a
worn finish of each material's colour into it with Cycles, stamps decals on it and then draws every
baked material from the picture. The finish is panel seams, chipped and rubbed edges, ambient
occlusion with grime in the corners, mottling and fine scratches. A material baked as a vent gets slats across it.

A builder calls `unwrap`, `bake`, any `stamp`s and then `dress`, after its parts are built and before
it exports. Parts are baked as they stand when built, each by itself: one part does not shade another.

`Coat` is the other way to such a picture, for a model that has a baked surface as well (`surface.py`): its colours
painted texel by texel from what that bake says of each, so both are laid out alike.
"""

import contextlib
import math

import bpy
import numpy as np
from mathutils import Vector

# The finishes a baked material can be given.
PLAIN, VENT = "plain", "vent"
# The panels' seams: how far apart they run along each of a part's axes and where they start, and
# how wide a seam is, metres.
SEAM_PERIOD = (1.15, 0.95, 1.25)
SEAM_OFFSET = (0.31, 0.17, 0.44)
SEAM = 0.02
# The ambient occlusion baked in: how far round a point the part is looked for, metres, and how dark a
# point it hides completely is (the share of its light taken away).
AO_REACH = 1.0
AO_DEPTH = 0.7


def unwrap(objects, materials, margin=0.004):
    """Lays the faces of `objects` drawn in `materials` (indices) out in one picture, all at one scale.
    Faces in any other material keep no room in it. The parts are shared out between the picture's
    four quarters, none crossing from one into another, as the Quest cuts a picture larger than its
    layers into quarters and reads each triangle from one."""
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
        for polygon in obj.data.polygons:
            polygon.select = polygon.material_index in materials
    edit(objects)
    bpy.ops.uv.smart_project(angle_limit=math.radians(50.0), island_margin=margin, area_weight=0.0, correct_aspect=True, scale_to_bounds=False)
    bpy.ops.object.mode_set(mode="OBJECT")

    def area(obj):
        return sum(p.area for p in obj.data.polygons if p.material_index in materials)

    quarters = [[] for _ in range(4)]
    for obj in sorted(objects, key=area, reverse=True):
        min(quarters, key=lambda quarter: sum(map(area, quarter))).append(obj)
    for quarter in quarters:
        edit(quarter)
        bpy.ops.uv.select_all(action="SELECT")
        bpy.ops.uv.pack_islands(rotate=True, margin=2.0 * margin)
        bpy.ops.object.mode_set(mode="OBJECT")

    # Each quarter packed to fill the picture: shrunk into its own corner, all to the scale of the
    # most crowded, so a metre is as many texels on every part.
    def density(quarter):
        laid = sum(uv_area(obj, p) for obj in quarter for p in obj.data.polygons if p.material_index in materials)
        return math.sqrt(laid / max(sum(map(area, quarter)), 1e-9))

    scale = 0.5 * min(density(quarter) for quarter in quarters)
    for k, quarter in enumerate(quarters):
        shrink = scale / density(quarter)
        corner = Vector(((k % 2) * 0.5, (k // 2) * 0.5))
        for obj in quarter:
            uv = obj.data.uv_layers.active.data
            for polygon in obj.data.polygons:
                if polygon.material_index in materials:
                    for loop in polygon.loop_indices:
                        uv[loop].uv = corner + uv[loop].uv * shrink


def edit(objects):
    """Puts `objects`, and only them, in edit mode together."""
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]
    bpy.ops.object.mode_set(mode="EDIT")


def uv_area(obj, polygon):
    uv = obj.data.uv_layers.active.data
    points = [uv[k].uv for k in polygon.loop_indices]
    return abs(sum(a.x * b.y - b.x * a.y for a, b in zip(points, points[1:] + points[:1]))) / 2.0


class Nodes:
    """Builds a material's node tree a node at a time: each call takes sockets or numbers and gives
    the socket it made."""

    def __init__(self, material):
        self.tree = material.node_tree
        self.tree.nodes.clear()

    def node(self, kind, **props):
        n = self.tree.nodes.new(kind)
        for key, value in props.items():
            setattr(n, key, value)
        return n

    def feed(self, socket, value):
        if isinstance(value, bpy.types.NodeSocket):
            self.tree.links.new(value, socket)
        else:
            socket.default_value = value

    def math(self, op, a, b=0.0, clamp=False):
        n = self.node("ShaderNodeMath", operation=op, use_clamp=clamp)
        self.feed(n.inputs[0], a)
        self.feed(n.inputs[1], b)
        return n.outputs[0]

    def vec(self, op, a, b=(0.0, 0.0, 0.0)):
        n = self.node("ShaderNodeVectorMath", operation=op)
        self.feed(n.inputs[0], a)
        self.feed(n.inputs[1], b)
        return n.outputs["Value" if op == "DOT_PRODUCT" else "Vector"]

    def scale(self, a, by):
        n = self.node("ShaderNodeVectorMath", operation="SCALE")
        self.feed(n.inputs[0], a)
        self.feed(n.inputs["Scale"], by)
        return n.outputs["Vector"]

    def lerp(self, a, b, t):
        """From colour `a` to `b` as `t` goes from 0 to 1."""
        return self.vec("ADD", a, self.scale(self.vec("SUBTRACT", b, a), t))

    def ramp(self, value, low, high):
        """0 below `low`, 1 above `high`, smooth between."""
        n = self.node("ShaderNodeMapRange", interpolation_type="SMOOTHSTEP")
        self.feed(n.inputs["Value"], value)
        n.inputs["From Min"].default_value, n.inputs["From Max"].default_value = low, high
        return n.outputs["Result"]

    def noise(self, vector, scale, detail=3.0):
        n = self.node("ShaderNodeTexNoise")
        self.feed(n.inputs["Vector"], vector)
        n.inputs["Scale"].default_value, n.inputs["Detail"].default_value = scale, detail
        return n.outputs["Fac"]

    def axis(self, vector, k):
        n = self.node("ShaderNodeSeparateXYZ")
        self.feed(n.inputs[0], vector)
        return n.outputs[k]


def finish(material, colour, kind, image, worn):
    """Gives `material` a tree that bakes `colour` (linear RGB) worn as the model wears it into `image`.
    Where it is rubbed bare it shows `worn`."""
    # Scratches show on paint, hardly at all on what is dark to begin with.
    scratched = 0.35 if sum(colour) > 0.15 else 0.1
    t = Nodes(material)
    at = t.node("ShaderNodeTexCoord").outputs["Object"]
    normal = t.node("ShaderNodeNewGeometry").outputs["Normal"]
    base = colour

    if kind == VENT:
        # Slats across it every 7 cm along the part, the gaps between them nearly black.
        slat = t.math("LESS_THAN", t.math("FRACT", t.math("DIVIDE", t.axis(at, 1), 0.07)), 0.55)
        base = t.lerp((0.006, 0.006, 0.007), colour, slat)
    else:
        # Panel seams: a grid of thin dark lines over every face, across whichever two axes lie in it,
        # each with the panel's edge catching the light beside it.
        seams, lips = 0.0, 0.0
        for k in range(3):
            lies = t.math("LESS_THAN", t.math("ABSOLUTE", t.axis(normal, k)), 0.6)
            along = t.math("FRACT", t.math("DIVIDE", t.math("ADD", t.axis(at, k), SEAM_OFFSET[k]), SEAM_PERIOD[k]))
            seams = t.math("MAXIMUM", seams, t.math("MULTIPLY", lies, t.math("LESS_THAN", along, SEAM / SEAM_PERIOD[k])))
            lip = t.math("MULTIPLY", t.math("GREATER_THAN", along, SEAM / SEAM_PERIOD[k]), t.math("LESS_THAN", along, 2.0 * SEAM / SEAM_PERIOD[k]))
            lips = t.math("MAXIMUM", lips, t.math("MULTIPLY", lies, lip))
        # Each panel a shade lighter or darker than the next.
        panel = t.vec("FLOOR", t.vec("DIVIDE", t.vec("ADD", at, SEAM_OFFSET), SEAM_PERIOD))
        shade = t.node("ShaderNodeTexWhiteNoise", noise_dimensions="3D")
        t.feed(shade.inputs["Vector"], panel)
        base = t.scale(base, t.math("ADD", 0.9, t.math("MULTIPLY", shade.outputs["Value"], 0.2)))
        base = t.lerp(base, t.scale(colour, 1.35), t.math("MULTIPLY", lips, 0.6))
        base = t.lerp(base, t.scale(colour, 0.35), t.math("MULTIPLY", seams, 0.85))

    # Mottled, as paint weathered unevenly.
    mottle = t.math("ADD", 0.86, t.math("MULTIPLY", t.noise(at, 1.8, 4.0), 0.28))
    base = t.scale(base, t.math("MULTIPLY", mottle, t.math("ADD", 0.96, t.math("MULTIPLY", t.noise(at, 22.0, 2.0), 0.08))))

    # Fine scratches: long thin flecks a little lighter than the paint.
    streak = t.vec("MULTIPLY", at, (6.0, 1.2, 6.0))
    scratches = t.ramp(t.noise(streak, 9.0, 6.0), 0.66, 0.72)
    base = t.lerp(base, worn, t.math("MULTIPLY", scratches, scratched))

    # The edges: rubbed and chipped down to bare metal in places.
    bevel = t.node("ShaderNodeBevel", samples=8)
    bevel.inputs["Radius"].default_value = 0.03
    edge = t.ramp(t.math("SUBTRACT", 1.0, t.vec("DOT_PRODUCT", bevel.outputs["Normal"], normal)), 0.02, 0.12)
    chips = t.ramp(t.noise(at, 14.0, 4.0), 0.42, 0.52)
    base = t.lerp(base, worn, t.math("MULTIPLY", edge, t.math("ADD", 0.25, t.math("MULTIPLY", chips, 0.65))))

    # Shade and grime gathered in its corners and recesses, from what of the part itself is near.
    ao = t.node("ShaderNodeAmbientOcclusion", only_local=True, samples=32)
    ao.inputs["Distance"].default_value = AO_REACH
    base = t.scale(base, t.math("ADD", 1.0 - AO_DEPTH, t.math("MULTIPLY", t.math("POWER", ao.outputs["AO"], 1.5), AO_DEPTH)))

    emit = t.node("ShaderNodeEmission")
    t.feed(emit.inputs["Color"], base)
    out = t.node("ShaderNodeOutputMaterial")
    t.tree.links.new(emit.outputs[0], out.inputs["Surface"])
    target = t.node("ShaderNodeTexImage", image=image)
    t.tree.nodes.active = target


def bake(objects, finishes, size, samples=16):
    """Bakes each material in `finishes` ({material: (linear rgb, kind, worn rgb)}) into a new
    `size` square picture, and gives it back. Every other material of `objects` bakes nowhere."""
    image = bpy.data.images.new("skin", size, size, alpha=False)
    spare = bpy.data.images.new("spare", 8, 8, alpha=False)
    for obj in objects:
        for material in obj.data.materials:
            if material in finishes:
                colour, kind, worn = finishes[material]
                finish(material, colour, kind, image, worn)
            elif not any(n.type == "TEX_IMAGE" and n.image == spare for n in material.node_tree.nodes):
                material.node_tree.nodes.active = material.node_tree.nodes.new("ShaderNodeTexImage")
                material.node_tree.nodes.active.image = spare
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = samples
    scene.render.bake.margin = 8
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = objects[0]
    bpy.ops.object.bake(type="EMIT")
    bpy.data.images.remove(spare)
    return image


# A pixel font for the decals: each letter five wide (a full stop one) and seven high, rows from the top.
FONT = {
    "A": ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
    "C": ["01110", "10001", "10000", "10000", "10000", "10001", "01110"],
    "E": ["11111", "10000", "10000", "11110", "10000", "10000", "11111"],
    "I": ["11111", "00100", "00100", "00100", "00100", "00100", "11111"],
    "K": ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
    "N": ["10001", "11001", "10101", "10011", "10001", "10001", "10001"],
    "O": ["01110", "10001", "10001", "10001", "10001", "10001", "01110"],
    "S": ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
    "T": ["11111", "00100", "00100", "00100", "00100", "00100", "00100"],
    "U": ["10001", "10001", "10001", "10001", "10001", "10001", "01110"],
    "D": ["11110", "10001", "10001", "10001", "10001", "10001", "11110"],
    "G": ["01110", "10001", "10000", "10111", "10001", "10001", "01111"],
    "J": ["00111", "00010", "00010", "00010", "00010", "10010", "01100"],
    "R": ["11110", "10001", "10001", "11110", "10100", "10010", "10001"],
    "-": ["00000", "00000", "00000", "11111", "00000", "00000", "00000"],
    "8": ["01110", "10001", "10001", "01110", "10001", "10001", "01110"],
    "0": ["01110", "10011", "10101", "10101", "11001", "10001", "01110"],
    "7": ["11111", "00001", "00010", "00100", "01000", "01000", "01000"],
    "4": ["00010", "00110", "01010", "10010", "11111", "00010", "00010"],
    "M": ["10001", "11011", "10101", "10101", "10001", "10001", "10001"],
    "P": ["11110", "10001", "10001", "11110", "10000", "10000", "10000"],
    "Y": ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
    "1": ["00100", "01100", "00100", "00100", "00100", "00100", "01110"],
    "2": ["01110", "10001", "00001", "00110", "01000", "10000", "11111"],
    "5": ["11111", "10000", "11110", "00001", "00001", "10001", "01110"],
    "6": ["01110", "10000", "10000", "11110", "10001", "10001", "01110"],
    ".": ["0"] * 6 + ["1"],
    " ": ["00000"] * 7,
}


def words(text, rgb):
    """A decal of `text` in `rgb` (sRGB 0..1), clear between the letters: RGBA rows from the top."""
    rows = ["0".join(FONT[c][r] for c in text) for r in range(7)]
    ink = np.array([[ch == "1" for ch in row] for row in rows], dtype=np.float32)
    return paint(ink, rgb)


def smoothed(picture, times=12):
    """A decal of few dots drawn large, its steps rounded off: `times` as many dots each way."""
    ink = np.pad(picture[..., 3], 1).repeat(times, axis=0).repeat(times, axis=1)
    for axis in (0, 1) * 2:
        ink = sum(np.roll(ink, k, axis) for k in range(-(times // 3), times // 3 + 1)) / (2 * (times // 3) + 1)
    return paint((ink > 0.45).astype(np.float32), picture[0, 0, :3])


def paint(ink, rgb):
    picture = np.zeros(ink.shape + (4,), dtype=np.float32)
    picture[..., :3] = rgb
    picture[..., 3] = ink
    return picture


def hazard(rgb=(0.85, 0.66, 0.12), long=48, high=8):
    """Yellow and black stripes slanting across a strip, `long` by `high` pixels."""
    x, y = np.meshgrid(np.arange(long), np.arange(high))
    stripe = ((x + y) // 4) % 2 == 0
    picture = np.ones((high, long, 4), dtype=np.float32)
    picture[..., :3] = np.where(stripe[..., None], np.array(rgb, dtype=np.float32), np.array((0.05, 0.05, 0.05), dtype=np.float32))
    return picture


def arrow(rgb, side=9):
    """A solid triangle pointing up the decal."""
    x, y = np.meshgrid(np.arange(side), np.arange(side))
    ink = (abs(x - (side - 1) / 2) <= y / 2).astype(np.float32)
    return paint(ink, rgb)


def dials(rows, columns, seed, dots=28):
    """A panel of round instruments, each a dark face with its marks and hand in a grey ring."""
    rng = np.random.default_rng(seed)
    v, u = np.mgrid[0 : rows * dots, 0 : columns * dots]
    a, b = (u % dots + 0.5) / dots * 2 - 1, (v % dots + 0.5) / dots * 2 - 1
    far, turn = np.hypot(a, b), np.arctan2(b, a)
    hand = rng.uniform(-math.pi, math.pi, (rows, columns))[v // dots, u // dots]
    picture = paint((far < 0.86).astype(np.float32), (0.3, 0.31, 0.31))
    picture[far < 0.74, :3] = (0.03, 0.03, 0.035)
    ticks = (far > 0.5) & (far < 0.68) & (np.abs((turn / (math.pi / 4) + 0.5) % 1.0 - 0.5) < 0.16)
    needle = (far < 0.55) & (np.abs(np.angle(np.exp(1j * (turn - hand)))) * far < 0.1)
    picture[ticks | needle, :3] = (0.8, 0.8, 0.74)
    return picture


class Picture:
    """The baked picture's pixels, to stamp decals on before they are written back."""

    def __init__(self, image):
        self.image = image
        self.size = image.size[0]
        self.pixels = np.empty(self.size * self.size * 4, dtype=np.float32)
        image.pixels.foreach_get(self.pixels)
        self.pixels = self.pixels.reshape(self.size, self.size, 4)

    def stamp(self, obj, start, direction, up, extent, picture, opacity=0.9):
        """Lays `picture` (RGBA rows from the top) `extent` (width, height) metres on the face of `obj`
        that a ray from `start` along `direction` meets first, centred where it meets it, its top
        towards `up`. All three are in the part's own frame. Nothing is laid past the face's edges."""
        hit, at, normal, index = obj.ray_cast(Vector(start), Vector(direction).normalized(), distance=5.0)
        assert hit, f"no face of {obj.name} from {start} along {direction}"
        polygon = obj.data.polygons[index]
        # The side of the face the ray came from, whichever way the face is wound.
        normal = polygon.normal if polygon.normal.dot(Vector(direction)) < 0 else -polygon.normal
        right = Vector(up).cross(normal).normalized()
        top = normal.cross(right)
        uv = obj.data.uv_layers.active.data
        corners = np.array([((obj.data.vertices[v].co - at).dot(right), (obj.data.vertices[v].co - at).dot(top)) for v in polygon.vertices])
        uvs = np.array([tuple(uv[k].uv) for k in polygon.loop_indices])
        # Where on the picture each point of the face is: the face is flat, so it is laid out by an affine map.
        affine, *_ = np.linalg.lstsq(np.c_[corners, np.ones(len(corners))], uvs, rcond=None)
        texel = 1.0 / (self.size * max(np.linalg.norm(affine[0]), np.linalg.norm(affine[1])))
        width, height = extent
        xs = np.arange(-width / 2, width / 2, texel / 4)
        ys = np.arange(-height / 2, height / 2, texel / 4)
        x, y = np.meshgrid(xs, ys)
        x, y = x.ravel(), y.ravel()
        inside = within(corners, x, y)
        x, y = x[inside], y[inside]
        rows, columns = picture.shape[:2]
        ink = picture[np.clip(((height / 2 - y) / height * rows).astype(int), 0, rows - 1), np.clip(((x + width / 2) / width * columns).astype(int), 0, columns - 1)]
        u, v = (np.c_[x, y, np.ones(len(x))] @ affine).T
        px = np.clip((u * self.size).astype(int), 0, self.size - 1)
        py = np.clip((v * self.size).astype(int), 0, self.size - 1)
        # Each texel takes the average of the samples that fall in it, so a stroke thinner than a texel
        # is laid fainter rather than lost.
        texel = py * self.size + px
        weight = ink[:, 3] * opacity
        cover = np.bincount(texel, weights=weight, minlength=self.size * self.size)
        count = np.bincount(texel, minlength=self.size * self.size)
        touched = np.nonzero(count)[0]
        alpha = (cover[touched] / count[touched])[:, None]
        colour = np.stack([np.bincount(texel, weights=weight * ink[:, c], minlength=self.size * self.size)[touched] for c in range(3)], axis=1)
        colour /= np.maximum(cover[touched], 1e-6)[:, None]
        flat = self.pixels.reshape(-1, 4)
        flat[touched, :3] = flat[touched, :3] * (1.0 - alpha) + colour * alpha

    def write(self):
        self.image.pixels.foreach_set(self.pixels.ravel())
        self.image.pack()


def within(polygon, x, y):
    """Whether each point (x, y) is inside `polygon`, by counting the edges a ray out along +x crosses."""
    inside = np.zeros(len(x), dtype=bool)
    for (x0, y0), (x1, y1) in zip(polygon, np.roll(polygon, -1, axis=0)):
        crosses = (y0 > y) != (y1 > y)
        at = x0 + (y - y0) * (x1 - x0) / np.where(y1 == y0, 1e-12, y1 - y0)
        inside ^= crosses & (x < at)
    return inside


def noise(at, seed=0):
    """Smooth noise from 0 to 1 at each of `at` (n × 3), its lumps one across; the same everywhere for one `seed`."""
    cell = np.floor(at).astype(np.int64)
    t = (at - cell).astype(np.float32)
    t = t * t * (3.0 - 2.0 * t)
    out = np.zeros(len(at), dtype=np.float32)
    for corner in range(8):
        step = [(corner >> k) & 1 for k in range(3)]
        x, y, z = (cell[:, k] + step[k] for k in range(3))
        mixed = (x * 73856093) ^ (y * 19349663) ^ (z * 83492791) ^ (seed * 2654435761)
        mixed = ((mixed & 0xFFFFFFFF) * 0x9E3779B1) & 0xFFFFFFFF
        mixed = ((mixed ^ (mixed >> 15)) * 0x85EBCA6B) & 0xFFFFFFFF
        weight = np.ones(len(at), dtype=np.float32)
        for k in range(3):
            weight *= t[:, k] if step[k] else 1.0 - t[:, k]
        out += weight * ((mixed ^ (mixed >> 13)) & 0xFFFF).astype(np.float32) / 65535.0
    return out


def lumps(at, seed=0, octaves=3):
    """Noise with finer noise on it, from 0 to 1."""
    total, weight = np.zeros(len(at), dtype=np.float32), 0.0
    for k in range(octaves):
        total += noise(at * 2.0**k, seed + k) * 0.5**k
        weight += 0.5**k
    return total / weight


class Coat:
    """A model's colours (`colour`, linear RGB) at every texel of a baked surface, to paint on: `of` is its material's number
    and `part` its object's, `place` and `facing` where it is on the vehicle and the way it looks, `sky` how open it is,
    `height` the relief there, metres, `behind` how far in under a louvre's slat, and `edge` how far its surface bends off its face, 0 on the flat.
    `alpha` goes into the picture's alpha, which has one if any of it is under 1."""

    FIELDS = ("colour", "of", "part", "place", "facing", "sky", "height", "behind", "edge")

    def __init__(self, *fields):
        for name, field in zip(self.FIELDS, fields):
            setattr(self, name, field)
        self.alpha = np.ones(len(self.of), dtype=np.float32)

    @contextlib.contextmanager
    def on(self, part):
        """The coat of the object of the number `part` alone."""
        found = np.nonzero(self.part == part)[0]
        own = Coat(*(getattr(self, name)[found] for name in self.FIELDS))
        own.alpha = self.alpha[found]
        yield own
        self.colour[found], self.alpha[found] = own.colour, own.alpha

    def lay(self, amount, rgb):
        """Blends `rgb` in by `amount`, a number for each texel."""
        amount = np.clip(np.asarray(amount, dtype=np.float32), 0.0, 1.0)[..., None]
        self.colour = self.colour * (1.0 - amount) + np.asarray(rgb, dtype=np.float32) * amount

    def mark(self, wall, u, h, wide, high, picture, opacity=0.9, deep=0.4):
        """Lays `picture` (RGBA rows from the top, its colours sRGB) on a flat face, `wide` by `high` metres about (u, h) on
        the `surface.Wall` given, on what lies within `deep` metres of it."""
        at, right, top = (np.array(tuple(wall.spot(*p)), dtype=np.float32) for p in ((u, h), (u + 1.0, h), (u, h + 1.0)))
        right, top, normal = right - at, top - at, np.array(tuple(wall.facing(u, h)), dtype=np.float32)
        off = self.place - at
        x, y = off @ right / wide + 0.5, 0.5 - off @ top / high
        found = np.nonzero((x >= 0) & (x < 1) & (y >= 0) & (y < 1) & (np.abs(off @ normal) < deep) & (self.facing @ normal > 0.9))[0]
        rows, columns = picture.shape[:2]
        ink = picture[(y[found] * rows).astype(int), (x[found] * columns).astype(int)]
        amount = ink[:, 3:] * opacity
        self.colour[found] = self.colour[found] * (1.0 - amount) + ink[:, :3] ** 2.2 * amount


def dress(objects, baked, image, name="armour"):
    """Draws every material in `baked` from `image`: one material, `name`, in place of all of them."""
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    bsdf = material.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 1.0
    texture = material.node_tree.nodes.new("ShaderNodeTexImage")
    texture.image = image
    material.node_tree.links.new(texture.outputs["Color"], bsdf.inputs["Base Color"])
    for obj in objects:
        slots = [k for k, slot in enumerate(obj.data.materials) if slot in baked]
        for k in slots:
            obj.data.materials[k] = material
        # All of it in the first of those slots, so each part is drawn from the picture in one piece.
        for polygon in obj.data.polygons:
            if polygon.material_index in slots:
                polygon.material_index = slots[0]
    return material
