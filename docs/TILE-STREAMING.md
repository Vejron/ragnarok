# Tile streaming

How the browser brings a tile of the world in and out around the player, and which thread does what.
The rule: the main thread only does what has to happen in step with the frame (input, prediction,
colliders, the scene, the GPU upload). Everything else a tile turns into is made by one pure
function, `prepareTile`, in one Web Worker, and the arrays are transferred back without copying. Rust
compiled to WASM is used where the client must compute exactly what the server does, and for the
meshes both clients draw (`crates/worldmesh`, [QUEST.md](QUEST.md#worldmesh)). How a frame is measured
is in [PERFORMANCE.md](PERFORMANCE.md).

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
    D -- "carveBuilding" --> SIM
  end
  subgraph tw["Tile worker (keeps every prepared tile's ground)"]
    T["prepareTile · WASM #2<br/>terrain · relief · cover<br/>roads · rails · water<br/>buildings · lines · rasters"]
  end
  P -- "TileInput (clone)" --> T
  T -- "PreparedTile (transfer)" --> P
  T -. "shaded: new relief for a neighbour" .-> A
  A -. "remesh · reground · buildings · drop" .-> T
  SRV[("Server · native Rust<br/>same crates/shared + crates/sim")]
  SRV -- "snapshots · carved · cratered" --> D
  main -- "inputs" --> SRV
```

| Thread | Owns | Keeps between tiles | WASM |
|---|---|---|---|
| Main | Streaming, the scene and GPU upload, prediction and colliders (`ClientSim`), carve and damage state, the surface and grass lookups | Everything that is attached | #1, the whole simulation module, initialised by `SimMotor.create` |
| Tile worker (`render/tile.worker.ts`, driven by `render/tileworker.ts`) | `prepareTile` for every streamed-in tile; remeshing a tile's terrain at another level of detail, or after a crater | The ground and relief of every tile it prepared, until `drop` | #2, the same module, initialised in the worker and awaited before the first tile |
| Look worker (`render/look.worker.ts`, driven by `render/lookworker.ts`) | Redrawing hurt buildings, cutting out the sections that fall from them, and their rubble heaps; once, at the start, the pictures of what walls and roofs are built of and of the ground's grain (`render/grain.ts`) | Each hurt building's look and cells | the same module |

Without a worker (no `Worker` or `OffscreenCanvas`: tests, Node), or when a request fails,
`attachTile` runs the same `prepareTile` on the main thread. There is one fallback, and it is the same
code.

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
  WV->>TW: prepare(TileInput)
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
  TW-->>WV: meshed: terrain buffers (and ribbons, if their step changed)
  Note over St: beyond the unload radius
  St->>WV: detach
  WV->>Sim: removeTile
  WV->>TW: drop: forget its ground
```

### The tile file

`Tile` in `crates/shared/src/world.rs`, msgpack. The bulky fields are binary, so decoding
(`decodeTile` in `client/src/world.ts`) is mostly taking views:

- **Ground:** most of what a client downloads, so it is packed (`heights`): rounded to `GROUND_STEP`
  (2 cm), each sample written as its difference from the plane through its left, above and above-left
  neighbours, zigzagged, as `[step, bin]` with every low byte first and then every high byte. On
  smooth ground the differences are mostly 0 and ±1, and brotli takes the rest down to about a third.
- **Water:** heights in centimetres as a `bin` of little-endian `i32`s (`samples32`), read as an
  `Int32Array`. It is one level over wide areas, so it compresses to almost nothing.
- **Detail slopes:** a `bin` of `i8`s (`samples8`). **Building cells:** packed `bin`s.

The rest (cover, roads, trees, the collision mesh) are arrays of numbers.

### Streaming

`TileStreamer` (`client/src/stream.ts`):

- **Load and unload:** tiles within `LOAD_RADIUS` (450 m) of the player are loaded, and dropped beyond
  `UNLOAD_RADIUS` (550 m), with four fetches at a time. The game's first frame waits only for those
  within `PRIME_RADIUS` (150 m) ([PERFORMANCE.md](PERFORMANCE.md)). A tile that fails is retried.
- **Prepare:** `prepare` runs off the frame and is always awaited before a tile is attached or
  discarded, so a worker reply never arrives for a tile the view has already dropped.
- **Attach:** the ready queue attaches the nearest tiles first, for up to `ATTACH_BUDGET_MS` (4 ms) a
  frame, but always at least one, whatever it costs. That is why everything costly happens in
  `prepare`.

### Prepare

`WorldView.prepareTile` sends the worker a `TileInput` (`render/tileprep.ts`):

- **`tile`:** the parts it reads (`tileParts`): cover, crops, stones, roads, rails, ski tracks, water
  and its rasters, streams, buildings and their look, bridges, the collision mesh, lines and detail
  slopes, with the trees and graves as flat arrays (`woods`, `graves`). The file's bytes are left out.
  Every part the worker's code reads must be listed here, or the worker builds that part from nothing
  while the sim uses the real thing.
- **`ground`:** its heights as they are now: the file's, with the server's dug ground and every crater
  since laid on them (`WorldView.groundFor`).
- **`salt`:** for the buildings' colours and styles.
- **`level`:** the terrain's level of detail for its distance.
- **`finest`:** the finest level of detail its buildings are made at, for its distance (`finestLevel`).
- **`place`:** where the tile lies, for the rasters.

The worker answers with a `PreparedTile`, which `WorldView` keeps until the tile attaches.

### Attach

`WorldView.attachTile` is the frame's work:

- **Damage check:** if more buildings were hurt while the tile was being prepared, its buildings alone
  are rebuilt here (`buildingBuffers`). Buildings hurt while the tile was away are drawn hurt
  at once.
- **Meshes:** `tileGroup` wraps the terrain, ribbons, buildings and lines in meshes with shared
  materials and adds the trees; `buildWater` does the water. The worker has packed their vertices in
  the renderer's layout (`packPrepared`, `render/packing.ts`), so the renderer only copies them to the
  GPU.
- **Lookups:** `Surfaces.add` and `Grass.addTile` keep the prepared rasters for what the main thread
  asks about the ground under a point.
- **Colliders:** `ClientSim.addTile` decodes the tile's bytes again in Rust and builds its ground,
  trunks, fences and tombstones. It stays on the main thread because the predictor steps the
  simulation with every input and replays it on correction. Its buildings wait in a queue
  (`Physics::build_pending`): every frame `WorldView.buildNear` makes solid those within `BUILD_NEAR`
  (80 m) of the camera, and as many more as `BUILD_BUDGET_MS` (2 ms) allows, nearest first, each with
  what was done to it meanwhile (cells carved out, gates opened). Making a town tile's every collider
  at once held its frame up by as much as 12 ms.

### Level of detail

The terrain is simplified to one of four error levels (`TERRAIN_LOD_ERRORS`: 4, 15, 50 and 100 cm)
by the distance to the tile's nearest edge (`TERRAIN_LOD_RANGES`: 150, 300 and 380 m), with 20 m of
hysteresis (`render/terrainmesh.ts`, mirroring `crates/worldmesh/src/terrain.rs`). When the viewer has
moved far enough, `WorldView.focus` asks the worker to `remesh` the tiles whose level changed, from the
ground it kept, and to drape their roads and rails again where the ribbons' step changed
(`ribbonStep`: a metre near, four from the second level on). A tile's buildings are made whole within
120 m of its edge, hollow within 240 m and as shells further off, with every coarser level beside them
(`BUILDING_TILE_RANGES`; `relevel`, the worker's `buildings`); the renderer picks each building's own
([RENDERING.md](RENDERING.md)). Water is draped once and not remeshed.

### Seams

A tile shaded or draped before its neighbour arrived only saw its own edge. The worker re-sends the
relief of every neighbour when a tile arrives (`shaded`). A tile prepared on the main thread is
re-stitched there (`restitchTerrain`). Ribbons and water are draped once, with whatever neighbours
were there.

## What `prepareTile` makes

- **Terrain** (`render/terrainmesh.ts` over `terrain_mesh` and `relief_pixels` in `crates/worldmesh`):
  the mesh at the requested error, and the relief map, which reads the neighbours' ground through
  `around`.
- **Cover:** painted by the `paint` the caller passes. The worker paints on an `OffscreenCanvas` and
  sends an `ImageBitmap`; without one, `tileGroup` bakes it on a DOM canvas.
- **Roads, car parks, rails and ski tracks** (`crates/worldmesh/src/ribbons`, through `ribbonsOf` and
  `drapedMeshes` in `render/groundmesh.ts`).
- **Water** (`crates/worldmesh/src/water.rs`, through `render/groundmesh.ts`): the lake and river
  surface and stream ribbons. `render/watermesh.ts` keeps their type and the numbers the shader shares.
- **Buildings** (`crates/worldmesh/src/buildings`, through `buildingBuffers` in
  `render/buildingmesh.ts`): the walls with their windows cut, roofs, eaves, trim and rooms, welded, at each
  level of detail, with each building's box and indices (`BuildingParts`) and the glass apart. Each building's colours and style come from the
  same Rust (`building_styles`).
- **Fences, walls and power lines** (`crates/worldmesh/src/lines.rs`, through `lineBuffers` in
  `render/lines.ts`): posts, poles and walls as one mesh, the wires and a game fence's netting as two
  more, and where the gates are (`gatesOfTile`). A broken piece draws the tile's lines again on the main
  thread, through the same call.
- **The ground's rasters** (`crates/worldmesh/src/ground`, through `groundRasters` in
  `render/groundrasters.ts`, one call a tile): what lies under each cell (`Surfaces`), the forest's
  stands, the gardens, where grass grows, how wet a marsh is, the shore and the stony ground and bare
  rock. Where the main thread was not handed one it asks for that one alone, through the same call.
- **Packing** (tile worker only): the terrain, ribbons and buildings in the renderer's vertex layout
  with their bounds (`packPrepared`).

None of these modules import the engine or touch the DOM. `render/world.ts` turns the result into
meshes (`tileGroup`), and `render/water.ts` does the water (`buildWater`).

| Message | Direction | Carries | Sent as |
|---|---|---|---|
| `init` | main → worker | world size, tile size and the season | — |
| `prepare` / `prepared` | both ways | `TileInput` / `PreparedTile` | clone / transfer |
| `shaded` | worker → main | a neighbour's new relief | transfer |
| `remesh` / `meshed` | both ways | a level / terrain buffers, and ribbons if their step changed | — / transfer |
| `reground` / `regrounded` | both ways | a tile's dug heights / its terrain, relief and ribbons again | — / transfer |
| `buildings` / `built` | both ways | a tile's buildings and their finest level / their buffers | — / transfer |
| `drop` | main → worker | the tile to forget | — |
| `failed` | worker → main | why a request failed; the main thread then does it itself | — |

The only copies are the input on its way in, which the main thread keeps using, and, in the worker,
the ground and relief it keeps for seams and the tile's roads and rails, to drape them again on dented
ground.

## Damage

```mermaid
flowchart LR
  SRV[("Server")] -- "carved · damaged" --> C["BuildingDamage<br/>carve · dent · shards"]
  HIT["a round lands<br/>(chipped)"] --> C
  SRV -- "cratered · dug · healed" --> G["WorldView: dig the ground<br/>→ reground in the worker"]
  C -- "first carve or dent" --> R["showBuildings: that building's<br/>part is no longer drawn"]
  C -- "a hurt building's look" --> LW["look worker:<br/>redraw · falling sections"]
  C --> COL["carveBuilding<br/>→ ClientSim's collider"]
```

- **The carve state** is on the main thread: `BuildingDamage` (`render/damage.ts`) and `Shell` in
  `sim/carve.ts`, which unpacks a building's cells only once something asks after single cells.
- **The tile worker knows nothing of damage.** It builds a tile with every building standing.
- **Taking a building out:** when a building's first dent hands it to the shards, its part of the tile's
  mesh is no longer drawn, and it is again if it comes back. Nothing is made or sent anew.
- **A hurt building's look** is redrawn by the look worker, which is told each building once and then
  only what is gone from it, and cuts out the sections that fall with the redraw that shows their hole.
- **A crater** digs the ground of every loaded tile it reaches, gives the physics the new heights
  (`ClientSim.setTileGround`) and has the worker `reground` the terrain, relief and roads; a tile that
  streams in later is dug before it is prepared ([DESTRUCTION.md](DESTRUCTION.md#craters)).

## Measuring

`BENCH=1 npx vitest run tiles.bench --silent=false` (from `client/`) times every stage of
`prepareTile` over the dev world, every tile's ground loaded so ribbons near an edge sample their
neighbours as in the game. It skips itself without `BENCH` or the dev world. Node runs V8 as Chrome
does, so the numbers are close but not the same. A whole tile takes the worker a few tens of
milliseconds, so one worker keeps well ahead of tiles arriving at driving speed; what a tile holds in
memory is measured by `client/scripts/mem-bench.mjs` ([PERFORMANCE.md](PERFORMANCE.md)).

## Not done

- **Ribbon seams.** Re-drape the ribbons along a shared edge when a neighbour arrives, as the relief
  is, if roads show a step there.
- **A carve-only WASM for the workers.** They load the whole simulation module (Rapier included) for the
  meshing and carve functions; split out a smaller module only if that shows in a trace or a memory
  profile.

## Decided against

- **`ClientSim` in a worker:** every prediction step would be a message away, a frame of input latency
  and an asynchronous reconcile.
- **A worker per kind of mesh:** two protocols, two prepared maps and a fallback per mesh, for a few
  milliseconds of latency that never touched the frame.
- **A pool of workers each preparing whole tiles:** draping needs the neighbours' ground in one place.
- **Shared WASM memory across threads:** it needs cross-origin isolation and WASM threads.
- **Decoding in the worker:** hash and decode take about a millisecond, and a worker would cost a clone
  of `TileData` back.
