"""
The K98: a Mauser bolt-action rifle, made here from its measurements as `guns.py` makes the others from
their files. A walnut stock with a half-pistol grip, a handguard over the barrel, two
bands, a stepped barrel, a bolt with its handle turned down, a tangent rear sight, a hooded post at the
muzzle, and a short box magazine of twelve under the receiver, which is a mesh of its own.

Written in plain numbers as (s, x, z), metres from where the right hand holds it: `s` runs ahead to the
muzzle, x is the gun's left and z is up; `rifle()` hands the faces back in the builder's gun space, where
ahead is -y. No Blender in here.
"""

import math

# Colours, linear rgb: the pack's blued steel, so that it lies beside the other guns, and walnut.
STEEL = (0.0376, 0.0376, 0.0380, 1.0)
WORN = (0.0600, 0.0610, 0.0630, 1.0)
BRIGHT = (0.1500, 0.1520, 0.1560, 1.0)
WALNUT = (0.1150, 0.0510, 0.0230, 1.0)
WALNUT_DARK = (0.0720, 0.0310, 0.0140, 1.0)
DARK = (0.0120, 0.0110, 0.0100, 1.0)

# The bore's height over the grip, the muzzle and the butt along the gun, and the height of the sight line.
BORE = 0.05
MUZZLE = 0.82
BUTT = -0.29
SIGHT = 0.083

# The stock's sections from the butt to the front band: (s, top, bottom, half width).
STOCK = [
    (-0.284, 0.016, -0.106, 0.0205),
    (-0.205, 0.022, -0.091, 0.0215),
    (-0.130, 0.027, -0.073, 0.0210),
    (-0.080, 0.026, -0.064, 0.0200),
    (-0.048, 0.028, -0.062, 0.0195),
    (-0.022, 0.033, -0.047, 0.0190),
    (0.004, 0.039, -0.026, 0.0195),
    (0.040, 0.046, -0.014, 0.0220),
    (0.200, 0.048, -0.013, 0.0240),
    (0.360, 0.048, 0.000, 0.0218),
    (0.545, 0.049, 0.012, 0.0190),
    (0.686, 0.050, 0.021, 0.0165),
]
SIDES = 12


def solid(faces):
    """`faces` (corner lists) of a closed solid, each turned to face outward."""
    volume = 0.0
    for face in faces:
        ax, ay, az = face[0]
        for (bx, by, bz), (cx, cy, cz) in zip(face[1:], face[2:]):
            volume += ax * (by * cz - bz * cy) - ay * (bx * cz - bz * cx) + az * (bx * cy - by * cx)
    return faces if volume > 0 else [face[::-1] for face in faces]


def loft(rings, hidden=()):
    """The solid through `rings`, each as many points round, its two ends closed but for those `hidden` in what
    they run into (0 the first ring's, 1 the last's)."""
    n = len(rings[0])
    ends = [list(rings[0])[::-1], list(rings[-1])]
    sides = [[a[i], a[(i + 1) % n], b[(i + 1) % n], b[i]] for a, b in zip(rings, rings[1:]) for i in range(n)]
    whole = solid(ends + sides)
    return [end for k, end in enumerate(whole[:2]) if k not in hidden] + whole[2:]


def section(s, top, bottom, half, square=2.6, sides=SIDES):
    """An upright section at `s`: an ellipse squared off by `square` (2 is a true one)."""
    middle, tall = (top + bottom) / 2, (top - bottom) / 2
    points = []
    for i in range(sides):
        c, d = math.cos(2 * math.pi * i / sides), math.sin(2 * math.pi * i / sides)
        points.append((s, half * math.copysign(abs(c) ** (2 / square), c), middle + tall * math.copysign(abs(d) ** (2 / square), d)))
    return points


def tube(steps, sides=10, x=0.0, z=BORE, hidden=()):
    """A round bar along the gun through `steps`, each (s, radius)."""
    return loft([[(s, x + r * math.cos(2 * math.pi * i / sides), z + r * math.sin(2 * math.pi * i / sides)) for i in range(sides)] for s, r in steps], hidden)


def box(s, x, z, top=None):
    """A box between the pairs `s`, `x` and `z`; `top` is its upper face's `s`, if that is another's."""
    lower, upper = s, top or s
    return loft([[(at[0], x[0], h), (at[1], x[0], h), (at[1], x[1], h), (at[0], x[1], h)] for at, h in ((lower, z[0]), (upper, z[1]))])


def strip(path, half, thick):
    """A flat bar `half` wide each way and `thick` through, bent along `path` ((s, z) places)."""
    rings = []
    for i, (s, z) in enumerate(path):
        (s0, z0), (s1, z1) = path[max(i - 1, 0)], path[min(i + 1, len(path) - 1)]
        long = math.hypot(s1 - s0, z1 - z0)
        ns, nz = -(z1 - z0) / long * thick / 2, (s1 - s0) / long * thick / 2
        rings.append([(s + ns, half, z + nz), (s + ns, -half, z + nz), (s - ns, -half, z - nz), (s - ns, half, z - nz)])
    return loft(rings)


def rod(a, b, ra, rb, sides=6, hidden=()):
    """A round bar from `a` to `b`, neither along the gun: the bolt's handle."""
    d = [q - p for p, q in zip(a, b)]
    long = math.sqrt(sum(c * c for c in d))
    d = [c / long for c in d]
    # `u` lies along the gun, square to the bar, and `v` square to both.
    u = [1.0 - d[0] * d[0], -d[0] * d[1], -d[0] * d[2]]
    size = math.sqrt(sum(c * c for c in u))
    u = [c / size for c in u]
    v = [d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]]
    turn = [(math.cos(2 * math.pi * i / sides), math.sin(2 * math.pi * i / sides)) for i in range(sides)]
    return loft([[tuple(p[k] + r * (c * u[k] + e * v[k]) for k in range(3)) for c, e in turn] for p, r in ((a, ra), (b, rb))], hidden)


def ball(at, r, sides=7, rows=4):
    """A ball of radius `r`, the knob on the bolt's handle."""
    s, x, z = at
    rings = []
    for row in range(1, rows):
        a = math.pi * row / rows
        rings.append([(s + r * math.sin(a) * math.cos(2 * math.pi * i / sides), x + r * math.sin(a) * math.sin(2 * math.pi * i / sides), z + r * math.cos(a)) for i in range(sides)])
    return loft(rings)


def arch(s, z, half, tall, thick, sides=6):
    """A hood standing on height `z` over the pair `s`, `half` wide each way and `tall`: over the front sight."""
    turn = [(math.cos(math.pi * i / sides), math.sin(math.pi * i / sides)) for i in range(sides + 1)]
    rings = [[(at, (half - by) * c, z + (tall - by) * e) for at, by in ((s[0], 0.0), (s[1], 0.0), (s[1], thick), (s[0], thick))] for c, e in turn]
    return loft(rings)


def stock():
    """The wood under the metal."""
    return loft([section(*at) for at in STOCK], hidden=(0,))


def band(s, long, top, bottom, half):
    """A steel band round the stock and the handguard at `s`, `long` along the gun, its lips let into the wood."""
    lip = 0.004
    whole = [section(at, top - by, bottom + by, half - by, 2.3) for at, by in ((s, lip), (s, 0.0), (s + long, 0.0), (s + long, lip))]
    return loft(whole, hidden=(0, 1))


def body():
    """Everything but the magazine: (faces, colour) for each solid."""
    parts = [(stock(), WALNUT)]

    # The finger groove along each side of the fore-end: a dark line let into the wood.
    parts.append((loft([[(s, half, 0.0230), (s, -half, 0.0230), (s, -half, 0.0310), (s, half, 0.0310)] for s, half in ((0.225, 0.0242), (0.372, 0.0222))]), WALNUT_DARK))
    # The butt plate, cupped a little round the wood, the sling's slot through the butt and the disc in its side.
    s, top, bottom, half = STOCK[0]
    parts.append((loft([section(s + 0.003, top + 0.002, bottom - 0.002, half + 0.002), section(BUTT, top, bottom, half)], hidden=(0,)), WORN))
    parts.append((box((-0.215, -0.175), (-0.0222, 0.0222), (-0.020, -0.006)), DARK))
    parts.append((rod((-0.120, -0.0225, -0.030), (-0.120, 0.0225, -0.030), 0.0085, 0.0085, 8), WORN))

    # The handguard over the barrel, from the rear sight to the front band.
    rings = []
    for at, r in ((0.318, 0.0185), (0.330, 0.0195), (0.545, 0.0180), (0.686, 0.0165)):
        rings.append([(at, r * math.cos(math.pi * i / 6), BORE - 0.004 + (r + 0.002) * math.sin(math.pi * i / 6)) for i in range(7)])
    # Its underside lies on the barrel.
    parts.append(([face for face in loft(rings) if len(face) > 4 or max(z for _, _, z in face) > BORE], WALNUT_DARK))
    parts.append((band(0.425, 0.014, 0.0695, 0.0015, 0.0232), STEEL))
    parts.append((band(0.655, 0.026, 0.0672, 0.0172, 0.0202), STEEL))

    # The barrel in its steps, the crowned muzzle and the dark of the bore; the cleaning rod and the bayonet's lug under it.
    parts.append((tube([(0.185, 0.0165), (0.225, 0.0155), (0.235, 0.0130), (0.690, 0.0100), (MUZZLE - 0.004, 0.0092), (MUZZLE, 0.0075)], 10, hidden=(0,)), STEEL))
    parts.append((tube([(MUZZLE - 0.01, 0.0042), (MUZZLE + 0.0006, 0.0042)], 5, hidden=(0,)), DARK))
    parts.append((box((0.690, 0.742), (-0.0065, 0.0065), (0.0215, 0.0365)), STEEL))
    parts.append((tube([(0.690, 0.0032), (0.790, 0.0032)], 5, z=0.0265, hidden=(0,)), WORN))

    # The receiver: its ring, the bridge behind, and the bolt between them, bright where it slides.
    parts.append((tube([(0.108, 0.0165), (0.112, 0.0180), (0.182, 0.0180), (0.188, 0.0165)]), STEEL))
    parts.append((tube([(-0.012, 0.0150), (-0.006, 0.0172), (0.036, 0.0172), (0.040, 0.0160)]), STEEL))
    parts.append((tube([(0.036, 0.0118), (0.112, 0.0118)], hidden=(0, 1)), BRIGHT))
    parts.append((box((0.030, 0.112), (-0.0150, -0.0095), (0.050, 0.0575)), WORN))
    # The clip's guide on the bridge.
    parts.append((box((0.030, 0.040), (-0.0100, 0.0100), (0.062, 0.0715)), STEEL))
    # The bolt's sleeve and cocking piece behind the bridge, and the safety standing on it.
    parts.append((tube([(-0.052, 0.0075), (-0.034, 0.0092), (-0.031, 0.0135), (-0.010, 0.0140)], hidden=(1,)), WORN))
    parts.append((box((-0.032, -0.022), (-0.0020, 0.0095), (0.060, 0.0745)), STEEL))
    # Its handle, out to the right and turned down along the stock, and the knob.
    root, bend, end = (0.004, -0.012, 0.052), (0.004, -0.030, 0.046), (0.000, -0.041, 0.018)
    parts.append((rod(root, bend, 0.0066, 0.0058, hidden=(0,)), BRIGHT))
    parts.append((rod(bend, end, 0.0058, 0.0050, hidden=(1,)), BRIGHT))
    parts.append((ball((-0.001, -0.0435, 0.010), 0.0112), BRIGHT))

    # The rear sight: its bed on the barrel, the leaf rising back to the notch, and the slide across it.
    parts.append((box((0.232, 0.318), (-0.0095, 0.0095), (0.056, 0.0685), top=(0.236, 0.312)), STEEL))
    parts.append((loft([[(0.240, 0.0062, 0.0755), (0.240, -0.0062, 0.0755), (0.240, -0.0062, 0.0785), (0.240, 0.0062, 0.0785)], [(0.308, 0.0062, 0.0680), (0.308, -0.0062, 0.0680), (0.308, -0.0062, 0.0710), (0.308, 0.0062, 0.0710)]]), WORN))
    parts.append((box((0.262, 0.274), (-0.0105, 0.0105), (0.0705, 0.0775)), STEEL))
    # The notch: a cheek to each side of it, up to the sight line.
    for side in (-1, 1):
        parts.append((box((0.236, 0.241), tuple(sorted((side * 0.0018, side * 0.0085))), (0.0745, SIGHT)), STEEL))
    parts.append((box((0.236, 0.241), (-0.0018, 0.0018), (0.0745, SIGHT - 0.0035)), STEEL))

    # The front sight: its base, the post, and the hood over it.
    parts.append((box((0.776, 0.812), (-0.0088, 0.0088), (0.0560, 0.0705), top=(0.782, 0.806)), STEEL))
    parts.append((box((0.789, 0.799), (-0.0011, 0.0011), (0.0690, SIGHT)), STEEL))
    parts.append((arch((0.783, 0.805), 0.0700, 0.0100, 0.0162, 0.0018), STEEL))

    # The floor plate the magazine goes through, the trigger's guard and the trigger.
    parts.append((box((0.082, 0.196), (-0.0135, 0.0135), (-0.0165, -0.0080)), STEEL))
    parts.append((strip([(0.088, -0.0150), (0.078, -0.0260), (0.062, -0.0400), (0.042, -0.0430), (0.022, -0.0360), (0.008, -0.0240)], 0.0060, 0.0032), STEEL))
    parts.append((strip([(0.046, -0.0100), (0.041, -0.0230), (0.045, -0.0360)], 0.0033, 0.0042), WORN))
    return parts


def magazine():
    """The box of twelve under the receiver, its walls stepped where they are pressed, and its floor."""
    def ring(z, by):
        s0, s1, w, c = 0.1015 + by, 0.1685 - by, 0.0135 - by, 0.0035
        return [(s0 + c, w, z), (s1 - c, w, z), (s1, w - c, z), (s1, -w + c, z), (s1 - c, -w, z), (s0 + c, -w, z), (s0, -w + c, z), (s0, w - c, z)]

    walls = [ring(-0.006, 0.0), ring(-0.030, 0.0), ring(-0.033, 0.0018), ring(-0.052, 0.0018), ring(-0.055, 0.0), ring(-0.070, 0.0)]
    return [(loft(walls, hidden=(1,)), WORN), (loft([ring(-0.070, -0.0020), ring(-0.076, -0.0020)]), STEEL)]


def rifle():
    """The K98 as `guns.fitted` gives a gun: `body` and `mag` (each a list of faces, a face being its corners'
    places and its colour), and `muzzle`; it has no scope, so `lens` is None."""
    def placed(parts):
        return [([(x, -s, z) for s, x, z in face], colour) for faces, colour in parts for face in faces]

    return dict(body=placed(body()), mag=placed(magazine()), muzzle=(0.0, -MUZZLE, BORE), lens=None)
