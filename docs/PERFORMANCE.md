# Client performance

How the browser client's cost is measured and the rules that keep it down: the GPU's frame, the main
thread's frame, memory and a cold start. Each has a script in `client/scripts/` that drives the real game
in headless Chrome. The server's side is [SERVER-PERFORMANCE.md](SERVER-PERFORMANCE.md), the renderer
[RENDERING.md](RENDERING.md), the Quest's GPU [QUEST.md](QUEST.md#getting-more-out-of-the-tiled-gpu).

## Working on the renderer

The engine (`engine/`) is judged by what the GPU spends per frame, and on the high-resolution laptops it
is played on that is pixels and memory traffic, not draw calls: the renderer spends about 0.3 ms of CPU a
frame, while a Retina drawing buffer is millions of pixels drawn with 4× multisampling into 16-bit float
colour.

- **Measure with `node client/scripts/gpu-bench.mjs`** before and after a change: whole frames to the
  GPU's finish at Retina size, each variant timed alternately with the full frame (`--extra`, `--parts`,
  `--breakdown`). Don't trust the per-pass GPU timers on headless Metal, and don't compare against an
  older run. A change that doesn't measure faster is reverted.
- **The main thread is measured with `node client/scripts/frame-bench.mjs`.** One run of it is not
  enough: the same build's median frame differs by half a millisecond from run to run. Run before and
  after in turn, two or three times each, and compare the spreads.
- **The GPU is tile-based (Apple).** It skips hidden opaque pixels itself, so overdraw of opaque,
  non-discarding surfaces is nearly free, and a depth pre-pass only pays for materials that `discard`
  (`ShaderMaterial.depthPrepass`). Never store a multisampled attachment: resolve it in the pass that
  draws it. After the main pass, read the single-sample `sceneDepth` and draw at one sample a pixel.
- **Pixels cost more than triangles.** Solid trees are cheaper than impostors, and the pixel ratio is the
  biggest lever. `rgba16float` was faster than `rg11b10ufloat`.
- **Work that repeats across the screen goes in a texture made once a frame**, by compute where it can
  (the sky panorama the water mirrors), not in every pixel's shader.
- **Memory is measured with `node client/scripts/mem-bench.mjs`**: what the page, the workers and the GPU
  hold, and the garbage a frame makes. A big mesh or texture that nothing reads again is made with
  `uploadOnce`, so only the GPU keeps it; it must then be made again when the renderer is replaced
  (`Scene.onRendererReplaced`).
- **A cold start is measured with `node client/scripts/load-bench.mjs`**: each stage of `Game.start` and
  the time to the first frame, on a fresh build with an empty cache, optionally on a throttled line.
  Anything new the first frame waits for shows up there.
- [RENDERING.md](RENDERING.md#measuring-and-traps) lists the renderer's own traps, WGSL's among them.
- **The Quest engine (`crates/vkengine`) is on a different tiled GPU (Adreno 740).** Keep `discard` out of
  its opaque draws, texture reads out of its vertex shaders, and everything in its one pass.
  [QUEST.md](QUEST.md#getting-more-out-of-the-tiled-gpu) says why and what is still to try.

## The GPU: `gpu-bench.mjs`

```sh
node client/scripts/gpu-bench.mjs --world umea --breakdown
node client/scripts/gpu-bench.mjs --world vindeln --views forest,night --parts gunsmoke --no-shots
```

It loads `worlds/<--world>/` from Vite on port 5287 (or `--url`) in headless Chrome over Metal, a
1512 × 982 window at device scale 2 (a 14" MacBook Pro's buffer), quality `high` (or `--quality`). At each
view it stops the game's loop and times `--frames` renders to `onSubmittedWorkDone()`, each variant
alternately with the full frame, `--rounds` times, and prints the medians.

- **Views:** `forest` (the spawn), `vista` (high ground near it), `water` (a shore), `field` (wheat),
  `ground` (looking down, so what is put along that line is in view and hidden) and `night` (headlamp
  on). In Umeå also `street` (a street of low houses), `centre` (blocks of flats), `meadow` (open grass),
  `road` (asphalt filling the lower half) and `rocks` (a wood with boulders). `--at
  'name=x,z,yaw,pitch,above'` adds one.
- **`--against <url>`** times another build beside this one, in turn and in a Chrome of its own: a change
  against a clone of the tree served on another port. Compare only times from one such run, and only where
  the draws and triangles printed for the two are what the change should make them.
- **`--breakdown`** turns off each costly part in turn: shadows, reflection, sky, shafts and flare,
  effects, trees, grass, crops, buildings, terrain. **`--parts`** limits it to those named, or adds something to the view:
  tree variants (`solids`, `impostors`, `trees2x`), effects ([EFFECTS.md](EFFECTS.md#what-effects-cost)),
  effects buried in the `ground` view (`blastBuried`, `smokescreenBuried`) and one far particle in a pool
  (`smokeFloor`, `haloFloor`, `sparkFloor`: what the pool's passes cost whenever it is not idle).
- **`--extra 'name=<js>'`** adds a variant: the JS sees `g` (the game), `r` (the renderer) and `e` (the
  scene), and returns an undo. **An undo must run all it added to its end**, halos included; the bench
  then draws until the pools read back empty (`settle`), or every later variant reads low.
- **Screenshots** go to `client/bench-out/`; `--shoot` saves one per variant. On a heavy world at scale 2,
  reading the canvas back wedges the page: time with `--no-shots`, take pictures with `--scale 1`.

Headless Metal's per-pass timestamps are misattributed (a quarter-size pass can show 2.7 ms). Software
rendering is far too slow to time. Editing the client mid-run can make Vite reload the page under it.

### What holds on the GPU

- **The multisampled image never leaves the tile.** The main pass resolves as it ends; a short pass copies
  the multisampled depth's first sample into `sceneDepth` for the effects, shafts, beams and flare.
  Multisampled targets are transient attachments (`TRANSIENT_ATTACHMENT`), given no memory.
- **A depth pre-pass only for what discards.** A `depthPrepass` material (the tree impostors) is drawn
  depth-only first (override `PREPASS` 1), then shaded with depth compare `equal` (`PREPASS` 2), its
  position `@invariant`; `ShaderMaterial.coverage` writes its sample mask in the pre-pass.
- **No `discard` in the text of the main view's shaders.** A tiled GPU decides by the pipeline whether it
  can skip hidden pixels, and an `override` constant does not help: the statement must be absent.
- **Pixel ratio 1.5, sharpened.** `maxPixelRatio` is 1.5 on `high` and `medium`, and the output pass
  sharpens what the browser stretches (`Renderer.sharpen`, contrast-adaptive sharpening). The adaptive
  scale lowers it further while frames are slow.
- **Once a frame, not once a pixel.** The water mirrors a 256 × 256 sky panorama drawn by compute
  (`SkyPass.drawPanorama`), only when a material in view binds it; its chop reads a noise baked once at
  load (`chopPixels` in `water.ts`); what is the same over a grass blade or a gust tens of metres across is
  worked out per vertex.
- **Passes with nothing to draw are left out**: an `idle` effect's passes are skipped.
- **`select()` runs both sides**, so a costly choice branches. A shader material gets its pixel position
  from the rasteriser (`Surface.pixel`).
- **Few cards that face the eye** cost less than many that lie over one another: what a crown costs goes by
  its cards' area, not by their number or their triangles.
- **Solid trees to 80 m** (`TREE_LEVELS_FROM`): a solid shades each pixel once, an impostor reads three
  pictures. The impostors stay for weaker GPUs, which pay more for triangles.
- **Triangles count in a town.** A house's rooms, reveals and window frames are most of it, and its shadow
  needs none of them: see the levels in [RENDERING.md](RENDERING.md).
- **What cuts pixels away is drawn last of the opaque** (`DrawItem.cuts`): the tile skips a leaf or an
  impostor hidden behind a wall only if the wall is in the depth already.
- **Opaque draws nearest first only off Apple's GPUs** (`Renderer.nearFirst`).
- **Shadow maps are `depth16unorm`**: steps of 6 mm near and 12 mm far, half the memory.

### Smoke costs by the pixels it starts

A pixel of smoke costs what it costs to start: a buried smoke screen cost the same whether its pixels were
worked out in full or left at once, and a quarter as much with quads half as wide. So the half-resolution
smoke pass tests against a half-size depth of its own, filled by its first draw and never stored, and lays
the smoke over only the rectangle it can touch ([RENDERING.md](RENDERING.md#smoke-at-half-resolution)).

## The main thread: `frame-bench.mjs`

```sh
node client/scripts/frame-bench.mjs --scenario drive --world umea --seconds 40 [--speed 25] [--heading 90]
HOUSE=10 DEMOLITION_OUT=$PWD/client/bench-out/cuts.json RAGNAROK_WORLD=$PWD/worlds/umea/world.msgpack cargo test --release -p server -- --ignored --nocapture demolition_cost
node client/scripts/frame-bench.mjs --scenario demolish --cuts client/bench-out/cuts.json --every 0.6 [--shoot]
node client/scripts/frame-bench.mjs --scenario chaos --world umea --seconds 30 --craters 2000 --people 150 --cars 40 [--deaths 60]
```

It loads the game with `?bench` (Vite on port 5288) and records a CPU profile. It prints the spread of the
frames' intervals and own time (`cpu`), the time in each named span, the costliest functions in long
frames and between frames, and the worst frames; every frame record goes to `client/bench-out/<label>.json`.
`--probe <js>` runs code in the page first (gathering into `window.__probe`), `--after <js>` after.
**Spans** (`client/src/spans.ts`: `span(name, fn)`, or `t = lap(name, t)`) are kept only under `?bench`;
one that ran outside a frame is shown with a `~`.

### A long fight: craters and crowds

`--scenario chaos` stands in for the end of a long session, as headless Chrome has no server: it digs
`--craters` within `--reach` metres through `WorldView.cratered`, feeds `--people` and `--cars` with their
crews as the bytes of whole snapshots 30 a second, and walks the player in a circle while another crater
lands every `--every` seconds; `--deaths` throws that many a minute for the ragdolls. The snapshots are
decoded before the game's frame, so they show in its interval, not its `cpu`.

### Traps

- A long frame shows in the next frame's interval, not its own; the report judges frames by their own time.
- Headless Chrome on Windows runs at about 165 Hz, so an interval of 6.1 ms is a frame with nothing wrong.
- The game alone tries to reach a server and, giving up, reloads the world without its damage; the bench
  stops those tries.
- The `tiles.bench` and `destruction.bench` specs time stages in Node, which is not the browser.

### What holds on the main thread

- **Heavy work goes to a worker.** The tile worker prepares and packs a tile's meshes in the renderer's
  layout (`packVertices`, `render/packing.ts`), so the arena copies bytes as they are; the look worker
  redraws hurt buildings and cuts their falling sections and rubble (`render/lookjobs.ts`). A tile's
  buildings are made solid from a queue (`Physics::build_pending`, `WorldView.buildNear`: those within
  80 m at once, then about 2 ms a frame). [TILE-STREAMING.md](TILE-STREAMING.md) has which thread makes
  what.
- **Ask the cheapest question first, and find things by place**: a grass chunk asks its mask before its
  growth and the rest (`chunkBlades`, `Growth.plantsOn`), and ground layers find craters in a `CraterGrid`.
- **Look again only when something moved**: grass, the forest floor and gardens (`ChunkLayer.update`)
  once the camera has moved half a metre.
- **Do only what plays**: the animator samples only weighted clips, a soldier keeps only the body it wears
  in the scene (`Character.dress`), and the people's gaits, far crowd and ragdolls run in the WASM
  ([PEOPLE.md](PEOPLE.md)).
- **Each Web Audio call costs**: a param is written only when its target has moved half a percent
  (`Eased` in `vehicleaudio.ts`, [AUDIO.md](AUDIO.md)).
- **Upload only what was written**: the bone table sends each written range (`engine/src/gpu/bones.ts`);
  the arena (`gpu/arena.ts`) uses `writeBuffer` up to 64 KB and a ring of 4 MB mapped staging buffers past
  it; readbacks never wait for the GPU.
- **Generic typed-array paths are slow**: `Int32Array.from(a, map)` took eight times a loop into a kept
  array (`centimetres` in `worldview.ts`).
- **Calls into the WASM are cheap** (tens of nanoseconds); the work inside is what costs.

## Memory: `mem-bench.mjs`

```sh
node client/scripts/mem-bench.mjs --label <name> [--walk] [--held-only] [--eval <js>] [--seconds 10]
```

It prints the JS heap and typed arrays' storage on the page and in each worker after a forced collection;
every GPU texture and buffer alive by label (it wraps `createTexture` and `createBuffer`, since WebGPU
cannot be asked); the GPU process's footprint (`footprint <pid>`, not `ps`, which leaves the textures out);
and bytes allocated a frame, by function. `--walk` goes 600 m off and back to show what a tile leaves.
It serves from `[::1]:5288`, which the game server refuses, so the client plays alone: pass `--url
http://127.0.0.1:5173/` with a server and bots to measure a busy game. The WASM module's memory never
shrinks and is not in the typed arrays: read `memory.buffer.byteLength` with `--eval`.

- **`uploadOnce`** for a tile's buildings, terrain, roads, grass chunks and cover, and the trees' atlas; a
  fallen building is a part no longer drawn (`MeshParts.hidden`). When the renderer is replaced the tiles go through the streamer again (`Game.redrawWorld`) and the atlas is baked again.
- **Buildings are welded** (`Soup::into_mesh`) within a building at one level of detail, never across, so
  each is a range of its own.
- **The vertex arena grows by half, by 64 MB at most**, and never shrinks.
- **A frame makes as little garbage as it can**: names, keys and vectors are made once and looked up by
  number.

## Cold start: `load-bench.mjs`

```sh
node client/scripts/load-bench.mjs [--world umea] [--runs 5] [--down 20 --latency 40] [--cpu 4] [--warm] [--no-build]
```

It builds the client as a deploy does (release WASM, `vite build`, left in `src/sim/wasm` until `npm run
build:wasm`), serves it over HTTP/2 with brotli, and loads it with an empty cache and no service worker
`--runs` times. Each stage of `Game.start` leaves a `load.<stage>` measure (`client/src/loading.ts`); the
bench prints their medians, `first-frame`, `shown` and `joinable` (`connect` may start), and what was
downloaded before them. `--down` and `--latency` throttle the page and `--cpu` slows its main thread, but
neither touches its workers, so they compare builds, not lines or machines. `--shot <png> --shot-at <ms>`
saves a picture. A desktop on a fast line draws its first frame in about 0.6 s and can join at 0.8 s.

`--warm` measures a reload, with the browser's caches and the service worker in use, and lists every request
that reached the server: only `build.txt` and the files that are revalidated (a 304 each) should. It fails if
a file named by its content was fetched again.

- **The start runs in parallel** (`Game.start`): device, manifest, physics and the soldier's model at once.
- **The first frame waits for the near tiles only** (`PRIME_RADIUS`, 150 m), fetched and prepared before
  they can be attached (`TileStreamer.seek`).
- **The trees' pictures are made in a worker** (`render/treebake.ts`). The first tile waits for the leaves'
  only; the impostors' atlas takes seconds to bake, and until it comes the trees beyond their solids'
  range are not drawn. The worker keeps both in the browser (`treekeep.ts`), named by the code, looks and
  solids they were made from (`__TREE_BAKE__`), so only the first load after a change of the trees bakes.
- **Models come after the first frame**, and `connect` waits for the small ones: guns, animals, parachutes
  and a battle's flags. **A vehicle's is fetched when its kind is first seen**, the rest two at a time behind
  the game (`KindModels`). A vehicle without its model yet is in the game, and is drawn once it has it.
- **One worker unpacks the vehicles' baked surfaces**, one after another (`render/baked.ts`).
- **Clips are pruned and packed** (`tools/gltf_prune.py`): silent tracks go, as the `Animator` tops up rest
  values, and turns are stored as 16-bit integers.
- **Assets are asked for by content hash** (`assetUrl`), so they are cached for good. Everything else is
  revalidated each time (`cache_policy` in the server's `main.rs`).
- **A page of an earlier build finds out at the start** ([NETWORKING.md](NETWORKING.md#same-build-same-world)),
  before it loads a game it would have to leave.
- **The loading screen** (`LoadingScreen.vue`, `LoadTracker`) weights its bar by `STAGE_WEIGHTS`, and its
  first state is plain HTML in `index.html`.

## Tried and dropped

- `rg11b10ufloat` for the HDR image: slower than `rgba16float`.
- A depth pre-pass for everything opaque; no pre-pass for the trees; every tree an impostor: all slower.
- Every tree a solid: several milliseconds dearer with leafy crowns. Many leaf cards on the pines, which are most of a forest: they discard, and each card's pixels are paid for in the depth pre-pass however many lie behind one another, so the cost goes by how many cards a crown has. The leafy kinds have many, the pine about a hundred in all (RENDERING.md, "Crowns"). Cutting each card to the outline of its picture, an octagon for a square: a fifth fewer pixels and three times the triangles, no gain.
- A dark solid core inside the spruce, to hide the cards on its far side: under a tenth of a millisecond, and it showed for what it was up close.
- Writing each impostor pixel's own depth: over a millisecond in a forest.
- `shader-f16` in the water; a cheaper mirror image; `@interpolate(flat)` and `textureGather` in smoke: no gain.
- A cached static shadow map, GPU culling with Hi-Z, not storing the multisampled depth: too little to win.
- A PCSS penumbra for the near shadows: little to see for its cost.
- An upload budget in the renderer: packed vertices made it unneeded.

## Not done

- The grass is the most a frame spends driving through meadows (about 3 ms at worst); moving it to the
  Rust needs the tiles' masks, stones, ground and craters in the WASM.
- The prediction's collider is the biggest main-thread cost of a cut (about 2 ms).
- A crowd's near soldiers still cost the scene walk over their bones (`updateWorld`).
- `considerLevels` allocates about 17 KB a frame; tile textures are uncompressed RGBA8; window glass is
  unwelded; the vertex layout is 64 bytes for every mesh.
- The first visit's atlas bake could be shipped as images; the physics' WASM is compiled twice; pipelines
  are made on first draw.
- Play-test on the laptop the game is played on: the main thread's numbers are a desktop's.
