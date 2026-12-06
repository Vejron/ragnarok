# Quest 3: a native client

A second client for the game, built to run natively on a Meta Quest 3, next to the browser client and
playing on the same servers, worlds and protocol. The browser client stays the main one. On a Quest a
browser cannot reach the frame budget: JavaScript and its garbage, no multiview, no foveation, no Space
Warp, and a WebXR/WebGPU binding that is still a draft ([VR.md](VR.md)).

**Where it stands.** The client's game logic without drawing (`crates/client-core`) is built: it joins a
real server over WebTransport, rebuilds its snapshots, predicts the soldier and is put right by the
server, as the browser does. A test drops a native client into the fixture world, lands it and walks it
(below). The tile meshing is Rust, shared with the browser (`crates/worldmesh`). On the headset, phase 0's
spike (`crates/quest`) runs on a Quest 3 at 90 Hz, foveated, with Space Warp (below). The engine
(`crates/vkengine`) draws a world's ground, buildings, sun shadow and the browser's sky and light at any time of day, on a Mac into a PNG and on the
headset in both eyes: Umeå's centre at 90 Hz in about 5 to 6 ms of GPU ([below](#the-engine)).

## The plan

The choices, each made for the fastest frame on the Quest 3's Adreno 740:

| Layer | Choice | Why |
|---|---|---|
| Language | Rust, all of it | `crates/shared` and `crates/sim` run natively, with no bridge |
| XR | OpenXR (`openxr` crate, Meta's loader) | The Quest's native runtime: direct swapchains, late-latched poses, the `XR_FB_*` extensions |
| GPU | Vulkan through `ash`, directly | `wgpu` hides subpasses, transient attachments, multiview, fragment density maps and Space Warp |
| App | `android-activity` (NativeActivity), built by `cargo-ndk` and packaged by `scripts/quest-run.sh` with the SDK's `aapt2`, `zipalign` and `apksigner` | No Java and no Gradle |
| Shaders | WGSL to SPIR-V with `naga` at first, the hot ones rewritten by hand as profiling asks | The existing look on the headset quickly, then tuned |
| Network | `wtransport` on tokio, the messages decoded straight into `shared::protocol` | Built: `crates/client-core` |
| Audio | AAudio through `oboe`, our own mixer and HRTF | |
| UI | egui drawn into textures, shown as OpenXR quad layers | Sharp text that costs no eye pass |

The frame, at 90 Hz (11.1 ms):

- **One render pass** draws both eyes at once (multiview). It is forward-shaded at 4× MSAA, and the
  samples are resolved in the tile. Depth and the multisampled colour are lazily allocated and never stored.
  Tone mapping is the last lines of each fragment shader, written straight to the sRGB eye image, so
  there is no HDR buffer and no full-screen pass at all.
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
| 0 | A spike on the headset: `ash` + OpenXR, multiview, MSAA resolved in the tile, foveation, Space Warp, measured with OVR Metrics | **Runs** on a Quest 3, foveated, at 90 Hz, with Space Warp measured (below) |
| 1 | `client-core`: the session, replica, clock, health and prediction on foot, natively | **Built**, with the reconnect loop and the rules hash `welcome` names |
| 2 | `worldmesh`: the tile meshing in Rust, shared with the browser through WASM | **Done for the tile worker but the painted cover**: everything `prepareTile` makes is Rust in both clients (below): the terrain mesh and relief map, the ribbons, the water, the buildings whole and hurt, the fences and power lines, and the ground's rasters. The painted cover stays a canvas in the browser. What the main thread places from those (trees, rocks, the grass's and the forest floor's chunks, the gardens' plants) comes with the engine, in phase 3 |
| 3 | The Vulkan engine, on a desktop (MoltenVK) and then on the headset | **Built** and measured on the headset: the arena, culled indirect draws, the ground, buildings and their glass, one shadow cascade, the browser's day baked per quarter hour, roads with their paint and worn paths, water with waves, trees with leafy crowns, rocks, and dynamic resolution ([below](#the-engine)). Left out on purpose, with the reasons below: a material table and culling in compute |
| 4 | VR play for the slice: on foot, the AK5, a car, a tank's sight, the Titan | **Started**: the headset joins a server and the player is a soldier on foot ([below](#phase-4-on-foot)). Nobody else is drawn yet |
| 5 | Sound and menus | |
| 6 | Holding 90 Hz in the busiest place, 30 minutes without throttling | |
| 7 | Everything else | |

## Phase 4: on foot

With `--server host:port` the app joins a development server through `client-core`'s `Link` and the
player is a soldier in its game (`crates/quest/src/world.rs`). Without it they fly through the world
alone, as before.

```sh
RAGNAROK_WORLD=worlds/umea/world.msgpack RAGNAROK_PORT=8798 RAGNAROK_BIND=0.0.0.0 cargo run --release -p server
scripts/quest-run.sh --world worlds/umea --at 300,-520 --server <the Mac's address>:8798
```

- **The server must be reachable and the same.** A development server listens on its own machine
  alone; `RAGNAROK_BIND=0.0.0.0` lets the headset reach it over the network. It must run the world the
  script pushed and the rules the app was built with (`welcome` is checked for both), so build both
  from one checkout. Its certificate is trusted by the hash it serves on the next port up, read anew at
  each connect, since a development server makes a new one every time it starts.
- **The floor of the play area is at the soldier's feet.** The predicted soldier's place, blended
  between ticks, is where the middle of the floor is in the world; the head is wherever it really is
  over that. Leaning and stepping about move the view and not the soldier.
- **The left stick walks the way the head faces**, pressed it runs, and X (on the left controller) jumps. The right stick turns
  the play area in steps of 30°. Inputs are stepped at the server's 60 ticks a second whatever the
  display's rate, four in a frame at most.
- **`--one-stick` is for a controller whose left stick is broken**: the right stick walks and runs,
  the left is not read, and the player turns with their body alone.
- **`--at` is asked for as the spawn.** The server uses it if it will do (not in water or a building).
- **The log says how the game stands** once a second: the link, where the soldier is, the round trip,
  the largest correction and the inputs not yet acknowledged.

Measured on a Quest 3 on Wi-Fi against a server on the Mac (2026-12-06): it was welcomed 0.3 s after
starting, dropped under the parachute and landed where it asked to. The round trip was 11 to 15 ms,
corrections under the parachute were under 9 cm and on the ground none, and 5 to 7 inputs waited for
their acknowledgement. The frame held 90 fps with none repeated, and the CPU's share went from 1.0 to
1.3 ms with the prediction in it. Walking with the sticks has not been tried by a person yet.

Still to come in this phase: other players and vehicles drawn (models, and the material table with
them), the hands and the AK5, seats, the ghost and dying, and joining the live server over HTTPS for
the world's files.

## Phase 0: the spike

`crates/quest` is the headset app. For now it is a spike that settles what a frame can afford before
the engine is designed to it: OpenXR and Vulkan through `ash`, drawing a field of boxes on a ground slab.

- **Both eyes in one pass** (multiview). Colour and depth are 4× multisampled, lazily allocated and
  never stored, and the samples are resolved into the swapchain's image at the end of the pass, in the tile.
- **Fixed foveation** through `XR_FB_foveation` and a fragment density map the runtime hands out with each
  swapchain image, when the runtime and the GPU offer it (the Quest 3 does).
- **90 Hz** (`XR_FB_display_refresh_rate`), with the CPU and GPU at their sustained high levels
  (`XR_EXT_performance_settings`).
- **Reversed depth with no far plane**, as the engine will draw it.
- **Measured**: GPU timestamps around the pass, the CPU's time from the frame's start to its end, and
  the frames the compositor repeated because ours came late. A line goes to logcat (tag `quest`) once a second.
- The shaders are WGSL (`crates/quest/src/shaders`), compiled to SPIR-V by naga in the build script.

The controllers change what is measured while it runs, so one session sweeps the budget:

| Button | Steps through |
|---|---|
| A | Foveation: off, low, medium, high, high and dynamic |
| B | Boxes along a side of the field: 16, 32, 64, 128, 256 (12 triangles each) |
| X | Made-up work in every pixel: 0, 8, 32, 128 turns of a loop, to find the fill budget |
| Y | The eye buffers' size against the size the runtime recommends: 0.7 to 1.3. The swapchain is made again at each step |
| Right stick, pressed | Space Warp on or off |

**Ask for OpenXR 1.1.** Under API version 1.0 the Quest's runtime (v210) makes the foveated swapchain
but never fills in the density maps chained onto its images: the structs come back untouched. Under
1.1 it does. If a runtime hands out no map, the spike draws without foveation and logs a warning.

**Draw with +y up.** Vulkan's clip space puts +y down the screen, but `naga` writes SPIR-V that turns
it over (its `ADJUST_COORDINATE_SPACE` flag, on by default), so a WGSL shader works in WebGPU's clip
space whatever it is compiled for. With y also flipped in the projection the world came out
upside-down, and moved up as the head looked up. The projection (`maths::projection`) therefore keeps
+y up, and faces counter-clockwise from outside stay counter-clockwise on screen. A shader that turns
clip space into a texture coordinate (the shadow map's) flips y there, as it would in the browser.

**No dynamically indexed tables in the vertex shader.** The boxes' corners first came from two local
arrays, one indexing the other (`corners[faces[vertex]]`). On the Adreno 740 that drew nothing at all,
with no error. The corners are now worked out from the vertex's index with arithmetic. Local tables
spill to memory on a tiled GPU anyway.

**One SPIR-V module for each entry point.** Once `scene.wgsl` held Space Warp's entry points too, the
Adreno 740's driver failed to build even the eyes' pipeline from the shared module
(`VK_ERROR_UNKNOWN`, nothing else in the log). The build script now writes one module for each entry
point (`scene-boxes.spv` and so on, through naga's `PipelineOptions`), and every pipeline builds.

### What a frame costs (first sweep, 2026-12-05)

`scripts/quest-run.sh --sweep` draws 4,096 boxes on 2,500 ground slabs from a fixed place (1.6 m up,
looking level along the field), so that where the head looks changes nothing. It holds every eye size,
foveation level and amount of made-up pixel work for 3 s, and logs the GPU's median time for the pass
over the last 2 s. Quest 3, runtime 210, 90 Hz, CPU and GPU at sustained high. No frame was repeated in
any setting, and the CPU took 0.6 to 0.9 ms a frame throughout. GPU medians, ms (p90 within 0.1 ms):

| Eyes (× recommended) | Turns | Off | Low | Medium | High |
|---|---|---|---|---|---|
| 1680×1760 (1.0) | 0 | | | 1.96 | 1.83 |
| | 8 | | | 2.52 | 2.26 |
| | 32 | | 4.81 | 4.59 | 3.91 |
| 1848×1936 (1.1) | 0 | 2.29 | 2.24 | 2.14 | 2.22 |
| | 8 | 3.52 | 2.91 | 2.69 | 2.70 |
| | 32 | 9.01 | 5.34 | 5.37 | 4.71 |
| 2016×2112 (1.2) | 0 | 2.69 | 2.52 | 2.43 | 2.32 |
| | 8 | 4.08 | 3.28 | 3.08 | 2.83 |
| | 32 | 9.15 | 6.59 | 6.26 | 4.78 |
| 2184×2288 (1.3) | 0 | 2.85 | 2.87 | 2.77 | 2.57 |
| | 8 | 4.34 | 3.77 | 3.54 | 3.21 |
| | 32 | 9.75 | 8.33 | 7.02 | 6.27 |

(The smaller sizes and the empty cells were lost from the device's log before it was read; the script
now follows the log live, so a run through it keeps every line.)

What it says:

- **The pass itself is cheap**: 2 to 3 ms with plain shading at any size, multiview, 4× MSAA and the
  resolve included. The transient attachments and the in-tile resolve work as planned.
- **The cost is in the shading of each pixel**, and that is where foveation pays: with heavy shading
  (32 turns) high foveation saves 35 to 50 % (9.15 → 4.78 ms at 1.2×). With light shading it saves little.
- **Size costs less than the pixel count suggests** at these loads (1.1× → 1.3× is 40 % more pixels,
  8 % more time with foveation off): the GPU's clock rises with the load under the sustained level, so
  read the table as what fits in a frame, not as cost per pixel.
- **The design target**: eye buffers at 1.2× the recommended size with high foveation (dynamic under
  load). Even the heavy shading fits there in under 5 ms, half the 11.1 ms frame, leaving room for the
  compositor, the shadow cascade and the effects.

### Space Warp

With `XR_FB_space_warp` the game draws at half the display's rate, and the compositor makes up every
other frame from the last one. It moves the image by the head's new pose and by motion vectors the game
draws, with their depth. In the spike (`crates/quest/src/warp.rs`):

- **Two swapchains of their own** at the size the runtime recommends (`XrSystemSpaceWarpPropertiesFB`:
  420×440 for each eye on the Quest 3, a quarter of the eyes' width and height): motion vectors in
  `R16G16B16A16_SFLOAT`, and depth in `D32_SFLOAT`, both eyes in two layers each.
- **A second, small pass** after the eyes', multiview at one sample, with the same reversed depth. It
  writes each surface's motion in normalised device coordinates: where it is now less where it was a
  frame ago, both seen with this frame's eyes, so the vectors carry only what moved in the world. The
  compositor makes up the head's own movement. Every eighth box slides to and fro, so there is motion to carry.
- **An `XrCompositionLayerSpaceWarpInfoFB` chained onto each eye's projection view**, naming its layer
  of both swapchains. Depth reads `near_z` = infinity at 0 and `far_z` = `NEAR` at 1 (reversed, no far
  plane). The runtime takes this without complaint. `app_space_delta_pose` is the identity until the
  player moves through the world.
- The scene's clock is the display's predicted time, so the vectors span exactly the time between the
  frames shown.

**The runtime halves the rate by itself.** Once a frame carries the Space Warp info, `xrWaitFrame` paces
the app at 45 Hz with no request from it, and it goes back to 90 Hz the frame after the info stops.

`scripts/quest-run.sh --sweep-warp` holds 1.2× eyes with high foveation, the design target, and steps
the pixel work with Space Warp off and on, twice through (2026-12-05). GPU medians for the whole frame,
ms, the two rounds:

| Turns | Off (90 fps) | On (45 fps) | Motion pass, when on |
|---|---|---|---|
| 0 | 2.49, 2.29 | 3.05, 2.89 | 0.41, 0.37 |
| 8 | 3.07, 2.79 | 3.72, 3.40 | 0.41, 0.37 |
| 32 | 5.18, 4.71 | 6.45, 5.75 | 0.41, 0.37 |
| 128 | 11.26, 11.19 (89 fps) | 14.28, 14.31 | 0.37 |

No frame was repeated in any setting, and the CPU took 0.5 to 0.8 ms a frame.

- **The motion pass costs about 0.4 ms**, at a sixteenth of the eyes' pixels.
- **The eyes' pass takes 20 to 30 % longer at 45 Hz.** Its work is the same, so this is the GPU's clock
  falling with half the load. Space Warp therefore buys less than twice the time: 128 turns, which
  overruns 90 Hz at 11.2 ms, takes 14.3 ms at 45 Hz, well inside the 22.2 ms frame.
- **It stays the safety net.** The game is designed to hold 90 Hz without it. With it, a scene twice as
  heavy still shows at 90 Hz, at the price of the made-up frames' artefacts on fast motion: whether the
  sliding boxes and the edges against the sky smear is judged by eye in the headset, with the right stick.

### Building and running it

Install once:

```sh
brew install openjdk@17
brew install --cask android-commandlinetools android-platform-tools
export JAVA_HOME=/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home
export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
sdkmanager --licenses
sdkmanager "platforms;android-34" "build-tools;35.0.0" "ndk;29.0.14206865"
rustup target add aarch64-linux-android
cargo install cargo-ndk
```

On the Quest, turn on developer mode (in the Meta Horizon app on the phone), plug it in over USB, and
allow the computer on the headset. `adb devices` should then list it.

`scripts/quest-run.sh` builds `libquest.so` for arm64, fetches the Khronos OpenXR loader from Maven
Central (kept in `target/quest/cache`), packages and signs the APK with the debug key, installs it,
starts it and follows its log. `--build` only builds `target/quest/ragnarok.apk`, and `--debug`
builds the Rust without optimising it. `--sweep` and `--sweep-warp` run the measurements above with
the headset on the desk. `--world <dir>` runs the engine in a world instead of the spike
([below](#on-the-headset)). Start them with the headset just taken off at the home screen: while it sleeps
the system cannot place the app, and the launch times out. The app then sits in the headset's library under "Unknown sources".

Measure with the log's lines and with the OVR Metrics Tool's overlay (installed from the Meta Horizon
store), which shows the GPU's and CPU's levels and use, stale frames and the temperature.

The crate also builds on the Mac, so the workspace's tests and clippy cover it, but it only runs on the headset.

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
| `link` | A client kept in a game: it connects, and connects again when the session dies or falls out of step | `game.ts` (`checkHealth`, `onDisconnect`) |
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
- **`welcome.rules` is checked, not `welcome.build`.** `build` is the hash of the browser build the
  server hands out, which says nothing to a native client. `rules` is `sim::RULES`: a hash, made when
  `sim` is built (`crates/sim/build.rs`), of the source of `shared` and `sim` without their test files,
  and of the versions of `rapier3d`, `parry3d` and `nalgebra` in `Cargo.lock`. A client built from
  other rules than the server's would predict against them and be corrected all the time, so it stops
  (`Status::Outdated`), as it does for another protocol or world. It is strict: a comment changed in
  `shared` is other rules, so the headset's app is built from the commit the server runs. The browser
  does not check it: its `build` covers the same and more.
- **A `Link` keeps the client in a game.** The frame loop calls its `pump` and `tick` and never waits:
  connecting runs on the tokio runtime. A session that closes, goes silent or falls out of step
  (`health`) is left with a `bye` that says why, everything it said is forgotten (the replica, the
  clock, the vehicles in the physics, what was destroyed and carved, with the tiles that lost it), and
  it connects again after the backoff's wait: about 1 s the first time, doubling to 30 s, starting
  over once it is welcomed. The soldier stays where they were until the new session's first snapshot.
  It stops for good when the server runs other rules, another protocol or another world, or when
  rejoining three times in three minutes has not put it right. `Link::standing` says which, for the
  player to be told.
- **The browser's `reseed` is not here.** Its health first starts a driver's prediction afresh before
  it rejoins. The native client predicts no vehicle yet, so that comes with driving, in phase 4.

### The test

`crates/server/tests/native_client.rs` starts the server binary on the fixture world, on a port of
its own (`RAGNAROK_PORT`; the certificate hash is on the next port up). A `client-core` client joins it
through a `Link`, with the dev certificate pinned by hash, asking for a spawn on a street that runs the
way it then walks. It drifts down under the parachute every new player gets, lands
and walks ahead for 4 s, and the test checks:

- it is welcomed and its pings come back;
- it walks a plausible distance (about 16 m in 4 s);
- the median correction each snapshot makes is under 5 cm, both gliding and walking. It measures
  3 to 5 mm.

A second test closes the session under the client a second into the game, and checks that it says it
is reconnecting, is welcomed again as a new player and has its snapshots rebuilt.

They take about 25 s, most of it the parachute.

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

## The engine

`crates/vkengine` is the renderer, on `ash` alone: it knows nothing of OpenXR or Android. It is handed
a Vulkan device and, each frame, the views of a two-layer image to draw the eyes into. The Quest app
hands it the runtime's device and swapchain (`Gpu::adopt`); the desktop tool makes its own device on
MoltenVK (`Gpu::desktop`) and reads the picture back. So the same passes, shaders and culling run on
both, and a fault in a shader is found on the Mac, with the validation layers on, before a headset is
picked up.

| Part | What it is |
|---|---|
| `gpu.rs` | The device and its memory: buffers that stay mapped, images, and the desktop's device with validation |
| `arena.rs` | One vertex buffer and one index buffer for every mesh. A mesh takes a range of each and gives it back two frames after it is removed. A vertex is 20 bytes: the place in metres from its tile's corner, the normal, and an sRGB colour |
| `passes.rs` | The eyes' pass (multiview, 4× MSAA resolved in the tile, the foveation map) and the shadow map's, and the pipelines |
| `engine.rs` | The frame: the meshes, culling, the ground's texture, recording and timing |
| `world.rs` | Streaming a world: a worker thread makes the tiles around the eyes with `worldmesh` and the engine takes them as they come |
| `light/` | The light at a time of day: the sun or the moon, the sky's fill, the sky itself and the exposure, read from the browser's day baked into `table.generated.rs` and `sky.generated.bin` |
| `trees.rs` | Each kind of tree's shape and each rock's at three levels of detail: leafy crowns and tiered spruces near, the browser's plain shapes further off |
| `resolution.rs` | Dynamic resolution: which of a ladder of eye sizes a frame is drawn at, from what the GPU spent on the frames before |
| `shaders/world.wgsl` | Every shader: the ground, what is draped on it, buildings, trees, water, the shadow map's casters and the sky |

**A frame** is two passes in one command buffer. The shadow map first: one 2048² 16-bit cascade
96 m around the eyes, snapped to its texels so it does not crawl. Then both eyes: buildings, trees, the
ground, what is draped on it, the sky as one triangle at the far end of depth, and then the water and the windows' glass, blended over it all. Depth is reversed and endless, as in the
browser. The fragment shaders light, haze and tone map (the browser's neutral curve) and write sRGB.

**Culling is on the CPU, drawing is indirect.** Each frame every mesh's ball is tested against both
eyes' planes and the shadow's box, and what passes goes into eight lists (ground, buildings, draped, water, glass, casters, trees and the
trees that cast) of `VkDrawIndexedIndirectCommand`, each drawn with one call and, but for the water and the glass, nearest first. A draw's place (its tile's corner from the
frame's origin, the layer of its ground texture) is a row of a storage buffer, read by
`instance_index`. The frame's origin is the eyes' place in the world as `f64`, so the shaders only see
small numbers. With some 70 meshes and 400 groves this is 1 ms with everything else on the thread.

**Culling is not moved to compute.** There are tens of meshes and hundreds of groves to cull, not
thousands, and the whole thread's frame is 1 ms. A compute pass would also have to write the draws'
counts on the GPU, which means `vkCmdDrawIndexedIndirectCount` and a list with every possible draw
in it, and long indirect lists are the one thing measured dear on this GPU (below). It would be
built if trees were culled one by one, and nothing asks for that yet.

**The ground** is `worldmesh`'s terrain mesh at its three levels of detail, drawn to 1200 m. The
levels change much nearer than the browser's 150 m and 320 m: within 30 m of a tile the ground is
true to 4 cm, within 120 m to 15 cm, and past that to half a metre. At the browser's distances the
ground was over half the frame's triangles; from the same place it went from 280,000 to 165,000, and
what the shadow map draws from 240,000 to 134,000. Its colour comes from one texture array, a layer a tile and a
texel a cell: the cover's colour, and in alpha the relief tone `worldmesh::relief` gives. Snow is a flat
colour, and so is water further off than its surface is drawn.

**Buildings** are drawn to 700 m, each tile's as one mesh, and in two makes. Within 100 m they are
whole: windows, frames and the rooms behind them. Further off, and in the shadow map at any distance,
they are shells: the walls and roof in the look's two colours. Before the shells, the windows of
Umeå's centre were 800,000 triangles that nobody could see, and most of the frame.

**Roads, car parks, rails and ski tracks** are `worldmesh`'s ribbons, drawn within 300 m of a tile,
all of a tile's layers as one mesh. The browser lays a cross-section every metre so a road follows
the ground's bumps; that was 169,000 triangles from the test view. `Draped::step` now sets the
spacing, the browser passes 1 m and the engine 4 m, which is 23,000. Each layer's place in the order
they lie in (`Ribbon::offset`) goes in the fourth byte of the vertex's normal, and the vertex shader
draws the layer nearer by that share of its distance, in place of the browser's depth bias for each
material. Each vertex has its layer's colour and the ground's tone.

- **The lines on asphalt are triangles.** The browser works the paint out in every pixel of a road
  from four numbers a vertex. Here `paint_of` cuts each of an asphalt ribbon's triangles down to
  what of it lies in a line (`painted_lines`: the edge lines, the centre line and the lane lines,
  whole or broken, from the same packed profile) and lays the pieces over the road, one step nearer
  in the order. It costs no pixel anything and a few thousand triangles. Nothing is painted across
  a junction. The asphalt's patches, cracks and crumbling edge are not drawn.
- **A worn path's edge is ragged.** The fragment shader eats into the edge with two reads of the
  browser's own noise and fades the earth to green before it ends (`wornLook`, without its stones
  and damp patches). How far a vertex is from the middle is in its colour's alpha, and how ragged
  the layer is in two bits beside its order, so the vertex stays 20 bytes. The shader discards, for
  every ribbon, so ribbons are drawn after the ground.

**Water is flat, and its waves are in its light.** Its surface is drawn within 500 m of a tile, after the sky, blended over what
is under it: a mirror of the baked sky by the angle it is seen at (Schlick), over the water's own
colour, clear in the shallows and thinning to nothing at the shore. The fragment shader tilts the
mirror by the slopes of the five swells the boats ride (`shared::waves::SWELLS`, the two long ones at
a third, as a lake's short reach leaves them) and of three ripples of chop that fade out by 110 m,
and the sun glints off it. The surface itself does not rise and fall: a boat will sit on waves the
water round it only shades. `worldmesh::water` cuts the
surface every 1.5 m for the waves to bend, 153,000 triangles from the test view. The engine has no
waves that move it, so it makes its own surface (`surface_of`): a quad for each cell of the ground at the shore,
and one quad for a whole stretch of deep, level water, 17,000 triangles. The sky is read in the
fragment shader: read at the vertices, a quad a lake wide showed as streaks. Streams are
`worldmesh`'s ribbons as they are. Water takes no shadow and has no foam or current, and nothing is drawn differently from under it. A winter world's frozen water stays the ground's ice.

**Trees** are instanced, within 500 m of a tile. The tile lists every tree (116,000 in Umeå, at most
1,300 a tile): its place, height, crown and kind. Each kind's shape is in the arena once at three
levels (`trees.rs`). Within 30 m a broadleaf's crown is lumpy clumps of leaves round a dark core
(the browser's leafy crown without its tufts, hanging strands and limbs, 500 to 2,100 triangles a
tree) and a spruce is six tiers of drooping boughs (522). To 120 m they are the browser's plain
shapes, 20-triangle crowns and 5-sided cones, and past that one 12-triangle crown or one cone, which
is also what casts the shadow. **Rocks** are among the tile's trees and are drawn the same way: a
ball cut by a few planes as `rocks.ts` cuts it, five carvings, 320, 80 and 20 triangles, a quarter
of it under the ground. They have no moss, lichen or wet line. A tree is 32 bytes in a storage buffer: its place in the world as floats (the
frame's origin goes to the shader as floats and what they leave out, so nothing is lost), its turn
about the trunk, its size and a tint. A tile's trees of one kind in one 64 m square are a grove, which
is culled and given its level as one.

- **Hundreds of draws are dear, triangles are cheap.** With a draw for each grove, 56,000 triangles
  of trees in 370 draws cost 5 ms and took the frame to 70 a second. With one grove a tile, 213,000
  triangles in 60 draws cost 1.1 ms. Sorting the draws nearest first changed nothing. Now each frame writes the trees to draw into an `order` buffer, kind
  by kind and level by level, and all the trees of a kind at a level are one draw: at most 27 for
  the eyes and 9 for the shadow map. The same 56,000 triangles then cost 0.4 ms.
- **A tree casts by its far side** (the shadow pipeline culls front faces), so the side towards the
  sun, which is not the same shape at every level, never shades itself.
- Not built: bark, wind, and the fade between levels (a grove changes level at once, and at 30 m
  that is from clumps to a ball). Disc golf baskets, which the tile lists among its trees, are not
  drawn. A winter world's trees are as summer's.
- A grove takes its level as one, but a grove that reaches within 30 m gives each of its trees the
  near or the next level by the tree's own distance (measured below).

**The day is the browser's, baked.** The engine has no atmosphere. A spec in the client
(`quest-sky.spec.ts`) runs the browser's own day and night (`daynight.ts`, the soft look's palette and
its winter one) at every quarter of an hour and writes two files into `light/`: a table of the light
(where the sun and moon are, the light's colour, the fills, the sky's tint, the night's glow, the sun's
disc), and the sky itself as 96 pictures of 16 × 16 texels, 196 KB. A picture's columns run from the
sun's bearing round to opposite it, since the sky is the same on both sides of the sun, and its rows
from the horizon to straight up, crowded toward the horizon. The pictures lie one behind the other in a
volume texture, so one read gives the sky between two steps of the day, and counting the columns from
the sun keeps its glow in one place while the hours blend. The spec fails when the files no longer say
what the browser's day does; `UPDATE_QUEST_SKY=1 npx vitest run src/__tests__/quest-sky.spec.ts`
writes them again.

- **The sky has the light scattered many times.** The browser works that out on the GPU; the spec
  does the same sums in TypeScript. With single scattering alone the sky overhead at noon came out navy.
- **Surfaces are lit as in the browser**: the light through the terrain's eight-step toon ramp, the
  fill from the sky above and the ground below, the neutral tone curve. The ramp is written as steps
  added up, not as a table (see the spike's trap above).
- **The haze fades to the sky behind it**, read at the horizon in the vertex shader, so a far roof at
  sunset fades to the glow on that side and not to an average.
- **The exposure is baked too.** The browser's eye adaptation meters the picture; here its curve is run
  on the light that falls on open ground at each step, so the night is lifted as an eye would lift it,
  by at most the browser's 1.6. It does not open up in a dark forest.
- The sun's disc and glare are the browser's. The moon is a plain disc, and there are no stars or clouds.

**Glass** is `worldmesh`'s own mesh of the windows' panes, drawn with the whole buildings within
100 m, after the water: a tinted sheet lit as any surface, seen through by as much as it is clear,
with the curtains some windows have. After dark the lamps behind some of them come on (as the sun
goes under, `frame.disc.w`) and a lit pane is as solid as it is bright. As in the browser it mirrors
nothing. Broken panes come with the game, in phase 4.

**Dynamic resolution** is a ladder of three swapchains, 0.9, 1.05 and 1.2 of the recommended eyes,
each with its own foveation. A foveation map lies over a whole image, so drawing into a part of one
would put the sharp middle off centre; hence a swapchain a size. `resolution.rs` keeps a running
mean of the GPU's time for a frame and steps down a rung when it is over the budget (9 ms of the
11.1), and up when the frame would fit a larger rung with a fifth to spare, never twice within 45
frames. `--budget <ms>` sets the budget, so a low one shows the steps.

**There is no material table.** Everything drawn carries its colour in its vertices or in the
ground's array, and the few things a material would say (how ragged, which lamp, how deep) fit the
spare bytes of the 20-byte vertex, so a table would have nothing to hold and every vertex would pay
for an index into it. It comes with the first textured model, the soldier or a vehicle in phase 4,
together with the bindless textures it would point at.

### On the desktop

```sh
brew install molten-vk vulkan-loader vulkan-validationlayers
cargo run --release -p vkengine --example shot -- --world worlds/umea --at 300,-520 --yaw 200 --out shot.png
```

`shot` streams the world in around `--at`, draws frames until the tiles are in, and writes the left
eye as a PNG, with the GPU's times, the triangle counts and the arena's use. `--up` is the eyes'
height over the ground in metres, `--yaw` and `--pitch` are degrees, and `--size` is the eye's
`WxH`, and `--time` is the time of day, 0 to 1 from midnight (0.5, noon, without it). The validation layers are on, and a complaint from them fails the run (`VK_VALIDATE=0` turns
them off). Its times are MoltenVK's on an Apple GPU and say nothing of the headset.

- **Homebrew's libraries are not on the loader's path.** `shot` starts itself again with
  `DYLD_FALLBACK_LIBRARY_PATH` holding `/opt/homebrew/lib`, or the validation layer is not found.
- **MoltenVK is a portability driver.** The instance needs `VK_KHR_portability_enumeration` and the
  device `VK_KHR_portability_subset`, with its features asked for and turned on: a multisampled
  image with two layers is one of them.
- **No lazily allocated attachments on MoltenVK.** With them the depth test failed everywhere and the
  picture was the clear colour. `Gpu::lazy` is off on the desktop and on for the headset.

### On the headset

```sh
scripts/quest-run.sh --world worlds/umea --at 300,-520           # fly it
scripts/quest-run.sh --world worlds/umea --at 300,-520 --still   # measure it, headset on the desk
```

`--world` copies the world's `world.msgpack` and `tiles/` to the app's files on the headset (only what
changed, after the first time) and starts the app in the world at `--at`, at 1.2× the recommended eyes
with high foveation. The left stick flies the way the head faces, the right turns in 30° steps and
rises or sinks. `--still` fixes the view, level and 1.6 m up, and ignores the sticks, so two runs
draw the same thing. `--time` is the time of day, as for `shot`. `--compare trees` (or `ground`, `buildings`, `draped`, `water`, several with commas) leaves those out every other second, to measure them. `--budget 6` lets a frame cost 6 ms on the GPU before the eyes are drawn smaller (9 without it). The log says once a second what a frame cost.

Umeå's centre from 300, -520, fixed view, 2016×2112 an eye, high foveation, 90 Hz with no frame
repeated (2026-12-05):

| | GPU, ms | Shadow map | Eyes | Triangles in the eyes | In the shadow map | CPU, ms |
|---|---|---|---|---|---|---|
| Every building whole | about 10 | 1.7 | 8.5 | 1,200,000 | 800,000 | 0.7 |
| Shells past 100 m and in the shadow map | 5.1 to 5.9 | 0.6 to 1.2 | 4.4 to 4.7 | 425,000 (235,000 ground) | 233,000 | 0.7 |

That is about 2 ms for the two passes with little in them and 5 to 6 µs for each thousand triangles,
through both eyes. The same view measured 5.1 ms and, later the same evening with the headset warm,
5.9 ms, so differences under a millisecond between runs mean nothing. Over half the triangles left are the ground,
at levels of detail chosen for a browser's screen.

**With the nearer levels of detail and the baked day**, which came after this table, the same view
measures 4.9 ms on the GPU (shadow map 0.45, eyes 4.5) at 90 frames a second, with 355,000 triangles
through both eyes (166,000 ground) and 133,000 in the shadow map, and 0.85 ms on the CPU. Dusk
(`--time 0.74`) measures the same, with 156,000 triangles in the shadow map as the low sun's map
reaches more buildings. The frame time held within 0.05 ms from second to second in both runs.

**With roads and water** the same view holds 90 frames a second with none repeated, at 398,000
triangles (draped 24,000, water 19,000), and they cost 0.3 ms. That is from `--compare draped,water`, which leaves
them out every other second and says in the log which a line is: over a minute, 6.23 ms without and
6.56 ms with. The split between the two passes is not to be trusted at this size (the shadow map read
0.4 ms less with them, though it draws the same): on a tiled GPU the passes' timestamps are not where
the work is. Add the two.

- **Compare in one run, never between runs.** That run's 6.2 ms is the view that measured 4.9 ms an
  hour before, unchanged, and a run in between wandered from 5.0 to 8.0 ms in twenty seconds: the GPU's
  clock moves under the sustained level, as the spike found.
- From under the river's surface at 600, -940, with blended water over the whole of both eyes, a
  frame is a steady 4.4 ms (139,000 triangles), so the water's blending and its read of the sky are
  affordable over a full view.

**With roads, water and trees**, everything so far, the same view is 6.8 ms at 90 frames a second with
none repeated: 454,000 triangles (56,000 of them trees) in 70 draws, against 5.0 ms for the ground and
buildings alone in the same run (`--compare trees,draped,water`). That leaves 4.3 ms of the frame.

**With everything in phase 3** (leafy crowns and tiered spruces, rocks, the roads' paint and worn
edges, glass, waves) the same view is 7.6 ms at 90 frames a second with none repeated: 500,000
triangles in 77 draws, against 5.8 ms for the ground and buildings alone in the same run. One at a
time (`--compare`, each its own run): trees 1.2 ms, the buildings with their glass 1.35 ms, what is
draped 0.25 ms, water 0.1 ms. That leaves 3.5 ms of the frame.

- **A near level of detail is chosen tree by tree.** With a whole grove taking the leafy level at
  once, a 64 m square of thousand-triangle crowns round the player, the trees cost 2.1 ms. With each
  tree of a near grove choosing by its own distance they cost 1.2 ms, which is what all-plain trees
  measured in the next run (1.0 to 1.45 ms): the leafy crowns within 30 m cost nothing that can be told
  from one run's drift to the next.
- **Dynamic resolution steps, and smaller eyes save less than their pixels.** With `--budget 5` the
  eyes went from 2016×2112 down to 1512×1584 with no frame repeated, and the frame from 7.6 to
  6.2 ms: 44 % fewer pixels for 18 % less time. Most of this frame is triangles and fixed cost, so
  the ladder is a safety net here, as Space Warp is, and not the way to buy time.
- **The system holds a launch back while one of its dialogs is open** ("Launch is blocked because: a
  Reprojected OS dialog is currently showing" in `adb logcat`), with nothing in the app's own log,
  and ends a session that has started when one opens.

- **Measure inside the boundary.** With the headset outside its boundary the system fades the room
  in under the picture and draws alongside the app. The bare view then read 8.5 ms, not 5.0, and the
  last commit's build read 9.1 ms. The system's own log line says so: `adb logcat -s VrApi:I` shows
  `LCnt=3` (three layers composited) and a second process's line, against `LCnt=1` when the app is
  alone. Check it before believing a number.
- **Many draws in an indirect list are dear.** Each mesh cut into eight draws (560 in all, the same
  triangles) took the frame from 8.7 to 13.4 ms through `vkCmdDrawIndexedIndirect`, and to 9.4 ms as
  560 direct draws, at 2 ms more on the CPU. At the 70 draws a frame has now the two are the same
  within 0.1 ms and the direct ones cost the CPU 0.3 ms, so the lists stay, and merging the tiles'
  meshes would gain nothing measurable. It is what made a draw for each grove of trees 5 ms. Keep
  the count of draws in the tens.

- **A pass with multiview starts with nothing bound.** The descriptor set, the vertex and index
  buffers, the pipeline and the viewport set before `vkCmdBeginRenderPass` are gone inside it. Bind
  them in each pass. Only the validation layers said so.
- **Tell the compositor the pose the picture was drawn for only if it is the head's.** The fixed view
  first gave the layer its made-up pose, and the compositor reprojected the picture to where the head
  really was: off to one side, so the eyes were black. It now gives the head's own pose, and the view
  is fixed to the head.
- **A screenshot of the eyes** comes from the headset's own capture, since `adb exec-out screencap` is
  black in VR:
  ```sh
  adb shell am startservice -n com.oculus.metacam/.capture.CaptureService -a TAKE_SCREENSHOT
  adb shell ls -t /sdcard/Oculus/Screenshots | head -1
  ```
- **`adb push` does not make directories on the headset.** The script makes `tiles/` with `adb shell mkdir -p` first.
