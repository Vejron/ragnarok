# Rendering

How the client turns the simulation into a picture: the scene, the light, the shading style, the
soft-lighting options and what each one costs. The drawing is done by the WebGPU engine in
[`engine/`](../engine/README.md), a package of its own; the game's side of it is `client/src/render/`,
and `client/src/game.ts` drives it once per animation frame. Networking and prediction are in
[NETWORKING.md](NETWORKING.md), where the world comes from is in [WORLD.md](WORLD.md).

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
        ├─ main pass        4× MSAA, rgba16float, reversed depth; held meshes (the map in hand) last
        ├─ effects half     smoke at half resolution into its own target (`halfResolution` effects),
        │                   tested against the scene's depth at that size, which the pass makes first
        ├─ effects pass     that target laid over where the smoke is, then particles, ribbons + flashes, depth read-only,
        │                   then the overlay (the gunsight), over everything; the image resolves
        │                   (both left out while every effect is `idle` and there is no overlay)
        └─ output pass      ink from depth, white-hot, tone mapping, sRGB → canvas
                            then the HUD's flat sprites, in the same pass (a pass of its own
                            reloaded and stored the whole frame on tiled GPUs)
```

## The engine and the game's side of it

The engine ([engine/README.md](../engine/README.md) has its design) keeps everything a frame needs on the
GPU between frames: one object record per mesh (written only when it changes), one material table,
one vertex arena. Meshes that share geometry and render state become one instanced draw, whatever
their materials. That is why the renderer costs a fraction of what three's did, and why the game can
make a `Material` per car or per player without it costing a pipeline.

The game talks to it through the same shapes as before: a `Scene` graph of `Group`s and `Mesh`es, a
`Material` per look, `Geometry` for vertex data. Things that differ from three, and matter when
touching this code:

| | three | engine |
|---|---|---|
| Vertex data | `BufferGeometry` + attributes | `Geometry` with typed arrays: `positions`, `normals`, `uvs`, `colors`, `custom`, `joints`, `weights`, `indices` |
| Changing vertices | `attribute.needsUpdate` | `geometry.needsUpdate()`, or `needsUpdateRange(first, count)` for a few vertices |
| Changing a material | set the field | set the field, then `material.needsUpdate()` (records are rewritten only then) |
| Rotation | `rotation` / `quaternion` | the same pair, kept in step; `rotation` takes an order |
| Transparency | `transparent` + `opacity` | `blend: 'alpha' \| 'additive'`; transparent meshes sort far to near and never cast shadows |
| Polygon offset | `polygonOffset*` | `depthBias` and `depthBiasSlope`, positive toward the camera |
| Fog / tone mapping per material | `fog`, `toneMapped` | `fog`; tone mapping is global (see below) |
| Shaders | GLSL `ShaderMaterial` | WGSL `ShaderMaterial` with a `surface()` function (water, skidmarks) |
| Sprites | `Sprite` | a quad `Mesh` turned to the camera (`damagenumbers.ts`) |
| Skinning | `SkinnedMesh`, `AnimationMixer` | `SkinnedMesh`, `Animator` (same weighted blend, driven by hand) |
| Loading | `GLTFLoader` | `parseGlb` (`render/models.ts` swaps in lit materials) |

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
| Tiles | `world.ts` `buildTile` | Terrain mesh, buildings (from their own walls and roofs, `Tile.look`, or from their collision triangles in a world built by hand), roads and trees of one 250 m tile. Streamed in and out around the player. |
| Vehicles | `car.ts`, `tank.ts`, `heli.ts`, `plane.ts`, `walker.ts`, `strvs.ts`, `mortar.ts` | glTF models from `client/public/models/`, one clone per vehicle (the mortar is built by hand). |
| Characters | `character.ts` | Skinned clones of one shared model (`Crowd`), outfit colour by player id. |
| Items, pickups, rockets | `items.ts`, `pickups.ts`, `rockets.ts` | Small hand-built meshes. |
| Effects | `effects.ts` | Muzzle flashes, tracers, sparks, smoke: the particle pools and `FlashEffects`, below. |
| Particles | `particles.ts` | Smoke, dust, gravel, sparks and flames: GPU particles, below. |
| Skidmarks | `skidmarks.ts` | A ring of quads with a birth time, faded in the shader. |
| Damage | `damage.ts`, `hurtlook.ts` (in Rust: `fracture.rs`, `facade.rs`, `eaves.rs`, `openings.rs` in `crates/worldmesh/src/buildings`), `shards.ts`, `windows.ts`, `glass.ts`, `glazing.ts`, `fracture.ts` | A hurt building with a look (`Tile.look`) is redrawn from its own walls and roof: the triangles near a hole are sliced along the 72 cm cell grid, pieces in cells that are gone are left out, the hole's edge (the sides of gone pieces that no other gone piece runs along, and never the sides of a window's hole) is given a wall's depth in a cross-section colour, its corners are pushed about in the wall's plane so it is ragged, and soot fades smoothly round it. At the hole's edge, by the walls' pattern: broken rafters reach into a roof's hole along its slope (joists any way on a flat roof), splinters stick out of a wooden wall's, and cracks run out across a brick or rendered wall, each step kept on what stands of it. Rounds that strike leave chips on the wall, more as a cell wears. What is blasted flies as flat-faced plates in the wall's and roof's colours (`shards.ts`), not cubes; a section that loses its hold falls whole, cut from the walls and roof with the hole's own ragged edge (`lookChunk`), and tips over towards the gap; landing on its edge, it topples about the corner it stands on onto its broad side (its geometry's thinnest way across), slowly at first and faster as it goes, and lies still once flat. Everything thrown comes to rest with its lowest corner on the terrain where it lands (`BuildingDamage.groundAt`), lies there 10 s, then sinks slowly into the ground over 20 s, so all of it is gone 30 s after it lands; past 60 pieces lying round one building the oldest start sinking at once, small bits before sections. Glass shards and a blast's earth chunks (`Debris`) sink sooner: from 6 s after they are thrown, gone at 10 s. A section always falls, however many pieces are about: only pieces still moving count towards the limit on bits thrown. A section of a dozen cells or more coming down also raises a heavy cloud round where it lands that hangs about 2.6 times as long as a puff. Rubble is heaped round the building's foot from the cells that are gone (`rubbleSoup`), so it is the same on every client and after a tile streams back in; on a live loss it comes about a second later, under the dust. Windows and doors (`windows.ts`) are placed on the walls of buildings with a look, rows a storey apart and a door on the longest wall; one keeps its frame only while the wall stands just outside each of its four sides (`openingStands`: that wall's cell neither removed nor orphaned), so no frame hangs in the air, and its glass goes with the frame or when a hole comes within a cell of it. Each window is a real hole: the wall's triangles are cut round it (`facade.rs`), a reveal 20 cm deep lines the hole and a frame rings it, and inside the house is a room to see into: the walls' and roof's inner faces 20 cm in, dim (each corner moved in as every face round it is, `inset_of`, so the inner faces meet at the house's inner and outer corners and under the eaves, and no slit of daylight shows between them), and a dark floor over the footprint (ear-clipped from the walls' bottom edges; near gone cells it is cut column by column and goes where no cell of the building stands in or next to its column, so none is left over the ground of a demolished house), so a window shows the room and the far wall's windows rather than the sky through the back of the roof. The glass itself (`glass.ts`) is a translucent sheet in each window in one mesh a tile, apart from the walls, so a pane breaks on its own (`glazing.ts`): a round from anyone through it (the window is a hole in the server's collider too, so the round flies on into the house; the server works out which panes its path crossed, `shared::windows::crossed`, and tells every client with a `WEAPON_GLASS` shot event, so all break the same pane; a round that ends on a window anyway marks no chip on the wall), a blast within its radius, or one out to 1.6 radii by a falloff decided from the pane and the blast point alone, or a hole blown in the wall within a cell of it. The sheet collapses in place, two to four jagged teeth are left in the frame (none when the wall round it is gone: that pane goes whole, with its frame), and when it happens in sight a few shards of glass fly in or out by the side the round or blast came from (`Debris`). What broke is remembered while a tile is away. The glass itself and the overhang have no collider: a pane never stops a round, and an eave is walked through. The roof's overhang (`eaves.rs`) is worked out from the look too: each roof edge with a wall hanging below it (not a step up to a higher roof part, and not a flat roof) is carried on past the wall along the roof's plane, 40 cm at an eave and 25 cm at a gable's verge, mitred at the corners, with a 15 cm fascia along its outer edge and a soffit under it, in strips about a metre long; a strip goes when the roof cell it hangs from is blasted out, and falls with its section (`lookChunk`). Where a tiled or shingled roof is hit, loose shingles fly off as thin plates, and at a roof hole's edge one lies slid out of its course and another is missing. A building without a look (a world made before looks) is still redrawn from its cubes (`fracture.ts`): holes through walls and roofs, cubes burnt black round a hole and darkened where this player's rounds landed, thrown and falling chunks of cubes. |
| Placed cubes | `construct.ts` | What players built with bricks, a mesh per 16³ chunk with a colour per vertex, cubes that fell coming down as one piece, and the ghost cube where the next one would go. See [BUILDING.md](BUILDING.md). |
| Trajectory | `trajectory.ts` | The arc a held grenade would take. |
| Field mortar | `mortar.ts`, `mortar-arc.ts` | A hand-built gun, and the landing marker its gunner aims by. See [VEHICLES-V.md](VEHICLES-V.md). |
| Contact shadows | `contact.ts` | Blob shadows, below. |
| Gunsight | `gunsight.ts` | A gunner's reticle, an overlay laid on the camera. |

The camera is a 75° perspective camera, near 0.25 m, far 2000 m, with reversed depth (the near plane
maps to 1, so distant geometry keeps its precision). `Scene.follow` orbits it behind a target by
yaw/pitch (over the right shoulder on foot, further back per vehicle); `aimFrom` is the gunner's view
along a barrel. Both clamp it above the terrain via `groundAt`, and both also move the sun so the
shadow map stays centred on what the camera follows.

## Look: toy shading

The style is flat and bright, not physically based.

- **Lit materials.** Almost everything is a `Material` made through `litMaterial()` in `lit.ts`. The
  engine lights it as `colour/π × (sun × share(N·L·0.5 + 0.5) × shadow + hemisphere(N)) + emissive`,
  then linear fog, where the share of the sun is smooth, with no bands: `sunShare` (`common.wgsl.ts`)
  runs straight from 0.38 in deep shade to full light, and `groundShare`, for terrain and roads
  (`terrain: true`) and the ground's own shaders (`groundLight` in `groundlight.ts`), runs through eight
  levels (`TERRAIN_LEVELS`), low and flat in shade and steepest across the middle, so slopes read as
  hills. The foliage and rock shaders take `sunShare` too. Lamps (headlights) are unlit (`lit: false`),
  so they stay bright. Until 2026-12 the light fell in hard cel bands (four levels for objects, eight
  for the ground); the smooth curves pass through the middles of those bands, and on the game's
  flat-faced models the change hardly shows.
- **Building surfaces.** Walls and roofs carry a pattern drawn in the shader (`MAT_WALLS`, `engine/src/materials/walls.wgsl.ts`), picked per building in `buildingSurfaces` (buildingmesh.ts) and passed as each vertex's custom x: upright boards for falu red and dark wood, lap boards for ochre, white and beige, brick for dark red, mottled render for greys; France's painted walls (`paint::WALLS` in the importer) get cut stone for limestone and sandstone, render for plaster and ochre and brick for its brick. Roof tiles for red and slate roofs, standing-seam sheet for the rest, felt for flat ones. Laid out in world space along each face, so no uvs; every line is antialiased and evens out into its average tone as it nears a pixel, so it does not shimmer far off. Kept on a hurt building's standing walls (`lookFracture`), not on hole edges, chips, windows or falling pieces (those move, and a world-space pattern would slide over them). The roof's pattern carries on over the top of its overhang (`eaves.rs`), which lies in the same plane; the fascia and soffit are plain. Tiles and slate are courses with a deep shadow under each course's edge and a lit lip on the one below, every tile's lower edge a little higher or lower than its neighbours' so the courses run unevenly; the timber roof colour is wooden shingles, shorter and narrower courses of the same. Each patterned vertex also carries its building's seed, the foot of its walls and its plinth's height in custom y, z and w (unused before, so no vertex is added or split), from which the shader gives the building a tint, board widths, a plinth and an age of its own ([BUILDING-STYLES.md](BUILDING-STYLES.md)). A boarded house's wall vertices also carry how far along the wall its two ends are in their uv, and the colour of its corner boards as a place in `WALL_TRIMS` in what is over 16 in custom x: the shader draws a board over each corner from them, again with no vertex added. The pattern cost 0.02 ms of a frame before that and costs about 0.04 ms now ([GPU-PERFORMANCE.md](GPU-PERFORMANCE.md)). Window glass is one translucent mesh a tile whose material has `glow`: each vertex's custom x scales the material's `emissive`, so some panes are lit after dark and one colour turns every lamp up or down.
- **Fixed palettes.** Building colours (natural house paint: falu red, ochre, white, render greys, dark wood), roof colours, cover colours (`cover.ts`) and player outfits
  (`character.ts` `PALETTE`) are fixed lists, picked by index so they are stable between reloads.
- **Rim light and gloss** (`Material.rim`, `Material.gloss`; `FIGURE`, `PAINTED`, `MATTE` and `GLASSY`
  in `lit.ts`). What moves through the world (soldiers, vehicles, animals) has a rim light: a hard
  band of the sky's light round its outline, where the surface turns away from the eye (past 0.62 of
  edge-on), and of the sun's on the side toward it. It goes by the normal, not by pixels, so a far
  figure keeps it, and it lifts a green soldier off a green lawn. A vehicle's paint and glass also
  have a highlight: one hard-edged spot of sunlight where the surface mirrors the sun toward the
  eye (N·H to the 48th, cut at 0.5), none in shadow; camouflage paint (`MATTE`) barely any. Terrain,
  buildings and trees have neither. Both are a material's numbers (`emissive.w` and `params.z` of its
  record), so they cost nothing where they are 0; `parseModel` gives every model's materials the
  rim, and each vehicle's paint material takes its look from `lit.ts`.
- **Sky shut out at a wall's foot.** The ground is darkened along the foot of every house, by
  `FOOT_SHADE` (0.45) at the wall and fading out over `FOOT_SHADE_REACH` (2.8 m), painted into the
  cover texture (`paintOcclusion` in `terrainmesh.ts`) in thin black bands, each house's on its own, so
  a narrow gap between two houses is darker than either side of one, and an outer corner lighter than
  the middle of a wall. Lone trees darken the ground under their crowns a little (`TREE_SHADE`, 0.2);
  in a wood, its floor has its own shade. The wall itself darkens toward its foot too
  (`WALL_FOOT_SHADE`, 0.3, fading over 1.6 m, in `wallsLook`). Both are what ambient occlusion would
  give, at no cost to the frame. A house blown away leaves the darkened ground round where it stood,
  under its rubble.
- **Baked terrain tone.** `shade.ts` computes a brightness multiplier for the terrain: hillshade
  from a lower light than the sun, darker on steep ground and in hollows, brighter on rises. It is
  kept in the alpha of the tile's relief map (`reliefPixels`) and multiplied over the ground's colour
  in the shader (`normalMapTone`), so hills read as hills even when the sun is high. The hollows look
  into the neighbouring tiles (`HeightSource`); when a neighbour arrives the texels along the seam are
  worked out again (`restitchTerrain`).
- **Painted ground cover.** `paintCover` (`terrainmesh.ts`) rasterises each tile's land-cover polygons
  into a per-tile canvas texture at 4 texels per metre, each in the colour of that ground and varied
  by painted layers; bare rock gets its joints and grain from the shader near the eye
  ([GROUND.md](GROUND.md)). Water is not painted: see below. A tile's fine relief is an object-space
  normal map (`reliefPixels`), lighting only.
- **Water** (`water.ts`) is translucent geometry, not paint. Lakes and rivers are carved into the
  ground by the importer and drawn as a surface at the water level: every ground sample is a vertex,
  only cells touching water are triangulated, and a per-vertex depth (`water − ground`) is
  interpolated, so the shoreline is where depth crosses zero and islands stay dry. Streams are
  ribbons lifted 0.1 m over the terrain with a depth profile across them. One shared WGSL
  `ShaderMaterial` tints shallow to deep, ruffles the surface with a chop read from a noise map,
  mirrors the sky's panorama and (near the mirrored plane, which leans with a falling river) the scene, draws a breathing
  foam line where depth is under ~0.35 m and fades alpha to nothing at the edge; it supports fog.
  It reads no depth texture, so it needs no extra pass. The geometry's `custom` attribute carries
  what the shader needs: depth in x, and in yzw a stream's flow (along, across, is-stream) or a
  lake's or river's reach and current. A surface's uv carries which mesh it is and the foam a river
  carries, and its normal how the still surface leans. Water with a current is drawn as a river:
  ripples that ride the current, glassy where it runs deep and broken where it runs thin, stained
  and lit by its shaped surface (RIVER-SURFACE.md). The waves' clock is the server's tick;
  `setWaterLight` points the reflection and glint at the palette's sky and sun.
- **Roads** are draped ribbons that follow the ground every metre (every 4 m on a tile past 150 m, `RIBBON_STEPS`), with a casing and fill layer, and
  mitred bends, with a round patch only at a sharp bend or an end (ROADS.md). They share the terrain's light and sit over it by a depth bias per layer.
  Paved roads (`ROAD_MAJOR`, `ROAD_MINOR`) are asphalt in summer (`MAT_ASPHALT`, `asphalt.wgsl.ts`):
  dark grey with broad mottling, mended patches with a sealed seam on a 6 m grid, grit and the odd
  crack close up (faded by how many metres a pixel spans, so nothing shimmers far off) and an edge
  that crumbles a few per cent into the verge. Everything is in world space, so it runs on unbroken
  across tile borders and the joint discs. Their casing is a gravel shoulder 0.6 m each side, drawn
  with the worn paths' look (`MAT_WORN`). Worn paths, shoulders and asphalt fade into the ground
  beside them rather than end on a line: their ribbons sample the tile's cover map (`MAT_GROUND`, at
  uvs the tile's terrain uses, toned as the terrain is) and carry their half width, so a path's last
  0.6 m and a shoulder go over to the ground's own colour and the asphalt's last half metre is
  dusty with it. How far across a ribbon a vertex is comes from how deep into the whole surface of
  its kind it is (`Reach`), so where roads overlap at a junction, an edge lying inside another road
  is drawn as the middle of the road. In winter roads are ploughed snow, as before.
- **Trees** are instanced: one `InstancedMesh` per archetype per tile (at most ten draw calls per
  tile), built from merged unit-space parts with vertex colours. The parts are low-poly: a crown
  sphere is a 42-vertex icosphere, a cone is twelve-sided, trunks have six sides. Normals are smoothed
  per vertex, so the faces read as bold shapes rather than a faceted mesh.
  The deciduous kinds (birch, ornamental, broadleaf, columnar, low-wide; `LEAFY`) have a **leafy
  crown** in their near solid instead (`leafyCrown`), about 1,600 triangles: a dark core, 7 to 12
  lumpy clumps over it, and on each clump's outward side small tufts (flattened octahedra turned every
  way, standing half out of it) whose points break the outline as leaves do, with a few branches from
  the trunk into the lower clumps. It is built in metres at the kind's usual height over crown radius,
  so the clumps are round on a tree of the usual size. Its light is painted rather than modelled: a
  point's normal is mostly its clump's round one and partly the whole crown's (`CLUMP_SHADING`), and
  its colour darkens toward the crown's middle and its underside, so the clumps read as soft balls with
  shade between them. All of it is opaque, so it costs triangles and not discarded pixels. The
  impostors are baked from it, so far trees show the same clumps. A crown's make is a `CrownStyle`. A
  **birch**'s is airy: 16 smaller clumps over a smaller core, so its white branches (one into each of
  the nine lowest clumps) and its leader, which runs on up to nine tenths of its height, show through
  the gaps, and strands of twigs hang under each clump. Its trunk bows gently to one side
  (`BIRCH_BOW`); about 2,350 triangles. A near tree's trunks and branches are `barkTube`s, each ring's
  first point twice so its `uv.x` runs 0 to 1 round the tube. A pine makes both its flat crowns
  leafy, 7 clumps each (about 2,000 triangles), a layered umbrella on its tall trunk. A **bush** is
  one leafy mound about as tall as it is wide, 9 big clumps with no trunk or branches (about 1,140
  triangles), so it matches the trees it grows under. A **spruce**
  (`spruceShape`, about 530 triangles) is six tiers of branches inside its cones' outline, each a
  drooping skirt whose hem is cut into 14 branch tips (out and down) and notches (in and up), sagging
  between hem and apex, with a dark underside; each tier is turned and its tips varied, and its normals
  lean outward more than its slope so it shades as one soft skirt.
  **Trees sway in the wind** (`sway` in the foliage's vertex code), along the same wind that carries
  the smoke and leans the grass and wheat (`setTreeWind` and `Grass.blowing`, from `game.ts` each frame; solo, where the clock never syncs, its average
  heading `WIND_HEADING`). A tree bends downwind, stiff at the foot and freest at the top, its treetop
  leaning about `TREE_SWAY` (0.014) of its height at a middling gust: a gust rolling downwind across the
  trees, each tree's own slower swing, and a little rock across the wind. The top dips as it leans, so
  the trunk keeps about its length. Leaves (told by colour, as the fragment tells them) shiver up to
  `LEAF_SHIVER` (3 cm) on top of that. An impostor's card sways the same, each corner by its height, so
  the fade between solid and impostor holds. The bark's pattern is taken where a point stands still,
  so it stays on the trunk. A felled tree does not sway, and shadows do not: the shadow pass runs no
  vertex code.
  **Bark** is drawn by the foliage shader (`bark`) on a near solid's trunk and branches, which
  `treeGeometries` marks by their colour in `custom.w` (`BARK_FURROWED`, `BARK_BIRCH`; 0 is
  everything else, an impostor's is above 0). The pattern goes round each tube by its `uv.x`, so it
  follows a bent trunk or a leaning branch, and up it by the point's height in the tree's own frame,
  metres from the foot, which the vertex shader hands the fragment, so it stays on a turned or felled
  trunk. Furrowed
  bark is ridges up the trunk, wandering side to side and broken across into plates of their own shade,
  with dark furrows between. Birch is white, faintly banded where it peels, with lenticels across it
  (dashes of many lengths in uneven rows, each row turned its own way), now and then a dark scar
  drooping either side of where a branch was, and toward the foot dark, fissured bark breaking through
  in patches that close over it at the ground. The shader mixes linear colour, so a mark meant to read as dark is mixed
  nearly all the way to black. It fades out from 18 to 40 m (`BARK_NEAR`, `BARK_FAR`), before it is too
  fine to draw cleanly. The impostor bake's own tests use
  the spruce's plain cones (`plainShape`), whose outline is simple to reason about. Trees have their own small shader (`FOLIAGE_WGSL` in `trees.ts`): the same four cel
  bands with their edges softened, and on leaves (told by their colour: green, not bark, snow or a
  flag) the bands raised to a power for more between light and shade, a cool shadow side and a warm
  lit one, and the sun glowing through a crown's edges when it is behind it; plus a 4×4 ordered dither that removes pixels within 2.5 m of the eye, so standing in a crown,
  or behind a felled one, you still see what you aim at. Trees take no shadow. A felled tree's instance
  is scaled to nothing in place.
  Each tree is culled on its own, and drawn as its solid near the camera and as an **impostor** from
  80 m (`TREE_LEVELS_FROM`; the quality's `treeDetail` scales it, 0.7 at medium and 0.5 at low). An
  impostor is one quad showing pictures of the solid (`impostors.ts`): when the first tile is built,
  each kind's full mesh is drawn on the CPU, its own triangles, colours and smoothed normals, from 64
  directions over the upper half of the sky (a hemi-octahedral grid of 8 × 8, its edge the horizon), 64
  pixels a picture, into one atlas of all nine kinds (1536² colour and coverage, and 1536² normal and
  depth; about 300 ms). Three things make a picture hold as much of the tree as it can:
  - **It frames the upright cylinder that holds the tree**, stretched to fill the picture both ways
    (`frameExtent`), not the tree's bounding sphere. A birch seen level was 26 texels tall in a picture
    of its sphere and is 60 now.
  - **Its coverage is a signed distance to the outline itself**: the mesh's edges between a face toward
    the viewer and one turned away, where nothing else of the tree lies over them. Measured between
    pixels instead, the distance stepped along a slanting edge and had to be blurred, which rounded
    every corner and put a wobble on every crown. Stored as a distance, the edge stays where it is
    however near a picture is drawn and the mips do not thin it. Pixels just off the tree take the
    nearest one's colour and normal.
  - **The rings of views crowd toward the horizon**, about 0°, 6°, 30° and 73° up rather than every
    25°: a tree is mostly seen from the ground, and a camera a little above one used to blend its level
    picture with one from well overhead.

  The foliage shader's `displace` opens the quad to face the camera, fitted to the same cylinder (a
  quad sized to the bounding sphere was three times the pixels, and in a forest the shader's cost is
  its pixels), and works out where the direction to the camera falls on the grid of pictures, once a
  tree. The fragment shader takes the three pictures round it, meets each where the pixel's own line of
  sight crosses its plane (with the tree's single direction instead, a near tree lost its foot), blends
  them, and lights the colour and normal found with the same light and winter snow as the solid.
  The coverage says how much of the pixel lies inside the outline, and that many of the pixel's four
  samples are drawn (`ShaderMaterial.coverage`), so an impostor's edge is anti-aliased as a solid's is.
  The pictures are of the solid itself rather than of ideal shapes: drawn from ellipsoids and cones,
  their outlines and band edges differed from the faceted solid's, and the fade between them showed.
  The change is a **cross-fade**, not a swap: over the 20 m before it (`TREE_FADE`, the engine's
  `DetailLevel.fade`) a tree is drawn as both. The impostor takes a share of each pixel's samples that
  grows with the distance of the tree's middle and the solid takes the rest, so the two blend as the
  frame resolves and no sample is left empty or drawn twice. With one sample a pixel (quality low) the
  4×4 ordered dither that clears the view inside a crown gives each pixel to one or the other, which
  shows as a fine screen. The impostor's quad is flat, through
  the tree's middle, and the solid's surface is up to a crown in front of it: dithered together, the
  ink saw a step at every pixel. So over the third of a band before the fade a solid is pressed toward
  that card, each corner slid along its own line of sight (so it does not move on the screen) to a
  twentieth of its depth, and lit where it really is. Writing each impostor pixel's own depth would
  have kept the ink's inner lines (between a spruce's tiers) and met the ground exactly, but it cost
  more than a millisecond in a forest, since the GPU can no longer skip hidden pixels, and was left out.
  Earlier versions swapped shapes outright: ever fewer-sided solids (far forests read as diamonds),
  then a few-sided solid from 70 m and a billboard a part from 130 m, and both changes showed. The
  shadow pass does not run the vertex shader, so an impostor casts its shadow from a solid
  (`DetailLevel.shadow`): the few-sided one (a 20-triangle crown) out to 160 m and a crude one (one
  crown, a 12-triangle hexagonal bipyramid, and one 6-sided cone) past it, where only the shadow
  changes. The crude crown was an octahedron, whose shadow was a plain diamond. The far shadows' height
  map takes every tree at the crude shape. A felled tree is a mesh of its
  own with a material that never fades. It is the engine's `InstancedMesh.levels`; rocks have it too
  (below).
- **Rocks** (`rocks.ts`) are a few shapes a kind, carved from an icosphere by flat cuts and drawn
  flat-faced, one `InstancedMesh` a shape per tile. Each rock is turned, tipped, sunk and stretched by its
  position, and its instance colour carries its stone's tint in rgb and its moss in alpha (how much forest
  stands within about 8 m). `ROCK_WGSL` adds world-space mottling, lichen, moss and snow on top, so two
  copies of a shape never match, and rocks take the sun's shadow. Grass does not grow through them.
- **Stony ground** (`Tile::stones`) is drawn in three layers that hand over to each other. The terrain's
  shader (`stones.wgsl.ts`, `MAT_STONES`, the grid as an RGBA texture at group 2 binding 3) lays a
  Voronoi of cobbles or blocks over the ground, each its own tone with a dome or tipped face for the
  light, evening out to their average where a cell is a few pixels. Within 16 m, `Stones`
  (`render/stones.ts`) stands a low-poly rock on each painted stone, from the same hash in chunks of
  16 m, flattening them from 7 m onto the painted stones under them, which have the same place, size
  and tone. A cobble is a hand high, so it swells out of its picture unseen as you come. (Sinking them
  0.5 m looked like mushrooms coming up; a dither left a speckled band.) The vertex code gets each
  vertex's height over the stone's foot as its colour's alpha: the shape's share in the vertex colour
  times the stone's height in the instance's. As they stand up, the shader fades the painted stones under them into the
  ground between the stones, leaving a soft shade where each stone meets it.
- **The shore** (`shore.ts`): the level of the water within 12 m of each 2 m cell of a tile, spread out
  from its water samples. The terrain's stones texture carries the ground's height over it in blue, and
  the shader darkens the ground and the painted stones within about 0.3 m of the water, with an uneven
  edge and the marsh's wet sheen. A boulder's instance alpha packs the water's level beside its moss
  (`packRockAlpha`: the whole part is the level in 5 cm steps, the rest the moss, a quarter up), and
  `ROCK_WGSL` darkens and wets it below the line, with no moss or lichen there. A carpet stone is all wet
  or all dry, darkened on the CPU. In the densest
  spot on Kläppudden it is about 11,000 stones and 0.9 M triangles, under 1 ms of GPU in headless Metal.
- **Materials are shared** where they can be (per colour for buildings and terrain). Materials cost no
  shader compile in this engine (only the render state picks a pipeline), but sharing keeps the table
  small; only a tile's own cover texture and instance buffers are per-tile and are freed with it
  (`disposeTile`).

## Effects

Short-lived things are not meshes. They are records on the GPU, drawn by the engine's effects pass
after the solid scene, with the scene's depth bound read-only so they can be soft where they meet it.

- **`Effects`** (`effects.ts`) is every muzzle flash, tracer, spark and puff of a shot. Whatever is
  round in the air goes to the particle pools below: light to `glow` (`shape: 'glare'`, which has no
  edge), fire and smoke to `smoke` (`shape: 'puff'`), a big gun's billows to `blast`, blood to `blood`. A gun that fires shells is
  drawn by `gunfire` and `barrelSmoke` from a `MuzzleProfile` ([GUNSMOKE.md](GUNSMOKE.md)).
- **`FlashEffects`** (the engine's) is only tracers, a laser's beam and flares, and rings on the ground.
  Each is one 80-byte record written when it is spawned, a formula of its age (`at + direction × along·p`,
  radius `size + grow·p`) that the vertex shader evaluates, so nothing is touched per frame. A streak is a
  camera-facing strip, `soft` ones falling away to nothing at their edges; `bright` pieces ignore fog.
- **Half resolution.** An effect with `halfResolution = true` (the alpha smoke pool) draws into a
  half-width, half-height target, cleared to nothing. Its soft-particle fade reads the nearest of the
  four full-resolution depths each pixel covers, so smoke errs towards hiding at an edge rather than
  painting over what is in front. The target holds premultiplied colour and coverage and is blended
  over the image at the start of the effects pass. Smoke is big, soft overdraw whose cost goes with
  pixels covered, so this quarters it (the barrage of a dozen overlapping wrecks and shells at
  2560×1600 went from about 35 ms to about 12 ms of GPU time). Small hard particles (sparks, gravel)
  are in the full-resolution additive pool and stay sharp.
  - **What the scene hides is never started.** Smoke costs by the pixels it starts and not by what
    they work out ([GPU-PERFORMANCE.md](GPU-PERFORMANCE.md#smoke)), so the pass has a depth of its
    own to test against: the scene's at half size, each pixel the nearest of its four, which is
    exactly where the soft fade reaches nothing. The pass's first draw fills it
    (`HalfResolution.nearest`), and it is cleared when the pass begins and discarded when it ends, so
    on a tiled GPU it is never loaded or stored. A puff is tested where its billboard stands. A
    book, whose surface swells toward the eye, and a glare, which shows on what stands just in front
    of it, are tested that much nearer.
  - **Only where the smoke is.** Each half-resolution pool has the GPU work out the rectangle of the
    screen its live particles can touch (`bound` in the simulation, four atomics beside the count of
    the dead), and `Effect.bounds` has it copied into `HalfResolution.bounds`, with no reading back.
    The draw that fills the depth and the one that lays the target over the image cover the
    rectangle round them all and no more. An effect that cannot say (`bounds` returns false) makes
    it the whole screen.
- **The blast's books** (`Flipbook`, [EXPLOSIONS.md](EXPLOSIONS.md)): 64 frames of a fireball turning
  to smoke and 32 of the smoke that stands after it (a small fluid simulation, `SmokeBake`), baked by
  compute over the first 43 frames a renderer draws, and played by particles with `shape: 'flipbook'` and `'smokebook'`, each frame
  carried along its motion into the next and swirled each particle's own way. A blast's fire and
  smoke are a handful of these in a pool of their own (`Game.blast`), drawn in a fixed order.
- **`Particles`** (`particles.ts`, over the engine's `ParticleSystem`): smoke, dust, gravel, spray,
  sparks and flames, 4096 alpha-blended and 2048 additive. A particle can change colour over its life
  (`colorEnd`: fire cooling to ember red, soot greying), spin, stretch along its velocity (`stretch`:
  sparks), be multiplied past 1 (`glow`, so it burns white) and have a billowy noise-eaten edge
  (`shape: 'puff'`) instead of a smooth disc. Smoke can also churn in the air (`turbulence`), be
  carried by the game's wind (`wind`, set each frame by `Particles.blowing`) and keep its opacity for
  half its life before it thins (`hold`); alpha puffs are shaded by the sun and lit by the frame's
  point lights, which the compute pass gathers per particle ([GUNSMOKE.md](GUNSMOKE.md)). The CPU only writes a 160-byte emit command
  per `spawn`; a compute pass expands commands into a pool and another integrates every live particle
  (drag, gravity, bounce on a ground height field, size, fade), and each blend class draws with one
  indirect call whose instance count the GPU wrote. When the pool is full, new particles are dropped.
  Particles are soft where they meet the ground and fogged with distance. Bouncing needs ground
  heights: the wrapper samples `groundAt` into a 256 m, 2 m grid around the camera and re-sends it
  after 32 m of travel (only once something has asked to bounce). `alive` is a tally kept on the CPU,
  for the explosion's budget, and does not need a read-back.
- **`ProjectileTrails`** (`trails.ts`, over the engine's `Ribbons`): smooth camera-facing ribbons
  behind rockets, shells, bombs and bullets, in a `RibbonStyle` per projectile kind (a hot additive
  core and a pale smoke line for a rocket, a bright tracer for a bullet). The CPU lays a point down
  each half metre or so; `update`/`extend` are CPU only and `prepare` writes this frame's segments as
  one storage buffer drawn instanced. A trail whose owner is gone (or stops being extended for half a
  second) is kept and fades; its segments' ages are written fresh each frame, so nothing is rebased.
- **Shells are sized by the view** (`Rockets.view`, `rockets.ts`): a tank shell, mortar bomb or
  cannon round is drawn as small as the real round, but never shorter on screen than its
  `SlugSize.pixels`, and no bigger than the fat slug that can be followed a kilometre off. So it
  leaves the barrel at the barrel's size and grows only as it draws away from the eye. The sizing
  uses the camera's field of view, so a scope's zoom draws a distant shell smaller. Its hot streak
  follows the same rule in the ribbon's vertex shader: a `RibbonStyle` with a `trueWidth` is
  narrowed to that width near the eye, but never below `minPixels` on screen (the picture's pixels),
  and the sheath round it scales both with its width.
- **Blast lights and shockwaves:** `scene.lights` (the engine's `PointLights`) takes short-lived point
  lights; `Game.blast` flashes one per explosion. They light lit surfaces without shadows, through the
  light grid (see Light below). The shockwave is a `Flash`
  with `ring: true`: a ring whose band is `length` metres thick, laid on whatever the scene's depth
  shows within a few metres of its height ([EXPLOSIONS.md](EXPLOSIONS.md#the-rest-of-a-blast)), so it
  follows the ground and is not a flat sheet.
- **Glow** is not a pass. Each flash, fire and lamp spawns its own halo, a wide faint `glare` in a
  half-resolution additive pool, hot ribbons have a soft sheath, and the output pass burns what is far
  past white to white. [GLOW.md](GLOW.md) has it, and why the bloom pass went.
- **Skidmarks** are an ordinary `Geometry` + WGSL `ShaderMaterial` with a ring of quads; a new quad is
  written with `needsUpdateRange` (four vertices go to the GPU) and fades by `now − birth` in the
  fragment shader.

Tone mapping applies to the whole HDR image, effects included (the engine has one output pass), so
unlike three's `toneMapped: false` materials a tracer's or the gunsight's colour is rolled off a
little by the soft palette's Neutral tone map: a pure yellow comes out about 12% dimmer.

## Light

One hemisphere light (sky colour above, ground bounce below) and one shadow-casting sun, 120 m from
its target, plus any number of point and spot lights (below). Behind the world is a physical sky with
a sun, moon, stars and clouds, which also colours the fog (150–600 m) and the low mist: see
[ATMOSPHERE.md](ATMOSPHERE.md).

### Point and spot lights

`scene.lights` (`PointLights`, up to 256 alive) holds point lights and, given a `direction`, `angle`
and `penumbra`, spot lights such as headlights. `flash` a light at an event or `hold` it every frame
to keep it on. They light without shadows, with a wrapped falloff (`pointLight` in
`materials/lights.wgsl.ts`), and every shader that knows a world position can add them: the standard
one, and grass, water, trees and skid marks through `GROUND_LIGHT_WGSL`.

Each frame the renderer bins them into a grid over the ground (`LightGrid`, `scene/lightgrid.ts`): 64
by 64 cells of 8 m, 512 m across, centred on the camera and snapped to whole cells. Lights whose sphere
is outside the view (or the reflection's) are left out, the rest go strongest first (strength over
distance from the camera), and each cell lists up to 32 that reach it, the weakest dropped past that.
A fragment looks up its cell by world x and z and walks only that list, so the cost follows the lights
near a surface rather than all of them. Height is left to each light's radius test, which is why one
grid serves the main view and the reflection alike. The grid goes up as two storage buffers at group 0
bindings 7 and 8 (`gpu/lights.ts`); with no light listed nothing is uploaded and the shaders skip it.
`renderer.showLightGrid` tints lit surfaces by their cell's count instead, and `stats.lights` and
`stats.lightEntries` say how many lights and cell entries the frame listed. The `lights` engine example
stresses it.

Headlights are spot lights: the `Headlights` presenter (`entities/presenters/headlights.ts`) holds one
per vehicle whose driver has switched its lamps on (L, `FLAG_LAMP`): a car's from the middle of its front
`lamp` meshes (`CarModel.headlight`), a helicopter's searchlight under its nose gun
(`HeliModel.searchlight`), a Titan's from its visor, and anything else's from the front of its hull, along
the nose and dipped a little. They are at full strength after dusk (`nightAt` in `render/daynight.ts`, 0
by day and 1 once the sun is down) and 15% of it by day, fade over a quarter second, and go out when a
car's front lamps are smashed (`LIGHTS_BREAK`) or the vehicle is wrecked ([HEADLIGHTS.md](HEADLIGHTS.md)).

### Day and night

The day lasts an hour (`DAY_SECONDS` in `crates/shared/src/consts.rs`), counted from the server's tick, so
every player sees the same time. A fresh server opens at noon. `skyAt(phase, palette)` gives the
light for a phase of the day (0 midnight, 0.25 sunrise, 0.5 noon, 0.75 sunset) and
`Scene.setTimeOfDay` applies it to the sun, hemisphere, sky, fog and water. `Game` calls it every frame
once the clock has synced; the editor never does, so it stays at noon.

- The sun rises, arcs through the bearing the old fixed sun had and peaks at 35°. At noon the light is
  the palette's exactly.
- The sun fades out at the horizon. By night the same light becomes a dim blue moon opposite the sun,
  held at least 25° up so it never shines from under the ground and shadows keep working.
- The sunlight reddens and the fill shifts as the atmosphere's light does near the horizon, and both
  blend to night blues after sunset ([ATMOSPHERE.md](ATMOSPHERE.md)).
- `?time=0.27` in the address pins the time of day (here, just after sunrise), to look at one time.
- What the engine does not light follows the ground's light so it darkens with it. Custom shaders
  drawn on or over the terrain (grass, water, skid marks) light themselves with `GROUND_LIGHT_WGSL`
  (`render/groundlight.ts`): the sun by the ground's share of it (`groundShare`), the hemisphere and point lights. Grass
  also takes the sun's shadow (`ShaderMaterial({ shadows: true })`, one tap). Unlit particles and smoke
  are tinted as they are born by `Sky.tint` (`Scene.groundLight`): the light on flat ground against
  noon's per channel, white at noon and dark blue at midnight.

The sun's shadow map is a square orthographic frustum centred on the camera's target, lowered towards
the ground under it by up to 30 m (`sunOver`, `SHADOW_DROP_MAX`): seen from the sun, the ground under
an aircraft lies well off to one side of it, so a map centred on the aircraft itself covered the ground
beside the view and left half of a look straight down to the far shadows. Lowered no further, the
aircraft's own shadow stays in the sharp middle of the map. With far
shadows on, the sun's horizon over a wider square round the camera carries the shadows on past it
(see "Far shadows" below). The map is kept still:

- **Against moving.** Its centre is snapped to whole texels in the light's view, so the edges
  do not crawl as the target moves.
- **Against the sun turning, if asked.** It can be drawn from a direction that follows the sun in
  steps of `SunShadow.step` radians, so edges hold still between steps instead of re-rasterising every
  frame. The game uses 0, following the sun every frame: at 0.001 rad the shadows moved in visible
  ticks of two texels every half second, and the 3×3 filter softens what shimmer the edges show as
  they move. Lighting keeps the live direction; the two never differ by more than the step.

The lookup is moved along the surface normal to avoid acne, and filtered with Castaño's PCF: bilinear
compare taps weighted so the kernel is a smooth tent with no holes, 4 taps over 3×3 texels for a
blur radius up to 2 (classic light) and 9 over 5×5 past it (soft light). The old 3×3 filter spread its
taps two texels apart for soft light, which left gaps, stepped the edges and made them crawl. One-tap
materials (`sunShadowTap`) take one bilinear tap. Transparent meshes cast no shadow; meshes
outside the map's frustum are skipped by it.

The map's shadow gives way over the outer 40% of its square and of its depth range (from 30 to 50 m
across the sun), crossfaded into the far shadows, which fade to light at their own edge, so no shadow
ends in a line. Its edge also softens away from the player: sharp over the inner 15% of the square,
then widening to 6.25 texels (about 30 cm) where that band begins (`SHARP_UNTIL`, `SOFTEST_TEXELS`), so
the near shadows are already nearly as soft as the far ones where the two meet
([SUN-HORIZON.md](SUN-HORIZON.md#how-it-is-read-sunshadowwgslts)). Wider than 3×3, the 5×5 filter is
spread to the width. That is as far as it spreads: the 3×3 filter's 4 taps spread apart left gaps
that showed as stripes along a soft edge at any spread, and the 5×5 one's past a quarter further apart.
It cost nothing measurable (`vindeln`, forest and vista, against the fixed filter).

A penumbra that widened with distance from what casts (PCSS's cheap half, two `textureGather`s for the
casters' depth) was tried as well: 0.01 to 0.02 ms, and it added little to see, so it went.


## Soft-lighting options

Five independent switches, in `render/look.ts` (`Look`). The HUD panel in `App.vue` shows them while
the pointer is not captured; `Game.setLook` applies and saves them to `localStorage`
(`ragnarok.look`). Defaults are on, except far shadows, which start off on coarse-pointer (touch)
devices. (Ambient occlusion was removed with the move to the engine: it added little to a
flat-shaded look and cost a second geometry pass.)

The saved choice carries a version (`LOOK_VERSION` in `look.ts`). When a default changes for existing
players, bump it and list the flag in `RESET_ON_BUMP`: older saves then drop that flag, so players
who never chose it get the new default. Ink is listed, so everyone starts with outlines on, including
players who had turned them off; a saved `ao` is ignored.

### Soft light (`soft`)

Swaps the `Palette` (`CLASSIC` ↔ `SOFT` in `look.ts`). Applied by `Scene.setLook`:

| | Classic | Soft |
|---|---|---|
| Sky / fog | `#9fd3f0` | `#b3dcf4` |
| Hemisphere sky / ground | `#dff3ff` / `#6b8f4e` | `#eaf4ff` / `#9bb871` |
| Hemisphere intensity | 1.0 | 1.5 |
| Sun colour / intensity | white / 2.4 | warm `#fff0d6` / 1.8 |
| Tone mapping | none | Neutral |
| Shadow blur radius | 1 | 4 |

The idea: weaker sun and stronger, warmer fill so shaded faces keep colour instead of going grey, and
a tone map that rolls off highlights without shifting hues (Khronos Neutral, chosen over ACES because
it keeps authored toy colours). Switching it off restores the original look exactly.

### Contact shadows (`contact`)

`ContactShadows` (`contact.ts`) is one `InstancedMesh` of up to 128 flat quads textured with a soft
radial falloff, drawn transparent, unlit and without depth writes. Each frame `Game` calls `begin()`,
adds one blob per live character and vehicle, then `end()`. A blob is

- placed on the terrain at `(x, z)`, lifted 4 cm to avoid z-fighting (plus a depth bias),
- tilted to the terrain's slope from four height samples,
- sized from the vehicle's chassis half extents (`halfExtentsOf`), 0.6 m for a character,
- turned to the vehicle's yaw, and
- shrunk with height above the ground and gone by 24 m, so a helicopter does not leave a blob far
  below it.

It only knows the terrain height, so someone on a roof gets their blob on the ground beneath, hidden.
It is a separate thing from the sun's shadow: the shadow map is too coarse and offset to ground small
objects, the blob darkens the spot right under them.

### Ink outlines (`ink`)

Part of the engine's output pass (`engine/src/passes/output.wgsl.ts`), not a pass of its own: it reads
the scene's depth while the frame is converted for the screen. It draws a dark line wherever the
picture's depth bends sharply: a silhouette (a tree against the sky, a car against the grass) or an
edge where one thing sits in front of another. Each pixel's view depth is compared with its four
neighbours, `width` CSS pixels (1.2) away (further where the pen's line swells). The test is the second difference, `l + r − 2c` and
`d + u − 2c`, relative to the pixel's own depth, against a threshold of 0.05. A smooth surface, even a
long slope of ground seen at a low angle, changes its rate but does not bend, so it stays clear of
ink. The line darkens whatever it is drawn over (to 30% of its brightness, blended at 60%) rather than
painting a fixed colour, so the outline keeps the hue of what it outlines.

Things to know:

- **Only silhouettes and depth jumps are outlined.** Creases with no depth change, such as the seam
  of a box, are not, so the lines come from geometry, not from normals.
- **Overlays and effects have no depth**, so they get no ink and do not break an outline.
- **The line is a pen's.** It fades with distance (`fade`), strays, swells and runs dry (`waver`), and
  the "Pen hatching" option (`hatch`) shades shadows with strokes: see [GLOW.md](GLOW.md).
- `Ink` (`darken`, `strength`, `threshold`, `width`, `fade`, `waver`, `hatch`) is a plain object on
  the scene; `Scene.setLook` sets it to `null` when the option is off, which skips the work in the shader.

### Far shadows (`far`)

Carries the sun's shadow on past the near map, from the sun's horizon over the heights round the
camera: a top-down map of how high the casters that hold still stand, and from it, for each of its
texels, how high a point must stand there to see the sun and how far off what hides it is, which
softens the shadow's edge with distance as a penumbra does. A height-field distance-field shadow:
[SUN-HORIZON.md](SUN-HORIZON.md) has how it is made, read and what it costs.

| | |
|---|---|
| Square side | 1024 m (`SHADOW_FAR` in `scene.ts`), round the camera |
| Maps (high / medium / low) | 1024² / 1024² / 512² (`shadowFar`) |
| Casters | what has held still since the map was last drawn, trees at their crudest shadow, nothing under 1.5 m |
| Height map drawn | every 60 frames (`farEvery`), or when the camera has gone 128 m |
| Horizon worked out | when the height map is drawn, or the sun has turned 0.002 rad |
| Looked up | past the near map's square only, four texels |

It costs about 0.01 ms a frame on `vindeln` against 0.03 to 0.07 ms for the old far map (a 600 m
square drawn from the sun at 2048², every fourth frame), and 0.3 to 0.4 ms on the frame its maps are
made, once a second at most. It sees only the tops of things: what is under a bridge or an eave is not
shaded by it, and thin things cast nothing, all of it 45 m or more off.

## The gunsight

`GunSightView` (`gunsight.ts`) is a tank gunner's reticle: a crosshair along the barrel with a ladder
of range marks. Its parts are meshes with `overlay = true`: the engine draws them in a pass after the
effects pass, ignoring depth, so smoke or a wall in front never hides them. They are laid out in view
space under one group that `follow(camera)` puts on the camera each frame (`Scene.render` does it), so
the reticle is "in front of the camera at distance 1" exactly as the old overlay camera had it. The
ladder's bars are pooled, so a frame makes no new meshes.

## Performance notes

Measured in Chrome on a real GPU (Metal), 60 fps, the default look (soft, contact shadows, far
shadows and ink on), the same spot of the same world with no server connected, `?perf` readout:

| | master (three, WebGL) | engine |
|---|---|---|
| draw calls | 315 | 70 (18 of them the shadow pass) |
| triangles | 927k | 936k |
| renderer CPU time | 0.76 ms/frame | 0.29 ms/frame |
| GPU time by pass | n/a | shadow 0.8, main 1.1, effects 0.7, output 0.9 ms |

With a server and a crowd master measured about 840 draws and 1.25 ms (see the notes on the WebGPU
port, below); the engine's cost scales with the number of changed objects, not drawn ones. The
readout (F3, or `?perf`) shows draw calls, triangles, object records and how many were rewritten that
frame, materials, pipelines, and GPU milliseconds per pass when the browser exposes timestamp queries.

- Draw calls are kept down by instancing (trees, blobs, characters of one model), by building each
  tile's buildings as one mesh with a colour per vertex (a solo view went from 197 draws to 70, the
  shadow pass from 106 to 18), and by `parseModel(..., { merge: true })` for the tanks, walker,
  helicopter and planes. A node's lit, opaque pieces are joined into one vertex-coloured mesh, and
  parts with identical geometry (a tank's fourteen wheels) share one copy so they instance across
  every vehicle of the type. `paint`, glass and lamps stay separate, and the nodes stay, so the parts
  the game moves by name still move. With a server and a full set of vehicles in view that took the
  dev world from about 390 draws (250 of them shadow) to about 240 (120 shadow). Cars are merged too,
  keeping their tail lights (`red`) and windows apart as well, which `carwear.ts` swaps for broken and
  cracked ones. Its dents and cut-out panels work on a merged part as on any other, a panel taking its
  vertex colours with it. A period car went from 23–31 meshes to 14–16, and its four wheels to one
  geometry a side. With 100 cars driving round (`frame-bench.mjs --scenario chaos --cars 100`) the
  render took 2.0–2.2 ms a frame at the median rather than 2.4–2.6, and the whole frame's work 4.8–5.3 ms
  rather than 5.4–5.9. Different models sharing a wheel would save only some two draws a model in
  view, as the time left goes on each car's meshes and not its draws; a far tier for cars, drawn as
  whole instanced cars as the far soldiers are (FAR-CROWD.md), is what would cut that. Not done: render bundles per tile, a
  cached shadow map for static casters, and GPU culling (instances with `levels` are culled one by one
  on the CPU).
- **Fewer triangles far off.** Pixels, not triangles, set the frame on Apple's tiled GPUs, but not on
  every GPU the game is played on, so what the fog half hides past 150 m is drawn from less:
  - A tile's buildings past 200 m (`SHELL_RANGE`, 20 m of hysteresis) are shells
    (`shell_mesh` in `crates/worldmesh/src/buildings`): each one's own walls and roof from the look, in
    its colours and patterns, without the window cuts, reveals, frames, eaves, chimneys and rooms. That
    is about 30 triangles a house against about 1,600 whole: an Umeå tile's buildings average 32k
    triangles whole and 430 as shells, and the busiest 165k and 620. The glass is the same either way
    (its panes stand 5 cm out from the wall, so they still show on a shell, and are lit after dark).
    The worker makes the other mesh when a tile crosses the line (`WorldView.reshell`), and a tile
    that arrives has its levels looked at again from where the viewer is then.
  - The terrain gets a fourth level, 1 m of error past 380 m (above), and a tile's roads and rails are
    draped every 4 m instead of every metre from the second level on, past 150 m (`RIBBON_STEPS`):
    23k ribbon triangles a tile on average down to 3k, the busiest 79k down to 10k.
  - Rocks are carved from coarser spheres past 60 and 150 m (80 and 20 triangles, against 320 near),
    with the same cuts and bumps, so a rock keeps its shape; its shadow is drawn from the 80.
  - The readout shows the shadow maps' share of the triangles. In headless Chrome on the Umeå world, a
    view across lawns to houses 100 to 400 m off went from 2,426k triangles to 1,774k with no change
    to be seen, and one in the busiest tile, where most of what is drawn is near, from 1,808k to
    1,458k. The near shadow maps hold only near things, and are unchanged.
- A hurt building with a look is redrawn whole when it changes, in Rust (`Hurt::fracture` in
  `crates/worldmesh/src/buildings/fracture.rs`, through `hurtlook.ts`), in a worker of its own
  (`look.worker.ts`, driven by `LookWorker` in `lookworker.ts`), not on the main thread. The worker is
  told each building once, its own triangles of the look with its footprint, yards and rooms
  (`lookSlice`) and its cells (`Shell.flags`), and keeps the Rust's `HurtBuilding` for it, with its
  facade, windows, overhang and details worked out once; then it is told only what is gone from it; it hands back the mesh packed in the renderer's layout, flat normals, bounds and all, by the Rust (`worldmesh::packed`, to the byte as `computeNormals` and `packVertices` packed it), without a copy. One redraw
  of a building is out at a time, and what changes meanwhile goes in the next, so a barrage never
  queues work. A building hit while whole is drawn whole by its tile until its first look is back
  (`BuildingDamage.onShown`), so it never vanishes; a hole shows a frame or two late, under the dust.
  Without workers (tests) it is redrawn on the main thread, at the end of the frame. The redraw's cost
  grows with the building and its holes: on an M-series Mac a 2,235-cell house at Kläppudden takes 15 to
  27 ms (it was 51 to 107 ms), about 70 to 110 ms with the CPU slowed four times as a low-end laptop's
  would be. Most of what was saved was soot (only cells within two of a hole are searched), and the
  hole's edges and cracks looked up by grid cell rather than against every other edge and piece. With
  the CPU slowed four times, a machine gun or three rounds a frame into the big house hold 60 fps (they
  dropped it to 10 to 20 fps on the main thread), and so does a barrage of shells on six houses; what
  is left of a hit on the main thread is the collider (about 3 ms at that speed), the falling sections
  (`lookChunk`, up to 12 ms when a big one comes down) and the rubble heap (3 to 6 ms). Pieces lying
  about cost a draw each that is not a shared shard shape: about 110 more draws for some 750 pieces,
  gone 30 s after they land.
- The Rust redraw was made faster again on the biggest house of Umeå (101 redraws as 60 tank shells
  take 37% of it, up to 119,000 corners a redraw), with every redraw's bytes unchanged:
  - The soot search reads, for each cell, a five-bit mask of which cells of its row are gone, built
    once a redraw, rather than looking at all 125 cells round each corner. It ran 63 steps a corner.
  - What files pieces and edges by cell (`Buckets`) is laid out flat over the building's grid rather
    than a hash map of lists, and the maps keyed by cell or corner hash with Fx's hash, not SipHash.
  - Corners are worked out once a polygon on the stack, not in two lists per polygon, the soup is
    given room for the last redraw's size, and slicing no longer clones each piece's polygon.
  - The worker no longer works out the normals and bounds and packs in JavaScript (1.6 and 2.8 ms a
    redraw): the Rust writes each polygon's fan straight in the renderer's layout as it draws it
    (`Hurt::fracture_packed`, `worldmesh::packed::Packer`), each corner encoded once and each triangle
    given its own normal. That is 0.9 ms a redraw less than packing the soup after, natively, and
    about the same in WebAssembly, where the 64 bytes a corner cost what the pass after did.
  - Slicing on one stack of corners rather than a list for each half of each cut measured no faster,
    natively or in WebAssembly: its time is each piece's box and the cut, not allocation.

  Natively a redraw went from 14.2 to 9.5 ms. In the worker (WebAssembly in Node, the `wasm-dev`
  build), a redraw with its sections, packed, went from about 26 ms to 17.7 ms. `cargo test --release
  -p worldmesh -- --ignored --nocapture fracture_cost` times each stage of it from the asks
  `destruction.bench` dumps (`BENCH_DUMP`), with a checksum of the soups, and checks the packed redraw
  against the soup packed after. What is left is
  slicing (2.8 ms), the outline (1.5 ms) and the rooms (1.7 ms), each in proportion to the hole.
- Trees were nine tenths of the frame's triangles. At the spawn of `bussjobanan` (27,500 trees loaded in
  18 tiles, quality high) a frame was 4.59 M triangles, 4.3 M of them trees: 2.6 M in the shadow pass
  and 1.7 M in the main one, since a tile's trees were drawn whole and at full detail however far off.
  With a shape and a culling test per tree it is 0.63 M, for about 0.3 ms more of the renderer's CPU
  time on an M-series Mac (the loop over the trees of tiles within 300 m). Impostors (2 triangles a
  tree from 40 m) keep it about there, but cost pixels instead: at the `docksta` spawn, headless at
  1280 × 720 on an M-series Mac, the main pass is about 3.5 ms against 2.4 ms with the old shapes. Of
  that, about 0.25 ms is the quads themselves (alpha-tested, so the GPU cannot skip hidden ones) and the
  rest is the three pictures' reads and maths. Picking one picture a pixel by a dither cost about half,
  but the pictures are far enough apart that it speckled. Triangles do not go with
  the resolution, so neither adaptive resolution nor a lower pixel ratio helped a GPU that was slow on
  them.
- Pixel ratio is capped at 1.5 at quality high and medium, and the output pass sharpens what the browser
  stretches. On high-resolution screens the cost is pixels, not draws: see
  [GPU-PERFORMANCE.md](GPU-PERFORMANCE.md) for the benchmark (`client/scripts/gpu-bench.mjs`), the
  multisampled image that no longer leaves the tile, and the trees' depth pre-pass.
- The expensive options are pen hatching and ink (one full-screen depth read, most of the output
  pass). Far shadows used to be one of them (a 4096 map); they are off by default on touch devices.
- Everything here is a rendering concern only: none of it touches the simulation, so options can be
  changed at any time without affecting prediction or the server.

## History: why an engine

The client began on three.js's `WebGLRenderer` (this document's earlier versions). A port to three's
`WebGPURenderer` (branch `webgpu-renderer`, commit `77673b6`) worked but spent about twice master's
renderer CPU time: three walks the scene graph every frame, keeps a material and bind groups per
object, and makes a handful of native calls per draw, none of which a straight port avoids. That
branch is kept as a reference.

The engine replaces it by design: persistent per-object records, a material table, one geometry
arena, automatic instancing and GPU-side effects, as described in [engine/README.md](../engine/README.md).
Its own README gives the benchmark against three's two renderers, from when a comparison example was kept.

## Measuring, and traps

- `engine/scripts/inspect.mjs <url> [waitMs] [screenshot.png]` opens a page in headless Chrome on the
  real GPU, prints console errors and the page's stats and saves a screenshot. `EVAL="js"` runs a
  script in the page first (the game exposes `window.__game` in dev), which is how effects, damage
  numbers and the gunsight were checked.
- Compare builds on the same scene. Tile streaming follows the player, whose spawn comes from the
  server, so a client with no server connection draws different content and its numbers mean nothing
  against a connected one. The server only accepts the dev origins `localhost:5173` and
  `127.0.0.1:5173`.
- Headless Chrome with software rendering is about 100× too slow for timings. Use a real GPU.
- A pass that averages the HDR image must make each read safe first. One pixel that is not a number,
  or is infinite (a division by zero, an overflow of half precision), became a white blob through the
  bloom pass there once was, and a negative infinity a black rectangle a third of the screen wide: it
  averaged 13 taps before it clamped, `-inf × 0` is NaN, and halving mips carry it everywhere. The
  exposure meter and the shafts' mask read through `finite` (`passes/finite.wgsl.ts`), NaN and −∞ as black and +∞ as their brightest. The bad
  pixel itself is still drawn (black); the odd stray one turns up now and then, most after switching from
  high to low quality mid-game, and is not worth hunting.
- Memory is measured by `client/scripts/mem-bench.mjs` ([MEMORY.md](MEMORY.md)). A mesh or texture made
  with `uploadOnce` lets its arrays go once the GPU has them: it cannot be changed after (but for
  `Geometry.collapseRange`), and it is not uploaded to a new device. Whoever makes one must make it
  again when the renderer is replaced (`Scene.onRendererReplaced`), as the tiles and the trees'
  impostors are.
- A new renderer (the multisampling changed, or the device was lost) is a new device, and its first
  frame is where what crosses devices goes wrong. Two faults were found by switching quality beside
  water: the wave field destroyed the wake map's placeholder in the frame whose bind group held it,
  so the whole frame was refused ("Destroyed texture used in a submit") and what it made once was
  lost (the sky's tables: a black sky); and the refined water mesh, whose arrays are let go, was
  given no room in the new arena and wrote its vertices at its old place in it, over other meshes
  (shards across the ground and the water). A texture goes after the submit, and a geometry filled
  on the GPU says so (`Geometry.gpuFilled`). To check: stand by a lake, `__game.setQuality('low')`
  then `'high'`, with `console.error` watched.
- Two dev servers sharing one `node_modules` share Vite's dependency cache; give the second its own
  `cacheDir`, or the two builds' dependency bundles clash.
- GPU timings come from `client/scripts/gpu-bench.mjs`
  ([GPU-PERFORMANCE.md](GPU-PERFORMANCE.md)). Headless Metal's per-pass timestamps are misattributed:
  a quarter-size pass can show 2.7 ms. Time whole frames to `onSubmittedWorkDone`, with the thing on
  and off alternately.
- On a heavy world (Kläppudden) at device scale 2, both the page's screenshot and reading the canvas
  back wedge headless Chrome. Time with `--no-shots`, and take pictures at `--scale 1`.
- Editing the client while a headless run is going can make Vite reload the page under it. The
  DevTools replies in flight are then lost, so the bench gives up on each after two minutes.
- WGSL traps:
  - `select(a, b, c)` works out both `a` and `b`. Choose between two costly things with `if`.
  - A `discard` anywhere in a shader costs every pixel drawn with it a tiled GPU's hidden-surface
    removal, even behind a test that is never true, or a false `override` constant. Keep it out of
    the text of the main view's shaders ([GPU-PERFORMANCE.md](GPU-PERFORMANCE.md), step 8).
  - A NaN that the Mac never shows can still be black on another GPU. `normalize` of a zero vector,
    and a share divided by a coverage of nothing, drew black specks along every far treeline and blots
    in the water's mirror on an NVIDIA card (Windows, D3D12): a far tree impostor kept samples of
    pixels whose middle missed it. To find one, mark the HDR image's non-finite pixels magenta in
    `passes/output.wgsl.ts` (test the bits as `finite` does), then hide meshes until they go.
  - `from` is a reserved word.
  - A variable named `length` (or another builtin's name) shadows the builtin for the rest of its
    scope.
  - Code that shaders share goes in `COMMON_WGSL` (or a file it includes), or materials compiled
    without it fail.
  - The vertex stage's storage buffers are all spent at WebGPU's default of 8: the scene group has
    six, and the particles' pipeline binds two more of its own. The scar list reaches the vertex stage
    only on a device with a higher `maxStorageBuffersPerShaderStage`. Give any other new scene
    binding `FRAGMENT` visibility, or the particle pipeline fails to build on a default device.
  - The sky's functions (`sky.wgsl.ts`) use no derivatives, so the panorama's compute pass can call
    them. Keep `dpdx`/`fwidth` out of them, and pass a mip level in instead.

## Scars: damage on a mesh's own surface

Rounds that strike a vehicle leave **scars** (`engine/src/scene/scars.ts`, [HULL-DAMAGE.md](HULL-DAMAGE.md)):
dents, soot and char, holes ringed with blued steel, gouges to bare metal, and the glow of a fresh hit.
They are not decal meshes. A mesh given a slot (`Mesh.scars`, written to the free `misc.w` of its
object record) has its slot's scars worked out by the standard shader itself (`scars.wgsl.ts`):

- **The list.** `Scene.scars` is a pool of 512 slots, one per damaged mesh, of 24 scars each. The
  first 6 are a ring for bullets' chips, so a machine gun's hail never wipes out a shell's dent. Each
  scar is three `vec4`s: where it is and its reach, the way the round came, then its style flags,
  birth time and dent depth. It is uploaded slot by slot when changed, at group 0 binding 13.
- **In the mesh's frame.** The pixel's position is taken back into the object's frame with
  `toObject` (no matrix inverse: the axes are square), so scars ride a turret or a Titan's arm.
- **Dents.** Where the device allows the vertex stage a ninth storage buffer (`Renderer.vertexScars`:
  the renderer asks for it when the adapter has it), `scarDent` presses the vertices in. Everywhere,
  the shading draws the dent too, because the light's gentle fall-off barely shows a slight tilt of
  the normal: its slope tips the normal, its bowl is shaded darker, and its slope against the sun is
  shaded directly (`SCAR_RELIEF`). A low-poly face has few vertices to press, so the shading carries
  most of a dent there.
- **Cost.** It is paid only by a scarred mesh's pixels, and its noise only where a scar reaches. A
  Titan scarred all over and filling a 2268×1258 frame cost 0.28 ms (3.43 against 3.15 ms, timed
  alternately with the scars on and off).

## The HUD

Everything shown while playing (crosshair, health, hotbar, gauges, speedometer, minimap, kill feed,
scoreboard, notices, scope, drone feed) is drawn by the renderer, not as page elements. The page
(`App.vue`) keeps only what is clicked or tapped: the click-to-play screen, the graphics toggles, the
banners, the touch controls and invisible tap targets over the drawn hotbar.

- **Engine:** `HudLayer` (`engine/src/hud/layer.ts`) is a list of 2D sprites in CSS pixels from the
  top-left: a colour, an optional texture and uv rect, a rotation. `Renderer.hud` is drawn by the
  `hud` pass after the output pass, straight onto the canvas, so it is not tone mapped or inked,
  and is emptied after drawing. Consecutive sprites sharing a texture are one instanced draw. Colours
  and textures are taken as sRGB and blended as a web page does: make HUD textures with `srgb: false`.
- **Client:** `client/src/hud/`. `Game.report()` builds `HudStats` every frame and `InGameHud.draw`
  lays it out (`aim.ts` crosshair, scope, hit marker, drone feed, vignettes; `panels.ts` text panels;
  `gauges.ts` health, body map, hotbar, bars, vehicle health and speedometer; `map.ts` the map
  pictures). `Painter` (`paint.ts`) gives rounded boxes (a disc cut into nine), bars, rings, lines and
  text; text is drawn once per string on a canvas and kept in a least-recently-used `TextCache`.
  Shapes quads cannot make (the hit marker, the body map, the minimap) are a `CanvasSprite`, redrawn
  only when what they show changes.
- **The held phone** (`render/heldphone.ts`, M and T, [PHONE.md](PHONE.md)) is not HUD but scene: a phone
  in two gloved hands in view space, made of meshes with `held = true`. Those are drawn at the end of the
  main pass ignoring the scene's depth but writing their own, so a wall never cuts them, effects behind
  stay behind, and the ink outlines the phone rather than drawing the scene's edges over it. It is built
  at life size and drawn 2.6 times as large and as far off, beyond the camera's near plane. Its screen is
  a 540 × 1080 canvas texture the phone's apps draw on (`phone/`), redrawn when something changes or
  8 times a second. The view eases into first person at the eyes while it is up.

## A headset's two eyes

`Renderer.renderEye(scene, camera, target)` draws the whole frame into part of a texture that is not the canvas: one eye of a VR headset ([VR.md](VR.md)). It is `render` with three differences:

- the last pass draws into `target.view` at `target.x, y`, at the size `setSize` was last given, and keeps what is there already for an eye after the first;
- an eye after the first (`target.again`) keeps the first's shadow map and exposure;
- the camera's `lens`, when set, is its projection in place of the one `fov` and `aspect` make.

The canvas's path does none of this and costs what it did.

## Adding to the pipeline

- **A new model or effect:** add its root to the scene in `Game`'s constructor. Make its materials
  with `litMaterial()` from `lit.ts` to match, set `castShadow` on anything that should cast, and
  call `material.needsUpdate()` after changing a material's colour or opacity. A glTF goes through
  `parseModel` (`models.ts`), which swaps in lit materials and keeps their names.
- **A new short-lived effect:** a `Particles.spawn` for anything round in the air (flash, spark,
  fire, smoke; give smoke that lasts `turbulence` and `wind: 1`, never a wind of its own in its velocity); a `Flash` (`FlashEffects.spawn`) for a streak or a ground ring, which cost nothing per frame; a ribbon (`ProjectileTrails.follow`) for a trail behind something that
  moves; `scene.lights.flash` to light the surroundings. Avoid spawning meshes per event.
- **Something that must never be hidden** (a reticle, a marker): a mesh with `overlay = true` and a
  `blend: 'alpha'` material. It ignores depth and sorts by `renderOrder`.
- **Something held in front of the eyes** (a first-person item): meshes with `held = true`, in a group
  that follows the camera, as `HeldPhoneView` does.
- **A new HUD element:** a field in `HudStats` filled in `Game.report()`, drawn in one of the files in
  `client/src/hud/` with the `Painter`. Not a page element.
- **A new look option:** add a field to `Look` and `defaultLook`, apply it in `Scene.setLook`, and add
  a row to `LOOKS` in `App.vue`.
- **Palette tuning:** edit `SOFT` / `CLASSIC` in `look.ts`.
- **A new engine feature** goes in `engine/`, with a test or an example page; the engine must not
  import from the game.
