"""
The people's source: men and women made by MPFB 2 (MakeHuman for Blender), dressed for each look, and
saved for `build_character.py` to fit onto the game's skeleton (docs/PEOPLE.md).

    Blender -b -P tools/character/mpfb_bodies.py [-- --out .cache/characters/mpfb/people.blend]

This is the one script that needs MPFB: the extension installed in Blender, and MakeHuman's system
assets (`makehuman_system_assets_cc0.zip`, all CC0) unzipped into its data directory. What it writes is
plain Blender data, so the build that reads it does not need MPFB.

The file holds, for each look in `LOOKS`, a collection `look_<name>` with:

- its rig, MPFB's `game_engine` skeleton in MPFB's rest pose (arms down at an angle), named `rig`;
- the body, the low-poly proxy (`male1591` or `female1605`) with what the clothes hide cut away;
- what it wears, each piece fitted by MPFB, and its eyes and hair;

each mesh skinned to the rig by MPFB's weights and carrying `role` (which of the game's materials it
goes to: `skin`, `outfit` or `gear`) and `piece` (`body`, `clothes`, `eyes`, `hair`) as custom
properties. The skins of each tone (`TONES`) are kept as images named `skin_<tone>_<sex>`, and each
suit's ambient occlusion (MakeHuman's `<item>_ao.png`, where it has one) as `ao_<item>`, and the normal
maps the soldier's uniform takes its folds from as `normal_<item>` (`FOLDS`), all packed into the file.
"""

import os
import sys

import bpy

from bl_ext.user_default.mpfb.services import HumanService, LocationService, TargetService

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))


def arg(name, default=None):
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    return argv[argv.index(name) + 1] if name in argv else default


OUT = arg("--out", os.path.join(ROOT, ".cache", "characters", "mpfb", "people.blend"))
DATA = LocationService.get_user_data()

#: Each body's proxy (the low-poly topology the game draws) and MakeHuman's macros for it: a grown man
#: and woman of middling build, both near the 1.70 m the game's people stand.
SEXES = {
    "man": {"proxy": "male1591", "macros": {"gender": 1.0, "age": 0.5, "muscle": 0.55, "weight": 0.5, "height": 0.45}},
    "woman": {"proxy": "female1605", "macros": {"gender": 0.0, "age": 0.5, "muscle": 0.5, "weight": 0.5, "height": 0.55, "cupsize": 0.5}},
}

#: The skin tones, light to dark: MakeHuman's skin of that name for each sex.
TONES = {
    "light": "young_caucasian",
    "medium": "young_asian",
    "dark": "young_african",
}
#: The tone each look is made in; the client puts on the person's own (`skin_<tone>_<sex>`).
MADE_IN = "light"

#: Every look: its sex, what it wears (MakeHuman clothes, each with the game material it goes to:
#: `outfit` is tinted per person, `gear` keeps its colours), and its hair. A uniform is the plainest
#: clothes recoloured by the build; the gear over them (helmet, vest, cap) is the build's own.
LOOKS = {
    "soldier_man": ("man", [("male_casualsuit03", "gear"), ("shoes04", "gear")], "short04"),
    "officer_man": ("man", [("male_casualsuit03", "gear"), ("shoes04", "gear")], "short04"),
    "officer_woman": ("woman", [("female_casualsuit01", "gear"), ("shoes04", "gear")], "short02"),
    "medic_man": ("man", [("male_casualsuit03", "gear"), ("shoes04", "gear")], "short04"),
    "medic_woman": ("woman", [("female_casualsuit01", "gear"), ("shoes04", "gear")], "short02"),
    "civilian_tee": ("man", [("male_casualsuit06", "outfit"), ("shoes05", "gear")], "short03"),
    "civilian_jacket": ("man", [("male_casualsuit05", "outfit"), ("shoes02", "gear")], "short03"),
    "civilian_shirt": ("man", [("male_casualsuit03", "outfit"), ("shoes04", "gear")], "short04"),
    "civilian_blouse": ("woman", [("female_elegantsuit01", "outfit"), ("shoes04", "gear")], "bob02"),
    "civilian_sport": ("woman", [("female_sportsuit01", "outfit"), ("shoes05", "gear")], "short02"),
    "civilian_jeans": ("woman", [("female_casualsuit01", "outfit"), ("shoes06", "gear")], "bob02"),
}
EYES = ("low-poly", "brown")
#: The clothes whose normal maps, MakeHuman's folds and stitching, the uniform's bake reads.
FOLDS = ("male_casualsuit03", "shoes04")


def path(*parts):
    p = os.path.join(DATA, *parts)
    if not os.path.exists(p):
        sys.exit(f"Not in MPFB's data ({DATA}): {os.path.join(*parts)}. See docs/PEOPLE.md.")
    return p


def clear():
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o)
    for c in list(bpy.data.collections):
        bpy.data.collections.remove(c)


def apply_modifiers(obj, keep="ARMATURE"):
    """Applies every modifier but the armature, so the cut-away body and fitted clothes are plain meshes."""
    bpy.context.view_layer.objects.active = obj
    for m in list(obj.modifiers):
        if m.type == keep:
            continue
        with bpy.context.temp_override(object=obj, active_object=obj):
            bpy.ops.object.modifier_apply(modifier=m.name)


def make_look(name, sex, wear, hair):
    spec = SEXES[sex]
    macros = TargetService.get_default_macro_info_dict()
    macros.update(spec["macros"])
    basemesh = HumanService.create_human(macro_detail_dict=macros, scale=0.1)
    rig = HumanService.add_builtin_rig(basemesh, "game_engine")
    proxy = HumanService.add_mhclo_asset(path("proxymeshes", spec["proxy"], spec["proxy"] + ".proxy"), basemesh, asset_type="Proxymeshes", material_type="GAMEENGINE", subdiv_levels=0)
    tone = TONES[MADE_IN]
    HumanService.set_character_skin(path("skins", f"{tone}_{'male' if sex == 'man' else 'female'}", f"{tone}_{'male' if sex == 'man' else 'female'}.mhmat"), basemesh, bodyproxy=proxy, skin_type="GAMEENGINE", material_instances=False)
    parts = [(proxy, "skin", "body")]
    for item, role in wear:
        obj = HumanService.add_mhclo_asset(path("clothes", item, item + ".mhclo"), basemesh, asset_type="Clothes", material_type="GAMEENGINE", subdiv_levels=0)
        parts.append((obj, role, "clothes"))
    eyes = HumanService.add_mhclo_asset(path("eyes", EYES[0], EYES[0] + ".mhclo"), basemesh, asset_type="Eyes", material_type="GAMEENGINE", subdiv_levels=0)
    parts.append((eyes, "gear", "eyes"))
    hair_obj = HumanService.add_mhclo_asset(path("hair", hair, hair + ".mhclo"), basemesh, asset_type="Hair", material_type="GAMEENGINE", subdiv_levels=0)
    parts.append((hair_obj, "gear", "hair"))

    col = bpy.data.collections.new(f"look_{name}")
    bpy.context.scene.collection.children.link(col)
    rig.name = rig.data.name = f"{name}.rig"
    for o in [rig] + [p[0] for p in parts]:
        for c in list(o.users_collection):
            c.objects.unlink(o)
        col.objects.link(o)
    for obj, role, piece in parts:
        apply_modifiers(obj)
        obj["role"] = role
        obj["piece"] = piece
        obj["item"] = obj.name.split(".", 1)[-1]
        obj.name = f"{name}.{piece}.{obj['item']}"
        obj.parent = rig
    rig["sex"] = sex
    bpy.data.objects.remove(basemesh)
    verts = sum(len(o.data.vertices) for o, _, _ in parts)
    print(f"LOOK {name}: {sex}, {verts} vertices, {', '.join(f'{o.name} {len(o.data.vertices)}' for o, _, _ in parts)}")


def load_skins():
    for tone, skin in TONES.items():
        for sex, mh in (("man", "male"), ("woman", "female")):
            folder = path("skins", f"{skin}_{mh}")
            mhmat = open(os.path.join(folder, f"{skin}_{mh}.mhmat")).read().splitlines()
            texture = next(line.split(None, 1)[1].strip() for line in mhmat if line.startswith("diffuseTexture"))
            img = bpy.data.images.load(os.path.join(folder, os.path.basename(texture)))
            img.name = f"skin_{tone}_{sex}"
            img.use_fake_user = True
            print(f"SKIN {img.name}: {tuple(img.size)} from {os.path.basename(img.filepath)}")


def load_occlusion():
    """Each suit's ambient-occlusion map, `ao_<item>`, for the build to darken its picture in the atlas by."""
    items = sorted({item for _, wear, _ in LOOKS.values() for item, _ in wear})
    for item in items:
        ao = os.path.join(path("clothes", item), item + "_ao.png")
        if not os.path.exists(ao):
            continue
        img = bpy.data.images.load(ao)
        img.name = f"ao_{item}"
        img.colorspace_settings.name = "Non-Color"
        img.use_fake_user = True
        print(f"AO {img.name}: {tuple(img.size)}")


def load_folds():
    """The normal maps of `FOLDS`, `normal_<item>`."""
    for item in FOLDS:
        img = bpy.data.images.load(path("clothes", item, item + "_normal.png"))
        img.name = f"normal_{item}"
        img.colorspace_settings.name = "Non-Color"
        # As fine as the uniform is baked, and no finer: the file is large enough.
        if img.size[0] > 2048:
            img.scale(2048, 2048)
        # Packed here, as it was scaled: `pack_all` would pack the file it was read from.
        img.pack()
        img.use_fake_user = True
        print(f"NORMAL {img.name}: {tuple(img.size)}")


clear()
for name, (sex, wear, hair) in LOOKS.items():
    make_look(name, sex, wear, hair)
load_skins()
load_occlusion()
load_folds()
os.makedirs(os.path.dirname(OUT), exist_ok=True)
bpy.ops.file.pack_all()
bpy.ops.wm.save_as_mainfile(filepath=OUT, compress=True)
print("wrote", OUT)
