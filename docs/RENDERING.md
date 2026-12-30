# Rendering

How the browser client turns the simulation into a picture: the scene, the light, the shading style,
glow, shadows, the look options and the HUD. The drawing is done by the WebGPU engine in
[`engine/`](../engine/README.md), a package of its own; the game's side of it is `client/src/render/`,
and `client/src/game.ts` drives it once per animation frame. The sky, fog, weather and the light passes
after the image (shafts, flare, adaptation, grade) are in [ATMOSPHERE.md](ATMOSPHERE.md); blasts, gun
smoke and smoke screens in [EFFECTS.md](EFFECTS.md); how to measure and what costs what in
[PERFORMANCE.md](PERFORMANCE.md). The Quest's engine is in [QUEST.md](QUEST.md#the-engine).

WebGPU is required. There is no WebGL fallback: without `navigator.gpu` the game says so and stops.
The client has no other graphics dependency: what it calculates with (`Vector3`, `Quaternion`, `Matrix4`,
`Color`) is the engine's too.

```
game.frame()
  ├─ fixed ticks, interpolation          (not rendering)
  ├─ update vehicles / characters         poses written onto their nodes
  ├─ scene.follow() / aimFrom()           camera + sun shadow frustum follow the target
  ├─ tiles, effects, pickups, rockets     streamed in / animated
  ├─ contact.begin() … add() … end()      blob shadows for this frame's poses
  ├─ report() → hud.draw()                the HUD laid onto `renderer.hud` (client/src/hud/)
  └─ scene.render()                       engine Renderer.render(scene, camera)
        ├─ effect prepare   compute: particle emit + simulate
        ├─ shadow pass      sun depth map
        ├─ main pass        4× MSAA, rgba16float, reversed depth, resolved as it ends;
        │                   held meshes (the phone in hand) last
        ├─ effects half     smoke at half resolution into its own target (`halfResolution` effects),
        │                   tested against the scene's depth at that size, which the pass makes first
        ├─ effects pass     that target laid over where the smoke is, then particles, ribbons + flashes,
        │                   depth read-only, then the overlay (the gunsight), over everything
        │                   (left out while every effect is `idle` and there is no overlay)
        └─ output pass      white-hot, tone mapping, sRGB → canvas,
                            then the HUD's flat sprites in the same pass
```

## The engine and the game's side of it

The engine ([engine/README.md](../engine/README.md) has its design) keeps everything a frame needs on the
GPU between frames: one object record per mesh (written only when it changes), one material table,
one vertex arena. Meshes that share geometry and render state become one instanced draw, whatever
their materials, so the game can make a `Material` per car or per player without it costing a
pipeline. Its cost scales with the number of changed objects, not drawn ones.

The game talks to it through a `Scene` graph of `Group`s and `Mesh`es, a `Material` per look and
`Geometry` for vertex data. What matters when touching this code:

| | How |
|---|---|
| Vertex data | `Geometry` with typed arrays: `positions`, `normals`, `uvs`, `colors`, `custom`, `joints`, `weights`, `indices` |
| Changing vertices | `geometry.needsUpdate()`, or `needsUpdateRange(first, count)` for a few vertices |
| Changing a material | set the field, then `material.needsUpdate()` (records are rewritten only then) |
| Rotation | `rotation` and `quaternion`, kept in step; `rotation` takes an order |
| Transparency | `blend: 'alpha' \| 'additive'`; transparent meshes sort far to near and never cast shadows |
| Polygon offset | `depthBias` and `depthBiasSlope`, positive toward the camera |
| Fog, tone mapping | `fog` per material; tone mapping is global, in the output pass |
| Shaders | WGSL `ShaderMaterial` with a `surface()` function (water, skidmarks, trees) |
| Sprites | a quad `Mesh` turned to the camera (`damagenumbers.ts`) |
| Skinning | `SkinnedMesh` and `Animator`, driven by hand |
| Loading | `parseGlb` (`render/models.ts` swaps in lit materials) |
| Meshes nothing reads again | `uploadOnce`: the arrays are let go once the GPU has them ([PERFORMANCE.md](PERFORMANCE.md#memory-mem-benchmjs)) |

Colours are linear in the engine; hex numbers are sRGB and converted on the way in (`setHex`,
`Color.hex`).

## The scene

`render/scene.ts` owns the engine `Scene`, the camera and the `Renderer`. The renderer needs the GPU,
which is requested asynchronously, so `Scene.init()` (called first thing in `Game.start`) must finish
before the first frame; `render()` does nothing until then. Everything else adds a `root` to the
scene:

| Piece | File | What it is |
|---|---|---|
| Ground plane | `world.ts` `buildGround` | One grass plane under the world; shows only where a tile is late. |
| Tiles | `world.ts` `buildTile` | Terrain mesh, buildings (from their own walls and roofs, `Tile.look`), roads and trees of one 250 m tile, streamed in and out round the player ([TILE-STREAMING.md](TILE-STREAMING.md)). |
| Vehicles | `car.ts`, `tank.ts`, `heli.ts`, `plane.ts`, `walker.ts`, `strvs.ts`, `mortar.ts` and the rest | glTF models from `client/public/models/`, one clone per vehicle; each kind's presentation is in `client/src/kinds/`. |
| People | `character.ts`, `people.ts` | Skinned clones of one shared model (`Crowd`), posed by the WASM ([PEOPLE.md](PEOPLE.md)). The soldiers' uniform is drawn by a baked surface as the vehicles are, near and far, and its coat is dyed in the shader. |
| Items, pickups, rockets | `items.ts`, `pickups.ts`, `rockets.ts` | Small hand-built meshes. |
| Effects | `effects.ts`, `particles.ts`, `trails.ts` | Flashes, tracers, sparks, smoke: [below](#effects). |
| Skidmarks | `skidmarks.ts` | A ring of quads with a birth time, faded in the shader. |
| Hurt buildings | `damage.ts`, `hurtlook.ts`, `shards.ts`, `windows.ts`, `glass.ts`, `glazing.ts` | [Below](#hurt-buildings), and [DESTRUCTION.md](DESTRUCTION.md). |
| Placed cubes | `construct.ts` | What players built with bricks, a mesh per 16³ chunk with a colour per vertex ([DESTRUCTION.md](DESTRUCTION.md)). |
| Trajectory | `trajectory.ts` | The arc a held grenade would take. |
| Field mortar | `mortar.ts`, `mortar-arc.ts` | A hand-built gun, and the landing marker its gunner aims by. |
| Contact shadows | `contact.ts` | Blob shadows, [below](#contact-shadows-contact). |
| Gunsight | `gunsight.ts` | A gunner's reticle, an overlay laid on the camera. |

The camera is a perspective camera, 65° up and down (50.5° behind the shoulder on foot,
[SOLDIER.md](SOLDIER.md#behind-the-shoulder)), near 0.25 m, far 2000 m, with reversed depth (the near plane
maps to 1, so distant geometry keeps its precision). `Scene.follow` orbits it behind a target by
yaw and pitch (over the right shoulder on foot, further back per vehicle); `aimFrom` is the gunner's
view along a barrel. Both clamp it above the terrain via `groundAt`, and both move the sun so the
shadow map stays centred on what the camera follows.

### Hurt buildings

A hurt building is redrawn whole from its own walls and roof each time it changes, in Rust
(`Hurt::fracture_packed` in `crates/worldmesh/src/buildings/fracture.rs`, through `hurtlook.ts`), in a
worker of its own (`look.worker.ts`, driven by `LookWorker` in `lookworker.ts`), which keeps each building's
`HurtBuilding`, is told only what is gone, and hands back the mesh packed in the renderer's layout. One
redraw of a building is out at a time and what changes meanwhile goes in the next, so a barrage never
queues work; a building is drawn whole by its tile until its first look is back
(`BuildingDamage.onShown`), so a hole shows a frame or two late, under the dust. The look worker also cuts
the sections that fall (`lookChunk`) and heaps the rubble (`rubbleSoup`). Holes, windows and their rooms,
glass that breaks pane by pane (`glass.ts`, `glazing.ts`), eaves, shards and debris are in
[DESTRUCTION.md](DESTRUCTION.md) and [BUILDINGS.md](BUILDINGS.md).

## Look: toy shading

The style is flat and bright, not physically based.

- **Lit materials.** Almost everything is a `Material` made through `litMaterial()` in `lit.ts`. The
  engine lights it as `colour/π × (sun × share(N·L·0.5 + 0.5) × shadow + hemisphere(N)) + emissive`,
  then fog. The share of the sun is smooth: `sunShare` (`common.wgsl.ts`) runs straight from 0.38 in
  deep shade to full light, and `groundShare`, for terrain and roads (`terrain: true`) and the ground's
  own shaders (`groundLight` in `groundlight.ts`), runs through eight levels (`TERRAIN_LEVELS`), low and
  flat in shade and steepest across the middle, so slopes read as hills. The foliage and rock shaders
  take `sunShare` too. Lamps are unlit (`lit: false`), so they stay bright.
- **Building surfaces.** Walls and roofs carry a pattern drawn in the shader (`MAT_WALLS`,
  `engine/src/materials/walls.wgsl.ts`), picked per building in `buildingSurfaces` (`buildingmesh.ts`) and
  passed as each vertex's custom x: boards, brick, render or stone on walls; tiles, slate, shingles, sheet
  or felt on roofs. Each is a repeating picture, a layer of one texture (`WALLS` in `render/grain.ts`), of how
  the surface tips, how light it is and where its mortar is, so boards, brick and tiles take the sun as
  relief, and their gaps are dark. The look worker makes them while the world loads
  (`crates/worldmesh/src/surfaces/walls.rs`); until then walls are plain. A picture is laid out in world space
  along each face, with no uvs, and evens out to its average tone far off, so nothing shimmers. The shader gives
  every board, brick and tile a shade of its own over it, so the repeat does not show, and sheet, tiles and
  paint a little shine (`LAYINGS`). Custom x's fraction is the building's
  plinth, metres, and y, z and w carry its seed, the foot of its walls and how far over that the roof's edge
  is, from which each building gets its own tint, plinth and age. The uv is how far the wall's two ends are,
  for a boarded house's corner boards (`WALL_TRIMS`) and the shade in inner corners.
  The pattern stays on a hurt building's standing walls (`lookFracture`), not on what moves. Window glass
  has `glow`: each vertex's custom x scales the material's `emissive`, so some panes are lit after dark.
  [BUILDINGS.md](BUILDINGS.md) has the styles.
- **Fixed palettes.** Building colours (falu red, ochre, white, render greys, dark wood), roof colours,
  cover colours (`cover.ts`) and player outfits (`character.ts`) are fixed lists, picked by index so they
  are stable between reloads.
- **Rim light and gloss** (`Material.rim`, `Material.gloss`; `FIGURE`, `PAINTED` and `MATTE` in
  `lit.ts`). What moves through the world (soldiers, vehicles, animals) has a rim light: a hard band
  of the sky's light round its outline, where the surface turns away from the eye (past 0.62 of
  edge-on), and of the sun's on the side toward it. It goes by the normal, so a far figure keeps it, and
  it lifts a green soldier off a green lawn. A vehicle's paint also has one hard-edged spot of sunlight
  (N·H to the 48th, cut at 0.5), none in shadow; camouflage paint (`MATTE`) barely any. Terrain,
  buildings and trees have neither. Both are a material's numbers (`emissive.w` and `params.z` of its
  record), so they cost nothing where they are 0; `parseModel` gives every model's materials the rim.
- **Glass** (`Material.glass`, `MAT_GLASS`; `GLASSY` in `lit.ts`): every vehicle's `glass` and the
  windows of buildings. A pane's own colour is lit at 0.3 of a surface's, so it tints what is seen
  through it rather than covering it, and over that it mirrors what is round it by a share that grows
  from 0.12 seen square on to 0.9 seen along it (`glassMirror`): the sky and its clouds, a far line of
  woods ragged along the horizon, and the ground under it, dark close by and paler into the haze. A
  tinted pane, as the Skua's gold canopy, mirrors in its own colour. The sun glints off it in one small,
  hard spot, whole however clear the pane. A cracked or holed part mirrors nothing, and a lit window's
  lamp shows under the mirror. The Quest draws glass alike (`glazed` in `shaders/frame.slang`).
- **Weathered vehicles** (`Material.weathering`, `MAT_WEATHERED`, `engine/src/materials/weathered.wgsl.ts`).
  The military kind with no baked surface (the CB 90) wears the field: paint
  chipped to primer and to steel in stretches along their outward edges, the steel rusting, grime and rust
  streaked down upright faces, dirt and shut-out light in inward creases, rust pooled where a crease looks
  up, and dust on what faces up. It needs no texture or uvs. `markCreases`
  (`render/creases.ts`) gives each part's triangles, in their custom attribute, the distance from each of
  their three edges, divided by how sharp the crease is (an edge on a flat face is put 100 m off), which
  is exact across the triangle. An edge the model shades smoothly across is no crease. Its w holds which
  edges are inward and the corner's height over the model's lowest point, which the streaks run down (a
  wheel's is its hub's, so they do not turn with it). A wheel has no creases at all: a crease along one of
  its coarse rings would fall on every other triangle beside it, a sawtooth.
  An edge where a face looks down counts as inward, so a part's seam on the hull gathers dirt instead of
  wearing bright. How worn a kind is is a `looks::weathering` row on its `KindLook`; `weatherOf` picks each
  vehicle's wear and seed from its id, and `weatherVehicle` gives it its own weathered materials. Bands
  thinner than a few pixels fade out as they recede, so nothing shimmers far off. The scars are drawn over it.
- **Baked surfaces** (`Material.surface`, `MAT_SURFACE`; `render/baked.ts`). A model can carry its fine shape
  and how it takes the light in two pictures beside its `.glb`, both of two channels and neither with any
  colour, so paint and scars go on as before: the normal's x and y, and how open to the sky each point
  is (ambient occlusion) with how rough it is. A kind with one is drawn clean: it is not weathered as well.
  The Bv 206, the Strf 90, the Pbv 302, the Strv 104, the Strv S, the Strv 122, the RG-32, the AMV, the HIMARS, the Huey, the Pe-2, the Camel, the army jeep and the Titan have them ([VEHICLES.md](VEHICLES.md#baked-surfaces)
  says how they are made).
  - *Openness* dims the hemisphere light and the sky's share of the rim, and by `SURFACE_SHUT` the sun a
    little too, so that it reads on a sunny day.
  - *Roughness* sets how wide and how bright the sun's spot is, and how much sky a smooth part mirrors seen
    along it. The spot fades out softly, as satin paint's does. It is the toy look's highlight, not a physical one.
  - *The relief* is drawn steeper than it is (`SURFACE_RELIEF`), as the sun's fall-off is soft.
  - *Its slot* is the one the ground's stones use, so a lit material reads no more textures than before.
  - *Camouflage* under it (the Strv 104's, the Strv S's, the Strv 122's and the Strf 90's) is the material's `map`, sampled at the geometry's custom x and y
    (`Material.mapCustom`, `MAT_MAP_CUSTOM`), as the uvs are the surface's.
  - *The files* are KTX2 (ETC1S). `loadSurface` has a worker unpack them (`basis.worker.ts`) to BC5, or to
    plain texels on a GPU without it (`readsBlocks`), every level of detail made beforehand (`LevelData`).
    Nothing waits for them: a vehicle is drawn plain until they are there. The transcoder,
    `basis.generated.wasm`, is Basis Universal's cut down to this one format (`tools/basis/`).
- **Tracks of linked shoes** (`render/tracks.ts`). Each side's track is a part of its own in the model
  (`track_L`, `track_R`, made by `track` in `tools/vehicles/common.py`). Its uv's u counts links round
  the loop, a whole number of them so the texture meets itself where the loop closes. Its v picks one of
  three bands of the texture: the links' ends on the sides, the inside with its guide horns, and the
  tread. `trackPixels` draws one link from the kind's `looks::tracks` row as a height field: the shoe,
  its grouser or rubber pads, the pins and the guide horns. The colour (steel worn bright on top, mud in
  the gaps) and a tangent-space normal map both come from that height field, made once per look.
  `TankModel` gives each side its own material and sets its `uvOffset` from how far that side has rolled,
  so the ground run stays put under a moving tank and turning on the spot runs the two sides apart. The
  engine finds the normal map's frame per pixel from how the uv runs over the face (`tangentNormals`, a
  cotangent frame), so the models need no tangents. Tracks are left out of the creases' weathering.
- **A tracked vehicle's wheels** are made by `tracked_wheels` in `tools/vehicles/common.py`, turned on a
  lathe (`Part.lathe`) and shaded round: road wheels with a tyre on a dished wheel, a spoked idler, and a
  sprocket with a ring of teeth. The builder fits the sprocket's size to the track (`fit_sprocket`) so
  that a whole number of links lie round it, one to a tooth, and stands each tooth in the middle of a
  link. The track goes round the sprocket and the idler on its own thickness, so they turn at another
  rate than the road wheels: each carries that rate as `gearing` in its node's extras, which
  `parseGlb` puts in the node's `userData` and `TankModel` turns it by, and the teeth stay between the
  same links as the tank drives and turns. A side's road wheels are one mesh in the file, and so are the
  two idlers. From further than `looks::tracks::FAR_WHEELS` (40 m) they are drawn as the model's
  `wheel_far` instead (`far_wheels`, `TankModel.setDistance`): every wheel of both sides as a plain
  twelve-sided disc in one mesh that does not turn, about a sixth of their triangles in one draw.
- **Sky shut out at a wall's foot.** The ground is darkened along the foot of every house, by
  `FOOT_SHADE` (0.45) at the wall, fading out over `FOOT_SHADE_REACH` (2.8 m), painted into the cover
  texture (`paintOcclusion` in `terrainmesh.ts`) house by house, so a narrow gap between two houses is
  darker than either side of one. Lone trees darken the ground under their crowns (`TREE_SHADE`, 0.2).
  The wall darkens toward its foot too (`WALL_FOOT_SHADE`, 0.3, over 1.6 m, in `wallsLook`), under its eaves
  (`WALL_EAVE_SHADE`, 0.38, over 1.1 m) and into an inner corner (`WALL_INNER_SHADE`, 0.3, over 1.3 m). It is what
  ambient occlusion would give, at no cost to the frame. A house blown away leaves the darkened ground.
- **Baked terrain tone.** `shade.ts` works out a brightness multiplier for the terrain: hillshade from a
  lower light than the sun, darker on steep ground and in hollows, brighter on rises. It is kept in the
  alpha of the tile's relief map (`reliefPixels`) and multiplied over the ground's colour in the shader
  (`normalMapTone`), so hills read as hills when the sun is high. The hollows look into the
  neighbouring tiles; when a neighbour arrives the texels along the seam are worked out again
  (`restitchTerrain`).
- **Painted ground cover.** `paintCover` (`terrainmesh.ts`) rasterises each tile's land-cover polygons
  into a per-tile texture at 4 texels a metre, in the colour of that ground and varied by painted
  layers ([GROUND-COVER.md](GROUND-COVER.md)). A tile's fine relief is an object-space normal map
  (`reliefPixels`), lighting only.
- **Water** (`water.ts`) is translucent geometry at the water level, carved into the ground by the
  importer, with a per-vertex depth, so the shoreline is where depth crosses zero; streams are ribbons. One
  WGSL `ShaderMaterial` tints shallow to deep, ruffles it with a chop, mirrors the sky's panorama and the
  scene, draws foam where it is shallow and fades out at the edge, reading no depth texture. The waves'
  clock is the server's tick. [WATER.md](WATER.md) has it.
- **Roads** are draped ribbons that follow the ground every metre (every 4 m past 150 m, `RIBBON_STEPS`),
  a casing and a fill, mitred at bends, sitting over the terrain by a depth bias per layer. Paved roads are
  asphalt (`MAT_ASPHALT`, `asphalt.wgsl.ts`), mottled and patched in world space, so it runs on across tile
  borders; their casing is a gravel shoulder in the worn paths' look (`MAT_WORN`). Worn paths, shoulders and
  asphalt sample the tile's cover map (`MAT_GROUND`) to fade into the ground beside them, and where roads
  overlap an edge inside another road is drawn as its middle (`Reach`). In winter roads are ploughed snow.
  [GROUND-COVER.md](GROUND-COVER.md) has the roads.
- **Materials are shared** where they can be (per colour for buildings and terrain). Materials cost no
  shader compile (only the render state picks a pipeline), but sharing keeps the table small; only a
  tile's own cover texture and instance buffers are per tile and are freed with it (`disposeTile`).

## Trees

Trees are instanced: one `InstancedMesh` per archetype per tile (at most ten draw calls a tile), built
from merged unit-space parts with vertex colours and smoothed normals, so the faces read as bold shapes.
Each tree is culled on its own, drawn as its solid near the camera and as an impostor from 80 m
(`TREE_LEVELS_FROM`; the quality's `treeDetail` scales it, 0.7 at medium and 0.5 at low). Trees take no
shadow. A felled tree is a mesh of its own with a material that never fades; its instance is scaled to
nothing in place.

### Crowns

- **Leafy crowns** (`leafyCrown`, the deciduous kinds, `LEAFY`): 7 to 16 clumps round the
  crown's middle, laid out by a `CrownStyle`: a **birch**'s is 16 smaller clumps, so its white branches
  show, with twigs hanging and a bowed trunk (`BIRCH_BOW`); a **bush** is one mound with no trunk. A point's normal is mostly its clump's (`CLUMP_SHADING`) and its colour
  darkens toward the middle and underside, so a clump reads as a soft ball. Every one of these kinds wears leaf cards
  where its clumps would be.
- **Leaf cards** (a `CrownStyle` with `cards`; `looks::trees::LEAF_SPRAY`): the whole crown is
  flat cards cut to the outlines of leaves, with no core and no solid clumps, so between them are the
  branches and the sky. About fourteen lie round where each clump would be as shingles do, lifted off
  it with their tips drooping, and under a birch's four more hang. A columnar tree's tall crown has
  `more` such clumps besides, of cards alone. A card is seen from both sides and lit by that
  clump's round normals, so the cards shade as one soft ball. It shows one of three sprays of leaves,
  each a twig with leaves down its sides, from a picture drawn in code once (`leafspray.ts`): the
  colour is what the crown's own is multiplied by, averaging 1 over the leaves, and the alpha is a
  distance to the nearest outline, as an impostor's is. The foliage shader counts a pixel's samples
  out by it in the depth pre-pass (a vertex marked `LEAF_CARD` in `custom.w`), so the colour pass
  shades only what is in front. A card seen along its edge is left out, since its leaves would be
  streaks, and one far off is cut at the outline of the smaller picture read there, drawn out a little
  with each smaller copy so that needles thinner than a pixel still cover. In the impostor's pictures a leaf is smaller than a pixel, so a card
  is drawn there as the rough shape of its spray (`sprayCut`, the `CutOut` `bakeImpostor` takes).
  The shadow is the coarse shape's, as every tree's is.
- **Pine** (`pineShape`, `looks::trees::PINE`): a Scots pine as it grows in a forest. The trunk is bare
  for half its height, wanders a little among the limbs and thins to end inside the topmost tuft. Ten
  crooked limbs leave it at the golden angle, level low down and climbing higher up, each bent once, with
  a flattened tuft of cards at its end, the lower ones with another half way along; a few dead stubs stand under
  them. Nothing fills the crown between the tufts. A card shows a bough of needles (`PINE_SPRAY`): brushes
  of long needles on a forked twig. Cards rise from a tuft's middle at every angle and are rolled about
  their length, so a tuft is seen both from under it and from the side, and are lit as a dome. Pines are
  most of a forest, so the tree has only about a hundred cards. The two crowns `TREES` lists for it are
  only what its shadow is cast from.
- **Spruce** (`spruceShape`, `looks::trees::SPRUCE`): whorls of boughs up a trunk that thins to near the
  top, its bark dark in their shade. The whorls stand closer toward the top, where the boughs are short,
  so that they cover it. A bough (`spruceBoughs`, `SPRUCE_SPRAY`) is a strip folded along its limb as a
  tent is and rolled a little, so a side of it is seen from wherever the eye is, and bent once: it sags out
  from the trunk and its tip turns up. That makes it four leaf cards, each showing a part of its spray.
  The limbs hang in the lowest whorl and climb toward the top, where a leader of two crossed boughs stands
  on end, so the tree ends in a point. There are two sprays, each a limb with twigs hanging from both its
  sides, every twig a cord of short needles: a full one, and an old one for the lowest whorl, sparser and
  bare by the trunk. A limb's normal faces up and the hanging edges' a little down, which parts the boughs
  in the light and in winter lays the snow along the limbs.
  The Quest draws the same trees, their cards cut to the sprays' outlines in triangles
  ([QUEST.md](QUEST.md)).

Trees have their own shader (`FOLIAGE_WGSL` in `trees.ts`): lit by `sunShare` and the hemisphere, and
on leaves (told by their colour) more contrast between light and shade, a cool shadow side and a warm
lit one, and the sun glowing through a crown's edges from behind. A 4×4 ordered dither removes pixels
within 2.5 m of the eye (`NEAR_FADE`), so standing in a crown you still see what you aim at.

### Wind

Trees sway (`sway` in the foliage's vertex code) along the wind that carries the smoke and leans the grass
(`setTreeWind`, from `game.ts` each frame; solo, its average heading `WIND_HEADING`): downwind, stiff at the
foot, the top leaning about `TREE_SWAY` (0.014) of the height in a middling gust, with gusts rolling across
the trees and each tree's own swing; leaves shiver up to `LEAF_SHIVER` (3 cm). An impostor's card sways the
same, so the fade holds. Felled trees and shadows do not sway: the shadow pass runs no vertex code.

### Bark

The foliage shader draws bark on a near solid's trunk and branches, marked in `custom.w`
(`BARK_PINE`, `BARK_BIRCH`) by `treeGeometries`. They are `barkTube`s whose `uv.x` runs round the
tube, and up them the pattern follows height in the tree's own frame, so it stays on a bent or felled
trunk.

Each bark is one or two layers of the same small noise (`barkNoise`), worked out in every pixel with no
texture read. It is colour alone and multiplies the trunk's own: the light falls on a smooth trunk. It
is laid in metres: `uv.y` carries the tube's radius at its foot, which the vertex stage makes a girth
(`extra[2].x`) with a number of the tree's own (`extra[2].y`) that picks its noise. The noise's cells are
rounded to a whole number round the girth, so it closes with no seam, and up the trunk it repeats every
2.4 m (`BARK_REPEAT`). Past a few centimetres a pixel (their `fade`) the pattern is gone; a birch's
marks, larger than a pine's furrows are wide, last further off.

- **Pine bark** (`pineBark`, `looks::trees::PINE_BARK`) is on every brown trunk, spruce and broadleaf
  too: uneven plates with long dark furrows between them. Its mean is the trunk's own colour
  (`TRUNK_BARK`), which a far trunk and its impostor show. A pine's trunk turns copper between a third
  and a half of the way up, and its limbs are copper (`PINE.copper`): that is in the vertices' colours.
- **A birch's bark** (`birchBark`, `looks::trees::BIRCH_BARK`) is white paper with a few dark lines across
  it (`cut` says how few), and at the foot black fissured bark that reaches up in tongues to between
  0.2 and 1.2 m (`foot`). Far off it is plain white over a dark foot.

### Impostors

An impostor is one quad showing pictures of the solid (`impostors.ts`). When the first tile with trees
arrives, each kind's full mesh is drawn on the CPU (in a worker, `render/treebake.ts`) from 64 directions
over the upper half of the sky (a hemi-octahedral grid of 8 × 8, its edge the horizon), 64 pixels a
picture, into one atlas of all nine kinds (1536² colour and coverage, and 1536² normal and depth).
The bake takes how fine to draw as an `ImpostorSheet`; the browser's is `IMPOSTOR_SHEET`, and the
Quest's files are baked on a finer one ([QUEST.md](QUEST.md#the-engine)).

- **A picture frames the upright cylinder that holds the tree** (`frameExtent`), not its bounding sphere.
- **Coverage is a signed distance to the true outline** (the mesh's edges between faces toward and away
  from the viewer), so the edge stays put however near the picture is drawn. The bake bins each picture's
  facing triangles under the pixels they touch.
- **The rings of views crowd the horizon** (about 0°, 6°, 30° and 73° up): trees are seen from the ground.

The foliage shader's `displace` opens the quad to face the camera, fitted to the same cylinder, and
finds where the direction to the camera falls on the grid of pictures. The fragment shader takes the
three pictures round it, meets each where the pixel's line of sight crosses its plane, blends them, and
lights the result with the same light and winter snow as the solid. The coverage says how many of the
pixel's four samples are drawn (`ShaderMaterial.coverage`), so an impostor's edge is anti-aliased as a
solid's is. The impostors' tests use the spruce's plain cones (`plainShape`), whose outline is simple.

**The change is a cross-fade** over the 20 m before it (`TREE_FADE`, the engine's `DetailLevel.fade`): the
impostor takes a share of each pixel's samples that grows with distance and the solid the rest; with one
sample a pixel (quality low) the dither gives each pixel to one or the other.

The shadow pass does not run the vertex shader, so an impostor casts its shadow from a solid
(`DetailLevel.shadow`): a few-sided one (a 20-triangle crown) out to 160 m and a crude one (a
12-triangle hexagonal bipyramid and a 6-sided cone) past it. The far shadows' height map takes every
tree at the crude shape. It is the engine's `InstancedMesh.levels`; rocks have it too.

## Rocks and stones

- **Rocks** (`rocks.ts`) are a few shapes a kind, carved from an icosphere by flat cuts, one
  `InstancedMesh` a shape per tile, each turned, tipped, sunk and stretched by its position. The instance
  colour carries the stone's tint and, in alpha, its moss (how much forest stands near). `ROCK_WGSL` adds
  world-space mottling, lichen, moss and snow, and rocks take the sun's shadow. Past 60 and 150 m they are
  carved from coarser spheres with the same cuts; the shadow is drawn from the middle level.
- **Stony ground** (`Tile::stones`): the terrain's shader (`stones.wgsl.ts`, `MAT_STONES`) lays a Voronoi
  of cobbles or blocks over the ground, and within 16 m `Stones` (`render/stones.ts`) stands a low-poly
  rock on each painted stone from the same hash, flattened from 7 m onto its picture so it swells out of it
  unseen, while the shader fades the painted stones under them.
- **The shore** (`shore.ts`): the water's level within 12 m of each 2 m cell, carried in the stones
  texture, so the shader darkens and wets the ground within about 0.3 m of the water; a boulder's instance
  alpha packs the level beside its moss (`packRockAlpha`).

## Effects

Short-lived things are not meshes. They are records on the GPU, drawn by the engine's effects pass
after the solid scene, with the scene's depth bound read-only so they can be soft where they meet it.
What the game spawns with them (blasts, gunfire, smoke screens) is in [EFFECTS.md](EFFECTS.md).

- **`Effects`** (`effects.ts`) is every muzzle flash, tracer, spark and puff of a shot. Whatever is round
  in the air goes to the particle pools in `game.ts`: light to `glow` (`shape: 'glare'`, which has no
  edge; `shape: 'spark'` for a hot grain), fire and smoke to `smoke` (`shape: 'puff'`), a blast and a big
  gun's billows to `blast`, halos to `halo`, blood to `blood`.
- **`MuzzleFlashes`** (the engine's, `engine/src/fx/muzzle.ts`) is guns' flashes: cards of a book of
  flames the GPU bakes once, crossed by the way the eye looks along the bore, and a glow round each laid
  on the screen with no depth test, in place of bloom ([EFFECTS.md](EFFECTS.md#the-flash)). A frame's
  flashes are written afresh, a few dozen 64-byte records, and drawn in two calls; a flash's life counts
  from the first frame that draws it.
- **Sparks** (`shape: 'spark'`) are lines of light at least 2 pixels across, fainter by as much as they
  are thinner, their streak the blur of a sixtieth of a second's flight across the view (no longer than
  they have been flying), so they read as sparks at any range and do not break into dashes.
- **`Particles`** (`particles.ts`, over the engine's `ParticleSystem`). A particle can change colour
  (`colorEnd`), spin, stretch along its velocity (`stretch`), be multiplied past 1 (`glow`), be `emissive`
  (fire: not shaded by the sun or dimmed by night), have a billowy edge (`shape: 'puff'`), play a book of
  frames of fire or smoke whose top points along an `axis` (`shape: 'book'`), churn
  (`turbulence`), ride the game's wind (`wind`, from `Particles.blowing`) and `hold` its opacity
  ([EFFECTS.md](EFFECTS.md#smoke-in-the-air)). The CPU writes a 160-byte emit command per `spawn`; compute
  passes expand it into the pool and integrate every live particle (drag, gravity, bounce on a 2 m ground
  grid round the camera, size, fade), and each blend class draws with one indirect call whose count the GPU
  wrote. A full pool drops new particles. `alive` is a tally kept on the CPU, with no read-back. The smoke,
  blast and smoke-screen pools draw slot by slot (`ParticleSystem.stableOrder`), since the GPU's live list
  changes order every frame and overlapping puffs then shimmer.
- **`FlashEffects`** (the engine's, `engine/src/fx/analytic.ts`) is tracers, a laser's beam, flares and
  rings on the ground. Each is one 80-byte record written when it is spawned, a formula of its age that
  the vertex shader evaluates, so nothing is touched per frame. A streak is a camera-facing strip, `soft`
  ones falling away to nothing at their edges and rounded off at their ends; `bright` pieces ignore fog. A ring (`ring: true`) is laid
  on whatever the scene's depth shows near its height ([EFFECTS.md](EFFECTS.md#the-rest-of-a-blast)).
- **`ProjectileTrails`** (`trails.ts`, over the engine's `Ribbons`): camera-facing ribbons behind rockets,
  shells, bombs and bullets, a `RibbonStyle` per kind from `looks::tracers` (`TRACERS` in `looks.ts`). The
  CPU lays a point down every half metre or so and `prepare` writes the frame's segments as one storage
  buffer drawn instanced. A trail whose owner is gone is kept and fades.
- **Shells are sized by the view** (`Rockets.view`, `rockets.ts`): a shell, mortar bomb or cannon round is
  drawn at its real size but never shorter on screen than its `SlugSize.pixels`, and no bigger than a slug
  that can be followed a kilometre off; the sizing uses the field of view, so a scope draws a far shell
  smaller. Its hot streak follows the same rule in the ribbon's vertex shader (`trueWidth`, `minPixels`), as
  a round's tracer does. A ribbon with a `nearFade` fades out nearer the eye than that, so a shooter's own
  tracer is not a bar beside their gun.
- **Lights:** `scene.lights` takes short-lived point lights (a blast flashes one), [below](#point-and-spot-lights).
- **Skidmarks** are an ordinary `Geometry` and WGSL `ShaderMaterial` with a ring of quads; a new quad is
  written with `needsUpdateRange` and fades by `now − birth` in the fragment shader.

### Smoke at half resolution

An effect with `halfResolution = true` (the smoke, blast, halo and smoke-screen pools) draws into a
half-width, half-height target, cleared to nothing, holding premultiplied colour and coverage, which is
blended over the image at the start of the effects pass. Smoke is big, soft overdraw whose cost goes
with the pixels it covers, so this quarters it. Small hard particles (sparks, gravel) are in the
full-resolution additive pool and stay sharp.

- **What the scene hides is never started.** Smoke costs by the pixels it starts, not by what they work
  out ([PERFORMANCE.md](PERFORMANCE.md#smoke-costs-by-the-pixels-it-starts)), so the pass has a depth of its
  own: the scene's at half size, each pixel the nearest of its four, which is exactly where the soft
  fade reaches nothing. The pass's first draw fills it (`HalfResolution.nearest`); it is cleared when
  the pass begins and discarded when it ends, so a tiled GPU never loads or stores it. A puff is tested
  where its billboard stands; a book, whose surface swells toward the eye, and a glare are tested nearer.
- **Only where the smoke is.** Each half-resolution pool has the GPU work out the screen rectangle its
  live particles can touch (`bound` in the simulation, four atomics), and `Effect.bounds` copies it into
  `HalfResolution.bounds` with no read-back. The depth fill and the blend over the image cover that
  rectangle and no more. An effect that cannot say makes it the whole screen.

Tone mapping applies to the whole HDR image, effects included, so a tracer's or the gunsight's colour
is rolled off a little by the soft palette's Neutral tone map: a pure yellow comes out about 12% dimmer.

## Glow

There is no bloom pass. Each flash, fire and lamp brings its own glow, so a frame with nothing burning
pays nothing (bloom cost about a tenth of a 3 ms frame, every frame).

- **Halos** (`halo` in `render/particles.ts`). Every flash (`Effects.flash`) spawns a second `glare`
  particle round it in the `halo` pool: `HALO.spread` (4) times as wide but reaching no more than
  `HALO.reach` (3.5 m) past the light, `HALO.strength` (0.16) as bright, in the light's colour, lasting
  `HALO.linger` (1.6) times as long, so a flash dies away rather than blinks (`looks::effects::HALO`, which
  the Quest reads too). The pool is additive and at half resolution: a halo has no detail.
- **A white-hot heart has none.** Most flashes are a small white heart inside a wider flash of the fire's
  colour; only the coloured one has a halo (`heart` in `Effects.flash`), so a gun's glow is orange. A flash
  that is white alone (a spark off steel) keeps a white halo.
- **Fire and lamps.** A blast has a halo round its fireball while it burns (`explosion.ts`). A wreck's fire,
  a burning flare and the lamps under a fuel station's canopy or a dealer's carport and along an airfield's
  strips (`render/airfields.ts`) spawn a halo every frame that lives two frames (`lampHalo`), so they are as bright at any frame rate; lamps within
  `LAMP_HALO_RANGE` (160 m), by night.
- **Sheaths** (`sheath` in `render/trails.ts`). Each hot ribbon behind a rocket, shell or flare (`Ribbon::sheath`; a round's thin tracer has none) has a
  second, `soft` ribbon `SHEATH.width` (5) times as wide and `SHEATH.glow` (0.12) as bright
  (`looks::tracers::SHEATH_WIDTH` and `SHEATH_GLOW`, the Quest's streaks' too), in the colour the streak
  cools to; it is narrowed and faded near the eye as its streak is. `Effects.tracer`, the streak of a hitscan
  gun with a single round, has a soft streak round an HDR core the same way; every gun firing one round
  today fires a round that flies.
- **A glare is light, not a body** (`engine/src/fx/particles.wgsl.ts`). A soft particle fades where it
  nears the surface behind it, which would wipe out the halo of a round striking a wall, so a `glare`
  shows whole on the surface it is cast from and is hidden only by what stands `GLARE_REACH` (0.5 m) in
  front of it. It is drawn down to a far lower opacity than other particles (`GLARE_FLOOR`), or the eye's
  adaptation at night shows where a halo is cut off as a ring.
- **White-hot.** A colour far past white is light, not paint. The output pass (`whiteHot` in
  `engine/src/passes/output.wgsl.ts`) blends a pixel toward its brightest channel as that channel climbs
  from `HOT_START` (2) to `HOT_FULL` (10), after the exposure and before grading, by `Scene.whiteHot`
  (1). The heart of a flash burns white and its rim keeps its colour, in both palettes. The sky is capped
  well below 2 (`softCap`), so it is untouched.

Not done: a depth test at a halo's centre in place of every pixel's (a light's halo behind a thin wall
shows up to half a metre in front of it), and heat shimmer, which needs a copy of the scene's colour.

## Light

One hemisphere light (sky colour above, ground bounce below) and one shadow-casting sun, 120 m from its
target, plus up to 256 point and spot lights. Behind the world is a physical sky with a sun, moon, stars
and clouds, which also colours the fog and the low mist ([ATMOSPHERE.md](ATMOSPHERE.md)).

### Point and spot lights

`scene.lights` (`PointLights`, up to 256 alive) holds point lights and, given a `direction`, `angle` and
`penumbra`, spot lights such as headlights. `flash` a light at an event or `hold` it every frame to keep
it on. They light without shadows, with a wrapped falloff (`pointLight` in `materials/lights.wgsl.ts`),
and every shader that knows a world position can add them: the standard one, and grass, water, trees and
skid marks through `GROUND_LIGHT_WGSL`.

Each frame the renderer bins them into a grid over the ground (`LightGrid`, `scene/lightgrid.ts`): 64 by
64 cells of 8 m, centred on the camera and snapped to whole cells. Lights whose sphere is outside the
view (or the reflection's) are left out, the rest go strongest first, and each cell lists up to 32 that
reach it. A fragment looks up its cell by world x and z and walks only that list. Height is left to each
light's radius test, so one grid serves the main view and the reflection alike. The grid goes up as two
storage buffers (`gpu/lights.ts`); with no light listed nothing is uploaded and the shaders skip it.
`renderer.showLightGrid` tints lit surfaces by their cell's count, and `stats.lights` and
`stats.lightEntries` say what the frame listed. The `lights` engine example stresses it.

Headlights are spot lights held by the `Headlights` presenter (`entities/presenters/headlights.ts`) for each
vehicle whose lamps are on (L, `FLAG_LAMP`), from where its model says (`CarModel.headlight`,
`HeliModel.searchlight`): full strength after dusk (`nightAt` in `render/daynight.ts`) and 15% of it by day,
out when the lamps are smashed (`LIGHTS_BREAK`) or the vehicle is wrecked ([VEHICLES.md](VEHICLES.md)).

### Day and night

The day lasts an hour and starts in the morning (`DAY_SECONDS` and `DAY_START_PHASE` in
`crates/shared/src/consts.rs`) unless the world's scenario says otherwise (`shared::day::Day`, which
`welcome` carries), counted from the server's tick, so every player sees the same time. `skyAt(phase, palette)` gives the light
for a phase of the day (0 midnight, 0.25 sunrise, 0.5 noon, 0.75 sunset) and `Scene.setTimeOfDay`
applies it to the sun, hemisphere, sky, fog and water. `Game` calls it every frame once the clock has
synced; the editor never does, so it stays at noon.

- The sun rises, arcs and peaks at 35°. At noon the light is the palette's exactly.
- By night the same light becomes a dim blue moon opposite the sun, held at least 25° up so it never
  shines from under the ground and shadows keep working.
- The sunlight reddens near the horizon and both lights blend to night blues after sunset
  ([ATMOSPHERE.md](ATMOSPHERE.md#the-light-it-gives)).
- `?time=0.27` in the address pins the time of day. In SOLO use `__game.scene.setTimeOfDay(phase)`.
- Custom shaders drawn on or over the terrain (grass, water, skid marks) light themselves with
  `GROUND_LIGHT_WGSL` (`render/groundlight.ts`): the sun by `groundShare`, the hemisphere and point lights.
  Grass also takes the sun's shadow (`ShaderMaterial({ shadows: true })`, one tap). Unlit particles and
  smoke are tinted as they are born by `Sky.tint` (`Scene.groundLight`): the light on flat ground against
  noon's, white at noon and dark blue at midnight.

### The sun's shadow map

The near shadow map is a square orthographic frustum, about 100 m a side, centred on the camera's
target and lowered towards the ground under it by up to 30 m (`sunOver`, `SHADOW_DROP_MAX`), so the
ground under an aircraft is still in the map while the aircraft's own shadow stays in its sharp middle.
It is 2048² on high and medium (`shadowNear`), `depth16unorm`. It is kept still: its centre is snapped to
whole texels in the light's view, so edges do not crawl as the target moves. It can also be drawn from a
direction that follows the sun in steps (`SunShadow.step`); the game uses 0, following the sun every
frame, since at 0.001 rad the shadows moved in visible ticks.

The lookup is moved along the surface normal to avoid acne and filtered with Castaño's PCF: bilinear
compare taps weighted into a smooth tent with no holes, 4 taps over 3×3 texels for a blur radius up to
2 (classic light) and 9 over 5×5 past it (soft light). One-tap materials (`sunShadowTap`) take one
bilinear tap. Transparent meshes cast no shadow; meshes outside the map's frustum are skipped.

Its shadow gives way over the outer 40% of its square and depth range (`SHADOW_FADE_FROM`, about 30 to
50 m across the sun), crossfaded into the far shadows. Its edge softens away from the player: sharp over
the inner 15% of the square, then widening to 6.25 texels (about 30 cm) where that band begins
(`SHARP_UNTIL`, `SOFTEST_TEXELS`), so the near shadows are nearly as soft as the far ones where they meet.
The 5×5 filter is spread to that width and no further: its taps spread more than a quarter further apart
leave gaps that show as stripes.

## Far shadows

Past the near map, the sun's shadow is carried on by a height-field form of distance-field shadows: a
top-down map of how high the things that hold still stand, and from it, for each point of the ground,
how high something there must stand to see the sun. It is the `far` look option (`Look.far`,
`SunShadow.far`).

A true distance-field shadow (3D fields marched from every pixel) is the wrong trade where pixels and
memory traffic are the cost, but far off the world is a height field. From a height field `H` and the sun,
one number a texel answers the shadow question for any height:

```
lit(x) = max over t > 0 of  H(x + t·toward the sun) − t·climb
```

where `climb` is how far the line to the sun rises per metre along the ground. A point at height `y` is lit
when `y > lit(x)`, and the `t` where the maximum was found, how far off what hides it stands, softens the
edge as a penumbra widens with distance from what casts it.

| | |
|---|---|
| Square side | 1024 m (`SHADOW_FAR` in `scene.ts`, the engine's `farSpan`), round the camera |
| Height map (high / medium / low) | 1024² / 1024² / 512² `depth32float` (`shadowFar`, `farMapSize`) |
| Casters | what has held still since the map was last drawn, trees at their crudest shadow, nothing under 1.5 m |
| Height map drawn | every 60 frames (`farEvery`), or when the camera has gone an eighth of the square |
| Horizon worked out | when the height map is drawn, or the sun has turned 0.002 rad (`HORIZON_STEP`) |
| Looked up | past the near map's square only, four texels |
| GPU memory | 12 MB at 1024² (4 MB height map, 8 MB horizon) |

### How far shadows are made

In `engine/src/passes/horizon.ts` and `renderer.ts`:

1. **The height map.** The casters round the camera are drawn into a `depth32float` map from straight above
   (`vsHeight` in `materials/shadow.wgsl.ts`, with the shadow pass's coarsest shapes and its 1.5 m floor
   on a lone mesh's size), depth 0 at 1500 m over the camera and 1 at 1500 m under it, snapped to whole
   texels.
2. **Only what holds still.** A mesh whose world matrix (or, instanced, whose instances) changed since the
   map was last drawn with it in reach is left out (`holdsStill`, from the node's `worldVersion` and the
   mesh's `version`): a car driving off leaves no shadow standing where it was, and casts again once
   parked. A mesh met for the first time counts as still, so a new tile casts at once.
3. **The horizon.** A full-screen pass over the map (`HorizonPass`) marches from each texel toward the sun,
   a texel at first and 6% more of the distance with each step, out to 400 m of relief over the sun's
   climb or the map's side, and writes `lit` and the distance to what set it into an `rg32float` map. A
   half float's metre steps at heights over 1000 m would show, so it is read with four loads rather than
   one filtered tap. The stepped sun direction keeps edges from creeping every frame.

### How far shadows are read

`horizonShadow` (`materials/sunshadow.wgsl.ts`) takes the four texels round the point (pushed off the
surface along its normal by a texel and a half), compares the point's height with each texel's `lit`
over a soft edge of 0.4 m plus 1.5 cm a metre of distance to what casts, and blends the four. It fades to
light over the outer 15% of the square. Inside the near square it is not looked at: the near map is
sharper there, and every pixel paying for the lookup cost more than the whole of far shadows does.

Across the band where the two meet (the outer 40% of the near square), the near map's shadow is
crossfaded with the horizon's, which counts every caster there, so a blend cannot darken twice what both
hold; with the near map's edge already softened, a tree's sharp shadow hands over to the horizon's blob
with no lighter gap between them.

Far shadows cost about 0.01 ms a frame, and 0.3 to 0.4 ms on the frame their maps are made, once a
second at most. The Quest's engine has the same far shadows, made on the CPU and a thread of its own
([QUEST.md](QUEST.md#far-shadows)).

### What far shadows cannot do

They know only the tops of things. The road under a bridge sees the bridge as standing on it, a wall
under eaves is not shaded by them, and thin things (wires, fences, small lone meshes) cast nothing. All
of it is 45 m or more from the player and under the fog at 400 to 600 m.

## Soft-lighting options

The look options are in `render/look.ts` (`Look`, listed for the settings by `LOOK_OPTIONS`): soft light,
contact shadows, far shadows, sun rays, the water's reflection, grass, scorch marks, adaptive resolution
and the network numbers. The settings (`Settings.vue`) and the panel in `App.vue` show them; `Game.setLook` applies them and `saveLook` keeps them in `localStorage` (`ragnarok.look`). The
defaults are in `defaultLook`: far shadows, sun rays and the reflection start off on coarse-pointer
(touch) devices.

None of the options touches the simulation, so they can change at any time without affecting
prediction or the server.

### Soft light (`soft`)

Swaps the `Palette` (`CLASSIC` and `SOFT` in `look.ts`), applied by `Scene.setLook`:

| | Classic | Soft |
|---|---|---|
| Sky and fog | `#9fd3f0` | `#b3dcf4` |
| Hemisphere sky and ground | `#dff3ff` / `#6b8f4e` | `#eaf4ff` / `#9bb871` |
| Hemisphere intensity | 1.0 | 1.25 |
| Sun colour and intensity | white, 2.4 | warm `#fff0d6`, 2.0 |
| Tone mapping | none | Neutral |
| Shadow blur radius | 1 | 4 |

A weaker sun and a stronger, warmer fill keep colour on shaded faces instead of greying them, and a tone
map that rolls off highlights without shifting hues (Khronos Neutral, which keeps authored toy colours
where ACES would not). A winter world takes `wintry(palette)`: a paler sky, light thrown back up off the
snow and a weaker sun.

### Contact shadows (`contact`)

`ContactShadows` (`contact.ts`) is one `InstancedMesh` of up to 128 flat quads with a soft radial
falloff, transparent, unlit and without depth writes. Each frame `Game` calls `begin()`, adds one blob per
live character and vehicle, then `end()`. A blob is placed on the terrain lifted 4 cm (plus a depth bias),
tilted to the slope from four height samples, sized from the vehicle's chassis (`halfExtentsOf`) or
0.6 m for a character, turned to the vehicle's yaw, and shrunk with height above the ground, gone by
24 m. It only knows the terrain, so someone on a roof gets their blob on the ground beneath, hidden. The
shadow map is too coarse to ground small objects; the blob darkens the spot right under them.

### Far shadows (`far`) and sun rays (`rays`)

[Far shadows](#far-shadows) above; the shafts, lens flare and lamp beams are in
[ATMOSPHERE.md](ATMOSPHERE.md#light-shafts-glare-the-eye-and-the-grade).

## The scope

`Renderer.scopeView` is a second view of the scene, drawn while it is set: what the lens of a gun's
scope shows ([PEOPLE.md](PEOPLE.md#scopes)). It is modelled on the water's reflection.

- **One view, 768 pixels square** (`SCOPE_SIZE`), multisampled and resolved in its pass into
  `Renderer.scopePicture`, which the lens's material samples. The pass runs between the reflection and
  the main pass, with its own frame block and scene group, and is left out whole while no view is set.
- **Its own draw lists.** `consider` tests each `'world'` mesh against the scope's frustum too
  (`Mesh.inScope` leaves one out: the lens, and the body and gun of the one looking through). Level of
  detail is the screen's for that mesh, since materials fade between levels by distance from the
  screen's camera. The scope's frustum also counts for which lights are kept.
- **The sky** is drawn with a second draw block (`SkyPass.setView`, `draw(…, view)`).
- **Effects** that draw at full resolution (tracers, flashes, sparks) are drawn again over the
  resolved picture against the scope's depth, with `EffectContext.view` 1; an effect keeps what it
  binds to a view's depth for each view (`ViewGroups`). Half-resolution smoke, beams, shafts and the
  flare are not in the picture.

The pass costs by its triangles more than its pixels: time it with `gpu-bench.mjs --extra` setting
`scopeView`.

## The gunsight

`GunSightView` (`gunsight.ts`) is a tank gunner's reticle: a crosshair along the barrel with a ladder of
range marks. Its parts are meshes with `overlay = true`: the engine draws them after the effects pass,
ignoring depth, so smoke or a wall in front never hides them. They are laid out in view space under one
group that `follow(camera)` puts on the camera each frame (`Scene.render` does it). The ladder's bars
are pooled, so a frame makes no new meshes.

## Level of detail and draw calls

- **Draw calls** are kept down by instancing (trees, blobs, characters of one model), by building each
  tile's buildings as one mesh with a colour per vertex, and by `parseModel(..., { merge: true })` for
  vehicles: a node's lit, opaque pieces are joined into one vertex-coloured mesh, and parts with identical
  geometry (a tank's fourteen wheels) share one copy so they instance across every vehicle of the type.
  `paint`, glass and lamps stay separate, and so do a car's tail lights (`red`) and windows, which
  `carwear.ts` swaps for broken ones; the nodes stay, so the parts the game moves by name still move.
- **Fewer triangles far off.** Pixels set the frame on Apple's GPUs, but not on every GPU the game is
  played on, so what the fog half hides past 150 m is drawn from less:
  - Each building is drawn at the level its own distance picks (`BUILDING_LEVELS_FROM`), below.
  - The terrain has a coarser level past 380 m, and roads and rails are draped every 4 m past 150 m
    (`RIBBON_STEPS`).
  - Rocks and trees have their levels, above.
- **A tile's buildings are one mesh in parts** (`MeshParts` in the engine, `levelled_mesh` in
  `crates/worldmesh/src/buildings`). Each building is a part with a box of its own: it is culled by itself
  in the view, the shadow map, the mirror and the scope, and left out by a flag once it has fallen or is
  drawn as shards (`showBuildings`). Neighbours seen at one level are one draw. A building has three levels:

  | Level | From | What it is | A block of flats | A villa |
  |---|---|---|---|---|
  | Whole | 0 m | With its rooms, reveals, sills and doors | 5,900 triangles | 1,070 |
  | Hollow | 80 m | The same from outside, with nothing in it | 2,850 | 520 |
  | Shell | 200 m | Its walls and roof in their colours and patterns, its balconies, chimney and roof boxes; its glass stands 5 cm out, so it still shows | 350 | 52 |

  A hollow building's windows are still holes, so somebody standing in one is seen from as far as before.
  A scope has the levels further off, by as much as it magnifies (`Renderer.nakedFov`). A tile holds the
  levels it may need for how far off it is (`BUILDING_TILE_RANGES`), and the tile worker makes it again
  when that changes (`WorldView.relevel`).
- **A house's shadow is not the house.** From close by its walls cast with their holes in them, with the
  roof, eaves and floors, so the sun falls into its rooms, and with the inner faces of its walls uncut,
  so it does not come out at the other side. Trim, reveals and frames cast nothing. Further off the shell casts.
- **A standing wall is cut leanly** (`Cut::Lean` in `facade.rs`): bands between the rows of windows and a piece
  between each two windows, which reach 2 mm over each other so that no pixel falls between them. A wall
  that is shot to pieces is cut along every line of every window instead (`Cut::Grid`), as the pieces need its edges.
- **A shader for each kind of surface** (`families.ts`): vehicles and people, walls, the ground, roads,
  worn paths and glass each have the standard shader with only the code they may need. A tiled GPU pays in every pixel for
  the registers and texture reads in a shader's text, whether or not a flag skips them. Within a family the
  material's flags choose. A material that mixes them is drawn by the one with everything (`any`), which
  costs a third more: give a new `MAT_*` flag a part in `PART` and a family.
- **Patterns read their noise from a map** (`noise.wgsl.ts`: `noiseValue`, `noiseSolid` in space,
  `noiseSlope`, `noiseFour`): asphalt, paths, walls, roofs, rock, marsh, wear and scars. One filtered read of a
  small texture of random numbers gives what is otherwise four hashes and their blend, or eight in space. It
  repeats every 256 cells, which no pattern shows, as each mixes several scales. What only has a few numbers to
  a cell (a brick's shade, a stone) hashes them (`noiseHash`). Trunks and boulders work their noise out: they are
  too few pixels to matter.
- **What covers whole pixels is drawn before what cuts them away** (`DrawItem.cuts`): among the opaque
  draws, ground, walls and trunks go first and shaders that `discard` or write a sample mask (leaves,
  impostors) after them, with their depth pre-pass, so a leaf behind a house is never shaded. Within
  each half they are sorted by pipeline, textures and geometry.
- **Opaque draws nearest first** (`Renderer.nearFirst`), in bands of 64 m and by state within a band, for
  GPUs that are not tiled and so shade every hidden layer drawn before the one in front. On Apple's GPU it
  changes nothing, so it is off there.
- **The readout** (F3, or `?perf`) shows draw calls, triangles (and the shadow maps' share), object records
  and how many were rewritten that frame, materials, pipelines, and GPU milliseconds per pass when the
  browser exposes timestamp queries (misattributed on headless Metal: [PERFORMANCE.md](PERFORMANCE.md)).

## Scars: damage on a mesh's own surface

Rounds that strike a vehicle leave **scars** (`engine/src/scene/scars.ts`, [VEHICLES.md](VEHICLES.md#damage)):
dents, soot and char, holes ringed with blued steel, gouges to bare metal, and the glow of a fresh hit.
They are not decal meshes. A mesh given a slot (`Mesh.scars`, written to the free `misc.w` of its object
record) has its slot's scars worked out by the standard shader itself (`scars.wgsl.ts`):

- **The list.** `Scene.scars` is a pool of 512 slots (`SCAR_SLOTS`), one per damaged mesh, of 24 scars
  each (`SCAR_POINTS`). The first 6 (`SCAR_LIGHT_POINTS`) are a ring for bullets' chips, so a machine gun's
  hail never wipes out a shell's dent. Each scar is three `vec4`s: where it is and its reach, the way the
  round came, then its style flags, birth time and dent depth. It is uploaded slot by slot when changed.
- **In the mesh's frame.** The pixel's position is taken back into the object's frame with `toObject` (no
  matrix inverse: the axes are square), so scars ride a turret or a Titan's arm.
- **Dents.** Where the device allows the vertex stage a ninth storage buffer (`Renderer.vertexScars`),
  `scarDent` presses the vertices in. Everywhere, the shading draws the dent too, since the light's gentle
  fall-off barely shows a slight tilt of the normal: its slope tips the normal, its bowl is shaded darker,
  and its slope against the sun is shaded directly (`SCAR_RELIEF`). A low-poly face has few vertices to
  press, so the shading carries most of a dent there.
- **Cost.** It is paid only by a scarred mesh's pixels, and its noise only where a scar reaches: a Titan
  scarred all over and filling the frame cost under 0.3 ms.

## The HUD

Everything shown while playing (crosshair, health, hotbar, gauges, speedometer, minimap, kill feed,
scoreboard, notices, scope, drone feed) is drawn by the renderer, not as page elements. The page
(`App.vue`) keeps only what is clicked or tapped: the click-to-play screen, the settings, the banners, the
touch controls and invisible tap targets over the drawn hotbar.

- **Engine:** `HudLayer` (`engine/src/hud/layer.ts`) is a list of 2D sprites in CSS pixels from the
  top-left: a colour, an optional texture and uv rect, a rotation. `Renderer.hud` is drawn at the end of
  the output pass, straight onto the canvas, so it is not tone mapped or inked, and is emptied after
  drawing (a pass of its own would load and store the whole frame on a tiled GPU). Consecutive sprites
  sharing a texture are one instanced draw. Colours and textures are taken as sRGB and blended as a web
  page does: make HUD textures with `srgb: false`.
- **Client:** `client/src/hud/`. `Game.report()` builds `HudStats` every frame and `InGameHud.draw` lays it
  out (`aim.ts` crosshair, scope, hit marker, drone feed, vignettes; `panels.ts` text panels; `gauges.ts`
  health, body map, hotbar, bars, vehicle health and speedometer; `map.ts` the map pictures). `Painter`
  (`paint.ts`) gives rounded boxes, bars, rings, lines and text; text is drawn once per string on a canvas
  and kept in a least-recently-used `TextCache`. Shapes quads cannot make (the hit marker, the body map,
  the minimap) are a `CanvasSprite`, redrawn only when what they show changes.
- **The held phone** (`render/heldphone.ts`, M and T, [GAME-MODES.md](GAME-MODES.md)) is not HUD but scene:
  a phone in two gloved hands in view space, made of meshes with `held = true`. Those are drawn at the end
  of the main pass ignoring the scene's depth but writing their own, so a wall never cuts them. It is built at life size and drawn 2.6 times as large and as far off, beyond the
  near plane. Its screen is a 540 × 1080 canvas texture the phone's apps draw on (`client/src/phone/`),
  redrawn when something changes or 8 times a second.

## Panels

A panel (`looks::panel`) is flat writing hung in the world: a cockpit's dial faces and screen and a car's
speedometer ([VEHICLES.md](VEHICLES.md#instruments)). The Quest draws the same marks in its eyes' pass
([QUEST.md](QUEST.md#the-wrist)); here `Renderer.panels`, a `PanelLayer` filled before each frame and emptied
after it, is drawn by `PanelPass` (`engine/src/passes/panels.ts`) first in the effects pass.

- **Marks.** Each is 24 floats (`MARK_FLOATS`) as `looks::panel::marks` writes them: a line's middle and half
  length, the unit vectors along and across it with its radius and breadth, its colour, its hollow band and what
  it shows, and its atlas cell. One instanced draw of six vertices a mark, from a storage buffer.
- **Edges** are worked out in the pixel from the distance to the line (`fwidth`), and letters from the
  distance kept in the atlas's alpha, so they are sharp however near; the atlas is the Quest's
  (`looks::panel::ATLAS_PICTURE`), handed over by the WASM (`panelAtlas`) and decoded as it is, linear.
- **Depth.** Tested against the scene's single-sample depth, not written: what is nearer hides a panel, and a
  panel is never inked.
- **Colour.** The Quest draws panels after its tone mapping, so their colours are what reaches the eye. Here
  they are divided by the frame's exposure (and the eye's adaptation's, when it adapts), which the output pass
  multiplies back, so a dial's ink and a screen's glow look the same by day and by night.
- The map and the lens fills are the Quest's alone: here they show as plain paper and dark glass.

## Adding to the pipeline

- **A new model or effect:** add its root to the scene in `Game`'s constructor. Make its materials with
  `litMaterial()` from `lit.ts`, set `castShadow` on anything that should cast, and call
  `material.needsUpdate()` after changing a material's colour or opacity. A glTF goes through `parseModel`
  (`models.ts`), which swaps in lit materials and keeps their names.
- **A new short-lived effect:** a `Particles.spawn` for anything round in the air (flash, spark, fire,
  smoke; give smoke that lasts `turbulence` and `wind: 1`, never a wind of its own in its velocity); a
  `Flash` (`FlashEffects.spawn`) for a streak or a ground ring, which cost nothing per frame; a ribbon
  (`ProjectileTrails.follow`) for a trail behind something that moves; `scene.lights.flash` to light the
  surroundings. Avoid spawning meshes per event.
- **Something that must never be hidden** (a reticle, a marker): a mesh with `overlay = true` and a
  `blend: 'alpha'` material. It ignores depth and sorts by `renderOrder`.
- **Something held in front of the eyes** (a first-person item): meshes with `held = true`, in a group that
  follows the camera, as `HeldPhoneView` does.
- **A new HUD element:** a field in `HudStats` filled in `Game.report()`, drawn in one of the files in
  `client/src/hud/` with the `Painter`. Not a page element. The Quest's wrist shows the same
  ([QUEST.md](QUEST.md)).
- **A new look option:** add a field to `Look`, `defaultLook` and `LOOK_OPTIONS`, and apply it in
  `Scene.setLook`.
- **Palette tuning:** edit `SOFT` and `CLASSIC` in `look.ts`.
- **A new engine feature** goes in `engine/`, with a test or an example page; the engine must not import
  from the game.

## Measuring, and traps

How to time the GPU, the main thread, memory and a cold start is in [PERFORMANCE.md](PERFORMANCE.md).
Here are the traps that are about the renderer itself.

- `engine/scripts/inspect.mjs <url> [waitMs] [screenshot.png]` opens a page in headless Chrome on the real
  GPU, prints console errors and the page's stats and saves a screenshot. `EVAL="js"` runs a script in the
  page first (the game exposes `window.__game` in dev).
- **A pass that averages the HDR image must make each read safe first.** One pixel that is not a number,
  or infinite (a division by zero, a half-float overflow), averaged over many taps and carried down mips,
  becomes a blob or a black rectangle. The exposure meter and the shafts' mask read through `finite`
  (`passes/finite.wgsl.ts`), NaN and −∞ as black and +∞ as their brightest. The bad pixel itself still
  draws black; the odd stray one, most after switching quality mid-game, is not worth hunting.
- **A new renderer is a new device** (the multisampling changed, or the device was lost), and its first
  frame is where what crosses devices goes wrong: a texture destroyed while a bind group of that frame
  held it refuses the whole frame ("Destroyed texture used in a submit"), and a geometry filled on the GPU
  whose arrays were let go must say so (`Geometry.gpuFilled`) or it is given no room in the new arena. A
  texture goes after the submit. A mesh or texture made with `uploadOnce` is not uploaded to the new
  device: whoever made it makes it again in `Scene.onRendererReplaced`, as the tiles and the trees'
  impostors are. To check: stand by a lake, `__game.setQuality('low')` then `'high'`, with
  `console.error` watched.
- Two dev servers sharing one `node_modules` share Vite's dependency cache; give the second its own
  `cacheDir`, or the two builds' dependency bundles clash.

### WGSL traps

- `select(a, b, c)` works out both `a` and `b`. Choose between two costly things with `if`.
- A `discard` anywhere in a shader costs every pixel drawn with it a tiled GPU's hidden-surface removal,
  even behind a test that is never true or a false `override` constant. Keep it out of the text of the
  main view's shaders: the mirror's clip lives in modules of its own (`standardWgsl(…, reflect)`), and
  only a worn or asphalt material's pipeline has the edge discard ([PERFORMANCE.md](PERFORMANCE.md#what-holds-on-the-gpu)).
- A NaN that the Mac never shows can still be black on another GPU. `normalize` of a zero vector, and a
  share divided by a coverage of nothing, drew black specks along far treelines on an NVIDIA card
  (Windows, D3D12). To find one, mark the HDR image's non-finite pixels magenta in
  `passes/output.wgsl.ts` (test the bits as `finite` does), then hide meshes until they go.
- `from` is a reserved word, and a variable named `length` (or another builtin's name) shadows the builtin
  for the rest of its scope.
- Code that shaders share goes in `COMMON_WGSL` (or a file it includes), or materials compiled without it
  fail.
- The vertex stage's storage buffers are all spent at WebGPU's default of 8: the scene group has six, and
  the particles' pipeline binds two more. The scar list reaches the vertex stage only on a device with a
  higher `maxStorageBuffersPerShaderStage`. Give any other new scene binding `FRAGMENT` visibility, or the
  particle pipeline fails to build on a default device.
- The sky's functions (`sky.wgsl.ts`) use no derivatives, so the panorama's compute pass can call them.
  Keep `dpdx` and `fwidth` out of them, and pass a mip level in instead.
