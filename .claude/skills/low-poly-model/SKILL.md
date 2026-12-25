---
name: low-poly-model
description: Build or rework a low-poly game model in Blender (tools/vehicles/build_*.py) that keeps the shape and silhouette of a detailed reference, by measuring the reference and building simple procedural solids to those numbers. Use when the user asks for a new model or a better-looking one, gives a detailed model (a download, a zip) or drawings to match, or says a part of a model looks wrong, does not line up or is in pieces.
---

# Building a low-poly model from a detailed one

The game's models are procedural Blender scripts (`tools/vehicles/build_<kind>.py`), flat-shaded and a few thousand triangles, which both clients draw from the `.glb` they write. A good one has the reference's silhouette, built from a few big solids, with only the details that read from a distance on top. `tools/vehicles/build_strv122.py` is the worked example: its outlines were traced from a 195,000-triangle download into about 2,700 triangles of body.

**Never import, decimate or retopologise the detailed model.** That was tried for the Strv 122 and thrown away: the result is lumpy, keeps the source's mistakes and textures, and can't be adjusted. Measure it and build simple solids to its numbers.

The exception is a source that is already at game size, a few thousand triangles. Its meshes can be imported as they are, with their texture: `tools/vehicles/build_heli.py` does this with a 1,900-triangle MD 500 (its source committed in `tools/vehicles/md500/`, its two 1024 px pictures each one layer of the Quest's pictures). Baking such a texture into our flat named materials was tried first and looked worse: its painted panels and grime came out as stray patches of colour.

The steps:
1. Take the source in.
2. Put it in our frame.
3. Look at it.
4. Measure it.
5. Build the big shapes.
6. Add the details.
7. Check the model against the source and in the game.

The scripts in `scripts/` do the looking and measuring. They are Blender scripts:

```sh
B=/Applications/Blender.app/Contents/MacOS/Blender
S=.claude/skills/low-poly-model/scripts
```

## 1. Take the source in

- **Where it goes:** unzip it into `tools/vehicles/sources/<kind>/`, which git ignores. Never commit it; the builder must not need it to run.
- **Licence:** read its licence. Credit it in `client/public/models/CREDITS.md` and in the builder's docstring, as its licence asks (CC-BY needs the title, author, licence and link).
- **No source:** with drawings rather than a model, trace them instead: the reference-drawing step in the add-vehicle skill.

## 2. Put it in our frame

The builders work in Blender metres:
- x is the vehicle's right, y forward (the way the gun points) and z up.
- The origin is the centre of the hull's bounding box. The ground is the ride height below it.

**Finding the transform:** import the source once and print its bounds, then find the gun's direction and the hull's nose and ground. From those, write the map and the offset; every script takes them:

```
--src-map -x,-y,z --src-offset 0,0.01,-1.18     # ours = (-x, 0.01 - y, z - 1.18), the Strv 122's
```

Write the same transform into the builder's docstring, so the next person can measure again.

**Hiding pieces:** `--src-hide` hides objects whose name, parent's name or material name contains any of the given strings. Use it for:
- See-through tracks and glass.
- Aerials.
- Whatever stands over the piece you are measuring.

## 3. Look at it

`views.py` renders the source and ours from the same cameras, grey with cavity shading, which shows shape far better than textures:

```sh
$B -b -P $S/views.py -- --src tools/vehicles/sources/strv122/scene.gltf --src-map -x,-y,z --src-offset 0,0.01,-1.18 \
   --ours client/public/models/strv122.glb --centre 0,2,1 --size 4.5 --out $SCRATCH/turret
```

- **Views:** `q`, `r` and `low` (three-quarter) and `side`, `front`, `top` and `back` (orthographic).
- **Framing:** `--size` is the metres across. Use a close-up (`--size` 4 or 5 around the part) for anything the user points at.
- **Reading the shapes:** read them the way the user will see them. Ask whether it is one solid with a crease, or two pieces. Ask which surfaces carry on into each other.

## 4. Measure it: numbers, not eyeballing

`heightmap.py` casts rays at the source and prints grids in our frame:

```sh
$B -b -P $S/heightmap.py -- --model tools/vehicles/sources/strv122/scene.gltf --model-map -x,-y,z --model-offset 0,0.01,-1.18 \
   --x -1.9:1.9:0.1 --y 3.1:0.4:-0.1 --bottom --widths 0.55,0.85,1.1 --profile-x 0.3
```

It prints four tables:
- **TOP:** the height of the top surface over a grid of points.
- **BOTTOM:** the height of the underside, for overhangs and the bellies of wedges.
- **WIDTH:** the outermost x at given heights; this is the plan outline, and it shows where a side bulges or leans.
- **PROFILE:** the top and bottom at one x along y.

Reading the grids:
- **A flat plane:** where a surface changes by the same step from cell to cell, it is a plane. Fit it as `z = a + b·|x| + c·y` from three cells, and check it against a few others. One plane in the source is one face in ours. The Strv 122's wedge top is `z = 2.37 − 0.35|x| − 0.475y`, and its underside is a second plane like it.
- **Where planes meet:** the edges are where two of those planes meet, or where a plane meets a level (a roof, a floor or a crease). Work the corners out from the planes rather than reading them off a picture.
- **Odd cells:** jumps in a grid are details (a sight box, a hatch, a lamp), not the main shape. Note where they are for step 6.
- **Narrowing it down:** measure the part on its own (hide the rest), or a hatch reads as the roof.

Round the numbers to a centimetre, and write them into the builder as literal constants.

## 5. Build the big shapes first

Build only the masses that make the silhouette: the hull, the turret, the gun and the tracks (or the body, the cab and the wheels). Leave out details until these match.

**Tools** (`tools/vehicles/common.py` unless noted):
- **`Part.prism(profile, x0, x1, mat)`:** a (y, z) side outline extruded across x. Use it for hulls and skirts.
- **`Part.loft(stations, mat)`:** sections along y. Use it for barrels and round bodies.
- **`Part.box` and `Part.cylinder`:** for small parts.
- **`convex(part, points, mat)`:** the smallest convex solid round a list of points, each flat side one face. It is in `build_strv122.py`; move it into `common.py` when a second builder wants it. It is the tool for armour and anything faceted: give it the corners worked out in step 4, and it makes the faces.

**Rules for solids:**
- **One solid where the reference is one solid.** A part made of pieces must read as one:
  - Its pieces meet on the same planes, at the same heights.
  - A surface that carries on in the reference carries on in ours.
  - The Strv 122's wedge was first two blocks stuck on a box, under its roof and not lining up. The user saw it at once.
- **Splitting a concave solid:** split it into convex pieces along planes where the pieces have the same section there. Compute both sides from one function (as `roof(y)` in `build_strv122.py`), so the join does not show. The Strv 122's turret is two halves either side of the gun's slot, plus the block behind the slot.
- **Points for `convex`:** de-duplicate the points first; mirrored points at x = 0 coincide, and the helper does this.
- **Scale:** build at real size.

**Running gear and moving parts:**
- **Tracked running gear:** use `fit_sprocket`, `track_loops`, `track` and `tracked_wheels`, on the measured wheel positions. Keep the game's wheel radius if both clients roll wheels at that size; a few centimetres from the source is invisible. Staggered wheels are drawn alike on both sides, halfway between.
- **Node names:** a part the game moves keeps its name and origin (`turret` on the ring, `gun` on the trunnions, `mg`, `mg_gun`, `wheel_*`). The add-vehicle skill lists what the game looks up.

## 6. Then the details

Add only what reads from a few metres away and gives the kind its character. For a tank that is:
- The skirts and their add-on armour, with dark panel seams.
- The smoke dischargers.
- The hatches and periscopes.
- The fan grilles and intakes.
- Stowage, lamps, shackles, aerials and mud flaps.

Use a box or a low cylinder each, and a thin `dark` inset for a grille, a lens or a seam rather than modelled holes.

- **A kind with a baked surface** has its grilles, hinges, bolts and seams in its pictures instead: follow the bake-vehicle-surface skill once the big shapes match.
- **Seat every detail on the surface under it.** When a surface moves (a roof lowered to the source's height), check what stood on it; the Strv 122's sight box was left floating.
- **Materials:**
  - **`paint`:** each vehicle is given its camouflage at runtime. Use it only for painted armour.
  - **Barrels, the running gear and fittings:** these must not take the camouflage. Use `metal`, `dark`, `steel` or `wheel`.
- **Moving parts of one material:** the browser joins every plain-material mesh at its parent's origin into one draw (`mergeParts` in `client/src/render/models.ts`). A moving part of one material vanishes into its parent unless the model's `parseModel` keeps it by name (`keep`). The tank family keeps `gun` (`client/src/render/tank.ts`). Give a new kind's moving parts the same, or the specs fail with "Cannot read properties of undefined".
- **Shading:** flat everywhere. Use `smooth=True` only on round parts (barrels, wheels, rollers).

## 7. Check it

**Silhouette overlap:** run it after the big shapes, and again at the end:

```sh
$B -b -P $S/silhouette.py -- --src … --src-hide <its tracks,wheels> \
   --ours client/public/models/<kind>.glb --ours-hide wheel_,track_ --box -2.1,2.1,-4.2,6,-1.25,1.75 --out $SCRATCH/cmp
```

- **What it prints:** the overlap (intersection over union) for the side, top and front.
- **What it draws:** overlays, grey where both are, blue ours only, red the source's only.
- **Aim:** about 0.9 or better from the side and the top. Read the overlays, not only the numbers:
  - A strip along a whole edge is a wrong height or width.
  - A blob is a missing or extra part.
  - Hide what only one model has, on both sides (wheels, a longer gun, aerials).

**Close-ups:** `views.py` close-ups of every part you changed, beside the source's, from three views. Look at them before you report.

**Triangles:** the builder prints `tris` and `body tris`. A tracked kind is about 7,000 to 11,000 in all, mostly running gear, with the body 2,000 to 4,000. The kind's spec in `client/src/__tests__/<kind>.spec.ts` holds the budget; set it to what the model measures, plus about 15%.

**Measured constants:** when what you measured differs from the game's numbers, change the numbers in `crates/shared/src/vehicles/<kind>.rs` and the heads in `crates/looks/src/kinds.rs`, then regenerate (AGENTS.md's edit loop). Numbers that change this way include:
- The turret's pivot, and the barrel's length.
- A machine gun's mount.
- The hull's extents.
- The crew's heads.

**Tests:**
- **Browser:** `npx vitest run src/__tests__/<kind>.spec.ts src/__tests__/tracks.spec.ts src/__tests__/creases.spec.ts`, and the specs of any kind sharing its loader.
- **Quest:** `cargo test -p vkengine -p quest models`.

**Vehicle sheet:** rebuild it with AGENTS.md's last row, with `render_overview.py -- --only <slug>`.

**In the game:** a headless screenshot, as in docs/DEVELOPING.md. It shows the camouflage, the shading and the turret and gun moving.
