---
name: bake-vehicle-surface
description: Give a Ragnarok vehicle a baked surface (a normal map, ambient occlusion and roughness in two small compressed pictures) and take out the polygons it makes redundant, as was done for the Bv 206 and the Strf 90. Use when the user wants a vehicle to look more detailed, more real or more like a render or photo they give, asks for normal maps, PBR, baked materials, textures or ambient occlusion on one, asks to swap its rust and grime for real detail, or asks which of its polygons are redundant.
---

# Baking a vehicle's surface

A vehicle with a baked surface keeps a few big solids for its shape and has everything finer in two pictures without colour. `tools/vehicles/build_bv206.py` is the worked example, and `build_strf.py` the one for a tank with a turret. How the pictures, the baker and the shader work is in [VEHICLES.md, "Baked surfaces"](../../../docs/VEHICLES.md#baked-surfaces) and [RENDERING.md](../../../docs/RENDERING.md#look-toy-shading): read both first. This skill is the order to work in, and what goes wrong.

For the shape itself, or to match a detailed model, use the low-poly-model skill first.

What they came to, as a yardstick (raised detail, then baked):

| | Bv 206 | Strf 90 |
|---|---|---|
| Body, triangles | 5,713 → 3,938 | 2,565 → 1,326 |
| Whole vehicle up close, triangles | 13,633 → 9,634 | 10,481 → 4,886 |
| Both pictures | 245 KB | 250 KB |

A frame with it filling the view takes no longer than with it hidden.

## 0. Can this kind have one?

- **A camouflaged kind (the tanks) can keep its camo.** The uvs are the baked surface's, so the camo's place goes in the geometry's custom attribute (`boxCustom`, `mapCustom`), as `client/src/render/tank.ts` does it. Ask the user which they want: camo, or one plain coat, as the Strf 90 has (`.plainly(&[…])` on its row in `kinds.rs`). The game's grading makes camo stronger than its numbers look: for a faint one, bring the four colours close together.
- **The Quest does not draw baked surfaces.** Whatever moves from polygons into the pictures is gone there. Say so to the user, and add the kind to its line in `docs/PARITY.md`.
- **A baked kind is drawn clean.** The procedural rust and grime hid the detail, so `.weathered()` comes off its row in `crates/looks/src/kinds.rs`, and a `tank(…)` row gets `.clean()`. Tell the user if they have not asked for that.

## 1. Look before you build

```sh
S=.claude/skills/bake-vehicle-surface/scripts
node $S/photograph.mjs <kind> <scratch dir> --tag before
python3 $S/texels.py client/public/models/<kind>.glb
```

- **`photograph.mjs`** stands the vehicle in the real game and photographs it from set places, in about 15 seconds. It starts and stops its own Vite and Chrome. Take the "before" pictures now: they cannot be taken once the model is replaced.
- **`texels.py`** lists the triangles of every part by material, and later where the room in the picture goes.
- **The user's reference** (a render, a photo): find its angle with `--at x,y,h:x,y,h` (several may be given) and take ours from there, so the two can be laid side by side. List what makes the reference look as it does, in this order: proportions, how soft the corners are, colour and gloss, the thin dark lines round doors and windows, then fittings. The first three did more for the Bv 206 than any bolt. Look at such pictures; never copy one into the repo or onto the model.

## 2. Sort every detail into one of three

| It is | Make it |
|---|---|
| Seen from its edge, or casts a shadow (mirrors, rails, lamps, steps, flaps) | A solid |
| A change of colour on a flat wall (rubber round a door, a grille, a cross) | A flat face just off the wall: `Body.sheet`, `band`, `window` |
| Neither (hinges, latches, bolts, louvres, seams, pressed panels, tread) | Relief in the pictures only: `detail` in the builder |

The pictures hold no colour, so the paint stays the game's to choose, and dents and bullet holes still draw on top.

## 3. Take out the polygons

Use `--plain` for this: it leaves the bake out, so the shape comes back in seconds.

- **Raised panels** become a flat face or relief. This is where most of the triangles are.
- **Faces nobody can see** go with `surface.drop_unseen`: the feet of what stands on the body, and what is shut inside. Judge them with the doors away, or an open door shows a hole.
- **Soft corners** come from `surface.shade_round`, not from more faces. Armour plate stays crisp: leave it out.
- **Wheels:** plain ones, with rims and bolts in relief. They are the largest share of a tracked kind, as each is drawn many times.
- **Join what touches.** Two solids lying face against face leave hidden faces that waste the picture and come out speckled. Make them one solid (`Shell.join`). It took the Strf 90 from 10.6 to about 8 mm a texel. Join many at once with `Shell.join_all`: a long chain of `join` can lose the whole body without an error, so look at it after.

If a measured size changes (a door, a hinge), change it in `crates/shared/src/vehicles/<kind>.rs` too, regenerate, and tell the user that a running server keeps the old one until it is rebuilt.

## 4. Lay out and bake

Copy the builder's "Its surface" section; `surface.Wall`, `wheel_kinds`, `lay_as` and `wheel_relief` are there to use. A bake takes about a minute, so gather several changes to the detail into each. Bake to the scratch directory first, with `--out <dir>/<kind>.glb --keep <dir>`, and **look at both PNGs** before going on.

Then run `texels.py <dir>/<kind>.glb`, and spend the room on what is seen:

- **Left and right share a place** by themselves (`mirror_faces`). Give `apart` whatever is on one side only, or a back door gets hinges on both edges.
- **Roofs, floors and cab insides** get less: `coarse`, and `fineness` for what is in a cavity.
- **Copies** (wheels, the other door) share one place: `twins`, `copy_uvs`.
- **A turret and its gun** are a group each in `Bake`, and a disc stands in for the turret over the hull (`build_strf.py`). Keep the faces its turning, lifting or loss shows.

The Bv 206 went from 12 to 7.7 mm a texel at the same size of picture this way. Do this before asking for a larger one: 2048 instead of 1024 adds about 280 KB of download, and is the user's choice.

**Making the detail read:**
- A texel is about 8 mm, so anything under 25 mm is a blur. Draw small things larger and two or three times taller than they are.
- Ring a raised thing with a shallow seam or put it in a pocket. The dark line at its foot is what the eye catches.
- Satin paint is about 0.46 rough. At 0.40 the sun made hard pale stripes along the rounded corners.

## 5. Wire it into the browser

Only for a kind that has none yet. Follow `client/src/render/bv206.ts`: a `plainSurface()`, given to the parser and to the paint through `surfaced(...)`, then `loadSurface('<kind>', …)` once the model is in, without waiting for it. `parseTankAsset` takes a surface already; the cars' (`parseCarModel`) needs `surface` added to the options it gives `parsePaintedModel`, and no `markCreases`. Any material swapped in at runtime needs `surfaced(...)` too, or that part alone stays flat.

## 6. Look at it in the game

**Judge it in the game, never in Blender.** The toy shading, the drawn outlines and the sun's soft fall-off change everything, and a Blender render of the Bv 206 promised more than the game showed.

```sh
node $S/photograph.mjs <kind> <dir> --tag new --views front,rear,left,right,close,above,low,night,mid,far
node $S/photograph.mjs <kind> <dir> --tag open --js open.js --at 3.5,-9.6,2.2:0.2,-4.3,1.1
```

`open.js` is run with `v`, the model. For the Bv 206's doors and joint:

```js
for (const n of ['door_FL', 'door_FR', 'door_B']) v.root.getObjectByName(n).quaternion.setFromAxisAngle({ x: 0, y: 1, z: 0 }, n === 'door_FL' ? -1 : 1)
v.setBend([0, Math.sin(0.2), 0, Math.cos(0.2)])
```

The first line it prints gives the vehicle's size and `surface 512 bc5-rg-unorm`. `no baked surface` means step 5 is missing something.

- [ ] The same angle as the reference, beside it.
- [ ] Both sides: one is in the sun, the other in the shade.
- [ ] Every door open, every joint bent, a turret turned: no holes.
- [ ] `low`, `night`, `mid` and `far`: nothing glitters or turns black.
- [ ] Dents and bullet holes on it still draw (`scene/scars.ts`).

**What a fault means:**

| You see | It is |
|---|---|
| Speckled or noisy patches | Hidden faces lying against each other: join the solids. `texels.py <glb> 1024 u,v` names the faces at a spot in the picture |
| Detail on the wrong side as well | It was mirrored: put it in `apart` |
| Relief pressed in where it should stand out | A channel of the normals is flipped. `baked.spec.ts` catches it |
| No louvres on a grille's sheet, though the wall under it has them | The wall is level or upright, so the box round the detail has no thickness and misses the sheet off it: draw them on a `Wall` at the sheet's own height, a hair off true (`slats` in `build_pbv.py`) |
| Hard pale stripes on the corners | The paint is too smooth: raise its roughness |
| A part with no detail among others that have it | Its material was swapped without `surfaced(...)`, or its uvs are at the spare point (`lay_flat`) |
| Hardly any change from before | It is still weathered, or the detail is too small to read |
| A change does not show, or the surface is empty | An old Vite: after a shader edit it serves a second copy of the module. `photograph.mjs` starts a fresh one each time |

## 7. Finish

1. Bake with the builder's plain command, straight into `client/public/models/`, and photograph that.
2. **Specs:** where the kind's spec limits its triangles, lower the limit to what it now measures plus about 15%. Add the kind to `BAKED` in `baked.spec.ts`.
3. **Docs:** VEHICLES.md, VEHICLE-KINDS.md and the Quest's line in PARITY.md, then the vehicle sheet (AGENTS.md's last row).
4. **Checks:** all of AGENTS.md's, and the engine's own (`cd engine && npx tsc --noEmit && npx vitest run`) if a shader changed.
5. **Cost:** if a shader changed, measure it as docs/PERFORMANCE.md says.

Tell the user, with one before and after picture of the same view: triangles and download before and after, what the Quest loses, any shared number that changed, and any choice of colour you made for them.
