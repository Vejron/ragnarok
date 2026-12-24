"""
Builds the Bv 206 (Bandvagn 206, an articulated tracked carrier of two cars) as a military ambulance and
exports it to client/public/models/bv206.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_bv206.py -- \
        [--out client/public/models/bv206.glb] [--preview DIR]

Everything is procedural and flat-shaded. Its proportions are read off pictures of the real one from the
side, the front and above, at its published size: 6.9 m long, 1.87 m wide and 2.4 m tall. Heights here
are given above the ground, as they were measured, and `at` turns them into the model's frame.

Conventions (as build_strf.py)
  * Blender: Z up, the vehicle faces +Y, its right hand side is +X. The glTF exporter turns that into
    Y up, facing -Z, which is the game's vehicle frame, so a game point (x, y, z) is Blender (x, -z, y).
  * Origin is the middle of the front car, `RIDE` (1.26 m) above the ground.
  * Two cars on the same running gear, sprocket at the front, four road wheels and an idler a side. The
    front car has the short nose with the engine in it and the cab; the rear car is the ambulance's
    ward. A swivel between them, which two rams steer by, is all that joins them.
  * Nodes the game looks up by name:
      `hull`            everything fixed to the front car
      `track_L`, `track_R`  the front car's tracks, their uv's u round the loop in links (`track` in common.py)
      `wheel_L_<n>`     the front car's left wheels: four road wheels (0 to 3, front first), sprocket (4)
                        and idler (5), origin on the axle
      `wheel_R_<n>`     the same on the right
      `wheel_far`       the front car's wheels, plain, for far off
      `rear`            the rear car, origin on the swivel (`JOINT`): turned about it, the vehicle bends
      `rear_track_L`, `rear_wheel_L_<n>`, `rear_wheel_far` and so on  the rear car's running gear,
                        children of `rear`
  * Materials: `paint` is given its colour per vehicle at runtime; `dark` (tracks, tyres, rubber,
    grilles), `pane` (the windows, which are not seen through), `metal` (fittings, canvas), `steel`
    (lamps), `wheel` (the running gear) and `white` and `red` (the red cross, and the tail lamps) keep
    their colours.
"""

import math
import os
import sys

import bpy
from mathutils import Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from common import MATERIALS, Part, arg, convex, export, fit_sprocket, material, track, track_loops, tracked_preview, tracked_wheels

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/bv206.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres), heights above the ground.
# --------------------------------------------------------------------------------------------------
RIDE = 1.26  # the ground below the origin
JOINT = Vector((0.0, -1.93, 0.68 - RIDE))  # the swivel between the cars, in the front car's frame
HALF_WIDTH = 0.935  # over the tracks and the rails above them
BODY_HALF = 0.91  # the bodies' sides at the rail
RAIL = (0.785, 0.86)  # the rail along each body's foot: its underside, and its top, where the body stands
TUB_HALF = 0.3  # the belly between the tracks is this wide either side
TUB_FLOOR = 0.36
KEEL = 0.67  # how low the body's underside comes over the back of the tracks

# The front car: its nose, the windscreen's foot and head, and its back.
NOSE_Y, NOSE_TOP = 1.389, 1.415
SCREEN_FOOT, SCREEN_HEAD = 1.185, 1.14
BELT = 1.487  # the bonnet's back and the windscreen's foot; the cab's sides lean in from here up
CAB_BACK = -1.138
EAVES, ROOF = 2.06, 2.158
EAVES_HALF, ROOF_HALF = 0.85, 0.8
# The rear car.
WARD_EAVES, WARD_ROOF = 1.99, 2.14
WARD_EAVES_HALF = 0.855
WARD_FRONT = (-2.437, -2.56)  # its front wall at the rail and at the eaves
WARD_BACK = (-5.266, -5.2)

TRACK_X = 0.625  # centre line of each track
TRACK_WIDTH = 0.62
TRACK_PITCH = 0.095  # how far apart the rubber track's cleats are, metres
TRACK_THICKNESS = 0.07
WHEEL_RADIUS = 0.19
WHEEL_DEPTH = 0.44
AXLE = WHEEL_RADIUS + TRACK_THICKNESS  # the road wheels' axles
# Each car's running gear, from its sprocket back: the road wheels, and the idler with its height and radius.
SPROCKET_HEIGHT, SPROCKET_RADIUS = 0.505, 0.19
ROAD_BACK = (0.42, 0.91, 1.31, 1.725)
IDLER_BACK, IDLER_HEIGHT, IDLER_RADIUS = 2.24, 0.25, 0.18
FRONT_SPROCKET, REAR_SPROCKET = 1.12, -2.592

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)

MATERIALS[:] = [
    material("paint", (0.27, 0.34, 0.25)),
    material("dark", (0.07, 0.07, 0.07)),
    material("metal", (0.17, 0.2, 0.15)),
    material("steel", (0.6, 0.6, 0.56)),
    material("wheel", (0.24, 0.3, 0.22)),
    material("pane", (0.1, 0.13, 0.14)),
    material("white", (0.85, 0.85, 0.82)),
    material("red", (0.7, 0.03, 0.03)),
]
PAINT, DARK, METAL, STEEL, WHEEL, PANE, WHITE, RED = range(8)


class Body(Part):
    """One car's body, drawn in the whole vehicle's frame with heights above the ground, whatever its origin."""

    def at(self, x, y, h):
        return Vector((x, y, h - RIDE)) - self.location

    def solid(self, points, mat):
        """The convex solid round `points` (x, y, height)."""
        convex(self, [self.at(*p) for p in points], mat)

    def block(self, x, y, h, mat):
        """An upright box, each of `x`, `y` and `h` its (from, to)."""
        self.solid([(a, b, c) for a in x for b in y for c in h], mat)

    def rod(self, a, b, width, mat):
        self.bar(self.at(*a), self.at(*b), width, width, mat)

    def disc(self, centre, radius, depth, mat, axis="Y", segments=12, smooth=True):
        self.cylinder(self.at(*centre), radius, depth, mat, axis=axis, segments=segments, smooth=smooth)

    def panel(self, face, outline, out, mat):
        """A flat piece standing `out` proud of `face`, a function from (across, height) to a point on a flat
        side of the body; `outline` is its corners on it."""
        corners = [self.at(*face(u, h)) for u, h in outline]
        normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalized()
        # Away from the car's middle, which every face looks away from.
        if normal.dot(corners[0] - self.at(0.0, self.middle, 1.5)) < 0:
            normal.negate()
        convex(self, [c + normal * d for c in corners for d in (-0.01, out)], mat)


def cut(u0, u1, h0, h1, low=0.0, high=0.0):
    """A rectangle's corners, those at the bottom cut off by `low` metres and those at the top by `high`."""
    corners = [(u0 + low, h0), (u1 - low, h0), (u1, h0 + low), (u1, h1 - high), (u1 - high, h1), (u0 + high, h1), (u0, h1 - high), (u0, h0 + low)]
    return list(dict.fromkeys(corners))


def cross(body, face, u, h, size):
    """The red cross on a white square `size` metres across, its middle at (u, h) on `face`."""
    half, arm, thick = size / 2, size * 0.39, size * 0.13
    body.panel(face, cut(u - half, u + half, h - half, h + half), 0.012, WHITE)
    body.panel(face, cut(u - arm, u + arm, h - thick, h + thick), 0.02, RED)
    for lo, hi in ((h - arm, h - thick), (h + thick, h + arm)):
        body.panel(face, cut(u - thick, u + thick, lo, hi), 0.02, RED)


def section(half, front, back, corner, h):
    """A level cut through a body at height `h`, its four corners rounded off in two steps over `corner` metres."""
    points = []
    for sx in (-1, 1):
        for y, inward in ((front, -1), (back, 1)):
            for a, b in ((corner, 0.0), (0.3 * corner, 0.3 * corner), (0.0, corner)):
                points.append((sx * (half - a), y + inward * b, h))
    return points


def chassis(body, front, back, sprocket_y):
    """What both cars stand on: the belly between the tracks, the rail along the body's foot, from `front`
    to `back`, the underside that comes down over the back of the tracks, and the beams behind the wheels
    that carry them, from the sprockets at `sprocket_y` back to the idlers."""
    body.block((-HALF_WIDTH, HALF_WIDTH), (back, front), RAIL, PAINT)
    length = front - back
    foot = RAIL[0]
    body.solid([(s * (BODY_HALF - 0.01), y, h) for s in (-1, 1) for y, h in ((front - 0.27 * length, foot), (back + 0.28 * length, KEEL), (back + 0.06 * length, KEEL), (back + 0.03 * length, foot))], PAINT)
    body.solid([(s * TUB_HALF, y, h) for s in (-1, 1) for y, h in ((front - 0.1, foot), (front - 0.1, 0.6), (front - 0.5, TUB_FLOOR), (back + 0.3, TUB_FLOOR), (back + 0.1, 0.5), (back + 0.1, foot))], METAL)
    axle = sprocket_y - ROAD_BACK[0]
    for s in (-1, 1):
        x = sorted((s * 0.34, s * 0.39))
        body.solid([(a, y, h) for a in x for y, h in ((sprocket_y, 0.56), (sprocket_y, 0.44), (axle, 0.18), (axle - 0.1, 0.38), (sprocket_y - IDLER_BACK, 0.2), (sprocket_y - IDLER_BACK, 0.32))], WHEEL)


def flap(body, side, top, bottom, thick=0.025):
    """A rubber mud flap across one track, hanging from `top` to `bottom` (y, height)."""
    x = sorted((side * (TRACK_X - TRACK_WIDTH / 2 - 0.02), side * (HALF_WIDTH + 0.015)))
    body.solid([(a, y + d, h) for a in x for y, h in (top, bottom) for d in (0.0, thick)], DARK)


# --------------------------------------------------------------------------------------------------
# The front car
# --------------------------------------------------------------------------------------------------
hull = Body("hull")
hull.middle = 0.0
chassis(hull, 1.5, -1.5, FRONT_SPROCKET)
# The body up to the belt, with the nose's sloping bonnet, and the cab on it: they meet on one level
# section at the belt, so the sides carry on from one to the other.
CORNER = 0.04
hull.solid(section(BODY_HALF, NOSE_Y, CAB_BACK, 0.09, RAIL[1]) + section(BODY_HALF, NOSE_Y, CAB_BACK, 0.09, NOSE_TOP) + section(BODY_HALF, SCREEN_FOOT, CAB_BACK, CORNER, BELT), PAINT)
hull.solid(section(BODY_HALF, SCREEN_FOOT, CAB_BACK, CORNER, BELT) + section(EAVES_HALF, SCREEN_HEAD + 0.007, CAB_BACK, CORNER, EAVES) + section(ROOF_HALF, SCREEN_HEAD, CAB_BACK + 0.045, CORNER, ROOF), PAINT)


def between(a, b, h0, h1, h):
    return a + (b - a) * (h - h0) / (h1 - h0)


def cab_side(s):
    return lambda y, h: (s * (BODY_HALF if h <= BELT else between(BODY_HALF, EAVES_HALF, BELT, EAVES, h)), y, h)


def screen(x, h):
    return (x, between(SCREEN_FOOT, SCREEN_HEAD + 0.007, BELT, EAVES, h), h)


def bonnet(x, y):
    """The bonnet's sloping top, by how far forward."""
    return (x, y, between(BELT, NOSE_TOP, SCREEN_FOOT, NOSE_Y, y))


# The windscreen, in two panes either side of a post, in its rubber.
hull.panel(screen, cut(-0.79, 0.79, 1.515, 2.045, low=0.05, high=0.07), 0.008, DARK)
for s in (-1, 1):
    a, b = sorted((s * 0.02, s * 0.76))
    hull.panel(screen, cut(a, b, 1.545, 2.015), 0.014, PANE)
# The engine's cover: a panel standing out from the middle of the nose, with the intake's grille on
# the slope above it.
hull.solid([(s * 0.58, y, h) for s in (-1, 1) for y, h in ((NOSE_Y - 0.02, 0.9), (NOSE_Y + 0.03, 0.9), (NOSE_Y + 0.03, NOSE_TOP - 0.01), (NOSE_Y - 0.02, NOSE_TOP + 0.007))], PAINT)
hull.panel(bonnet, cut(-0.56, 0.56, 1.215, 1.375), 0.012, DARK)
for x in (-0.42, -0.28, -0.14, 0.0, 0.14, 0.28, 0.42):
    hull.panel(bonnet, cut(x - 0.02, x + 0.02, 1.225, 1.365), 0.022, PAINT)
for x in (-0.38, 0.0, 0.38):
    hull.block((x - 0.12, x + 0.12), (NOSE_Y + 0.02, NOSE_Y + 0.042), (1.02, 1.17), PAINT)
for s in (-1, 1):
    # A headlamp in its round housing, with the marker lamp above it.
    hull.disc((s * 0.73, NOSE_Y + 0.01, 1.04), 0.11, 0.09, PAINT, segments=14)
    hull.disc((s * 0.73, NOSE_Y + 0.056, 1.04), 0.085, 0.012, STEEL, segments=14)
    hull.disc((s * 0.67, NOSE_Y + 0.005, 1.24), 0.04, 0.05, DARK, segments=8)
    # The black bumper's halves, which hang down ahead of the tracks.
    flap(hull, s, (1.5, 0.84), (1.44, 0.58), thick=0.03)
    # The doors: each a panel in its dark seam, over the bend at the belt, with a window and a handle.
    side = cab_side(s)
    for (y0, y1), (w0, w1), handle in (((0.233, 1.1), (0.31, 1.015), 0.4), ((-0.923, -0.078), (-0.844, -0.168), -0.75)):
        for inset, out, mat in ((0.0, 0.008, DARK), (0.025, 0.016, PAINT)):
            hull.panel(side, cut(y0 + inset, y1 - inset, 0.96 + inset, BELT, low=0.07), out, mat)
            hull.panel(side, cut(y0 + inset, y1 - inset, BELT + 1e-4, 2.05 - inset, high=0.07), out, mat)
        hull.panel(side, cut(w0, w1, 1.51, 1.995, low=0.05, high=0.05), 0.022, DARK)
        hull.panel(side, cut(w0 + 0.03, w1 - 0.03, 1.54, 1.965, low=0.04, high=0.04), 0.028, PANE)
        hull.panel(side, cut(handle - 0.095, handle + 0.095, 1.335, 1.45), 0.022, METAL)
    hull.panel(side, cut(-1.095, -0.985, 1.65, 1.985), 0.012, DARK)
    # Behind the cab: a bin on the rail, strapped, and the canvas over the stowage above it.
    x = sorted((s * 0.34, s * 0.88))
    hull.solid([(a, y, h) for a in x for y, h in ((CAB_BACK, RAIL[1]), (-1.48, RAIL[1]), (-1.44, 1.62), (CAB_BACK, 1.62))], METAL)
    for h in (1.27, 1.6):
        x = sorted((s * 0.35, s * 0.888))
        hull.solid([(a, y, k) for a in x for y in (CAB_BACK, -1.467) for k in (h - 0.022, h + 0.022)], DARK)
    x = sorted((s * 0.34, s * 0.87))
    hull.solid([(a, y, h) for a in x for y, h in ((CAB_BACK, 1.62), (-1.48, 1.62), (-1.37, 2.0), (CAB_BACK, 2.06))], PAINT)
    flap(hull, s, (-1.52, 0.83), (-1.53, 0.26))
# The radiator's housing between the bins, its grille looking back.
hull.solid([(s * 0.33, y, h) for s in (-1, 1) for y, h in ((CAB_BACK, RAIL[1]), (-1.5, RAIL[1]), (-1.5, 1.72), (-1.41, 2.04), (CAB_BACK, 2.1))], PAINT)
hull.block((-0.26, 0.26), (-1.512, -1.49), (1.08, 1.7), DARK)
for h in (1.2, 1.33, 1.46, 1.59):
    hull.block((-0.26, 0.26), (-1.524, -1.5), (h - 0.015, h + 0.015), PAINT)
# On the roof: two hatches and the red cross beside the front one.
for x, y in (((0.14, 0.7), (0.1, 0.71)), ((-0.38, 0.16), (-1.05, -0.45))):
    hull.block(x, y, (ROOF - 0.01, ROOF + 0.05), PAINT)
cross(hull, lambda u, v: (u - 0.32, v, ROOF), 0.0, 0.45, 0.6)
# The towing bracket under the nose.
hull.block((-0.2, 0.2), (1.38, 1.47), (0.56, 0.8), METAL)
hull.disc((0.0, 1.48, 0.68), 0.06, 0.04, DARK, segments=10)

# The front half of the joint: a yoke back to the swivel, and the two rams that steer, from the back of
# the car to the swivel's drum, which looks the same however far the rear car is turned.
SWIVEL_Y, SWIVEL_H = JOINT.y, JOINT.z + RIDE
hull.solid([(s * w, y, h) for s in (-1, 1) for w, y, h0, h1 in ((0.22, -1.4, 0.5, 0.78), (0.09, SWIVEL_Y, 0.58, 0.78)) for h in (h0, h1)], PAINT)
hull.disc((0.0, SWIVEL_Y, SWIVEL_H), 0.15, 0.3, METAL, axis="Z", segments=14)
for s in (-1, 1):
    a, b = Vector((s * 0.3, -1.45, 0.74)), Vector((s * 0.12, SWIVEL_Y, 0.74))
    hull.rod(a, a.lerp(b, 0.62), 0.09, METAL)
    hull.rod(a.lerp(b, 0.6), b, 0.045, STEEL)
hull_obj = hull.build()

# --------------------------------------------------------------------------------------------------
# The rear car: the ward
# --------------------------------------------------------------------------------------------------
rear = Body("rear", location=JOINT, parent=hull_obj)
rear.middle = -3.85
chassis(rear, -2.38, -5.38, REAR_SPROCKET)
WARD_CORNER = 0.12
rear.solid(
    section(BODY_HALF, WARD_FRONT[0], WARD_BACK[0], WARD_CORNER, RAIL[1])
    + section(WARD_EAVES_HALF, WARD_FRONT[1], WARD_BACK[1], WARD_CORNER, WARD_EAVES)
    + section(0.8, WARD_FRONT[1] - 0.05, WARD_BACK[1] + 0.04, WARD_CORNER, 2.09)
    + section(0.7, WARD_FRONT[1] - 0.14, WARD_BACK[1] + 0.12, WARD_CORNER, WARD_ROOF),
    PAINT,
)


def ward_side(s):
    return lambda y, h: (s * between(BODY_HALF, WARD_EAVES_HALF, RAIL[1], WARD_EAVES, h), y, h)


def ward_back(x, h):
    return (x, between(*WARD_BACK, RAIL[1], WARD_EAVES, h), h)


def ward_front(x, h):
    return (x, between(*WARD_FRONT, RAIL[1], WARD_EAVES, h), h)


for s in (-1, 1):
    side = ward_side(s)
    # The long panel the two windows are in, inside its dark seam, with the red cross between them.
    rear.panel(side, cut(-4.822, -2.957, 1.385, 1.985, low=0.09, high=0.09), 0.008, DARK)
    rear.panel(side, cut(-4.797, -2.982, 1.41, 1.96, low=0.08, high=0.08), 0.016, PAINT)
    for y0, y1 in ((-3.66, -3.145), (-4.616, -4.104)):
        rear.panel(side, cut(y0, y1, 1.475, 1.925, low=0.05, high=0.05), 0.022, DARK)
        rear.panel(side, cut(y0 + 0.03, y1 - 0.03, 1.505, 1.895, low=0.04, high=0.04), 0.028, PANE)
    cross(rear, lambda y, h, side=side: (lambda p: (p[0] + s * 0.014, p[1], p[2]))(side(y, h)), -3.882, 1.7, 0.4)
    rear.panel(side, cut(-5.0, -4.86, 1.59, 1.94), 0.012, DARK)
    # A tail lamp up at the eaves, and the mud flap behind the track.
    rear.disc((s * 0.68, -5.19, 2.05), 0.075, 0.14, PAINT, segments=12)
    rear.disc((s * 0.68, -5.266, 2.05), 0.058, 0.014, RED, segments=12)
    flap(rear, s, (-5.38, 0.83), (-5.4, 0.25))
    # The rack on the roof: two rails on posts, thicker than the real one's so that they carry.
    for h in (2.23, 2.33):
        rear.rod((s * 0.68, -2.98, h), (s * 0.68, -5.05, h), 0.03, PAINT)
    for y in (-3.0, -3.52, -4.04, -4.56, -5.035):
        rear.rod((s * 0.68, y, WARD_ROOF - 0.02), (s * 0.68, y, 2.33), 0.03, PAINT)
for h in (2.23, 2.33):
    rear.rod((-0.68, -5.035, h), (0.68, -5.035, h), 0.03, PAINT)
# The locker across the front of the roof.
rear.solid([(s * 0.72, y, h) for s in (-1, 1) for y, h in ((-2.62, WARD_ROOF - 0.05), (-2.62, 2.34), (-2.964, 2.34), (-2.964, WARD_ROOF - 0.05))], PAINT)
# The back door in its seam: a window, the red cross under it, and its handle.
rear.panel(ward_back, cut(-0.52, 0.52, 0.91, 1.965, low=0.05, high=0.07), 0.008, DARK)
rear.panel(ward_back, cut(-0.495, 0.495, 0.935, 1.94, low=0.045, high=0.065), 0.016, PAINT)
rear.panel(ward_back, cut(-0.32, 0.32, 1.56, 1.88, low=0.05, high=0.05), 0.022, DARK)
rear.panel(ward_back, cut(-0.29, 0.29, 1.59, 1.85, low=0.04, high=0.04), 0.028, PANE)
cross(rear, lambda x, h: (lambda p: (p[0], p[1] - 0.014, p[2]))(ward_back(x, h)), 0.0, 1.27, 0.44)
rear.panel(ward_back, cut(0.33, 0.46, 1.25, 1.31), 0.04, METAL)
# The heater's box on the front wall, and the towing eye at the back.
rear.panel(ward_front, cut(-0.28, 0.28, 0.95, 1.4), 0.1, PAINT)
rear.panel(ward_front, cut(-0.2, 0.2, 1.05, 1.3), 0.11, DARK)
rear.block((-0.13, 0.13), (-5.46, -5.3), (0.56, 0.78), METAL)
rear.disc((0.0, -5.47, 0.67), 0.05, 0.05, STEEL, segments=10)
# The rear half of the joint: a beam forward into the swivel's drum.
rear.solid([(s * w, y, h) for s in (-1, 1) for w, y, h0, h1 in ((0.2, -2.5, 0.5, 0.78), (0.2, -2.3, 0.5, 0.78), (0.1, SWIVEL_Y, 0.6, 0.76)) for h in (h0, h1)], PAINT)
rear_obj = rear.build()

# --------------------------------------------------------------------------------------------------
# Running gear: the same under both cars.
# --------------------------------------------------------------------------------------------------


def running_gear(sprocket_y, origin, prefix="", parent=None):
    """A car's two tracks and their wheels, its sprockets at `sprocket_y`, in the frame of `parent`, whose
    origin is at `origin`."""
    y, z = sprocket_y - origin.y, -RIDE - origin.z
    road = [y - back for back in ROAD_BACK]
    sprocket, idler = (y, SPROCKET_HEIGHT + z, SPROCKET_RADIUS), (y - IDLER_BACK, IDLER_HEIGHT + z, IDLER_RADIUS)
    # The sprocket is made the size at which a whole number of links lie round it, so that its teeth stay between them.
    circles, teeth, links = fit_sprocket([sprocket, *((r, AXLE + z, WHEEL_RADIUS) for r in road), idler], 0, TRACK_THICKNESS, TRACK_PITCH)
    outer, inner = track_loops(circles, TRACK_THICKNESS)
    tracks = [track(f"{prefix}track_{label}", outer, inner, side * TRACK_X, TRACK_WIDTH, DARK, links, parent=parent) for side, label in ((-1, "L"), (1, "R"))]
    return tracks + tracked_wheels(TRACK_X, AXLE + z, WHEEL_RADIUS, WHEEL_DEPTH, road, circles[0], idler, outer, links, TRACK_THICKNESS, teeth, DARK, WHEEL, METAL, prefix, parent, small=True)


gear = running_gear(FRONT_SPROCKET, Vector()) + running_gear(REAR_SPROCKET, JOINT, "rear_", rear_obj)

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, rear_obj, *gear]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("body tris:", sum(len(p.vertices) - 2 for o in (hull_obj, rear_obj) for p in o.data.polygons))
print("wrote", OUT)

if PREVIEW:
    tracked_preview(PREVIEW, 6.9, RIDE, back=2.93)
