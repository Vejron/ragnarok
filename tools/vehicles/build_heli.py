"""
Builds the helicopter (a Mil Mi-24 "Hind" in silhouette) and exports it to client/public/models/heli.glb.

    /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_heli.py -- \
        [--out client/public/models/heli.glb] [--preview DIR]

Everything is procedural and flat-shaded, a few thousand triangles in all, like the tank.

Conventions
  * Blender: Z up, the nose points along +Y, the helicopter's right hand side is +X. The glTF exporter turns
    that into Y up, nose along -Z, which is the game's vehicle frame (body axes +X right, +Y up, -Z forward).
  * Origin is the centre of the hull collider (a 2.2 x 3.0 x 11.2 m box). The wheels touch the ground 1.5 m
    below it. The tail boom, the wings and the rotor stick out of that box. Its size is the real one's: a
    17.5 m fuselage, a 17.2 m rotor and 6.66 m across the stub wings.
  * Nodes the game looks up by name:
      `hull`        everything fixed to the airframe, wings, pods and landing gear included, the `canopy` (the cockpits' glass) and
                    its `frames` are its children
      `cockpit`     the pilot's stick, collective (`lift_lever`) and dials (`common.cockpit`), drawn only from the
                    pilot's seat in first person
      `rotor`       origin on the rotor head: the game spins it about Y
      `tail_rotor`  origin on the tail rotor's hub: the game spins it about X
      `turret`      the chin gun's mount, origin on its pivot (HELI_GUN_PIVOT): the game yaws it
      `gun`         child of `turret`, origin on the pivot too; the game pitches it and slides it back in recoil
  * Materials: `paint` is tinted per helicopter at runtime; `glass` is drawn translucent; `dark` (blades,
    tyres, intakes), `metal` (pods, barrels, fittings) and `steel` (hubs, rims) keep their colours.
"""

import math
import os
import sys

import bmesh
import bpy
from mathutils import Matrix, Vector

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import common
from common import MATERIALS, about_x, about_y, about_z, arg, export

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = arg("--out", os.path.normpath(os.path.join(HERE, "../../client/public/models/heli.glb")))
PREVIEW = arg("--preview")

# --------------------------------------------------------------------------------------------------
# Dimensions (metres). Keep in step with HELI_* in crates/shared/src/vehicles/.
# --------------------------------------------------------------------------------------------------
GUN_PIVOT = Vector((0.0, 5.3, -0.75))  # game [0, -0.75, -5.3]: +Z in the game is backwards
GUN_LENGTH = 1.3  # pivot to muzzle
ROTOR_HEAD = Vector((0.0, 0.0, 2.6))
ROTOR_RADIUS = 8.6
ROTOR_BLADES = 5
TAIL_ROTOR_HUB = Vector((-0.4, -10.2, 2.2))
TAIL_ROTOR_RADIUS = 1.95
GROUND = -1.5
# The side view of the three-view drawing the shape is read from: pixels per metre, the pixel column of
# the rotor's mast and the pixel row of the ground.
SCALE, MAST, FLOOR = 41.8, 323.0, 247.0


def side(px, py):
    """A point (y, z) read off the drawing's side view, whose nose points left."""
    return ((MAST - px) / SCALE, (FLOOR - py) / SCALE + GROUND)

# --------------------------------------------------------------------------------------------------
# Scene and materials
# --------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene


def material(name, rgb, alpha=1.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*rgb, alpha)
    bsdf.inputs["Roughness"].default_value = 1.0
    bsdf.inputs["Alpha"].default_value = alpha
    m.diffuse_color = (*rgb, alpha)
    return m


MATERIALS[:] = [
    material("paint", (0.42, 0.48, 0.34)),
    material("dark", (0.1, 0.1, 0.1)),
    material("metal", (0.24, 0.26, 0.23)),
    material("steel", (0.55, 0.56, 0.55)),
    material("glass", (0.62, 0.84, 0.92), 0.5),
    material("dial", (0.86, 0.85, 0.8)),
    material("needle", (0.95, 0.42, 0.08)),
]
PAINT, DARK, METAL, STEEL, GLASS, DIAL, NEEDLE = range(7)


class Part(common.Part):

    def box(self, centre, size, mat, rx=0.0, rot=None):
        """A box. `rot` is a 4x4 rotation about its own centre; `rx` is the shorthand for one about X."""
        turn = rot if rot is not None else Matrix.Rotation(rx, 4, "X")
        m = Matrix.Translation(centre) @ turn @ Matrix.Diagonal((*size, 1.0))
        self._tag(bmesh.ops.create_cube(self.bm, size=1.0, matrix=m)["verts"], mat)

    def cylinder(self, centre, radius, depth, mat, axis="Z", segments=10, radius2=None, squash=(1.0, 1.0)):
        """A cylinder or frustum (`radius2` is the far end's, towards +axis). `squash` stretches the cross-section."""
        turn = {"Z": Matrix.Identity(4), "X": Matrix.Rotation(math.pi / 2, 4, "Y"), "Y": Matrix.Rotation(-math.pi / 2, 4, "X")}[axis]
        flat = Matrix.Diagonal((squash[0], squash[1], 1.0, 1.0))
        m = Matrix.Translation(centre) @ turn @ flat
        verts = bmesh.ops.create_cone(
            self.bm,
            cap_ends=True,
            cap_tris=False,
            segments=segments,
            radius1=radius,
            radius2=radius if radius2 is None else radius2,
            depth=depth,
            matrix=m,
        )["verts"]
        self._tag(verts, mat)

    def dome(self, centre, scale, mat, floor=0.0, u=12, v=7):
        """The part of an ellipsoid above the horizontal plane `floor` (relative to its centre)."""
        m = Matrix.Translation(centre) @ Matrix.Diagonal((*scale, 1.0))
        verts = bmesh.ops.create_uvsphere(self.bm, u_segments=u, v_segments=v, radius=1.0, matrix=m)["verts"]
        below = [vert for vert in verts if vert.co.z < centre[2] + floor * scale[2] - 1e-4]
        bmesh.ops.delete(self.bm, geom=below, context="VERTS")
        self._tag([vert for vert in verts if vert.is_valid], mat)


# --------------------------------------------------------------------------------------------------
# Hull: the airframe. A slim fuselage lofted from the nose to the tail
# boom, the two stepped cockpits, the engines side by side on its back, the stub wings with their pods,
# the swept fin and the landing gear.
# --------------------------------------------------------------------------------------------------
def body(part, stations, mat, segments=14, power=2.4, x=0.0):
    """A loft through `(px, top py, bottom py, half width)` stations of the side view."""
    rings = []
    for px, top, bottom, half in stations:
        y, high = side(px, top)
        _, low = side(px, bottom)
        rings.append((y, x, (high + low) / 2, half, (high - low) / 2))
    part.loft(rings, mat, segments=segments, power=power)


hull = Part("hull")
# The fuselage is a solid of its own until the pilot's well is cut into it: a cut goes wrong through
# solids run into each other.
fuselage = Part("fuselage")
body(fuselage, [
    (92, 193, 212, 0.14),
    (108, 188, 218, 0.45),
    (135, 183, 221, 0.62),
    (150, 178, 222, 0.68),
    (195, 167, 222, 0.8),
    (215, 134, 222, 0.88),
    (300, 130, 222, 0.88),
    (390, 131, 215, 0.82),
    (450, 133, 196, 0.55),
    (560, 139, 180, 0.34),
    (690, 142, 167, 0.2),
    (738, 143, 158, 0.1),
], PAINT, segments=16)

# Engines side by side over the cabin, their intakes behind domed dust filters, the exhausts turned out,
# and the gearbox fairing between them running back into the boom.
for flank in (-1, 1):
    x = flank * 0.6
    body(hull, [(212, 108, 134, 0.3), (225, 100, 138, 0.42), (305, 100, 138, 0.42), (330, 108, 138, 0.3)], PAINT, segments=10, x=x)
    body(hull, [(196, 113, 129, 0.12), (204, 107, 135, 0.28), (213, 107, 135, 0.28)], METAL, segments=10, x=x)
    y, z = side(300, 120)
    hull.cylinder((flank * 1.05, y, z), 0.24, 0.4, DARK, axis="X", segments=8)
body(hull, [(240, 96, 130, 0.35), (290, 90, 132, 0.55), (370, 104, 134, 0.45), (450, 128, 142, 0.2)], PAINT, segments=10)
mast_y, mast_z = side(323, 85)
hull.cylinder((0.0, mast_y, mast_z), 0.18, 0.6, METAL, segments=8)

# Stub wings with anhedral, 6.66 m across: two stores' pylons under each and a missile pod on the tip.
WING_ROOT = side(360, 168)[1]
WING_DROOP = 0.2  # how much lower the wing is, per metre out from the root
WING_Y = side(358, 180)[0]


def wing_z(x):
    return WING_ROOT - (abs(x) - 0.8) * WING_DROOP


for flank in (-1, 1):
    hull.box((flank * 2.05, WING_Y, wing_z(2.05)), (2.55, 1.05, 0.14), PAINT, rot=about_y(flank * WING_DROOP))
    for x in (flank * 1.8, flank * 2.5):
        z = wing_z(x) - 0.4  # the pod's axis
        hull.box((x, WING_Y, z + 0.24), (0.1, 0.7, 0.3), METAL)  # pylon
        hull.cylinder((x, WING_Y, z), 0.23, 1.7, METAL, axis="Y", segments=8)  # rocket pod
        hull.cylinder((x, WING_Y + 0.87, z), 0.23, 0.05, DARK, axis="Y", segments=8)  # the tubes' mouths
        hull.cylinder((x, WING_Y - 0.95, z), 0.23, 0.2, STEEL, axis="Y", segments=8, radius2=0.12)
    mx, mz = flank * 3.18, wing_z(3.18) - 0.15
    hull.box((flank * 3.3, WING_Y, wing_z(3.3)), (0.07, 0.9, 0.2), PAINT)  # wing-tip rail
    hull.cylinder((mx, WING_Y, mz - 0.05), 0.12, 1.5, PAINT, axis="Y", segments=8)
    hull.cylinder((mx, WING_Y + 0.8, mz - 0.05), 0.12, 0.12, DARK, axis="Y", segments=8, radius2=0.04)

# Tail: the swept fin with the tail rotor on its left, the tailplane across the boom and an infra-red
# jammer on the boom's back.
hull.prism([side(660, 150), side(742, 82), side(766, 82), side(738, 158)], -0.1, 0.1, PAINT)
plane_y, plane_z = side(668, 158)
hull.box((0.0, plane_y, plane_z), (2.9, 0.65, 0.08), PAINT)
y, z = side(448, 128)
hull.box((0.0, y, z), (0.3, 0.7, 0.22), METAL)

# Cabin windows, small and square, and the door between them and the nose.
for flank in (-1, 1):
    for px in (262, 285, 308):
        y, z = side(px, 171)
        hull.box((flank * 0.875, y, z), (0.04, 0.3, 0.26), DARK)
    y, z = side(237, 180)
    hull.box((flank * 0.872, y, z), (0.03, 0.6, 1.1), METAL)

# The sensor ball and the sight under the chin.
y, z = side(124, 224)
hull.dome((0.0, y, z), (0.22, 0.24, 0.24), METAL, floor=-1.0, u=8, v=6)
hull.box((0.35, side(140, 220)[0], side(140, 220)[1]), (0.22, 0.35, 0.22), DARK)

# Landing gear: twin nose wheels on one leg and a main wheel splayed out on each side of the cabin.
nose_y = side(187, 236)[0]
main_y = side(366, 232)[0]
hull.box((0.0, nose_y, -1.0), (0.1, 0.14, 0.6), METAL)
for flank in (-1, 1):
    for start, end in (((flank * 0.7, main_y + 0.1, -0.35), (flank * 1.36, main_y, GROUND + 0.36)), ((flank * 0.6, main_y - 0.9, -0.5), (flank * 1.36, main_y, GROUND + 0.36))):
        p, q = Vector(start), Vector(end)
        hull.box((p + q) / 2, (0.11, (q - p).length, 0.11), METAL, rot=(q - p).to_track_quat("Y", "Z").to_matrix().to_4x4())
hull_obj = hull.build()

# The pilot's well: cut down into the deck under the pilot's glass, its walls and floor dark, so the stick and the
# collective stand in it below the eye (HELI_SEAT_HEADS[0]).
EYE = (0.0, 0.7, -3.5)
WELL_BACK, WELL_FRONT, WELL_HALF = EYE[2] + 0.35, EYE[2] - 0.6, 0.55
fuselage_obj = fuselage.build()
common.cut_well(fuselage_obj, Part, (0.0, 0.3, (WELL_BACK + WELL_FRONT) / 2), (WELL_HALF * 2, 1.2, WELL_BACK - WELL_FRONT), DARK)
bpy.ops.object.select_all(action="DESELECT")
for obj in (fuselage_obj, hull_obj):
    obj.select_set(True)
bpy.context.view_layer.objects.active = hull_obj
bpy.ops.object.join()


# The two stepped cockpits: the gunner's in the nose, the pilot's raised behind. Their glass stands on the
# deck, with frames along it; the gunner's eye is at game [0, 0.3, -4.65] (HELI_GUNNER_EYE), and only the
# frames show from inside, since glass faces out.
GUNNER_GLASS = [(100, 187, 196, 0.2), (116, 165, 196, 0.42), (135, 159, 196, 0.5), (150, 166, 196, 0.48)]
PILOT_GLASS = [(150, 166, 190, 0.45), (168, 146, 190, 0.52), (192, 137, 190, 0.55), (215, 134, 190, 0.55)]
canopy = Part("canopy", parent=hull_obj)
for glass in (GUNNER_GLASS, PILOT_GLASS):
    body(canopy, glass, GLASS, segments=10)
canopy_obj = canopy.build()

frames = Part("frames", parent=hull_obj)
for glass in (GUNNER_GLASS, PILOT_GLASS):
    # Where a bar runs round each station: its crown and either shoulder.
    lines = []
    for px, top, bottom, half in glass:
        y, high = side(px, top)
        middle = (high + side(px, bottom)[1]) / 2
        lines.append([Vector((-half, y, middle)), Vector((-half * 0.75, y, middle + (high - middle) * 0.84)), Vector((0.0, y, high)), Vector((half * 0.75, y, middle + (high - middle) * 0.84)), Vector((half, y, middle))])
    bars = [(a[k], b[k]) for a, b in zip(lines, lines[1:]) for k in (1, 3)]
    bars += [(ring[k], ring[k + 1]) for ring in (lines[1], lines[-1]) for k in range(4)]
    for p, q in bars:
        frames.box((p + q) / 2, (0.018, (q - p).length + 0.01, 0.018), METAL, rot=(q - p).to_track_quat("Y", "Z").to_matrix().to_4x4())
frames_obj = frames.build()

# The pilot's cockpit (`common.cockpit`), seen only from the seat: the pilot's eye is HELI_SEAT_HEADS[0]. A
# helicopter has no throttle (its rotor is governed), and its lift lever is the collective.
cockpit_objs = common.cockpit(Part, hull_obj, EYE, {"dark": DARK, "metal": METAL, "dial": DIAL, "needle": NEEDLE}, throttle=False, lift=True)

# --------------------------------------------------------------------------------------------------
# Wheels (fixed, so part of the hull's own mesh would do, but a tyre and a rim make the gear read).
# --------------------------------------------------------------------------------------------------
gear = Part("gear")
for x, y, radius, width in ((-0.16, nose_y, 0.26, 0.14), (0.16, nose_y, 0.26, 0.14), (-1.5, main_y, 0.36, 0.26), (1.5, main_y, 0.36, 0.26)):
    z = GROUND + radius
    gear.cylinder((x, y, z), radius, width, DARK, axis="X", segments=10)
    gear.cylinder((x, y, z), radius * 0.55, width + 0.04, STEEL, axis="X", segments=8)
gear_obj = gear.build()
gear_obj.parent = hull_obj

# --------------------------------------------------------------------------------------------------
# Main rotor: a hub with a swashplate and five blades that cone a little.
# --------------------------------------------------------------------------------------------------
rotor = Part("rotor", location=ROTOR_HEAD)
rotor.cylinder((0, 0, 0), 0.42, 0.4, METAL, segments=10)
rotor.cylinder((0, 0, -0.28), 0.6, 0.1, STEEL, segments=10)
for k in range(ROTOR_BLADES):
    a = 2 * math.pi * k / ROTOR_BLADES
    # Root sleeve, then the blade itself, raised a little at its tip.
    reach = ROTOR_RADIUS
    cone = about_y(-0.03)
    turn = about_z(a)
    for start, end, width, mat in ((0.3, 1.4, 0.3, METAL), (1.3, reach, 0.55, DARK)):
        c = Vector(((start + end) / 2, 0, 0))
        position = turn @ (cone @ c)
        rotor.box(position, (end - start, width, 0.07), mat, rot=turn @ cone)
    tip = turn @ (cone @ Vector((reach - 0.4, 0, 0)))
    rotor.box(tip, (0.8, 0.56, 0.08), STEEL, rot=turn @ cone)
rotor_obj = rotor.build()

# Tail rotor on the fin's left side: three blades in the plane of the fin's side, turning about X.
tail_rotor = Part("tail_rotor", location=TAIL_ROTOR_HUB)
tail_rotor.cylinder((0, 0, 0), 0.2, 0.4, METAL, axis="X", segments=8)
for k in range(3):
    a = 2 * math.pi * k / 3
    c = Vector((0.0, 0.0, (TAIL_ROTOR_RADIUS + 0.15) / 2))
    tail_rotor.box(about_x(a) @ c, (0.05, 0.28, TAIL_ROTOR_RADIUS - 0.15), DARK, rot=about_x(a))
tail_rotor_obj = tail_rotor.build()

# --------------------------------------------------------------------------------------------------
# Chin gun: a four-barrel machine gun on a ball mount under the nose. The mount (`turret`) yaws, the
# barrels (`gun`) nod and recoil along their own axis.
# --------------------------------------------------------------------------------------------------
turret = Part("turret", location=GUN_PIVOT)
turret.cylinder((0, 0, 0.14), 0.3, 0.2, METAL, segments=10)  # the ring under the belly
turret.dome((0, 0, 0), (0.26, 0.3, 0.24), PAINT, floor=-1.0, u=10, v=6)  # ball housing
turret.box((0.3, -0.08, 0.0), (0.22, 0.45, 0.24), PAINT)  # ammunition feed
turret_obj = turret.build()

gun = Part("gun", parent=turret_obj)
gun.box((0.0, 0.25, 0.0), (0.34, 0.65, 0.3), METAL)  # breech and gearbox
gun.cylinder((0.0, 0.8, 0.0), 0.14, 0.5, METAL, axis="Y", segments=8)  # barrel shroud
for dx, dz in ((-1, -1), (-1, 1), (1, -1), (1, 1)):
    gun.cylinder((dx * 0.065, (1.0 + GUN_LENGTH) / 2, dz * 0.065), 0.034, GUN_LENGTH - 1.0, DARK, axis="Y", segments=6)
gun.cylinder((0.0, GUN_LENGTH - 0.06, 0.0), 0.13, 0.08, METAL, axis="Y", segments=8)  # muzzle clamp
gun_obj = gun.build()

# --------------------------------------------------------------------------------------------------
# Export
# --------------------------------------------------------------------------------------------------
export(OUT)
everything = [hull_obj, canopy_obj, frames_obj, gear_obj, rotor_obj, tail_rotor_obj, turret_obj, gun_obj, *cockpit_objs]
print("tris:", sum(len(p.vertices) - 2 for o in everything for p in o.data.polygons))
print("wrote", OUT)


# --------------------------------------------------------------------------------------------------
# Preview renders (optional)
# --------------------------------------------------------------------------------------------------
def preview(directory):
    os.makedirs(directory, exist_ok=True)
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.display.shading.light = "STUDIO"
    scene.display.shading.color_type = "MATERIAL"
    scene.render.resolution_x, scene.render.resolution_y = 900, 520
    cam_data = bpy.data.cameras.new("cam")
    cam = bpy.data.objects.new("cam", cam_data)
    scene.collection.objects.link(cam)
    scene.camera = cam
    mid = Vector((0, -2.5, 0.8))
    views = {
        "side": ("ORTHO", Vector((30, -2.5, 0.8)), mid, 23.0),
        "top": ("ORTHO", Vector((0, -2.5, 30)), mid, 23.0),
        "front": ("ORTHO", Vector((0, 30, 0.8)), mid, 19.0),
        "three": ("PERSP", Vector((18, 18, 9)), mid, 0),
        "rear": ("PERSP", Vector((-17, -24, 8)), mid, 0),
        "nose": ("PERSP", Vector((6.0, 11.0, 1.0)), Vector((0, 4.0, -0.2)), 0),
    }
    for name, (kind, pos, target, scale) in views.items():
        cam_data.type = kind
        if kind == "ORTHO":
            cam_data.ortho_scale = scale
        cam.location = pos
        cam.rotation_euler = (target - pos).to_track_quat("-Z", "Y").to_euler()
        scene.render.filepath = os.path.join(directory, f"{name}.png")
        bpy.ops.render.render(write_still=True)


if PREVIEW:
    preview(PREVIEW)
    common.cockpit_preview(PREVIEW, EYE)
