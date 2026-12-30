# World generation

How a world is made: `world.msgpack`, its `tiles/`, its map, from which open data, and how to run,
cache and debug the importer (`crates/osm-import`). What the files hold is in
[design.md](design.md) §8; how the client streams them is in [TILE-STREAMING.md](TILE-STREAMING.md).

```
OpenStreetMap ────────────┐  buildings, roads, railways, cover, golf, lifts, ski tracks,
  (Geofabrik extract,      │  lakes, rivers, streams, sea ► water surface, carved beds
   else Overpass)          │
Lantmäteriet DTM  ────────┤  terrain heights ──► ground grid
Lantmäteriet laser ───────┤  roof shapes ──────► buildings' roofs
                          │  canopy ───────────► trees (every tree in the woods too)
Umeå tree register ───────┤  planted trees ────► archetypes by species
NMD2023 species layers ───┤  forest mix ───────► species of the laser's trees
Orienteering map (OCAD) ──┘  where one is named ► roads, buildings, cover, rocks, stones
                              │
                      osm-import (assemble) ─► world.msgpack + tiles/{col}_{row}.msgpack + maptiles/
```

In France the height model, the laser and the aerial photo come from IGN instead ([Regions](#regions-sweden-and-france)).

## Running it

```sh
set -a; . ./.env.local; set +a        # credentials, see below
cargo run -p osm-import               # 8.6 km square of central Umeå, Backen to Nydala, 256 m tiles
scripts/world.sh                      # the same: loads .env.local, builds in release mode
osm-import --area worlds/<name>/area.json --out worlds/<name>/world.msgpack   # an editor world
```

Restart the server afterwards: it reads the whole world at start. The importer checks the terrain
first (relief is limited to `MAX_RELIEF`, 1500 m, and the error says where the extremes are), then
fetches. It wipes the `tiles/` next to `--out` and writes the manifest last.

| Flag | Meaning |
|---|---|
| `--center lat,lon --half m` | Square around a point (default 63.8225,20.235, 4300 m: Backen to Nydala). The world is always a square: `--bbox` uses the largest one around its centre. |
| `--bbox s,w,n,e` | An exact box; overrides `--center`/`--half`. |
| `--area file` | A map editor world: exactly its painted tiles of the global grid, at its `cell`. Overrides the three above. |
| `--tile m` | Tile side, default 256 m (the editor grid's). |
| `--cell m` | Terrain sample spacing, default 4 m (or an `--area` world's `cell`), must divide `--tile`. 1, 2 or 4 m make a 256 m tile `2^k + 1` samples a side, which the client simplifies best. `0` is flat ground and needs no credentials. |
| `--detail m` | Bake a slope map finer than the ground into each tile, for lighting only ([design.md](design.md) §8, Terrain). Off by default. |
| `--dem file.tif` | Take elevation from a local DTM GeoTIFF instead of Lantmäteriet (or IGN). |
| `--raw-ground` | Leave the height model as it is, without [shaping it](#shaping-the-ground). |
| `--no-water` | Leave out lakes, rivers and streams. |
| `--no-roofs` | Buildings stay boxes of their tagged height. The point cloud is then only read for trees; add `--no-lidar-trees` to skip it completely. |
| `--no-paint` | France: leave the buildings' colours to the client instead of the aerial photo. |
| `--no-trees` | Skip the tree register. |
| `--no-lidar-trees` | Only the register's trees: no woods, no garden trees. |
| `--min-tree-height m` | Shortest tree taken from the laser, default 3 m above the terrain. |
| `--species dir` | Where the unpacked NMD2023 species layers are, default `temp-maps/nmd2023`. See [Tree species](#tree-species). |
| `--ocad map.ocd` | An orienteering map to build from where it reaches. See [Orienteering maps](#orienteering-maps). |
| `--no-minimap` | Skip `minimap.webp` (the overview the settings page shows) and the [map tiles](#map-tiles). |
| `--maptiles world.msgpack` | Only redraw that world's map (`minimap.webp` and `maptiles/`) from its tiles as they are, and exit: a second or two. A world whose `area.json` lays a print over its map needs a whole import. |
| `--synthetic` | Offline procedural grid city with hills and a few trees. Needs no network at all. |
| `--proving` | [The proving ground](#the-proving-ground): a small made-up world to try things on. Needs no network either. |
| `--fetch-osm sweden` | Download Geofabrik's extract (or take a local `.osm.pbf`), index it into `.cache/osm/` and exit. See [Local OpenStreetMap extract](#local-openstreetmap-extract). |
| `--overpass url,url` | Overpass endpoints, tried in order (six mirrors by default; the public ones are often busy). |
| `--overpass-chunk m` | Ask Overpass for squares of about this many metres (default 2000) and merge, so a city-sized box does not time out. Each square is cached, so an interrupted run resumes. |
| `--cache dir`, `--no-cache`, `--refresh`, `--clear-cache` | The [download cache](#the-download-cache). |
| `--out file` | Where `world.msgpack` goes; `tiles/` and `maptiles/` are created next to it. |
| `--progress` | Print a `@progress {json}` line on stderr as the stage, its steps and the download rates change. The map editor runs with this. |

What works with which credentials:

| You have | Command | You get |
|---|---|---|
| nothing | `--synthetic`, or `--cell 0` | procedural city, or OSM on flat ground with boxes for buildings |
| nothing, but a DTM tile | `--dem m708_75.tif --no-roofs` | OSM with terrain |
| Lantmäteriet credentials | default | terrain, water, fitted roofs, trees |
| a French world | default | everything: IGN's data is open |

## Which world, and when

| World | Where | Made by | Used for |
|---|---|---|---|
| **Editor worlds** | `worlds/<name>/` (`area.json` and `scenario.json` committed, the generated files git-ignored) | the map editor, or `osm-import --area` | playing a chosen part of the map; what is deployed |
| **Dev** | `client/public/dev/` (git-ignored): 2816 m square around 63.83976, 20.31514 (Mariehem, Umeå), 121 tiles, ground every 1 m | `scripts/world-dev.sh` | quick to import, load and stream |
| **Big** | `client/public/world.msgpack`, `tiles/`, `minimap.webp` (git-ignored): 8.6 km square, Backen to Nydala | `scripts/world.sh` | checking things at full scale |
| **Proving ground** | `worlds/proving/` (`area.json` committed, the generated files git-ignored): 768 m square, 9 tiles, ground every 0.5 m | `scripts/proving-ground.sh` | trying vehicles and new things, away from the worlds that are played |
| **Fixture** | `fixtures/world/` (committed): a small synthetic city | `--synthetic --out fixtures/world/world.msgpack` | server and client tests only |

They never touch each other's files, and all of them share the download cache, which they only ever
add to.

### Choosing the world to play

The server loads `RAGNAROK_WORLD` (a path to a manifest; the tiles are read from `tiles/` next to
it), else the world the map editor made active (`worlds/active.json`, git-ignored), else
`client/public/world.msgpack`. The browser fetches from `VITE_WORLD_BASE` (the URL prefix of
`world.msgpack`, `tiles/` and `minimap.webp`; the dev server serves `client/public/` at `/`), else in
dev from the editor's active world. Set both or neither: if they disagree, the page warns that its
world differs from the server's.

### The dev world

```sh
scripts/world-dev.sh                  # once (needs LM_USER/LM_PASS in .env.local; --synthetic for offline)
RAGNAROK_WORLD=client/public/dev/world.msgpack cargo run -p server
cd client && VITE_WORLD_BASE=/dev/ npm run dev
```

Flags after the script name go to the importer, and a later `--center`/`--half` wins, so
`scripts/world-dev.sh --center 63.8225,20.235 --half 750` is a smaller world somewhere else, still in
`client/public/dev/`.

### The proving ground

```sh
scripts/proving-ground.sh             # generates the world if it is not there, then runs the server on it
cd client && VITE_WORLD_BASE=/worlds/proving/ npm run dev
```

It takes the usual ports, so stop any other server and client first. `RAGNAROK_PARK=<kind>:<x>,<z>` in front
of the script parks one more vehicle, and `--remake` generates the world anew. It is made up by
`crates/osm-import/src/proving.rs`, with nothing downloaded, and comes out the same every time. There are no
bots, traffic or police, since it has no `scenario.json`. Its `area.json` lists no tiles, so the map editor
cannot generate over it.

In metres from the crossing in the middle, x to the east and z to the south:

| Area | Where | What |
|---|---|---|
| Start | x 40 to 100, z -22 | The spawn, and every tracked vehicle in a row from the west: a Strv 104 at the head of the first lane, a Strv S, another Strv 104, a Strf 90, a Strv 122 at the head of the second lane, a Pbv 302 and a Bv 206 |
| Rough lane | x 40, northwards | Ripples 0.25 m high from z -50, bumps of 0.35 m under one track at a time from -105, humps of 1 m from -180, and a ditch 1 m deep at -260 |
| Step lane | x 80, northwards | Steps of 0.3, 0.5 and 0.8 m at z -60, -105 and -150, and a side slope of 15° from -215 to -270 |
| Hills | north-west | 10° at (-190, -130), 20° at (-120, -280) and 30° at (-285, -285), the highest 25 m |
| Wood | x 130 to 370, z -370 to -40 | About 1,600 trees |
| Village | along z 130, x 80 to 215 | A street with eight houses, their gardens and fences |
| Free field | x -260 to -60, z 60 to 260 | Flat, empty and fenced in: the place to put new things |

### Painting a world in the map editor

```sh
cargo run -p editor                 # API on :8700 (reads LM_USER/LM_PASS from .env.local)
cd client && npm run dev            # open http://localhost:5173/editor.html
```

Paint 256 m tiles on OpenStreetMap, name the world and save it (`worlds/<name>/area.json`).
**Download** fills the importer's cache for the blocks the tiles lie in, **Generate world** runs
`osm-import --area` on it, and **use** makes it the active world. [EDITOR.md](EDITOR.md) has the
rest.

- **One global grid per region.** Tiles are indexed `(gx, gy)` from a fixed anchor. Sweden's is
  `grid::ORIGIN` (central Umeå), with longitude scaled at one fixed latitude for every world
  (`shared::world::SCALE_LATITUDE`); France's is Lambert-93's. So a tile is the same ground whichever
  world it is in. A world's `area.json` keeps its `region` (absent means Sweden).
- **Downloads are per 2 km block of that grid** (8 × 8 tiles). A block's cache keys depend on the
  block only, so worlds share entries, and the editor tells which blocks are cached from the keys
  without downloading (`grid::Block::status`).
- **The world is the smallest square of tiles that holds the painted ones**, centred on it, with only
  the painted tiles in the manifest. A tile not listed is outside the world: it has no ground, nothing
  is generated there and no elevation is downloaded for it, spawns and pickups avoid it, and the
  server and the client put boundary walls along its edge (`boundary_walls` in `crates/sim`).

### Making another world

Any other area is the same command with `--out` pointing at a **dedicated** directory: the importer
deletes `<out dir>/tiles` before writing, and the default `--out` is the big world's.

```sh
scripts/world.sh --center 63.83976,20.31514 --half 1408 --out client/public/mine/world.msgpack
```

`--half` is half the side in metres. `--tile` must divide the side (256 m tiles: 2816 m is 11 tiles),
and `--cell` must divide `--tile`. Point the client at it with `VITE_WORLD_BASE=/mine/`.

### Deploying a world

```sh
WORLD_DIR=worlds/<name> DOMAIN=game.example.com scripts/deploy.sh user@host
```

Generate the world first and save its placements. The script ships `world.msgpack`, `tiles/`,
`maptiles/` and `minimap.webp`, and also the world's `area.json` as the server's, which it reads for
the hand-placed spawns, vehicles and items. It prints the placement counts before building. The world
is not committed, so it must exist on the machine that deploys; generate it where the cache is, since
a re-import is only byte-identical given the same cache. AGENTS.md says how to find the live world.

### Troubleshooting

| Symptom | Cause |
|---|---|
| The big world's tiles vanished | an import ran with the default `--out`, or another `--out` in `client/public/`; regenerate it (cached, so it is quick) |
| The page warns the world differs from the server's | `RAGNAROK_WORLD` and `VITE_WORLD_BASE` name different worlds, or the world was regenerated and the server not restarted |
| `/dev/world.msgpack: 404` in the browser | the dev world is not generated yet, or `VITE_WORLD_BASE` has no matching directory under `client/public/` |
| `LM_USER and LM_PASS are not set` | put them in `.env.local`, or add `--synthetic` |
| World version mismatch | the world was made by an older importer; re-import it |

## Credentials

Lantmäteriet's height model and point cloud need a free Geotorget account with the
*Markhöjdmodell* and *Laserdata Skog* services enabled. The importer reads `LM_USER` and `LM_PASS`
from the environment. Put them in **`.env.local`** at the repository root (git-ignored; never commit
it) and load it into the shell first, since the importer does not read the file itself:

```sh
set -a; . ./.env.local; set +a
```

The credentials are only sent to `api.lantmateriet.se` and `dl1.lantmateriet.se`, as HTTP Basic
auth, and never written to the cache or the world files. OSM, IGN and Umeå's register need none.

## Data sources

| Data | Source | Licence | Used for |
|---|---|---|---|
| Buildings, roads, railways, cover, water, golf, lifts, ski tracks | OpenStreetMap, from a local Geofabrik extract or [Overpass](https://overpass-api.de) | ODbL, © OpenStreetMap contributors | footprints and heights, `Road`, `Rail`, `Cover`, water, carved ground |
| Terrain (Sweden) | Lantmäteriet *Markhöjd grid 1 m* (DTM), STAC collection `dtm-cog`, cloud-optimised GeoTIFF | CC BY 4.0 | `Tile.ground`, building floors, tree bases |
| Laser points (Sweden) | Lantmäteriet *Laserdata Skog* (COPC), STAC collection `dsm-skoglig-copc` | CC BY 4.0 | roof fitting, trees |
| Street and park trees | Umeå kommun open data, [`trad-som-forvaltas-av-gator-och-parker`](https://opendata.umea.se/explore/assets/trad-som-forvaltas-av-gator-och-parker/) | CC0 | `Tile.trees` |
| Forest species | Naturvårdsverket's NMD2023 species layers, local only | CC0, credit "NMD, Naturvårdsverket" | species of the laser's trees |
| Terrain, laser and aerial photo (France) | IGN LiDAR HD, its MNT and BD ORTHO | Etalab 2.0, credit "IGN – LiDAR HD" | everything the Swedish sources give, and roof colours |
| Orienteering maps | the clubs that drew them, kept in the git-ignored `temp-maps/ocad/` | the club's permission | roads, buildings, cover, rocks, stony ground |

## The download cache

Everything fetched goes through `cache.rs`: the OpenStreetMap answer (keyed by query, so any
endpoint's answer serves), the tree register answer (keyed by bounding box), every STAC search, and
every block of DTM and point-cloud files with each file's length. Entries are plain files in
**`.cache/osm-import/`** (git-ignored), named `kind-hash`. A default 2 km world is about 250 MiB,
almost all point cloud. A second run reads it all from disk with no network and produces the same
world, byte for byte.

| | |
|---|---|
| Use the cache (default) | `cargo run -p osm-import` |
| Clear it | `--clear-cache`, or `rm -rf .cache/osm-import` |
| Re-download and overwrite | `--refresh` |
| Bypass it | `--no-cache` |
| Put it elsewhere | `--cache /path/to/dir` |

- Nothing expires. OSM, the register and new laser flights change over time: `--refresh` when you want
  current data. The key includes the whole URL or query, so an entry is never used for another request.
- Entries are written atomically, so an interrupted run leaves a valid cache and the next resumes.
  Two threads after the same entry wait for each other rather than both fetching it.
- A different box reuses whatever blocks overlap. Credentials are not part of any key or entry.
- `.cache/` is not shared between machines or CI. Keep the deploy machine's cache and don't
  `--refresh` casually: without it, OSM edits and new flights change the result.

## Local OpenStreetMap extract

```sh
cargo run --release -p osm-import -- --fetch-osm sweden     # once, and again to update it
```

downloads Geofabrik's `sweden-latest.osm.pbf` (about 950 MB) and `sweden.poly` (its border) into
**`.cache/osm/`**, then indexes it into `sweden.osmidx` (`pbf.rs`). After that every world inside
Sweden reads its OpenStreetMap from the index in under a second, with no network: the import says
`osm: local extract sweden of <date>`. A world the extract does not cover (France, or a block over
the border) falls back to Overpass, and says so. `--fetch-osm` also takes another Geofabrik region
(`europe/france/bretagne`) or the path of any `.osm.pbf` (its `.poly`, if beside it, sets what it
covers; else its header's box). `--refresh` with it downloads again. `--clear-cache` leaves
`.cache/osm/` alone.

The index keeps only what `osm::wants_*` keeps, with every way's geometry resolved. Indexing is three
parallel passes over the file: relations (and their member ways' ids), ways (and their node ids),
then the nodes' coordinates. Each element is filed by the middle of its bounding box in a fine cell
(0.05° × 0.1°) if it fits in one, a coarse cell (1° × 2°) if it fits in that, else among the few huge
ones (Vänern). Reading a box reads the cells of each level around it and keeps the elements whose
lines cross it, as Overpass's `(bbox)` does. **Bump `pbf::VERSION` when what it keeps changes** (a new
tag in `osm::wants_*`): an index of another version is skipped, with a message, until `--fetch-osm` is
run again.

The map editor counts a block covered by an extract as having its OpenStreetMap, and its download
job skips Overpass there. It opens the indexes once, at start: restart it after `--fetch-osm`.

## OpenStreetMap

One read of the box (`osm::load`) returns everything any pass wants (`osm::wants_way`,
`wants_relation`, `wants_node`): buildings, highways, railways and cover as ways with inline geometry,
multipolygon relations for cover and for buildings round a yard
([BUILDINGS.md](BUILDINGS.md#courtyards)), the shops and the like mapped as nodes (`osm::is_poi`),
and water, golf, disc golf, lifts and ski tracks. Each pass takes its own view of the answer
(`Data::main`, `osm_water::from`, `osm_golf::from`, `osm_disc_golf.rs`, `osm_lifts::from`,
`osm_ski::from`), so a world comes out the same whichever source served it. The read comes from a
local extract when one covers every block of the world, else from Overpass, which often answers 504:
the importer tries every endpoint, four rounds 15 s apart, for each square. A box larger than
`--overpass-chunk` is fetched as a grid of squares, and ways and relations that cross a border come
back twice and are merged by id.

### Building heights

Heights come from the `height` tag (the top of the roof), else `building:levels` (the eaves 3 m a
storey over a 0.5 m plinth, so two storeys have theirs at 6.5 m), else a guess of 6–12 m. The map's
height is taken over the laser's: a building tagged with either keeps the roof the laser shaped
(`Tagged` in `assemble.rs`), moved up or down whole, its walls stretched under it, until its top or its
eaves stand where the tags say. The import prints how many were moved.

- **A `height` must agree with its storeys.** It is believed only when the `building:levels` beside
  it can explain it (`levels_band`: from 2.2 m a storey to the eaves of that many storeys under a 4 m
  roof). Otherwise it is dropped for the storeys (`Tagged::Slipped`), and a laser roof within what the
  storeys allow is left as measured.
- **Too few returns.** Where the laser has too few returns over a building for a roof (a roof too dark
  to answer, or newer than the flight) and the map gives no height, it is a box of the height half of
  those returns lie under (`glimpsed`), 12 m at most and at least a storey, or 4 m for a building of
  250 m² or more.
- **Colours and materials.** `building:colour`, `roof:colour`, `building:material` and
  `roof:material` are kept where they are mapped (`finish.rs`, `Building::paint` and `Building::clad`;
  [BUILDINGS.md](BUILDINGS.md#colours-and-a-style-for-each-building)).
- **What a building is** (a barn, a hall, a shop, a church) is read from its tags, its name, the nodes
  in it, the land and the yard round it (`classify.rs`; [BUILDINGS.md](BUILDINGS.md#what-a-building-is)).

### Cover and roads

- `natural=wetland` is marsh by its `wetland` tag: `bog`, `swamp` and `fen` are `COVER_MARSH_DEEP`,
  `wet_meadow` `COVER_MARSH_FAINT` and the rest `COVER_MARSH`. `natural=bare_rock` is `COVER_ROCK`.
- `landuse=residential` is `COVER_GARDEN`, lawn with gravel round its houses; commercial, retail and
  school grounds are the paved `COVER_URBAN`; a car park (`amenity=parking` as an area) is
  `COVER_ASPHALT`, laid over the land it lies in.
- `landuse=cemetery` and `amenity=grave_yard` are park cover with tombstones stood in it
  ([BUILDINGS.md](BUILDINGS.md#graveyards)). `landuse=farmland` is farm cover with wheat grown on it; a
  farmyard, orchard, vineyard or nursery is the same cover, bare.
- The outlines of natural ground (woods, heath, rock, marsh) are bent away from roads, buildings and
  ground in use, bare rock spreads onto rough ground beside it, and shrubs and young birch line the
  woods' edges (`edges.rs`, `props::edge_scatter`).
- A major or minor road is asphalt whatever its `surface` says. A `highway=track` with a paved
  `surface` is a 3.5 m asphalt road (`ROAD_MINOR`); any other track is a worn path. A footway, path,
  cycleway or pedestrian street with a paved surface, and a cycleway or footway with no `surface`, is
  `ROAD_PAVED_PATH`: drawn and ridden as asphalt, graded, bridged and passed over as a path. A road's
  width, lanes and paint come from its `lanes`, `width`, `oneway` and `lane_markings` tags
  (`lanes.rs`), and a fast divided road gets a guard rail down its middle (`barrier.rs`). Ways that
  are one road are joined first (`network.rs`). [GROUND-COVER.md](GROUND-COVER.md) has how all of it is
  drawn.

### Paths along a street

OSM maps a street's pavements and cycle track as ways of their own beside it, with a short way across
at every crossing. They add nothing to the street and came out as a ribbon of asphalt beside the road
and a litter of stumps, so they are left out before anything reads the ways (`sidepaths::prune`): a
footway, cycleway or path tagged a `sidewalk` or a `crossing`, and one with 70 % of its length within
7 m of the edge of a street (a residential road or bigger, not a service road) and within about 30° of
its direction. A path of 40 m or less that led to one of those and now ends at nothing goes too, and
so does a short path (25 m or less, `LINK`) with a driven road at both ends, a link across a corner or
a traffic island. Steps, paths in tunnels and paths that only touch a street stay. The rule errs
towards dropping.

## Terrain

STAC finds the GeoTIFFs over the box; the importer reads only the 512 KiB blocks under the world with
HTTP range requests (`dem.rs`), takes the mean over each cell and stores it as `i32` centimetres
above the lowest sample. Coordinates are SWEREF 99 TM (EPSG:3006), heights RH 2000. The projection
from latitude and longitude is a Krüger series of our own, checked against an independent
implementation in a test; it must be exact, or the footprints and the laser do not line up.

### Shaping the ground

The height model is the laser's ground, filtered and smoothed. Under a road that leaves a lumpy crown
and soft cuts, a stream in a forest is a shallow smear, and a house stands on whatever the filter left
where its walls were taken out. So the importer shapes the model to what OpenStreetMap says stands on
it before it samples the ground (`condition.rs`). It aims for ground that looks built, not for a
truer measurement. The model is read onto a 1 m raster, only in 32 m blocks some feature reaches, and
four shapers run over it in this order:

1. **Building pads.** The ground inside a building's outline is pulled to its low quartile, by up to
   `PAD_MAX` (1 m), so a house on a slope sits into it rather than on a plinth. The pull eases off over
   a 2 m apron outside the walls.
2. **Streams and ditches.** Every OSM stream line gets a bed; a river's channel is cut with the water
   ([WATER.md](WATER.md)). The bed follows the lowest ground within 1.5 m of the line, binned every
   10 m and fitted with the closest profile that never rises downstream (`water::isotonic`), so a
   hump or an embankment does not dam it. A bed 2.5 m wide is cut 0.5 m below that profile, with banks
   of 1 in 1, and no cell more than 1 m below the model. Cutting only ever lowers the ground.
3. **Roads and rails.** Each way's long profile is sampled every 2 m along its centre line, then taken
   through a median and a mean over the way's `Grade` (±8 m for roads, ±5 m for paths and tracks,
   ±25 m for rails), kept within the grade's `shift` (1.5 m, 0.5 m, 2 m) of the model. The carriageway
   is held to that level across its width with a 2 % camber; beside it the ground may differ from the
   edge by no more than a bank of 1 in 2, so a cut or an embankment is a clean bank. Narrow ways run
   first, so the wider way wins where two meet. A road over a stream fills its channel back in, as
   over a culvert. Bridges, tunnels and ways with a negative `layer` are left alone.
4. **Underpasses.** A footway, cycleway or road in a short tunnel (`tunnel=yes` or a negative `layer`,
   at most 60 m portal to portal once its pieces are joined) that a road crosses over, or at most
   100 m that a railway's track does, is dug out last. The laser took the embankment for the ground,
   so the model has such a passage far too shallow or not at all.
   - The road's level over it is the lower of the highest ground along the road within 12 m either
     side, which bridges whatever dip the model has.
   - The floor runs straight from portal to portal, never higher than the headroom (3 m for a path,
     `bridge::HEADROOM_ROAD` for a road) and the deck's 0.7 m under the lowest road over it. The ways
     in come down to it at 6 % for up to 60 m. The floor is the way's width and half a metre either
     side, with banks of 1 in 1, never more than 5 m below the model.
   - Under tracks, every passage's level is read before any is dug (a yard's tracks cross two side by
     side, and the second would read the first's trench); a track that ends within 12 m of the
     crossing sets no level where another runs on past it; and the floor is wider and deeper
     (`PASSAGE_WIDER_RAIL`, `PASSAGE_SPARE_RAIL`), since sampling the ground every 2 m narrows so short
     a trench.
   - The road or track over it then gets its deck from `assemble::cuttings` or `track_cuttings`, which
     find the dug passage as a trench across it: a slab over the passage rather than a deck built
     solid down to it.

The result is kept as an offset from the model: each ground sample, and the detail slopes
(`detail.rs`), add the mean offset over their own cell (`Shaping::mean`). Lakes, rivers and the sea are
carved afterwards (`water::Surface::bed`). `--raw-ground` builds from the model as it is, for a before
and after comparison, and the import prints how much ground moved.

A new ground from the laser's raw class-2 returns would be newer but just as lumpy under roads and
less sure of narrow streams under trees. Shaping works on either model; a raw-laser ground is worth
trying only if hillshades side by side show it helps.

## Buildings

### Footprints

A footprint of at least 4 m², wholly inside the world (no corner within 2 m of its edge), not at
the end of a ski lift (where the lift's own station stands) and in a tile the world keeps is built;
the import counts the rest by why (`assemble::LeftOut`). Every footprint whose walls all run within
12° of one direction or its right angle is squared (`square.rs`): the walls made exactly parallel and
at right angles, jogs under 0.6 m taken out and kinked walls straightened. It is kept only if it
stays within 8 % of the drawn area and 1 m of the drawn outline. A round tower or a wedge stays as
drawn, and so do France's lattice pieces (over 1000 m²) and any footprint with a yard.

### Laser points

A small COPC reader of our own (`lidar.rs`) walks the octree and decompresses only the nodes that
touch a painted tile (plus 30 m), from the newest flight of each square, eight at a time. Returns are
bucketed in a 25 m grid and roofs are fitted on all cores, only for buildings on a painted tile.
Lantmäteriet's data is class 1 "unclassified" for most returns, so foliage is rejected by shape, not
by class: single returns are kept where enough are left, and returns more than 1 m over a first fit
are dropped before fitting again. Reading the points dominates the run time; the importer prints how
long each stage took. The editor always runs the release importer, since a debug one is several times
slower.

### The roof catalogue

A house (under 250 m², `roof::SPLIT_FROM`) gets its roof from a catalogue of common shapes
(`catalogue.rs`), not a free fit:

- **Wings.** The squared plan is cut into at most four rectangular wings. Each of its biggest
  rectangles (up to four, at least 1.5 m each way) is tried as the main wing in turn, and what is left
  is cut biggest first; on a T whose stem is wide, only the laser tells which way the ridge runs. A
  footprint that fills 85 % of its smallest rectangle may also be that one rectangle. A plan pays 10 %
  for each wing or porch more than the plainest plan, so a cut that only follows a sloppy drawing loses.
  A side wing at least 0.6 times as deep as it is wide has its ridge run out from the main wing and is
  carried in under its roof, meeting it in valleys (an L, T or U house). A bit under 1.5 m wide is a
  porch, roofed as a lean-to off the wing it stands against. A footprint that is not square, or needs
  more wings, is one wing: the smallest rectangle round it.
- **Shapes.** Flat; shed (one slope along either side); gable; hip (a pyramid on a square wing); and
  gambrel (steep up to halfway in, then shallow). Gable, hip and gambrel have one eave height and one
  slope for the whole house, the ridge down the middle of every wing. A gable or hip slopes 9° to 50°.
- **Footprints drawn off the house.** Before fitting, the returns are moved back under the footprint
  by the shift, up to 1 m each way in 25 cm steps, under which a gable fits best, when that fits
  clearly better (`catalogue::misplaced`). The roof is still built on the footprint as drawn.
- **Choosing.** Shapes are compared by their miss over the 75 % of returns they fit best, so a crown
  leaning over the roof does not hide its shape. The simplest shape that fits wins: each parameter past
  the first costs 15 %, a hip 10 % more than a gable, and nothing beats flat unless it misses by under
  70 % as much. OSM's `roof:shape` takes 30 % off its shape's cost.
- **Seen through trees.** A house whose best fit is flat or shed and still misses by about 0.3 m gets
  the usual roof: a gable (or the shape OSM names) at 27° from the eaves a house its size has (one
  storey under 40 m², else two). A house tagged with its height, or tall, keeps the shape the laser
  shows.
- **Dormers.** On a slope of 25° or more, at least 2.5 m from eave to ridge, a run of returns 2 to 6 m
  along the eave whose middle stands 0.6 m or more over the slope is a dormer, when its own gently
  sloping roof takes 30 % off what the slope misses by and its front is at least 1.2 m tall. At most
  three to a slope.
- In France a house keeps its [measured roof](#measured-roofs) when the catalogue misses its returns
  by over 0.35 m.

A building from 250 m² up to 800 m² is fitted from the catalogue too and keeps that roof when it
misses by 0.3 m or less; it never gets the house-under-trees roof. Any other building that big, and
every one from 800 m² up, is fitted freely (`roof::fit`, in parts with straight cuts, the ridge down
the middle), as is a block round a yard. A church has a fit of its own
([BUILDINGS.md](BUILDINGS.md#churches)). The import prints how many footprints it squared and how many
roofs each shape got.

### The roof mesh

`roof::build` cuts the footprint (earcut, round its yards) into pieces each under one plane of the
roof. Every line of the roof cuts every piece (valleys and dormer sides only those of their wings),
and each corner of a piece is added to the sides of its neighbours until no piece gains one, so
pieces meet corner to corner and leave no cracks. A piece narrower than `roof::SNAP` (0.5 mm) is left
out and its neighbour takes its corner. A side no other piece shares is an outer wall, round the
outline or round a yard; a side two pieces share with the roof higher on one is a step wall facing the
lower side (a dormer's front, the end of a higher part). Whatever the pieces come to, every side of the
footprint and its yards is checked for a wall along all of it, and one is stood on any stretch
without (`roof::BARED`, which the import counts: a number there is a roof whose pieces came out
wrong). Footprints that cannot be cut into triangles at all are counted as `roof::UNCUT` and have no
walls.

### Debugging a roof

Import a world with `ROOF_DUMP=<file>`: each house's footprint, returns, OSM shape and eaves go into
it as one JSON line. `ROOF_DUMP=<file> cargo test --release -p osm-import -- --ignored
survey_a_roof_dump --nocapture` fits every house of the dump again and prints its plan and shape;
`ROOF_ONLY=<line>` prints one house's footprint, wings and roof, `ROOF_AT=x,z` (or the `x,y,z` of an
F2 screenshot's `looking.point`) does the same for the house standing there, and
`ROOF_HEIGHTS=<file>` writes each return with the fitted roof's height over it.

### Looks and cells

Every building is baked into 72 cm cubes (`shared::carve::CELL`) as the tiles are written
(`voxels.rs`): its `cells` hold the grid and two flags a cell (a cube is there; it is roof), packed by
`carve::pack`. These are what is blasted and what holds a building up
([DESTRUCTION.md](DESTRUCTION.md#buildings)). Houses built wall to wall often both have a cube in the
same place; `voxels::share` gives each such cube to the first of them, across the whole world.

What is drawn and collided with is the building's **look** (`Tile::look`): its own walls and roof as
the importer built them, with the windows cut out (`shared::windows`) and the pieces in blasted cells
left out (`shared::facade`), the same on the server and every client, so a roof is the slope it is and a
round goes through a window. A big enough house also gets floors and stairs, worked out from its
footprint and look as the world is read and stored nowhere
([BUILDINGS.md](BUILDINGS.md#floors-and-stairs)).

## Trees

### Register trees

Umeå's register has position, scientific and Swedish name, broadleaf or conifer and sometimes a
planting date, but no height or crown size. Each species is mapped by genus to one of seven archetypes
(`classify` in `trees.rs`; [design.md](design.md) §8, Trees). Size is the archetype's, varied ±20 % by a
hash of the record id and scaled down for trees planted within 15 years of 2025, so a re-import gives
the same forest. To add a species, extend the genus match in `classify`; its tests list the
cultivar-name cases. In Paris the city's register (`trees::Register`, with measured heights) does the
same for any French world that touches it.

Register trees less than `LUMP_GAP` (2 m) apart, directly or through one another, are one lump, and at
most `LUMP_MOST` (3) of it stay, spread out (`trees::merge`): Umeå's has clumps of birches as a dozen
trees a metre apart. Those left out still claim the laser's crown over the clump, so it does not come
back as a laser tree. Otherwise register trees are never thinned, only kept off walls.

### Trees from the laser

The register is only what the municipality planted. Everything else (woods, gardens, yards) comes
from the point cloud (`canopy.rs`). Lantmäteriet's product has no vegetation class, so trees are told
from buildings by masking every OSM building outline (plus 1.5 m of eaves, over the roof only for a
building round a yard) and from shrubs and cars by height.

1. **Canopy height model:** a 1 m raster of the highest non-ground return per cell minus the DTM.
   Tower cranes are taken out first (`strike_jibs`): anything from 20 m up that is at least 30 m long,
   straight, a truss's width and level goes, with what stands over half as high along its line. Empty
   cells are filled from at least 3 known neighbours, then smoothed 3 × 3.
2. **Treetops:** local maxima at least `--min-tree-height` tall, within a window that grows with
   height (3 × 3 up to 7 × 7 cells).
3. **Crowns:** a watershed from the tops, highest cells first, to cells at least half the top's height
   and within 8 m. The radius is that of the circle with the crown's area. Segments over 200 m² (roofs
   the footprints missed) or mostly interpolated are dropped.
4. **Archetype:** from [the species layers](#tree-species) in a forest stand, else
   `canopy::classify` from the crown: near-infrared intensity separates conifers (about 800) from
   broadleaves (about 670); the height of the crown's lowest returns separates pine (≥ 0.47 of the
   height) from spruce; below 9 m a tree is ornamental (bright) or low-wide; the widest crowns are
   broadleaf and the slenderest columnar; everything else is birch.
5. **Merge** (`trees::merge`): a detected tree within max(2 m, its crown) of a register tree *is* that
   tree: it keeps the register's species and takes the laser's height and crown. Unmatched register
   trees (saplings under 3 m) stay; unmatched detections are added.

`canopy::classify` was fitted by the ignored `canopy::tests::calibration` test against the register's
species: it gets about three in four birches, two in three pines, half the spruces and three in four
ornamentals right, and broadleaf, columnar and low-wide barely at all. Rerun it after changing the
rules: `CAL_LAT=63.835 CAL_LON=20.28 cargo test --release -p osm-import calibration -- --ignored
--nocapture`. The laser misses trees under 3 m, merges neighbouring crowns of one height and counts
hedges over 3 m as trees; the flight's date decides leaf-on or leaf-off.

### Tree species

In Swedish forest what a laser tree is comes from Naturvårdsverket's NMD2023 species layers
(`species.rs`). A register tree keeps the register's species, and France does not use them. The layers
are one 14 GB download, used locally and never fetched by the importer. Unpack the five that are read,
about 10 GB, into the default directory:

```bash
unzip -j temp-maps/NMD2023_Tradslag_v1_1.zip 'NMD2023_tradslag_tall_v1_1.tif' \
  'NMD2023_tradslag_gran_v1_1.tif' 'NMD2023_tradslag_trivial_v1_1.tif' \
  'NMD2023_tradslag_adel_v1_1.tif' 'NMD2023_tradslag_lark_v1_1.tif' -d temp-maps/nmd2023
```

Without them the importer prints `no tree species` and `canopy::classify` names every tree; it was
fitted to Umeå's street trees and makes a pine forest mostly birch, so such a world is much worse in
the woods.

Each pixel is 10 m and holds a species' crown share, 0–100, or 255 for what is not forest. One pixel
is off by about 30 points, so the importer reads blocks of 3 × 3 pixels:

1. The block's forest pixels give its mix. With fewer than 3 of them it is not a stand, and its trees
   are left to `canopy::classify` (towns, fields, lone trees).
2. The mix becomes a whole number of trees of each species.
3. The trees rank among themselves: the dimmest in near-infrared are the broadleaves, and of the
   conifers the highest crown bases are the pines. Ranks need no threshold, so they hold across flights.
4. Shape picks a deciduous tree's archetype, since the layers call birch, aspen, alder and rowan one
   thing.

**255 means "not forest" only in `tall`, `gran` and `trivial`.** `adel` and `lark` have 255 on about a
fifth of the forest round Umeå where the product description says 0; read naively, Umeå looks a
quarter oak. There are no archetypes for oak, beech, larch or contorta: noble broadleaves are
`TREE_BROADLEAF`, larch is `TREE_SPRUCE` and contorta stays with the pine.

`WORLD=<name> cargo test --release -p osm-import world_trees -- --ignored --nocapture` prints a
world's trees by kind and a hash of their positions, which a change of species keeps.

### Thinning

The laser finds every crown, and a forest of them costs the client more than a player would miss:
foliage is alpha-tested, so every crown that overlaps another is paid for pixel by pixel. After the
roads and bridges have taken theirs, `assemble` drops (`thin.rs`):

- **Trees against a house.** No trunk within `TRUNK_CLEARANCE` (1.5 m) of a wall and no crown reaching
  one, register trees too. Rocks and shrubs may stand against a house.
- **Trees the laser read off a building or a bridge.** The wall of a tall house and the edge of a high
  deck come out as trees (pines with a 40 m trunk under a viaduct). A laser tree whose top is within
  4 m of a roof or roadway at least 10 m up (`reads_as_a_crown`), within `GHOST_WALL` (6 m) of that
  house's wall or `GHOST_REACH` (12 m) of that deck's edge, goes. Planted trees are kept.
- **Suppressed trees.** Tallest first, a tree no taller than `SUPPRESSED` (0.75) of a kept neighbour
  whose crown touches its own goes.
- **Crowded trees.** A tree nearer a kept neighbour than `CROWDED` (0.6) of their two crown radii added
  goes, and the taller stays.

The canopy's outline, its gaps and its tallest trees stay; in the home world about a quarter of the
trees go. The import prints both counts. `WORLD=<name> cargo test --release -p osm-import thinning --
--ignored --nocapture` measures a world's trees with each rule switched off in turn.

Trees within 4 m of a bridge's edge, on a building footprint, within half a road's width of a road,
or in a power line's lane are dropped too.

### Trunk colliders

A real forest is tens of thousands of trees, so only the register's and those within 20 m of a road
or a building are solid (`Tree::solid`); the rest are scenery you drive through. Rocks and bushes are
scattered over wood, park and sand covers (`props::scatter`, Sweden only: in France the laser sees what
is there).

## Railways

`railway=rail`, `light_rail`, `preserved` and `narrow_gauge` are `RAIL_TRAIN` tracks and `tram` is
`RAIL_TRAM`, in `Tile.rails`, cut at tile borders like roads; subways, tunnels and disused, abandoned
or planned lines are left out. The gauge is the `gauge` tag in millimetres (the first of a dual
gauge), else 1435 mm (1000 mm narrow gauge). A train track is drawn as a ballast bed `BALLAST_EXTRA`
(2.2 m, in the importer and `client/src/world.ts`) wider than the gauge under the roads, with sleepers
and raised rails over it; a tram is rails alone, flush with the street. Nothing collides with a track.
Its ballast is gravel to the tyres (`sim/surface.ts`), it keeps trees off like a road, it is a dark
line on the map, and it never offers spawns.

A track's ways are joined end to end as a road's are (`network::join_tracks`): the same gauge and kind,
both a bridge or both on the ground. Only tracks count where they meet, so a level crossing does not
end a track and a switch does. Railways cross over and under as roads do, through the same passes run
on a list of their own, so a track never shares a deck with a road.

On a deck a track is a `Rail` with a `deck` (`RailDeck`): the section it lies on, by its place in the
same tile's `buildings`, and the deck's height at each of its points. It is kept in the section's tile
rather than cut at tile borders. Its ballast is the deck's top (`DECK_BALLAST`); the client lays the
sleepers and rails on it (`render/decktrack.ts`) and takes them away where the deck under them is
blown out. Where a track comes off the ground it eases onto the deck over 6 m (`railway::ease`).

## Bridges

A highway way with `bridge=*` (and no `tunnel`) is still a road in `Tile.roads`, and its deck is also
built as geometry (`bridge.rs`). OSM has no heights, so they are inferred:

- **The deck** runs between the ground at its two ends, is lifted to the water surface plus a
  clearance (7 m major, 5.5 m minor, 3.5 m paths; `clearance`) where it crosses water, is limited to a
  6 % grade, and carries on as a ramp down to the ground if an end is still above it. Spans under 12 m
  are left to the terrain unless the ground under them dips more than a metre. In France, and wherever
  the laser classifies decks, the deck's height is measured instead ([bridge decks](#bridge-decks)).
- **Headroom.** Where a major or minor road on the ground passes under, the deck leaves 4.7 m clear
  under its slab (`HEADROOM_ROAD`), since the height model rarely has the embankment the road above
  stands on; over a train's track it leaves 6 m (`HEADROOM_RAIL`). A track over a road leaves 4.7 m,
  or the road's `maxheight` where that is lower, down to 3.6 m (`headroom_under`). A road alongside
  the deck, or one that ends at its end, does not count; one OSM cuts in two under the deck does. A
  deck over two roads runs level from one crest to the next (`fill_sags`).
- **Ramps** follow the road that leads on from the bridge's end (`assemble::onward`: the road ending
  there within 45° of the bridge's direction, and the next), so a ramp lands on its road where the road
  bends. A ramp over a road is held up the same unless it has come down to within 0.3 m (`AT_GRADE`),
  which is a crossroads on the ground. Past a deck two carriageways share, each has a ramp of its own.
- **Joined bridges.** A bridge with an end at a point of a higher bridge starts on that deck at its
  height and has no ramp there (`joined`), and keeps to that roadway while it lies on it (`rides`).
- **Landings.** A deck or ramp that ends on the ground lies on it 2 cm up at each corner (`LANDING`),
  and a roadway less than 0.5 m up follows the ground's slope across (`FOLLOWS`), so there is no step
  onto a bridge. A ground road is hidden only under the part of a ramp more than 0.3 m up.
- **Slip roads.** A road that joins a deck or ramp more than 0.3 m above the ground comes down from it
  on a ramp of its own along its line, at 6 % (`assemble::slips`, `bridge::slip`); a path at 25 %
  (`PATH_GRADE`), as steps would, lifting nothing it meets. A road that only ends under a deck passes
  under.
- **Piers** stand under stretches more than 2 m up, except where a road, a track or another bridge goes
  under (a carriageway alongside on its own deck does not count). A deck wider than 14 m stands on two
  columns rather than one pier wall (`WIDE_DECK`).
- **Railings**, where there is a drop beside the deck: a concrete edge beam 0.5 m wide rising 0.25 m
  (`EDGE_BEAM_WIDTH`, `EDGE_BEAM_HEIGHT`), and on its outer half a post every 3 m with rails at 1.1 m
  and 0.6 m (`RAILING_HEIGHT`, `MID_RAIL_HEIGHT`). The deck is an edge beam wider each side than its
  road. A footway beside a road bridge all the way widens the road's deck rather than getting one of
  its own (`paths_alongside`).
- **The roadway** is drawn as the road it carries (`deck_paint`): `DECK_ASPHALT`, `DECK_PLANKS` for a
  footpath or a track, `DECK_BALLAST` for a railway.
- **Cable-stayed bridges.** OSM does not say which are, so pylons with stay cables come from
  `LANDMARKS` in `bridge.rs` (a position and radius per bridge): Lundabron has a tower at each end,
  Kolbäcksbron one in the middle.

What OSM has is made drivable before the decks are built (`assemble.rs`):

- **Ways of one bridge are joined.** Bridge ways of a kind that meet end to end, two at a point, are
  one bridge (`joined_bridges`); each piece built alone came down to the ground where it ended.
- **A bridge reaches the top of its bank.** A bridge whose road rises more than a metre past its end is
  lengthened along that road to the top of the rise, up to 40 m (`onto_the_banks`). A span the terrain
  would carry is lengthened only where the road rises past both its ends.
- **A divided road crosses on one deck.** Two bridges of a kind beside each other all the way share a
  deck wide enough for both (`twin_decks`, `Pylons::Carried`).
- **A road over a cutting gets a deck.** A drivable road over a dip narrower than 24 m and more than
  1.5 m deep gets a deck flush with the road, with no railings (`cuttings`, `Pylons::Flush`). The paving
  between close carriageways is not a road for any of these rules.
- **Railways get the same** (`railway.rs`): joined and lengthened along tracks, ramps following the
  track on (`railway::lead`), at most 2.5 % (`MAX_GRADE_RAIL`), level across; a flush deck over a dip
  narrower than 40 m (`track_cuttings`); tracks within 2 m of each other's beds share one deck
  (`railway::decks`, `SHARED_GAP`). A road and a track never join, so neither rises where they share a
  point: a level crossing.
- **No pier stands on a road** or a track that goes under the bridge.

A bridge's concrete (deck, piers, railings) is cut into sections and each section is a building of
kind `BUILDING_BRIDGE`, which blasts can bring down ([DESTRUCTION.md](DESTRUCTION.md#bridges)). The
steel (pylon, stay cables) stays in the collision mesh of the tile of its position, listed in
`Tile.bridges` as `(first, steel)`. A road a deck carries has `carried` set (`carried_runs`): it is
driven, routed along and drawn on the map like any road, but not painted on the ground under the deck,
and nobody spawns on it.

## Water

Water comes from the OpenStreetMap read (`osm_water::from`): lakes (`natural=water`, reservoirs) and
wide rivers (`waterway=riverbank`, `water=river`) are polygons, rivers and streams are centre lines in
the direction the water flows, and the sea is built from the coastline. The data has no surface
height, depth or line width, so the importer works them out: a lake's level is the median of the DTM
inside it, a river falls along its course in steps fitted to the DTM, a river's line is given banks
and a channel, the beds are carved as bowls, and the current, foam and stirring of every river are
solved over its bed. [WATER.md](WATER.md) has how each is made and drawn.

What the tiles carry: `Tile.water` (the surface height at every ground sample, `NO_WATER` where none),
`Tile.reach` (how wide the open water is, which the waves grow with), `Tile.flow`, `Tile.foam`,
`Tile.stir` and `Tile.lane` (a river's current and what it does to the surface, empty where nothing
flows), and `Tile.streams` (2.5 m ribbons on the terrain). A stream goes under the roads and railways it
crosses as through a culvert: a way tagged `tunnel` is left out, and the stretch within a road's half
width or a track's ballast plus `CULVERT_SHOULDER` (1.5 m) is cut out (`assemble::culverted`). Water is
no cover. With `--cell 0` or `--no-water` the world has none.

### The sea

The sea has no polygon in OSM: coastline ways (land on the left) are joined, cut at the edge of the
world's grid and closed clockwise along it (`osm_water::sea`); islands become holes. The height model
leaves the sea out, so its surface is fixed at 0 m. Its bed follows only the distance `s` from land,
`0.3 + 11.7·t·(1.5 − 0.5·t)` m with `t = s / max(S, 600 m)` and `S` the farthest any sea sample is from
land, so it shelves gently off the beach to 12 m at the far edge. A world lying wholly in the sea gets
none.

## Fences, walls and power lines

They go in the tiles' `lines` layer (`Line`, `LINE_*`), left out of a tile file that has none. A fence
or wall is cut at tile borders like a road, with a point at every post (`LineKindDef::step`), and is
opened where a road crosses a wall (`open_at_roads`). A power line is its poles, set at its bends and
no more than 55 m apart (260 m for steel pylons), each span in the tile of its first pole, with the
ground height under every point. They come from the orienteering map and from OSM (`osm::line_kind`):
`barrier=fence`, `barrier=wall` and `barrier=city_wall`, `power=minor_line` (wooden poles) and
`power=line` (steel pylons); inside an orienteering map's outline OSM's are cut away. Every power line
clears its lane of trees, 14 m wide under wooden poles and 40 m under pylons (`under_power`), since the
laser reads the wires and pylons as trees. The poles are colliders like rocks. How fences and walls
stop things and break is in [BUILDINGS.md](BUILDINGS.md#fences-and-walls); they are drawn by
`crates/worldmesh/src/lines.rs`.

## Airfields

A world gets a military airfield where its `area.json` asks for one, for [the
front](GAME-MODES.md#the-front):

```json
"airfields": [
  { "at": [63.8450077, 20.1960257], "bearing": 105,
    "gates": [[[63.8440195, 20.1902437]], [[63.8421406, 20.1982386]]] }
]
```

- **`at`** is the middle of the site and **`bearing`** the way aircraft take off and land, in degrees
  clockwise from north. The site is 400 m along that and 194 m across, all of it on painted tiles. The
  strips are to the left of the middle and the buildings to the right.
- **`gates`** are the ways in. Each is a road from the airfield's service road over the points given
  to the last, which has to be within 20 m of a public road and is joined to it.

Every airfield has the same layout (`shared::airfield`), and `airfield.rs` stamps it into the map:

- **Before the world is built** from the map, whatever is on the site and within 6 m of it goes: its
  buildings, and the stretches of roads, paths, railways and fences across it. Power lines go for 260
  m past the ends. The airfield's own grass, service road, gates and buildings are put there instead,
  as if OpenStreetMap had them, so everything after that treats them as any other, from walls that
  break to the map. A building within 6 m of a gate's road goes too. The import prints how many did.
- **The ground** under the site is levelled as a building's pad is, by up to 6 m. More than that is
  left as a slope, so pick a site that is flatter than that.
- **After it is built** the asphalt is laid and the trees, crops and stones are taken off the site. So
  are the trees that stand in the way of an aircraft coming in, for 340 m before the strips and 60 m
  past them: the further out, the taller they may be.

The manifest's `airfields` have the middle, the heading and the height of each. All else about them is
worked out from the layout. To choose a site, look for open and level ground, and try it: the import
prints how many buildings went, how many ways were cut and how many trees were felled on the way in.

## Orienteering maps

An OCAD map (`.ocd`, versions 9 to 2018) is a second source next to OSM, in `ocad/`. Where it reaches
it replaces OSM's roads, buildings and cover, and places what OSM does not have: every boulder, group
of boulders, stony ground and small path. Outside it nothing changes. A world names its map in
`area.json`, so that editor builds get it too:

```json
{ "tiles": [...], "cell": 1, "ocad": "temp-maps/ocad/map.ocd", "ocad_shift": [0, 0],
  "minimap_image": "temp-maps/ocad/map.png" }
```

Maps belong to their clubs, so they stay in the git-ignored `temp-maps/ocad/`. Check a new map first:

```bash
cargo run -p osm-import --bin ocd-dump -- temp-maps/ocad/map.ocd
```

That prints the version, the georeferencing, the tiles the map covers (a world needs them, and a
margin) and how many objects it has of each symbol. The `add-orienteering-map` skill has the steps.

- **The map must be in SWEREF 99 TM, grid code 13002, and drawn to ISOM 2017.** Anything else is
  refused with a message, and the world is built without it. The table is in `ocad/isom.rs`.
- **Placement.** The build prints `median offset` against OSM's buildings. `ocad_shift` moves the map,
  in metres east and south.
- **The outline** is the convex hull of the map's objects. Plain forest is undrawn in ISOM, so the
  whole outline is laid as wood under the rest, and no rocks are made up inside it.
- **What the map does not decide.** The terrain stays with the laser, but for the knolls and pits it
  adds (set `"cell": 1`, or they fall between the samples). The trees stay with the laser and NMD, but
  open land clears them. The water stays OpenStreetMap's, and so do bridges.
- **`minimap_image`** is a JPEG or PNG render of the map laid over the drawn map, which is then drawn
  4096 px across instead of 2048 so the symbols stay readable. With a world file beside it (`.pgw`,
  `.jgw` or `.wld`, as OCAD's georeferenced export writes, with a `.prj` that must be SWEREF 99 TM) it
  is placed by that, moved by `ocad_shift` as the map is. Without one it must show exactly the extent
  of the map's objects, which `ocd-dump` prints as paper bounds. It looks a few degrees turned, because
  the world's frame has true north up and the map SWEREF's grid north. A PNG's see-through pixels
  inside the outline are drawn white; in a JPEG, white paper joined to a corner outside the map is left
  out. It ships in `minimap.webp`, so a deployed world needs the mapmaker's permission for it too.
- **What the symbols mean**, and what each becomes in the world: [ORIENTEERING.md](ORIENTEERING.md).
- **Stony ground** goes in the tiles' `stones` layer: a 2 m grid of grades, the low seven bits how stony
  (`STONES_DENSITY`) and the top bit a boulder field's blocks (`STONES_ANGULAR`), after `lines` and left
  out when a tile has none. It slows soldiers on foot, and the client draws it. Only orienteering maps
  give it.
- **Crops** go in the tiles' `crops` layer, after `stones`: a 2 m grid of what grows in each cell
  (`CROP_NONE`, `CROP_WHEAT`). Wheat stands on `landuse=farmland` and a map's cultivated land where the
  cover is still farmland once the woods, parks, marsh and water over it are painted, off roads,
  ballast, streams and the 2 m beside them, deep water and buildings ([GROUND-COVER.md](GROUND-COVER.md)).
- **Not imported yet:** the map's walls.

## Map tiles

The game's maps (the minimap and the phone's Map app, [GAME-MODES.md](GAME-MODES.md)) are drawn from
tiles, the way a web map is: `maptiles/{z}/{x}_{y}.webp` next to `world.msgpack`, 512 px squares, lossy
WebP at quality 80 (`maptiles.rs`).

- **The levels.** Level 0 is one square over the whole world. Each level below splits every square in
  four, down to one square per world tile (256 m): 2 pixels a metre.
- **Drawing.** Every level is drawn from the world's shapes (`minimap::render_square`), not shrunk from
  the one below, so the roads stay crisp. Each square reads only the world tiles under it and their
  neighbours, and squares are drawn in parallel.
- **Squares left out.** A square with no world tile under it is left out, and the client draws plain
  paper there.
- **The index.** `maptiles/index.json` gives the levels, the side of a level-0 square in metres, the
  world's north-west corner, and a hash of the whole render. The client asks for tiles by that hash
  (`?h=`), so the service worker can keep them for good and a new render is fetched afresh.
- **In the client** (`client/src/hud/maptiles.ts`, `MapTiles`), a player fetches only the squares in
  view, the coarser one standing in while a finer one loads, up to 192 kept.
- **Redrawing.** A whole import writes them; `osm-import --maptiles worlds/<name>/world.msgpack` redraws
  only the map of a world already built. `scripts/deploy.sh` ships them with the world.

## Regions: Sweden and France

A world is built from one country's data, chosen by where it lies (`region.rs`): France inside
`shared::lambert93::FRANCE` (a box round mainland France and Corsica), Sweden everywhere else. An editor
world says which in its `area.json`. `Region` and `Place` (a world's frame, half-side, degree box and
source coordinates) carry the choice through the importer.

| | Sweden | France |
|---|---|---|
| World frame (`Manifest::frame`, `shared::world::Frame`) | equirectangular round the centre, longitude scaled at `SCALE_LATITUDE` (63.8°) | Lambert-93 (EPSG:2154), shifted to the centre |
| Editor grid (`Region::grid`) | 256 m tiles from central Umeå | 256 m tiles of Lambert-93 from (700 000, 6 600 000) |
| Terrain | Lantmäteriet DTM (STAC, SWEREF 99 TM) | IGN MNT 0.5 m (WMS-R), or `--dem` |
| Laser | Lantmäteriet Laserdata Skog (STAC, credentials) | IGN LiDAR HD COPC (WFS index, open) |
| Water | OpenStreetMap | OpenStreetMap |
| Planted trees | Umeå's register | Paris's register, in Paris |

The fixed scale latitude suits Sweden only: at 47° N it would stretch a world 1.55 times east to west.
Lambert-93 is conformal, true to scale within 0.3 % in mainland France, and the grid IGN's data comes
in, so a French world's metres are IGN's and nothing is reprojected. Its meridians converge, so a
French world's grid north is turned up to a few degrees from true north, and its tiles are drawn turned
on the editor's map. `shared::lambert93` is the projection (tested against IGN's worked example) and
`client/src/editor/lambert93.ts` its copy for the editor.

```sh
cargo run --release -p osm-import -- --center 47.3966,0.6880 --half 384 --cell 1   # Tours, by Pont Wilson
```

### What IGN's laser gives

LiDAR HD has about 17 returns a square metre (Lantmäteriet's about 1) and full ASPRS classes, so
buildings, trees and bridges are read off the data rather than guessed. Outlines stay OSM's wherever it
has one: French OSM outlines come from the cadastre and beat anything traced.

| Class | Meaning | Use |
|---|---|---|
| 2 | ground | (the MNT is made from it) |
| 4, 5 | vegetation 0.5 to 1.5 m, over 1.5 m | bushes, trees |
| 6 | building | measured roofs, and the buildings OSM lacks |
| 9 | water | in the MNT, so in the water levels |
| 17 | bridge deck | deck heights |
| 64 | permanent structures: walls, pylons | not used yet |

#### Measured roofs

`field.rs`: a 0.5 m field of the highest class-6 return over each footprint, gaps filled from their
neighbours, meshed by cutting the footprint's triangles along the field's cells with walls rising to
the field along every edge. Towers, steps, domes and spires come out as measured. `roof::fit` stays the
fallback where returns cover under 35 % of a footprint, and a house the catalogue fits well keeps the
catalogue's roof. Measured roofs make far more collision boxes than fitted ones (their cube steps are
irregular), which is what a French world's extra tick cost is; fewer boxes is the first thing to try if
one runs heavy.

#### Buildings OSM lacks

`footprints.rs`: per tile (plus 40 m), a 0.5 m raster of class-6 returns at least 2 m above the ground;
what lies on or within 1.5 m of an OSM outline is struck out; one-cell gaps are closed, and regions of
at least 20 m² are traced by their cell edges and simplified to within 0.6 m. A region whose centre is
on water (a moored boat) is dropped. Laser-found regions, and OSM footprints over 1000 m², are cut on a
fixed 32 m lattice (`footprints::pieces`), each piece its own building, so a city block's structure
check stays cheap and its courtyards stay open; all pieces of one cut building share their colours. A
block mapped with a yard stays one building ([BUILDINGS.md](BUILDINGS.md#courtyards)).

#### Bridge decks

`bridge::measured_profile`: each 3 m cross section of an OSM `bridge=*` way takes the median of the
class-17 returns within 2 m; gaps between measured sections are filled linearly; where the way runs on
past the measured span the deck descends at 6 %, never below the ground. Inference stays the fallback
when under half the sections are measured.

#### Trees and bushes

The canopy reads class 5 only and does not mask OSM outlines. `canopy::classify_france` is fitted
against the Paris register (`calibration_france`): IGN's intensity runs about a third lower than
Lantmäteriet's, but conifers are again the bright ones, with fewer multiple returns; pine against spruce
is guessed from slenderness. Bushes come from class 4 (`bushes.rs`): one per 2 m block with at least two
1 m cells of three or more returns, at their centroid and measured height (0.6–1.6 m), left out under a
class-5 crown. A hedge comes out as a row of bushes. No rocks or bushes are scattered at random.

#### Colours

`paint.rs`, `ign::photo`: a roof's colour is the median of IGN's aerial photo inside its footprint,
leaving out foliage and deep shadow, snapped to a toon palette of nine roofs. Each palette entry holds
the colour as the photo shows it and as it is drawn, since photo roofs are much greyer. Walls come from
a muted palette (limestone, plaster, sandstone, ochre, some brick) picked by where the building stands.
Both go in `Building::paint`; a failing photo service only means no colours.

### IGN's services

- **Tile index:** the WFS `https://data.geopf.fr/wfs/ows`, layer `IGNF_LIDAR-HD_METADONNEE:metadata`,
  one feature per 1 km square and edition (`ign::squares`). A bbox query also returns squares that only
  touch its edge, so they are filtered. `coordonnees_nw` is the north-west corner in km, `url_npl` the
  COPC file (some still say `http://`), and `date_edition` the edition: the newest of each square is
  kept.
- **Point clouds:** COPC, LAS 1.4 point format 6 (no colour), coordinates in centimetres, about 105 MB
  a km², read with range requests (`lidar::read_files`). **The server allows about 10 requests a
  second** and answers 429 over that, so unauthenticated range reads are paced at one per 115 ms across
  all threads, back off and retry, and ask for 2 MiB blocks. A first import of a square kilometre takes
  a couple of minutes.
- **MNT** (`ign::mnt`): WMS-R `https://data.geopf.fr/wms-r`, layer
  `IGNF_LIDAR-HD_MNT_ELEVATION.ELEVATIONGRIDCOVERAGE.LAMB93`, as GeoTIFF: an uncompressed float32 strip
  with GDAL no-data. Pixel centres lie on multiples of 0.5 m when the box reaches 0.25 m past them. The
  importer asks for 400 m pieces on a fixed lattice, only under the painted tiles; the editor's
  Download fetches the same pieces (`Region::tile_window`). IGN's MNT includes the water and virtual
  points, so the lake levels read the laser's water surface as they are.
- **Aerial photo:** the same WMS-R, layer `HR.ORTHOIMAGERY.ORTHOPHOTOS` (20 cm), as PNG, in the same
  400 m pieces at 0.5 m.

### Checking a French world

```sh
cargo test -p shared lambert93
cargo test -p osm-import ign_probe -- --ignored --nocapture                      # network: one hectare of Tours
cargo test --release -p osm-import calibration_france -- --ignored --nocapture   # trees against the Paris register
```

Look at `minimap.webp` next to the world first: the river, the bridges and the old town's blocks
should be where the map has them, with no stretch east to west.

### Not done in France

- Fewer collision boxes for measured roofs.
- Cutting a block with a yard into pieces as one without is, keeping its yard open.
- Class 64 as props; the photo's colours on the map; BD TOPO's building use, heights and wall materials.
- The "IGN – LiDAR HD" attribution in the client's credits.

## Hand-placed spawns, vehicles, items and animals

The map editor writes `spawns`, `vehicles`, `items` and `animals` (latitude and longitude, plus
`kind`/`yaw`, `item`/`count`, or `kind`/`count`) into the world's `area.json`. They are not part of
`world.msgpack`, so changing them needs a save and a server restart but no new import. The server reads
`area.json` next to the manifest at start (`crates/server/src/placements.rs`). Vehicles, items and
animals are only where they are placed: the server adds none of its own. Placed spawns replace the
generated spawn points. Anything outside the painted tiles is dropped. A vehicle's `yaw` is in radians
as the simulation counts it (0 faces north, positive turns left).

## Output

`world.msgpack` is the manifest: the frame, extent, tile size, ground spacing, spawns, the tile list
with each file's FNV-1a hash, and what is needed whole wherever the player is (the ski lifts, a world's
bus lines, fuel stations, dealers, airfields, disc golf holes, the rivers' colour). Each tile is its buildings and
their looks and cells, roads, rails, collision mesh, ground, cover, trees, water and its rasters,
streams, bridges' steel, lines, stones, crops, graves and detail, in world-absolute centimetres. The
fields are `Manifest` and `Tile` in `crates/shared/src/world.rs`.

**The world format is checked, never upgraded.** Both sides check `WORLD_VERSION` and read only the
current layout. When the layout changes, bump it in `crates/shared/src/world.rs` **and**
`client/src/world.ts` and re-import every world (`osm-import --area worlds/<name>/area.json --out
worlds/<name>/world.msgpack`). The client's `world.spec.ts` and server tests read the small synthetic
world committed in `fixtures/world/`, so with any format change regenerate and commit it:
`cargo run -p osm-import -- --synthetic --out fixtures/world/world.msgpack`.

```sh
cargo test -p osm-import        # classification, roofs, tiling, cache
cargo test -p osm-import lidar_probe -- --ignored --nocapture   # needs credentials and network
```
