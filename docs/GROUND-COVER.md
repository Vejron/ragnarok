# Ground cover

What covers the ground between the buildings and the water: the colour of each kind of ground, the edges
where one meets another, bare rock, the grass, the forest's floor, gardens, wheat on the farmland, and the
roads. Water and its shores are in [WATER.md](WATER.md), trees and rocks in [WORLD.md](WORLD.md), craters
and scorch in [DESTRUCTION.md](DESTRUCTION.md).

Almost all of it is the client's and for show. The server knows a tile's covers, its roads and where wheat
stands, and nothing of the grass, plants or paint; wheat is what matters in play, since it hides people
([Crops](#crops)). Where each part is made:

- **The importer** (`crates/osm-import`) decides the covers, bends their edges, lays roads, lanes, paint
  and guard rails, and sows the crops.
- **`crates/worldmesh/src/ground`** makes a tile's rasters for both clients: what lies under each cell
  (`surface.rs`), the fray of natural edges (`mod.rs`), the grass mask (`grass.rs`), the forest's stands
  (`forest.rs`) and the gardens' plan (`gardens.rs`). The browser's tile worker asks for them all at once
  through the WASM (`client/src/render/groundrasters.ts`).
- **The painted cover.** The browser paints it on a canvas (`paintCover` in
  `client/src/render/terrainmesh.ts`), the Quest a texel at a time (`crates/worldmesh/src/ground/paint.rs`),
  both from the same colours and layers (`looks::paint`).
- **Roads** are ribboned in Rust (`crates/worldmesh/src/ribbons/roads.rs`) and drawn by the asphalt shader
  (`engine/src/materials/asphalt.wgsl.ts`).
- **What stands on the ground** is built on the browser's main thread about the camera
  (`client/src/render/turf.ts`, `grass.ts`, `forestfloor.ts`, `gardens.ts`, `croplid.ts`).

## Covers

Each cover is a `COVER_*` in `crates/shared/src/world.rs`, chosen from OpenStreetMap's tags by `cover_kind`
(`crates/osm-import/src/assemble.rs`) and painted in the order `cover_rank` gives. An orienteering map's
areas map onto the same covers ([WORLD.md](WORLD.md#orienteering-maps)).

- **Bare rock** (`natural=bare_rock`, an orienteering map's rock and cliffs) is `COVER_ROCK`, granite slab.
  No bush is scattered on it (`props.rs`).
- **Residential land** is `COVER_GARDEN`, lawn. `COVER_URBAN` is the paving round shops, schools and
  garages.
- **A car park** (`amenity=parking` as an area) is `COVER_ASPHALT`, whatever land use it also carries, and
  `SURFACE_ASPHALT` to tyres and boots. An underground, multi-storey or rooftop one is left out. It is
  painted after gardens and parks (a car park usually lies in one) and before water and marsh.
- **Farmland** (`COVER_FARM`) grows wheat where it is a field ([Crops](#crops)), and **woods**
  (`COVER_WOOD`) take the floor of their trees ([The forest's floor](#the-forests-floor)).

A local extract indexed before rock and car parks were read must be indexed again with `--fetch-osm`.

A car park is drawn as the roads are: `roadRibbons` lays it as a sheet in the roads' asphalt (`Layer.area`,
in bands a metre deep so it keeps to the ground), over worn paths and under paved roads. Car parks and paved
roads are one surface (`Reach`): no shoulder or crumbled edge where they meet or where a tile's border cuts
them. The cover under it is painted the asphalt's colour (`DECK_ASPHALT`), which is what shows under snow.

## Painted colour and layers

`COVER_COLORS` (from `cover_colour` in `paint.rs`) is each cover's colour as seen from standing height, not
a map's: a forest's floor the dark green and brown of moss and needles, a meadow a dull green, rock a cool
grey. The minimap keeps its map colours.

Over the flat colour `paintCover` lays each cover's layers (`COVER_LAYERS`): a small repeating noise tile
(`layerNoise`) filled into the outline as a pattern anchored to world metres, so a patch runs on into the
next tile. A layer lightens and darkens the ground or lays patches of a tint: drier grass in a meadow, moss
and bare needles in a wood, worn patches on a lawn, and on rock paler and darker stone, lichen and a
granite's pink. In a garden each house has `APRON_WIDTH` (2 m) of gravel round its walls. The ground darkens
at the foot of walls and under lone trees (`FOOT_SHADE`, `TREE_SHADE`), and the baked tone (`toneOf` in
`client/src/render/shade.ts`) adds hillshade, which makes the 1 m relief read on a slab.

All of it is in the cover texture, so it costs nothing a frame and is what the ground looks like far off.
The browser's texture is 4 texels a metre, so nothing painted is finer than about half a metre.

## Natural edges

OpenStreetMap traces a wood as it traces a car park, with straight sides and sharp corners. Four things
make natural edges curve, wander and fray, each at its own scale.

- **Bent outlines.** `crates/osm-import/src/edges.rs` rounds and bends the outline of every cover of ground
  left to itself (`edges::is_wild`: wood, scrub, heath, grassland, sand, beach, rock, wetland, meadow) by
  the noise that bends the shores (`shoreline::roughen`, [WATER.md](WATER.md#natural-outlines)), so a wood
  at a lake moves with its shore. The bending fades out near anything man-made (`Hard::strength`): none
  within 1 m of a road, a wall, a field, a garden, paving or a golf course, full at 9 m. A corner is rounded
  only where every outline through it runs on to the same neighbours, so a wood and the heath sharing its
  edge bend it alike.
- **Rock spreads onto rough ground.** Each point of a rock outline moves out, in 0.5 m steps up to 4 m,
  while the ground is steeper than 25° or a knoll 20 cm above its surroundings. Rock only grows and is
  painted over its neighbour, so no gap opens.
- **Frayed lines.** `fray_moves` (`crates/worldmesh/src/ground/mod.rs`): each texel within 1.45 m of a line
  where natural covers meet may take the cover of a texel that far off, by a noise of wavelengths 4, 1.5 and
  0.5 m. Gardens, fields, paving and golf never fray. The paint, the rock and marsh masks (`cover_mask`) and
  the grass mask take the same moves, so rock joints and blades stop where the painted edge does. It fades
  out within 1.5 m of a tile's edge, since a tile has only its own covers.
- **Growth at a wood's edge.** `props::edge_scatter` stands, every 3 m along a wood's outline and 7 times in
  10, a shrub or (one in four) a young birch 2.5 to 5 m tall, up to 2 m inside or 4 m out. None where the
  edge runs along something man-made or where the laser's trees already stand, nor in France or inside an
  orienteering map.

## Rock near the eye

Close up the painted texture is soft, so the terrain's shader draws rock's detail
(`engine/src/materials/rock.wgsl.ts`, `MAT_ROCK`, only on tiles with rock), where the stones texture's
alpha (`client/src/render/stones.ts`) says the ground is rock:

- **Joints**: two sets of wandering cracks a few metres apart, broken off in places, with earth and moss in
  them, never thinner than a pixel.
- **Crusts of lichen** a hand or two across, and **grain** a few centimetres across that tips the normal.
- **The waterline's dark zone**, 0.25 to 1.1 m above the water (from the shore height in the stones
  texture's blue), at any distance.

All but the dark zone are gone once a pixel spans 12 cm (`ROCK_FAR`), and they lighten as much as they
darken, so rock does not change tone or shimmer with distance. It costs about 0.2 ms with the screen full
of rock. Snow needs nothing of its own: it lies on the flat and leaves steep rock bare.

## Turf

Grass on lawns, parks, meadows and forest floors is a soft, even carpet of 320 fine curved blades a square
metre near the eye, combed in swathes (`client/src/render/turf.ts`). It hides no one.

### Blades made by the vertex shader

No blade is built on the CPU. One geometry of blades in a 2 m cell (`cellGeometry`) is drawn at every cell
round the camera, an `InstancedMesh` with a cell an instance. A vertex carries only its root's place in the
cell, its side, its height up the blade, the blade's rank and a draw; the vertex shader
(`TURF_VERTEX_WGSL`) builds the blade, and a hash of where the root falls gives its facing, height, width
and tone, and moves the root up to 15 cm off the cell's pattern, whose rows would show far off. Heights and
tones differ little from blade to blade, and most of a blade's droop is its swathe's: a smooth direction,
fixed to the ground, that turns over a few metres. The swathes keep still; only the wind moves the blades.

`TurfField` tells the shader about the ground: two 160 × 160 textures, a sample every half metre, 80 m
across, addressed by wrapping as the camera moves. `heights` holds the ground's height in three bytes and
how tall the grass grows in the fourth; `colours` the blades' colour, of which a blade takes one of the
two nearest by its draw, so blades of two covers mingle. On meadows, parks, lawns and the plain wood's floor that
is the colour the ground is painted there, drifts and pale patches too (`groundColorAt` in `terrainmesh.ts`). A tile arriving or a crater dug refills that much
of it (`Grass.onChange`). The height is by the cover (`turfHeight`): a lawn 9 cm, a park 16 cm, a meadow 20
to 46 cm by its patches, a forest floor about 10 to 26 cm.

### The grass mask

`grassMask` (`crates/worldmesh/src/ground/grass.rs`, read through `Grass.growsAt`) says what grows where,
drawn in the tile worker from the outlines that paint the ground on a `GRASS_CELL` (0.5 m) grid, so the
turf ends within a quarter of a metre of a path's or wall's painted edge. Nothing grows on roads, paths,
rock, in craters or under a boulder. Each cell's shade names the grass (`GARDEN_SHADE`, the forest floors'
`FLOOR_SHADES`, the marsh's). It is kept as runs of one shade a row (`PackedGrassMask`), some 15 to 40 KB a
tile. The physics' surface grid (`SURFACE_CELL`, 2 m) is separate.

### Thinning with distance

Every blade has a rank. Within `full` metres all show; past it only those ranked under
(full / distance)², the ones near the cut shrinking while the rest grow up to three times wider, and from
72% of `far` the last shrink to nothing. A cell further off is drawn with a geometry of only the first
blades with fewer segments (`InstancedMesh.levels`), taking over where the thinning has left no more than it
holds (`levelFrom`), so nothing pops. `TURF_FULL` is 320 blades a square metre to 6 m, gone by 34 m;
`TURF_LITE` (medium and low) 140, to 5 m, gone by 22 m.

### The grain of the ground

Where blades are thin, gone or kept off, and on all ground without grass, the terrain's shader lays a grain
over the cover's colour (`engine/src/materials/grain.wgsl.ts`, `Material.grain`). It is two pictures that repeat,
each texel with how the ground tips there, how light it is and which way its colour leans: tufts of grass over
dark gaps, for ground whose colour is green over red and blue, and soil in clods with stones in it for the rest
and for worn paths. The look worker bakes both in Rust while the world loads (`crates/worldmesh/src/surfaces.rs`,
`render/grain.ts`); until then the ground is plain.

A picture is read at three sizes, 2.4 m, 17 m and 118 m across, turned to each other so that no repeat shows: what
is a blade at the feet is a tuft across the field and a drift of longer grass beyond that, so the ground has
something in it from any distance and from the air. The two larger sizes are read blurred
(`GRAIN_SOFT`): sharp, a stroke of grass looks like a straw a metre long and a stone like a pale disc. Every channel averages to nothing, so far ground
keeps the colour it was painted in. The grain and the cover are read with much anisotropy (8 and 16), or ground seen
along its length is a smear; it costs nothing measurable.

### Shading and wind

`TURF_WGSL` lights the carpet as the ground under it (by the ground's normal, in its shadows), so it shades
as one surface. Over that: 0.82 of its colour at the root to 1.16 at the tip, a low contrast, as more reads as
specks; a warm glow looking into the sun; paler where a gust lays it over; charred where the ground is
(`craterGrass`). Past `full` a blade is shaded more and more as the height whose shade is the ground's own
colour (`TURF_EVEN`, which goes with the root's and tip's shares), so the last blades melt into the painted
ground and no edge shows where they end.

Turf, sedge and wheat move by the same code (`GRASS_LEAN_WGSL`, `writeBends` in `grass.ts`): gusts running
downwind with the game's wind (`Grass.blowing`), parting round whoever walks or drives through, laid flat by
a blast and springing back, flattened round a crater's rim.

The blades are opaque and discard nothing, the cheap kind of triangle on a tile-based GPU: about 0.3 ms with
a lawn filling the view.

## Sedge

A marsh's sedge, reeds and cottongrass are blades that stand apart (`SEDGE` in `client/src/render/grass.ts`),
built on the CPU in square chunks about the camera, each holding only the share of blades its distance can
show (`GRASS_FULL`, `GRASS_LITE`).

## The forest's floor

The ground under trees is the floor of the forest standing there: a pine heath, the moss under spruce or a
birch wood, each painted and grown in its own way, with stumps and mossy stones. Nothing in it is solid.

### Which forest stands where

The importer gives every tree its species (`crates/osm-import/src/species.rs`). `forest_of`
(`crates/worldmesh/src/ground/forest.rs`, reached through `forestOf` in `client/src/render/forest.ts`) counts
a tile's crowns by area on 8 m cells, each with the eight about it, into shares of three stands:

| Stand | Trees | Floor |
|---|---|---|
| `FLOOR_HEATH` | pine | dry and open: lingonberry, heather, reindeer lichen, thin hair-grass |
| `FLOOR_MOSS` | spruce | deep shade: moss, bilberry, hummocks, a few ferns, next to no grass |
| `FLOOR_LEAF` | birch and other broadleaves | grass and ferns, last year's leaves |

Where trees are few the shares shrink and the rest is `FLOOR_MIXED`. A painted texel blends the shares, and
a plant draws one floor by chance against them (`floorAt`), so stands have no line between them. The trees
reach the tile worker as four numbers each (`woodsOf`).

### What is painted and what grows

- **Paint.** `paintFloors` lays each stand's colour and layers (`FLOOR_COLORS`, `FLOOR_LAYERS`) into a wood,
  as opaque as its share: the heath's pale lichen cushions and rust-brown needles, the moss's bright drifts
  and damp hollows, the birch wood's lusher grass and leaves. Every tree drops litter round its foot
  (`LITTER`): a spruce's needles thick and dark, a pine's thin and rusty, a birch's leaves pale.
- **Grass.** Each floor keeps a share of a meadow's blades (`FLOOR_GRASS`): half in a mixed wood, three in
  ten on a heath, one in eight in the moss, all under birch.
- **Dwarf shrubs, cushions and ferns** (`client/src/render/forestfloor.ts`, the `undergrowth` layer): 1.5
  places a square metre, each growing what its floor's table has (`PLANTS`): bilberry, lingonberry or
  heather sprigs, a lichen cushion or moss hummock, or a fern. Shrubs and ferns grow in drifts some ten
  metres across (`driftsAt`).
- **Stumps and stones** (the `deadwood` layer, `TIMBER`): 30 places tried in every 32 m square, a stump at
  about one in eight and a small stone at one in five, most in spruce, moss on what faces up.

Nothing stands where the grass mask says nothing grows, and a crater clears what stood there. In winter the
plants are under the snow and the timber carries snow.

### How it is drawn

A `ChunkLayer` builds each layer on the CPU in square chunks about the camera (16 m for plants, 32 m for
timber), one merged mesh a chunk, two a frame at most, kept only on the GPU (`uploadOnce`). Every vertex
carries its root and the vertex shader shrinks each thing into it with distance: the plants thin as the grass
does (all within 24 m, gone at 48 m), the timber between 100 and 130 m. `FLOOR_LITE` grows half the plants
out to 30 m and the timber to 80 m. All opaque, it costs a few hundredths of a millisecond.

## Gardens

Many houses have a flower bed along the sunny wall and a rhubarb patch at the back. `garden_plan`
(`crates/worldmesh/src/ground/gardens.rs`, through `client/src/render/gardenplan.ts`) plans a tile's gardens,
each thing hashed from where it stands.

| House (`BUILDING_*`) | Bed | Rhubarb |
|---|---|---|
| `FARMHOUSE` | 60% | 65% |
| `PLAIN` | 60% | 30% |
| `VILLA` | 75% | 25% |
| `CABIN` | 15% | 30% |
| `FLATS` | 30% | |

- **The bed** lies along the wall facing south (+z) most squarely, never the front wall (which faces the road),
  if that wall is 3 m or more: 4 to 12 m long, 0.15 to 0.9 m out, painted as dug soil and kept clear of grass,
  with two rows of flower clumps in two or three of `FLOWER_COLORS`.
- **Rhubarb**: one to three plants 3 to 6 m out from the back wall.

A thing grows only on grass, clear of buildings and trees. A building over 700 m² has no garden, nor a house
within 25 m of a grave. `Gardens` (`client/src/render/gardens.ts`) draws the plan with the forest floor's
`ChunkLayer`, flowers thinning past 30 m and all gone by 60 to 80 m (`GARDENS_LITE`: 20 and 55 m); unlike the
floor, gardens cast shadows. A winter world has none.

## Crops

Farmland grows wheat 1.3 m high (`CROP_HEIGHT` in `crates/shared/src/consts.rs`). A crouched or prone soldier
is under it, a standing one shows head and shoulders, and it hides people from players and bots alike.

### Where wheat grows

`Tile::crops` is a 2 m grid laid out as `Tile::stones`, a byte a cell (`CROP_NONE`, `CROP_WHEAT`), baked by
`lay_crops` (`crates/osm-import/src/assemble.rs`) so client and server agree. A cell is sown when its centre is
in a field (`landuse=farmland`, or ISOM 412 cultivated land; `is_field` leaves farmyards, orchards and
nurseries bare) and the cover there is still farmland once woods, parks, marshes and water are painted. A field
stops about 2 m short of every road, path, railway and stream (`CROPS_VERGE`), and clear of water and
buildings; without the verge the lid would close over a path.

### Drawn near and far

- **Stalks.** A second `Grass` grows over the fields (`WHEAT`, masked by `cropMask`): a blade 0.14 m wide with
  a leaf and an ear, 0.9 to 1.1 of `CROP_HEIGHT`, moved by wind, movers, blasts and craters as grass is, so
  walking through wheat gives whoever is in it away. **Its density is the same at every quality**
  (`WHEAT_DENSITY`: 8 a square metre to 25 m, gone at 140 m), or a lower setting would see through it. That
  density is also the lever on memory.
- **Straw.** The ground under the crops is painted straw (`CROP_GROUND_COLOR`) inside the field's polygon, so
  what shows between the stalks is more field.
- **The lid** (`client/src/render/croplid.ts`). Past the stalks a soldier would stand in plain view, so each
  tile's crops make a solid slab 0.95 of `CROP_HEIGHT` high in the ears' colour, its outline where the sown
  share round a point crosses a half (`sownShare`), with skirts to the ground. It lies sunk near the camera and
  rises between 77 and 112 m as the stalks thin. Seen from above it comes nearer: each metre the camera is over
  5 m up counts as 4.5 m further (`LID_EYE`, `LID_PER_HEIGHT`). Its colour is measured to match the stalks on
  screen at 60 to 100 m (`LID_COLOR`): measure it again after changing the wheat's or the straw's colours. It is
  open over craters (`CropLid.dent`), and laid on its own tile's ground, since a neighbour may not have streamed
  in.

### Hiding from the bots

`senses::crop_cover` (`crates/server/src/mechanics/bots/senses.rs`, through `Physics::crop_at`) says how much
of someone in wheat a bot sees, which multiplies its awareness ([BOTS.md](BOTS.md)):

| In wheat | Share seen |
|---|---|
| Standing | 0.5 (`IN_CROP_STANDING`) |
| Crouched and moving | 0.15 (`IN_CROP_MOVING`) |
| Crouched and still, or prone | 0: a bot watching loses them, as behind a wall |

The wheat must also stand 2 m from them toward the bot (`CROP_DEPTH`), so at a field's near edge they are in
plain view. Within 3 m (`CLOSE_IN`) a bot finds them anyway. It does not count in a vehicle, under a parachute,
more than 0.5 m off the ground, or in winter, when fields grow `STUBBLE` with no lid and no straw.

## Roads

Roads are asphalt ribbons laid on the ground, as wide as their tagged lanes, with Swedish white paint and a
steel guard rail (mitträcke) down a fast divided road. Bridges are in [DESTRUCTION.md](DESTRUCTION.md) and
[WORLD.md](WORLD.md); traffic drives by the lanes ([TRAFFIC.md](TRAFFIC.md)).

### Width and lanes

`lanes::style` (`crates/osm-import/src/lanes.rs`) reads a highway's tags; paths and tracks keep their class's
widths (`road_style`).

| Tagged | Width |
|---|---|
| one lane (a one-way street, slip road, carriageway, service road) | 5.5 m (`ONE_LANE`) |
| two lanes or more | lanes × 3.25 m (3 m on a minor road) + 1 m of shoulders |
| a roundabout's ring | at least 6 m (`ROUNDABOUT`) |
| a paved track | 4.5 m |
| a `width` tag | used, within 1 m under and 2 m over the width above |

A road is one-way if tagged `oneway`, or a motorway or roundabout, and then has one lane unless tagged (two on
a motorway). `Road::forward` is how many lanes run the way its points do (`lanes:forward`, else half rounded up,
all on a one-way road), and `Road::one_way` says whether it is one-way at all.

### Paint

`Road::marks` holds the lines (`MARK_*` in `crates/shared/src/world.rs`). A major road is painted unless
`lane_markings=no`, a minor one only with `lane_markings=yes`. Edge lines are dashed 1 m on and 2 m off, solid
on a motorway or motorroad; the centre line dashed 3 m on and 9 m off, solid where overtaking is barred
(`overtaking=no`, or unequal lanes each way); lane lines dashed like the centre. A divided road's carriageway has
no edge line on its rail side (`MARK_NO_LEFT_EDGE`), or a solid one on a slow divided road (`MARK_LEFT_SOLID`).

The asphalt's own shader draws the paint, since a layer over it would fight it over bumpy ground. Each vertex
carries how far along the road it is (from `Road::along`, so dashes run on across tiles), how far right of the
middle, and the half width with the paint packed in (`PROFILE_SCALE`). At a junction the paint stops where
another road's asphalt covers it: `custom.x` holds how deep into the whole paved surface a vertex is (`Reach`),
and where that disagrees with its own road's distance from the middle it is inside another road.

### The guard rail

OSM draws a divided road as two one-way ways and tags no barrier, so `barrier::lay`
(`crates/osm-import/src/barrier.rs`) infers the rail. Every 4 m along a one-way motorway, trunk, primary or
secondary carriageway (not a slip road, roundabout or tunnel) it looks for another heading the other way, on its
left, within 30 m. Where both are fast (motorway, trunk, motorroad, `maxspeed` 70 or more, or a primary road with
none), the rail stands midway between their inner edges, stopping 20 m short of any junction, on bridges and in
tunnels; a rail under 20 m is not built.

The rail is a `LINE_GUARDRAIL` in the tile's `lines`, built and broken like the walls
([BUILDINGS.md](BUILDINGS.md)): square posts and two rails at 0.69 and 0.4 m, each 2 m piece a collider that
stops a light vehicle and breaks under a heavy one, a blast or a Titan. A grazing car slides along it:

- `sim::fences::RailHooks` makes each contact push square to the rail's line, level, so a car neither catches
  its corner on the next piece's square end nor is pushed out over the top at speed.
- It is slippery (friction 0.05), and breaks by the speed it takes out of a car in one tick (`run_down_trees`
  in `crates/server/src/mechanics/vehicles.rs`), not the car's own speed. With 90 health it takes a 15 m/s blow.
  At 108 km/h a car slides along unhurt up to about 17° and breaks through at about 57°.

Where two carriageways' edges are under 4 m apart the strip between is paved, an unpainted `ROAD_MAJOR` reaching
1 m under each, so the edges do not crumble into a sliver of verge; a slow divided road is paved the same, with a
solid line. Where a wider road forks into carriageways, the fork is paved as wide as that road until they have
drawn apart.

### The asphalt, its shoulder and its wear

A paved road is two ribbons, the gravel shoulder and the asphalt. The shoulder is a band along each edge from
0.25 m inside the asphalt (`SHOULDER_UNDER`), and no shoulder triangle lies under any road's asphalt (the
`Layer` is given the paved surface to keep out from under), or gravel pokes through on lumpy ground. A ribbon
runs 0.3 m past a tile border (`BORDER_OVERLAP`) so no hairline shows. Each kind of road has its own depth rank;
major and minor roads share one asphalt colour, which is a bridge deck's too.

**Mended patches** are laid in the road's own frame, one in three stretches of 11 m: a strip down a wheel track,
a lane-wide rectangle or a filled pothole. **Cracks** zigzag along a noise, their width set in metres by
dividing the noise's distance from its crossing by its slope (`asphaltNoiseSlope`); some are sealed with tar, as
is the joint down some painted roads. Grit, cracks, the joint and the paint's wear are each worked out only where
they can show, which keeps the shader cheap on the far, plain pixels that are most of a road.

### One road from junction to junction

OpenStreetMap cuts a road wherever a tag changes. `network::join` (`crates/osm-import/src/network.rs`) joins two
ways that meet end to end where no other road touches and are the same road there (kind, lanes, paint, level,
direction), evening widths within 1.5 m (`EVEN`); `network::join_tracks` does the same for tracks. In the
ribbons, a bend is mitred, with a round patch only past 60° (`MITRE`) or where the strips are too short; an end
meeting another road gets a patch no wider than the narrower, and a wide road tapers to a narrower one over 8 m
(`TAPER`).

## On the Quest

The Quest paints the same cover, stands, litter, gravel and straw (`worldmesh::ground::paint::paint_cover`) at 2
texels a metre with a texel's step at each edge ([QUEST.md](QUEST.md#the-grounds-paint)), draws two layers of
grass strokes near the eye by how green the paint is and no other grain, and draws roads with their paint, patches and cracks. It has no
turf blades, sedge, forest-floor plants, gardens, wheat or lid, and no rock detail; wheat hides a soldier from
the bots all the same, since that is the server's.

## Not done

- Scree and shingle are not imported; they would be better as stony ground (`Tile::stones`) than slab.
- A wood's edge is OpenStreetMap's, bent; the laser's crowns would draw it more truly.
- A car park is not levelled, keeps the trees in it, and has no bays painted.
- Stumps and stones are not solid, and bots see through them. Hollows are painted, not dug.
- In wheat a bot high above a field does not see down into it, bots do not use wheat as cover, and wheat does
  not slow anyone.
- No paint or guard rail on bridge decks (the deck's road is the `BUILDING_BRIDGE` mesh's roof, drawn by the
  walls' shader), no guard rails along embankments, and no wire-rope barriers.
