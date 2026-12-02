# Quest 3: a native client

A second client for the game, built to run natively on a Meta Quest 3, next to the browser client and
playing on the same servers, worlds and protocol. The browser client stays the main one. On a Quest a
browser cannot reach the frame budget: JavaScript and its garbage, no multiview, no foveation, no Space
Warp, and a WebXR/WebGPU binding that is still a draft ([VR.md](VR.md)).

**Where it stands.** The client's game logic without drawing (`crates/client-core`) is built: it joins a
real server over WebTransport, rebuilds its snapshots, predicts the soldier and is put right by the
server, as the browser does. A test drops a native client into the fixture world, lands it and walks it
(below). Nothing is drawn yet: the Vulkan renderer and the Android app are the next steps, and they need
the Android SDK and NDK and a headset.

## The plan

The choices, each made for the fastest frame on the Quest 3's Adreno 740:

| Layer | Choice | Why |
|---|---|---|
| Language | Rust, all of it | `crates/shared` and `crates/sim` run natively, with no bridge |
| XR | OpenXR (`openxr` crate, Meta's loader) | The Quest's native runtime: direct swapchains, late-latched poses, the `XR_FB_*` extensions |
| GPU | Vulkan through `ash`, directly | `wgpu` hides subpasses, transient attachments, multiview, fragment density maps and Space Warp |
| App | `android-activity` (NativeActivity), `cargo-ndk`, a minimal Gradle project for the manifest | No Java |
| Shaders | WGSL to SPIR-V with `naga` at first, the hot ones rewritten by hand as profiling asks | The existing look on the headset quickly, then tuned |
| Network | `wtransport` on tokio, the messages decoded straight into `shared::protocol` | Built: `crates/client-core` |
| Audio | AAudio through `oboe`, our own mixer and HRTF | |
| UI | egui drawn into textures, shown as OpenXR quad layers | Sharp text that costs no eye pass |

The frame, at 90 Hz (11.1 ms):

- **One render pass** draws both eyes at once (multiview). It is forward-shaded at 4× MSAA, and the
  samples are resolved in the tile. Depth and the multisampled colour are lazily allocated and never stored.
  Tone mapping is a second subpass reading the colour as an input attachment, so no full-screen pass
  leaves the tile.
- **Foveation**: `XR_FB_foveation` with a fragment density map.
- **Space Warp** (`XR_FB_space_warp`) is the safety net, not the plan. The first slice must hold 90 Hz without it.
- **Dynamic resolution** from GPU timestamps, about 0.8 to 1.2 of the recommended eye size.
- **A GPU-driven renderer**: one bindless set, mesh and material arenas as in `engine/src/gpu`,
  culling and LOD in compute, and indirect draws.
- **A look cut to the Quest**: a baked sky and ambient light per hour, one near sun shadow cascade, a
  Gerstner water surface, ASTC textures. None of the atmosphere's god rays, clouds or eye adaptation.

The world's meshes (terrain, roads, buildings, water, grass), which the browser makes in TypeScript in
its tile worker (`client/src/render/tileprep.ts`), move to one Rust crate. The Quest runs it natively and
the browser's tile worker runs it as WASM, so there is only ever one copy. Each part moves only when a
test shows the Rust gives what the TypeScript did.

Playing is full motion VR: hands hold and aim the guns, wheels and levers are grabbed, and you walk with the stick.
Aiming a gun from the hand rather than the eye needs the aim ray in the input frame, a protocol change.

The first milestone is a vertical slice: one world, on foot with the AK5, a car, a tank and the
Titan, against a real server, at 90 Hz.

| Phase | What | State |
|---|---|---|
| 0 | A spike on the headset: `ash` + OpenXR, multiview, MSAA resolved in the tile, foveation, Space Warp, measured with OVR Metrics | Needs the Android SDK and NDK and a headset |
| 1 | `client-core`: the session, replica, clock, health and prediction on foot, natively | **Built**; the reconnect loop and a rules hash for `welcome` are still to do |
| 2 | `worldmesh`: the tile meshing in Rust, shared with the browser through WASM | **Done for the tile worker but the painted cover**: everything `prepareTile` makes is Rust in both clients (below): the terrain mesh and relief map, the ribbons, the water, the buildings whole and hurt, the fences and power lines, and the ground's rasters. The painted cover stays a canvas in the browser. What the main thread places from those (trees, rocks, the grass's and the forest floor's chunks, the gardens' plants) comes with the engine, in phase 3 |
| 3 | The Vulkan engine, on a desktop (MoltenVK) and then on the headset | |
| 4 | VR play for the slice: on foot, the AK5, a car, a tank's sight, the Titan | |
| 5 | Sound and menus | |
| 6 | Holding 90 Hz in the busiest place, 30 minutes without throttling | |
| 7 | Everything else | |

## `client-core`

The browser's `client/src/net` and the soldier's prediction, in Rust on `shared` and `sim` directly:

| Module | What | The browser's |
|---|---|---|
| `session` | The WebTransport session: datagrams, the server's reliable stream, the client's own stream | `net/transport.ts` |
| `messages` | Every server message, decoded by its tag into `shared::protocol`'s structs; the client's messages | `net/codec.ts`, `messages.generated.ts` |
| `frames` | The reliable stream's 4-byte lengths | `net/frames.ts` |
| `replica` | Snapshots rebuilt on the baselines they name, with `shared::replicated::apply` | `net/replica.ts`, `replicated.ts` |
| `clock` | The server's tick as it arrives, the interpolation delay, the round trip | `net/clock.ts` |
| `health` | Whether the session is dead or out of step | `net/health.ts` |
| `backoff` | Delays between reconnects | `net/backoff.ts` |
| `predict` | The soldier stepped ahead and put right, the correction drawn away | `sim/predict.ts` |
| `world` | The manifest and the tiles round the player in the predicting physics, what the server says is gone kept for tiles streamed in later | `sim/motor.ts`, `stream.ts` |
| `client` | All of it as one session a frame loop drives: `tick` each tick, `pump` each frame | `game.ts` |

- **Nothing is generated.** The browser's codec is generated from the Rust structs. Here the structs
  are used as they are, so a new message only needs a line in `messages::decode_server`. A test fails
  for any `S_*` tag the protocol has and it does not decode, and the fixture's messages are decoded
  too.
- **Times are passed in**, seconds on the client's own clock, so a test can run the client at its own pace.
- **Tiles come from a `WorldSource`.** For now that is a directory (`DirSource`). On the headset it
  will be the server's files over HTTPS.
- **The server lets in a session with no `Origin`.** Only a browser sends one, and the check is there to
  keep other sites' pages out (`Transport::origin_allowed`).
- **`welcome.build` is not checked.** It is the hash of the browser build the server hands out. A
  native client needs a hash of the rules instead (the tables, the protocol version and `sim`), which
  both clients would check. That is still to do.

### The test

`crates/server/tests/native_client.rs` starts the server binary on the fixture world, on a port of
its own (`RAGNAROK_PORT`; the certificate hash is on the next port up). A `client-core` client joins it
with the dev certificate pinned by hash. It drifts down under the parachute every new player gets, lands
and walks ahead for 4 s, and the test checks:

- it is welcomed and its pings come back;
- it walks a plausible distance (about 16 m in 4 s);
- the median correction each snapshot makes is under 5 cm, both gliding and walking. It measures
  3 to 5 mm.

It takes about 25 s, most of it the parachute.

```sh
cargo test -p server --test native_client -- --nocapture
```

## `worldmesh`

The tiles' meshes, made in Rust for both clients. The browser runs them through the WebAssembly
module its tile worker already loaded (`crates/sim-wasm`, `terrain_mesh`), so nothing more is fetched.
Each part moves when it gives what the TypeScript gave, number for number, and the TypeScript is then
deleted.

| Part | State | Per tile, Umeå's 232 tiles at the finest level, median / p95 / max |
|---|---|---|
| The terrain mesh (`terrain.rs`: RTIN, cut back to the tile, skirts) | **Moved.** Identical to the TypeScript, every index, position, normal and UV, at every level, on the fixture world, on all of Umeå and on synthetic grids of ten sizes | TypeScript 8.3 / 11.4 / 31–38 ms; Rust 6.1 / 6.8 / 9–10 ms, mostly no garbage collection |
| The relief map (`relief.rs`: normals and the baked tone, carried into the neighbours) | **Moved.** Identical to the TypeScript, every byte, made fresh, alone and restitched when a neighbour comes, on the fixture world, all of Umeå and Holmön, synthetic ground and a synthetic fine slope map (no local world has one) | TypeScript 6.4 / 6.9 / 8–10 ms; Rust 1.3 / 1.5 / 2.1 ms with the nine grounds round it copied in. Restitching the edges: 1.0 against 0.28 ms |
| Roads, car parks, rails and ski tracks (`ribbons/`: `GroundShade`, `Layer`, `Reach`, roads, rails, ski) | **Moved.** Identical to the TypeScript, every array, colour, look and offset, summer and winter, on the fixture world and all of Umeå, Holmön and Vindeln (2,432 ribbons: 5,800 roads, 470 car parks, 42 tracks, 3 tram lines), and a synthetic tile for what no world has (ski trails, sharp bends). The track on bridges' decks stays in TypeScript: it follows the holes in the deck, which the main thread holds | TypeScript 6.1 / 18.7 / 39 ms; Rust 2.8 / 7.7 / 14.5 ms, the tile's lists flattened and the grounds round it copied in |
| Water (`water.rs`: the lake and river surface, cut finer for the waves, and the streams' ribbons) | **Moved.** Identical to the TypeScript on every tile of the fixture world, Umeå, Holmön and Vindeln (401 meshes: 318 tiles with lakes or rivers, 148 streams), and on a synthetic river with every foam, current and stir value and all 65,536 streak angles, at 1, 2 and 4 m cells. `libm`'s `cos` and `sin` gave V8's `f32` for every angle | Median over tiles with water: TypeScript 4.5–9.8 ms, Rust 0.6–1.6 ms |
| Buildings and bridges (`buildings/`: colours and styles, the facade with its windows cut, the rooms seen through them, eaves, frames, doors, chimneys and porches, a shelter's bed and fire ring, the corner boards' runs, the glass, and the welding) | **Moved.** Identical to the TypeScript, every array of the walls and the glass, their ranges and bounds, summer and winter, whole and with buildings left out, on the fixture world and every tile of Umeå, Holmön and Vindeln (296 tiles, 5,038 buildings). Where the windows go is `shared::windows` (`openings_exact`), as the server cuts them, and the rooms `shared::interior::rooms_of`: one copy each for the server and both clients | Median over tiles with buildings: Umeå 61 → 29 ms, Holmön 12 → 3.6 ms, Vindeln 9.7 → 4.5 ms; p95 Umeå 306 → 129 ms. Both include the rooms, which were already Rust |
| What a hurt building is drawn as (`fracture.rs`: the faces sliced round the holes, the ragged, sooted outline with its depth, rafters, splinters, cracks, loose shingles and chips, and the sections that fall), the colours and styles the main thread asks for, and where the windows are for its glass and gates | **Moved.** Identical to the TypeScript on 1,212 hurt buildings of the fixture world, Umeå, Holmön and Vindeln, each holed, dented and both, and its falling section; the styles of 9,606 buildings and 187,253 windows and doors identical too. The look worker loads the WebAssembly module and keeps a `HurtBuilding` for each building it is told. Only `openingStands` stays in TypeScript, asked of every pane and gate after a hit beside the building's cells; `hurtlook.spec.ts` holds it to the Rust's `stands` | Median per redraw, the facade worked out again each time: TypeScript 1.4–1.9 ms, Rust 0.6–0.9 ms; the worker keeps the facade between redraws |
| Fences, walls, guard rails and power lines (`lines.rs`: posts, poles and pylons, wall blocks with their capping, rails, the wires' ribbons and a game fence's netting, without the broken pieces) | **Moved.** Identical to the TypeScript, every array and bounding sphere, on every tile with lines of the fixture world, Umeå, Holmön and Vindeln (178 tiles, 386 lines of all seven kinds), whole, with every fifth piece broken, and on flat ground. The engine's `boxGeometry`, `cylinderGeometry`, `translate`, `rotate*` and `merge` are done as the engine does them, `f32` after each step. The materials and their shaders stay in `lines.ts`, with `Wires` for the ski lifts' cables. A broken piece redraws the tile's lines on the main thread through the same call | Median / p95 over tiles with lines: Umeå TypeScript 0.20 / 1.8 ms, Rust 0.07 / 0.33 ms; Holmön 0.10 → 0.03 ms; Vindeln 0.12 → 0.04 ms |
| The ground's rasters (`ground/`: the surface grid, the fray of natural covers, the wetness and rock masks, the forest's stands, the gardens, the grass mask packed as runs, the shore, the stony ground) | **Moved.** Identical to the TypeScript, every byte and number, on all 767 tiles of the fixture world, Umeå, Holmön and Vindeln (198 with gardens, 127 with marsh, 318 with a shore, 615 with trees, 3 with decked rails), with and without the forest's stands, the fray at two sizes, and a made-up stony layer on every tile with ground (no local world has one). One call a tile makes them all (`groundRasters`); the main thread's fallbacks and the cover painter ask through the same call. Where the gates are (`gatesOfTile`) was already the Rust's windows and rooms | Median / p95 per tile, all of them: Umeå TypeScript 12.7 / 23.8 ms, Rust 4.9 / 9.5 ms; Holmön 6.7 / 28.2 → 1.1 / 10.8 ms; Vindeln 13.5 / 20.8 → 5.3 / 8.8 ms |
| The painted cover (`paintCover`) | Stays a canvas in the browser, which paints it on the GPU. The Quest needs a rasteriser of its own, or the cover baked by the importer | |

- **Matching to the bit.** The Rust does the JavaScript's arithmetic: `f64` throughout, rounded to `f32`
  where the TypeScript stored into a `Float32Array`, JavaScript's `Math.round` (`js_round`) and V8's
  `Math.hypot` (`js_hypot3`), which `f64::hypot` does not always equal in the last bit.
- **V8's arithmetic, not the platform's.** `Math.cos` and `Math.sin` in Node are glibc's, and `Math.tan`
  and `Math.atan2` fdlibm's. Rust's `f64::cos` is the platform's (2–10% of results differ from V8 in
  the last bit), and the `libm` crate, the same on every target, differs in 0.04–0.3%. The discs' twelve
  directions are therefore V8's own values in a table, and the mitres use `libm`, the same in the
  browser and on the headset. `V8_MATH=<dump> cargo test -p worldmesh -- --ignored v8` compares them.
- **`Math.round` gives `-0`** for anything from -0.5 up to 0, and a normal rounded to `-0` does not
  weld with one rounded to `+0`. `js_round` does the same (and rounds 0.49999999999999994 down, as V8
  does), or a house keeps a quarter fewer vertices than the TypeScript did.
- **A hash with no `Math.sin` in it.** The buildings' curtains, lamps and broken glass were picked by
  `fract(sin(…) · 43758.5)`, which no other `sin` matches to the bit, nor did one browser's another's.
  It is now an integer hash of the numbers' bits (`hash` in `geom.ts` and `buildings/geom.rs`), the same
  everywhere. `Math.pow` (the sRGB colours) is a table of V8's 256 values; the round heads', fire
  rings' and chips' angles are few enough that a test checks `libm` against V8 on each. A crack's
  bends are any angle, through `libm`'s `cos` and `sin`; on every hurt building compared they gave
  V8's `f32`.
- **The look worker was told too little.** It got a building's own triangles but not its footprint or
  yards, so a hurt shelter lost its bed and fire ring there and a hurt house round a yard could move
  its door. The Rust is given both.
- **Rounding where the TypeScript rounded, and when.** `GroundShade` kept its values in `Float32Array`s
  as `this.means[at] = mean = ringMean(...)`: the first look at a point gave the `f64` worked out, every
  later one the `f32` kept. The Rust does the same, or one tone in five hundred is a bit off.
- **Where the time goes.** Natively, `terrain_errors` takes 3.7 ms of a 251-sample tile and the mesh
  0.3 ms. It looks at every sample under every triangle of the hierarchy. A cheaper way would change
  the rounding, so it waits until there is no TypeScript left to match. Keeping a tile's errors between
  levels of detail, rather than working them out again for each remesh, is the next saving.
  `cargo test -p worldmesh --release -- --ignored --nocapture` times it.
- **Cutting the windows was most of a tile's buildings.** Every piece of wall in a window's plane is
  cut along all four of its lines, also where the window is not, so the wall stays one mesh with no
  T-junctions and the window's sides stay edges (`fracture`'s `window_edge` reads them). The pieces
  therefore multiply with the windows along a facade, and each window looked at every piece, worked
  out its normal again and copied it through four cuts that left it whole: 85% of the time on Umeå's
  costliest tiles. Each piece now carries its normal, and a piece no line cuts (`uncut`: nothing
  beyond `EPS` on both sides, fewer than three corners on the line) goes on without a copy. The
  vertex welding hashes with Fx, as the redraw does. Every byte is the same on all 232 tiles of Umeå;
  the buildings of them all, in WebAssembly, went from 6.7 to 2.4 s, the costliest tile from 482 to
  131 ms (`tiles.bench`: median 5.4 → 3.0 ms, p95 114 → 43 ms; `prepareTile` p95 130 → 58 ms). The
  physics' copy (`shared::facade::cut_windows`) leaves a piece clear of the window whole instead,
  which is faster but makes T-junctions and edges that run past a window's side: the drawing cannot
  do that, and three specs of the hurt look say so. What is left is each window looking at every
  piece in its plane.
- **Packing a tile in Rust is not worth it yet.** `packPrepared` takes 1.0 ms of a tile's 23 (p95 3.8 of
  58), and the redraw found the Rust's packing about as fast as the JavaScript's in WebAssembly.
- **The grounds round a tile are copied in** for each relief map: the up to nine the client's `Terrain`
  holds there, with their own corners, since a height is rounded from its own tile's origin. That is
  about 2 MB, already counted in the times above. Keeping them in the module instead would save the copy,
  but every crater and reground would then have to reach that copy too.
- **A tile's errors are not kept between levels of detail.** Remeshing at another level works them out
  again (about 5 ms in the worker). Keeping them would cost about half a megabyte of the module's memory a
  tile, which never shrinks, for a remesh that comes only when a tile crosses 150 m or 320 m.
- **The module before the first tile.** The tile worker now awaits the module before every tile, not
  only those with buildings. That is the 46 ms the first tile with buildings already waited, now paid by the first tile.
