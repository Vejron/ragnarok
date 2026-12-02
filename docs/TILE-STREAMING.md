# Tile streaming

How the client brings a tile of the world in and out around the player, and which thread does what. The rule: the main thread only does what has to happen in step with the frame (input, prediction, colliders, the scene, the GPU upload). Everything else a tile turns into is made by one pure function, `prepareTile`, in one Web Worker, and the arrays are transferred back without copying. Rust compiled to WASM is used where the client must compute exactly what the server does.

On the 1 m dev world, attaching a tile costs the main thread about 0.3 ms to wrap its arrays in meshes (p95 1.1 ms), plus about 1.4 ms for its colliders (see [Costs](#costs)). On a town of `worlds/test` today, the whole of a tile's frame is at most about 4 ms, with its buildings made solid a few a frame afterwards; [FRAME-PERFORMANCE.md](FRAME-PERFORMANCE.md) has how that is measured and what was taken out of the frame.

## Threads

```mermaid
flowchart LR
  subgraph main["Main thread"]
    direction TB
    S["TileStreamer<br/>fetch · hash · decode"]
    P["WorldView.prepareTile"]
    A["WorldView.attachTile<br/>≤ 4 ms a frame, ≥ 1 tile<br/>tileGroup · buildWater"]
    SIM["ClientSim · WASM #1<br/>Rapier colliders · prediction"]
    D["Carve state · BuildingDamage<br/>Shell (carve_* in WASM #1)"]
    S -- "TileData" --> P
    P -- "PreparedTile" --> A
    A -- "tile bytes" --> SIM
    D -- "carveBuilding · fellBuilding" --> SIM
  end
  subgraph tw["Tile worker (keeps every prepared tile's ground)"]
    T["prepareTile · WASM #2<br/>terrain · relief · cover<br/>roads · rails · water<br/>buildings · surface · grass"]
  end
  P -- "TileInput (clone)" --> T
  T -- "PreparedTile (transfer)" --> P
  T -. "shaded: new relief for a neighbour" .-> A
  A -. "remesh · drop" .-> T
  SRV[("Server · native Rust<br/>same crates/shared + crates/sim")]
  SRV -- "snapshots · carved · fell" --> D
  main -- "inputs" --> SRV
```

| Thread | Owns | Keeps between tiles | WASM |
|---|---|---|---|
| Main | Streaming, the scene graph and GPU upload, prediction and colliders (`ClientSim`), carve and damage state, surface and grass lookups | Everything that is attached | #1, the whole simulation module, initialised by `SimMotor.create` |
| Tile worker (`render/tile.worker.ts`) | `prepareTile` for every streamed-in tile, and remeshing a tile's terrain at another level of detail | The ground and relief of every tile it prepared, until `drop` | #2, the same module, initialised in the worker and awaited before the first tile. It meshes the terrain, the roads and rails, the water, the buildings, the fences and power lines and the ground's rasters (`crates/worldmesh`) |

Without a worker (no `Worker` or `OffscreenCanvas`: tests, Node), or when a request fails, `attachTile` runs the same `prepareTile` on the main thread. There is one fallback, and it is the same code.

## A tile's life

```mermaid
sequenceDiagram
  autonumber
  participant St as TileStreamer
  participant WV as WorldView (main)
  participant TW as Tile worker
  participant Sim as ClientSim (WASM #1)

  St->>St: fetch · worldHash · decodeTile
  St->>WV: prepare(ref, tile)
  WV->>TW: prepare(TileInput: tileParts, ground, salt, level, undrawn, place)
  TW->>TW: prepareTile, with the neighbours it holds
  TW-->>WV: prepared: PreparedTile
  TW-->>WV: shaded: relief for each neighbour whose seam changed
  WV-->>St: prepared
  Note over St: queued, nearest first, until a frame has time
  St->>WV: attach(ref, tile)
  WV->>WV: tileGroup: terrain, ribbons, buildings, trees as meshes
  WV->>WV: buildWater · keep the surface and grass rasters
  WV->>Sim: addTile(bytes): Rust decodes them, builds the ground, trunks, fences
  Note over WV,Sim: each frame after, buildPending: its buildings, nearest first
  Note over WV,TW: while attached, moving away or nearer
  WV->>TW: remesh(level)
  TW-->>WV: meshed: terrain buffers
  Note over St: beyond the unload radius
  St->>WV: detach
  WV->>Sim: removeTile
  WV->>TW: drop: forget its ground
```

**The tile file** (`Tile` in `crates/shared/src/world.rs`) is msgpack. The bulky fields are binary, so decoding is mostly taking views:
- **Ground:** most of what a client downloads, so it is packed (`heights`): rounded to `GROUND_STEP` (2 cm), each sample written as its difference from the plane through its left, above and above-left neighbours, zigzagged, as `[step, bin]` with every low byte first and then every high byte. On smooth ground the differences are mostly 0 and ±1, and the home world's heights come to 4.8 MB after brotli instead of 12.8 MB.
- **Water:** heights in centimetres as a `bin` of little-endian `i32`s (`samples32`), read as an `Int32Array` and converted to metres. It is one level over wide areas, so it compresses to almost nothing as it is.
- **Detail slopes:** a `bin` of `i8`s (`samples8`).
- **Building cells:** packed into `bin`s (`Bits`).

The rest (cover, roads, trees, the collision mesh) are arrays of numbers.

**Streaming** (`stream.ts`):
- **Load and unload:** tiles within 450 m of the player are loaded, and dropped again beyond 550 m, with four fetches at a time. The game's first frame waits only for those within 150 m ([LOAD-TIME.md](LOAD-TIME.md)).
- **Prepare:** `prepare` runs off the frame and is always awaited before a tile is attached or discarded, so a worker reply never arrives for a tile the view has already dropped.
- **Attach:** the ready queue attaches the nearest tiles first, for up to 4 ms a frame, but always at least one, whatever it costs. That is why everything costly happens in `prepare`.

**Prepare** (`WorldView.prepareTile`) sends the worker a `TileInput`:
- **`tileParts`:** the tile's cover, roads, rails, water, streams, buildings, bridges, collision mesh and detail slopes. The trees and the file's bytes are left out.
- **`ground`:** its ground heights.
- **`salt`:** for the building colours.
- **`level`:** the terrain's level of detail for its distance.
- **`undrawn`:** the buildings to leave out (fallen, or drawn as shards).
- **`place`:** where the tile lies, for the rasters.

The worker answers with a `PreparedTile`, which `WorldView` keeps in `prepared` until the tile attaches.

**Attach** (`WorldView.attachTile`) is the frame's work:
- **Damage check:** if more buildings came down while the tile was being prepared, the buildings alone are rebuilt here (`buildingBuffers`).
- **Meshes:** `tileGroup` wraps the terrain, ribbons and building buffers in meshes with shared materials, and adds the trees. `buildWater` does the same for the water. The worker has packed their vertices in the renderer's layout (`packPrepared`), so the renderer only copies them to the GPU; the water keeps its arrays as well, for its refinement.
- **Lookups:** `Surfaces.add` and `Grass.addTile` keep the prepared rasters for what the main thread asks about the ground under a point.
- **Colliders:** `ClientSim.addTile` decodes the tile's bytes again in Rust and builds its ground, trunks, fences and tombstones. It stays on the main thread because the predictor steps the simulation with every input and replays it on correction. Its buildings wait in a queue (`Physics::build_pending`): every frame `WorldView.buildNear` makes solid those within 80 m of the camera, and as many more as about 2 ms allows, nearest first, each with what was done to it meanwhile (cells carved out, gates opened). Working out a town tile's every look and collider at once held its frame up by as much as 12 ms.
- **Damage first:** buildings that fell, or were hurt, while the tile was away are taken out at once.

**Level of detail.** The terrain is simplified to one of three error levels (`TERRAIN_LOD_ERRORS`, 4, 15 and 50 cm) by distance: up to 150 m, up to 320 m, beyond, with 20 m of hysteresis. When the viewer has moved 8 m, `WorldView.focus` asks the worker to `remesh` tiles whose level changed, from the ground it kept. Ribbons and water are draped on the true ground and are not remeshed.

**Seams.** A tile shaded or draped before its neighbour arrived only saw its own edge. The worker re-sends the relief of every neighbour when a tile arrives (`shaded`). A tile prepared on the main thread is re-stitched there (`restitchTerrain`). Ribbons and water are draped once, with whatever neighbours were there, and not redone.

## What `prepareTile` makes

```mermaid
flowchart LR
  IN["TileInput"] --> TER["terrainBuffers<br/>RTIN mesh at the level's error"]
  IN --> REL["reliefPixels<br/>baked shading, past the edge via around"]
  IN --> COV["paint: cover on an OffscreenCanvas<br/>→ ImageBitmap"]
  IN --> DR["drapedMeshes"]
  DR --> RIB["roadRibbons · railRibbons<br/>one GroundShade"]
  DR --> WAT["surfaceBuffers · streamBuffers"]
  IN --> BLD["buildingBuffers<br/>interior_of (WASM) · ranges"]
  IN --> GRD["groundRasters (one WASM call)<br/>surface · gardens · grass · wetness · shore · stones"]
  TER & REL & COV & RIB & WAT & BLD & GRD --> OUT["PreparedTile"]
```

- **Terrain** (`render/terrainmesh.ts`): `terrainBuffers` at the requested error, and `reliefPixels`, which reads the neighbours' ground through `around`.
- **Cover:** painted by the `paint` the caller passes. The worker paints on an `OffscreenCanvas` and sends an `ImageBitmap`. Without one, the cover is left out and `tileGroup` bakes it on a DOM canvas.
- **Roads and rails** (`render/roads.ts`, `rails.ts`, through `render/groundmesh.ts`): ribbons that share one `GroundShade` (`render/shade.ts`). It caches node heights and normals and a 3 m lattice of ring means for the tile and 16 m past its edge, so a ribbon vertex costs about one height sample instead of fourteen.
- **Water** (`crates/worldmesh/src/water.rs`, through `waterBuffers` in `render/groundmesh.ts`): the lake and river surface, and stream ribbons. `render/watermesh.ts` keeps their type and the numbers the shader shares.
- **Buildings** (`crates/worldmesh/src/buildings`, through `buildingBuffers` in `render/buildingmesh.ts`): the looked buildings' walls with their windows cut, roofs, eaves, trim and rooms, the others' collision triangles, welded, with each building's vertex range and the glass of the windows apart.
- **Fences, walls and power lines** (`crates/worldmesh/src/lines.rs`, through `lineBuffers` in `render/lines.ts`): posts, poles and walls as one mesh, the wires and a game fence's netting as two more. A broken piece draws the tile's lines again on the main thread, through the same call.
- **The ground's rasters** (`crates/worldmesh/src/ground`, through `groundRasters` in `render/groundrasters.ts`, one call a tile): what lies under each cell (`Surfaces`), the forest's stands, the gardens, where grass grows (packed as runs), how wet a marsh is, the shore and the stony ground and bare rock. The tile's lists are flattened for it once. Where the main thread was not handed one it asks for that one alone, through the same call (`rasterSurface`, `shoreOf`, `stonesPixels`, `wetnessPixels`, `grassMask`), and the cover painter asks for the fray (`frayMoves`) and the stands (`forestOf`).
- **For the main thread's layers:** the fences, walls and power lines (`lineBuffers`, made in Rust: `crates/worldmesh/src/lines.rs`), and where the gates are (`gatesOfTile`), so `tileGroup`, `Stones` and `GateView` do not work them out again.
- **Packing** (tile worker only): the terrain, ribbons and buildings in the renderer's vertex layout with their bounds (`packPrepared`, `render/packing.ts`).

None of these modules import the engine or touch the DOM. `render/world.ts` turns the result into meshes (`tileGroup`, `ribbonMeshes`, `mergedMesh`), and `render/water.ts` does the water (`buildWater`).

| Message | Direction | Carries | Sent as |
|---|---|---|---|
| `init` | main → worker | world size and tile size | — |
| `prepare` | main → worker | `TileInput` | clone, 0.1 / 0.2 / 0.3 ms |
| `prepared` | worker → main | `PreparedTile`: terrain buffers, relief, cover bitmap, ribbons, water, buildings with ranges, surface and grass cells | transfer |
| `shaded` | worker → main | a neighbour's new relief | transfer |
| `remesh` / `meshed` | both ways | a level / terrain buffers | — / transfer |
| `drop` | main → worker | the tile to forget | — |

The only copies are the input on its way in, which the main thread keeps using, and, in the worker, the ground and relief maps it keeps for seams and the tile's roads and rails, to drape them again on dented ground.

## Damage

```mermaid
flowchart LR
  SRV[("Server")] -- "fell" --> F["fellBuilding"]
  SRV -- "carved · damaged" --> C["BuildingDamage<br/>carve · dent · shards"]
  HIT["a round lands<br/>(chipped)"] --> C
  F --> R["rebuildBuildings"]
  C -- "first carve or dent" --> R
  R -- "only more left out" --> IP["collapse those buildings'<br/>vertex ranges in place<br/>needsUpdateRange"]
  R -- "otherwise" --> FULL["rebuild the tile's<br/>merged mesh (main thread)"]
  F --> COL["dropBuildingColliders<br/>→ ClientSim"]
  C --> COL
```

All damage is handled on the main thread, from the client's carve state, but for what the look worker draws (FRAME-PERFORMANCE.md): a hurt building's redraw, the sections that fall from it (cut out with the redraw that shows their hole), and its rubble heap:
- **The carve state:** `goneBuildings`, `BuildingDamage`, and `Shell` in `sim/carve.ts`, which unpacks a building's cells only once something asks after single cells.
- **What the worker knows:** nothing about damage. It only builds a tile as it was when it was prepared.
- **Taking a building out:** when a building's first dent hands it to the shards, the merged mesh collapses that building's vertices onto one point and re-sends only that range. A full rebuild happens only if a building comes back.

## Costs

The 1 m dev world (`client/public/dev`, 121 tiles of 256 m). Times are in ms per tile: median / p95 / max.

| Stage | Where | Now | Before this work |
|---|---|---|---|
| `tileGroup` + `buildWater` | main (Chrome) | 0.30 / 1.10 / 4.3 | 22.4 / 38.2 / 52.8, everything built on the main thread |
| Posting `prepare` | main (Chrome) | 0.10 / 0.20 / 0.30 | — |
| Hash + decode | main (Chrome) | 0.40 / 0.60 / 0.90 | about 4.5 median (Node) |
| `ClientSim.addTile` | main, WASM (Node) | 1.41 / 3.14 / 5.21 | same; its buildings are now made a few a frame after it |
| A building falling | main (Node) | 0.03 / 0.09 / 0.16 | 0.29 / 7.43 / 11.87 |
| `prepareTile`, the whole tile | worker (Node) | 26.2 / 35.0 / 61.0 | — |
| of which roads + rails | worker (Node) | 2.8 / 7.7 / 14.5 in Rust through WASM, on Umeå's tiles with any | 6.1 / 18.7 / 39 in TypeScript on Umeå; 5.7 / 13.2 / 20.4 on the dev world; 24.7 / 55.2 / 101.4 on the main thread before that |
| of which the terrain mesh, finest level | worker (Node) | 6.1 / 6.8 / 10 in Rust through WASM, on Umeå | 8.3 / 11.4 / 31–38 in TypeScript, on Umeå; 9.0 / 12.1 / 18.6 on the dev world |
| of which the water | worker (Node) | 0.6–1.6 median in Rust through WASM, by world, over tiles with water | 4.5–9.8 median in TypeScript |
| of which buildings | worker (Node) | Umeå 29 median, 129 p95 in Rust through WASM, the rooms included | 61 / 306 in TypeScript on Umeå; 1.8 / 10.2 / 15.4 on the dev world, before houses had rooms; up to 21 ms on the main thread |
| of which the relief map | worker (Node) | 1.3 / 1.5 / 2.1 in Rust through WASM, on Umeå | 6.4 / 6.9 / 8–10 in TypeScript, on Umeå |
| of which surface raster + grass mask | worker (Node) | about 0.7 / 1.8 / 2.6 | 0.9 / 3.1 / 11.5, on the main thread |

`prepareTile` takes about 26 ms of the worker's time per tile, so one worker keeps up with about 35 tiles a second. Tiles are fetched from 450 m away and arrive a few a second at driving speed, so that is plenty.

**Garbage.** Decoding a tile allocates about 0.5 MB on the main thread's heap and keeps about 150 KB of it. The rest is msgpack's temporary arrays for the cover, roads and trees, which die young. That was 1.1 MB before the ground and water became raw bytes. The worker allocates more (about 1.3 MB of shading cache per tile), but its collections never touch the frame. Off the heap the tile also keeps its ground and water heights (264 KB each) and its collision mesh; the file itself is let go once the physics has read it. [MEMORY.md](MEMORY.md) has what a tile holds in all, and how to measure it.

To measure, from `client/`:

```sh
BENCH=1 npx vitest run tiles.bench --silent=false
```

`src/__tests__/tiles.bench.spec.ts` times every stage, and `prepareTile` as a whole, over the dev world. Every tile's ground is loaded, so ribbons near an edge sample their neighbours as in the game. It skips itself without `BENCH` or the dev world. Node runs V8 as Chrome does, so the numbers are close but not the same: Chrome was faster on hashing and decoding.

## Code map

| File | What |
|---|---|
| `client/src/stream.ts` | `TileStreamer`: what to load and unload, fetches, the ready queue and the attach budget |
| `client/src/world.ts` | `fetchTile`, `worldHash`, `decodeTile` |
| `client/src/worldview.ts` | `prepareTile`, `tileInput`, `attachTile`, `discardTile`, `focus` (level of detail), damage entry points |
| `client/src/render/tileprep.ts` | `prepareTile`, `TileInput`, `PreparedTile`, `tileParts` |
| `client/src/render/tileworker.ts`, `tile.worker.ts` | The tile worker: its messages, its kept grounds, seams and remeshing |
| `client/src/render/terrainmesh.ts` | Levels of detail and cover painting; the terrain mesh and its relief map are `terrain_mesh` and `relief_pixels` in `crates/worldmesh` (through WASM, [QUEST.md](QUEST.md#worldmesh)) |
| `client/src/render/groundmesh.ts` | `drapedMeshes`: a tile's roads, rails and water |
| `client/src/render/groundmesh.ts` → `crates/worldmesh/src/ribbons` | Roads, car parks, rails and ski tracks, made in Rust through WASM (`ribbonsOf`, [QUEST.md](QUEST.md#worldmesh)) |
| `client/src/render/roads.ts`, `rails.ts`, `watermesh.ts` | The ribbons' types, the track on bridges' decks, and the water meshes' type and shader numbers |
| `crates/worldmesh/src/water.rs` | The water meshes, for both clients |
| `client/src/render/shade.ts` | Height sampling and tone |
| `client/src/render/buildingmesh.ts` | `buildingBuffers` (the Rust's, flattened in and read back), and each building's colours and style for the main thread (`building_styles`) |
| `crates/worldmesh/src/buildings` | The buildings' meshes and glass, for both clients |
| `crates/worldmesh/src/lines.rs` | The fences', walls', guard rails' and power lines' meshes, for both clients; `client/src/render/lines.ts` keeps their materials |
| `crates/worldmesh/src/ground`, `client/src/render/groundrasters.ts` | The ground's rasters (surface, forest stands, gardens, grass, wetness, shore, stones, fray), for both clients; `sim/surface.ts`, `grassmask.ts`, `shore.ts` and `forest.ts` keep the lookups the main thread makes |
| `client/src/render/world.ts` | `tileGroup`, `buildTile` (prepare and wrap at once, for tests), `rebuildBuildings` |
| `client/src/sim/carve.ts` | `Shell`: a building's cells, through WASM |
| `client/src/sim/motor.ts` | `SimMotor` / `ClientSim`: WASM #1 |
| `client/src/hud/maptiles.ts` | `MapTiles`: the map's own tiles (a pyramid of pictures, not world tiles), fetched by what the minimap and the phone show ([WORLD.md](WORLD.md#map-tiles)) |

## Open

- **Play-test.** Check roads at tile seams, in ditches and on distant tiles (beyond 320 m the terrain is drawn up to 50 cm off the true ground), and water. Record a Chrome trace while driving across the dev world: are any frames over 20 ms, and what are they spent on? Per-frame garbage in the game loop is measured by `mem-bench.mjs` ([MEMORY.md](MEMORY.md)).
- **Ribbon seams.** Re-drape the ribbons along a shared edge when a neighbour arrives, as the relief is, if roads show a step there.
- **Carve-only WASM for the worker.** The worker loads the whole simulation module (Rapier included) for the carve functions. Its first tile with buildings waits about 46 ms for it, and the module holds memory of its own. Split out a small `carve-wasm` crate only if that shows up in a trace or a memory profile.

## Decided against

- **Moving `ClientSim` into a worker.** Every prediction step would be a message away: a frame of input latency and an asynchronous reconcile. A tile's buildings are made solid a few a frame instead (`build_pending`).
- **A worker per kind of mesh** (as it was: a terrain worker and a buildings worker). It ran a tile's buildings alongside its terrain, but cost two protocols, two prepared maps and a fallback per mesh. The tile worker is one of each. It adds a few milliseconds of latency to preparing a tile, but no frame time.
- **A pool of workers that each prepare whole tiles.** Draping needs the neighbours' ground in one place.
- **Shared WASM memory across threads.** It needs cross-origin isolation headers and WASM threads. That is far more than this calls for.
- **Decoding in the worker.** Hash + decode is 1.2 ms p95 in Chrome, and a worker would cost a clone of `TileData` back.

## History

All on 2026-10-25, on master:

| Commit | Change |
|---|---|
| `b2dc2f5` | A building's faces come straight from its packed cells |
| `f0538a4` | Building meshes are written into arrays of their final size |
| `9e319c7` | A buildings worker |
| `a564a35` | The tile benchmark |
| `a45604b` | `worldHash` uses an indexed loop |
| `614b2a2` | `GroundShade` for road and rail shading |
| `46322e0` | Roads, rails and water move to the terrain worker |
| `97e918b` | `decodeTile` fills its arrays with loops |
| `7ae3cdc` | A fallen building is taken out in place |
| `5456d00` | One tile worker and one `prepareTile` replace the two workers; the surface and grass rasters move off the main thread |
| `65c81ce` | Ground, water and detail are stored as raw bytes (world version 14): decoding halves, its garbage halves, tiles are 30% smaller |
