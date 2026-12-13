# Working on Ragnarok

A browser multiplayer game. A server-authoritative Rust server (Rapier physics, WebTransport) runs the game, and a Vue 3 + WebGPU client predicts and draws it. [README.md](README.md) covers running it, and [docs/design.md](docs/design.md) the architecture. Each feature has its own write-up in [docs/](docs/).

## Where things are

| Path | What |
|---|---|
| `crates/shared` | Everything the server, physics and client agree on: constants (`consts.rs`), vehicle definitions (`vehicles/<kind>.rs`), weapon mounts (`mounts.rs`), armour (`armor.rs`), items, the wire messages (`protocol.rs`) and replicated components (`replicated.rs`) |
| `crates/sim` | The physics (Rapier). Built natively for the server and to WASM (`crates/sim-wasm`) for the client's prediction |
| `crates/server` | The game. `game/` is the room, the loop and replication (`replicate.rs` builds what clients see); `mechanics/` is one module per feature (gunnery, combat, vehicles, drones, bots and so on), each a `Mechanic` |
| `crates/osm-import`, `crates/editor` | The world importer and the map editor's backend |
| `crates/worldmesh` | What a tile is drawn as, made in Rust for both clients: the terrain mesh, relief map, roads and rails, water, buildings, fences and power lines, and the ground's rasters, and for the native client the ground's painted cover (`ground/paint.rs`, whose colours and layers the browser's canvas painter reads through `looks`). The browser calls it through `crates/sim-wasm` ([docs/QUEST.md](docs/QUEST.md#worldmesh)) |
| `crates/looks` | How things are drawn, for both clients: each vehicle kind's paint, gun slide, turret gun's muzzle, crew heads in hatches and lamps, blood, the particle budgets, how large a dropped prize lies, each kind of blast (its layers, its lights and which weapon goes off as which), each gun's muzzle (flash, smoke and light), the colours the ground throws up, halos and splashes, what each kind of round leaves behind it in the air (its hot streak and smoke, `tracers.rs`), and what tyres and tracks leave on the ground and throw up (`tyres.rs`: the marks, how hard a tyre is seen to slide, the smoke, dust, gravel and spray; each kind's mark width in its row), the people (`figure.rs`: who wears what, the held weapons' meshes, the clips' paces, the steps and the gait), the ragdolls (`ragdolls.rs`: the parts, the bones they drive, a killing blow's throw), trees and rocks (`trees.rs`: the parts, colours, leafy crowns, spruce tiers, bark, levels, and the rocks' carvings and stones picked by a hash of their place), and the ground's painted cover (`paint.rs`, re-exporting `worldmesh`'s table). The Quest reads it as it is, the browser through `client/src/render/looks.ts` |
| `crates/client-core` | The native client without drawing, for the Quest 3 ([docs/QUEST.md](docs/QUEST.md)): the WebTransport session, the server's files fetched into a mirror (`files.rs`), replica, clock, health, what a hit shows (`feedback.rs`), everyone else as both clients draw them (`entities.rs`: each snapshot rebuilt and kept, sampled at the render tick into numbers, which the browser reads through `sim-wasm`'s `Others` and `client/src/entities/others.ts`, and the Quest through `others.rs`), the hand guns' rounds in flight held with them (`rounds.rs`, flown by both, the browser's through `Others` into `client/src/events.ts`), a vehicle's gun's rounds, each one's arc cast as it is fired (`mounted.rs`, flown by both, the browser's through `sim-wasm`'s `Mounted` into `client/src/render/rounds.ts`), prediction (the soldier's, and of the vehicle they drive, a Titan's fists with it) and a Titan as both clients draw it, with its fists under mouse and keyboard (`titan.rs`, which the browser runs through `sim-wasm`'s `TitanFrames` and `TitanGuard`), on `shared` and `sim`. `crates/server/tests/native_client.rs` joins a real server with it |
| `crates/loadtest` | Synthetic players for the server ([docs/LOAD-TEST.md](docs/LOAD-TEST.md)): real sessions on `client-core` that shoot, throw, launch and drive by what their snapshots show (`roles.rs`), with no world or prediction of their own, and the report of how the server held. `crates/server/tests/stress.rs` runs them against the server binary; `target/release/loadtest --spawn worlds/<name>` runs fifty |
| `crates/vkengine` | The native renderer on `ash`, with no OpenXR in it: the mesh arena, culled indirect draws, the ground with its painted cover and strokes of grass, roads with their asphalt, water, buildings with the patterns of their walls and roofs and their glass, trees and rocks, fences, walls and power lines, what the server has broken of them (felled trees, blasted and fallen buildings, craters), bodies (the game's `.glb` models, moved, turned and scaled each frame, some glowing, a vehicle in its own paint), particles (`particles.rs`: smoke, fire and sparks written once and moved by their age in the vertex shader; `effects.rs`: a blast, a muzzle, a strike, blood, a tyre's smoke and dust), the marks tyres leave on the ground (`ruts.rs`), the light behind a round in flight (`streaks.rs`) and figures (the soldier, posed by a skeleton and its clips), sky, the browser's clouds traced into a panorama by compute (`clouds.rs`) and sun shadow, lamps (`lamps.rs`: headlights, searchlights, fires and the flashes of muzzles and blasts, eight a frame), what is laid over the view (a hit taken, blood, death, a ghost's veil), panels the player reads (`hud.rs`: shapes, letters and icons from an atlas, and the world's map round the player from `map.rs`), dynamic resolution, and the streaming of a world's tiles, with what each one's ground is made of and where its trees stand, for what is heard. `cargo run --release -p vkengine --example shot -- --world worlds/<name> --at x,z --out <png>` draws a place on the Mac through MoltenVK with validation on ([docs/QUEST.md](docs/QUEST.md#the-engine)) |
| `crates/quest` | The Quest 3 app (OpenXR, Vulkan through `ash`, NativeActivity): phase 0's spike, with `--world <dir>` the engine in a world, and with `--server host:port` a soldier on foot in a dev server's game, whose world, models and sounds it fetches from the server first (`client_core::files`), among the others on foot, animated (`figures.rs`), with the controllers as their hands a gun fired from its own muzzle (`hands.rs`), the sniper's, the AK5's and the Carl Gustaf's scopes looked through (`scope.rs`, [docs/QUEST-SCOPES.md](docs/QUEST-SCOPES.md)), gunfire and blasts seen (`fire.rs`), a vehicle's gun's rounds flown from its count of them (`client_core::mounted`), and a vehicle got into and driven from its seat, predicted, a tank's turret trained and fired by looking (`turret.rs`), its barrel run back as it fires (`recoil.rs`) and its crew's heads in their hatches (`hatch.rs`), tyres and tracks marking the ground and throwing up smoke, dust and spray (`tyres.rs`), and a Titan piloted with the controllers as its fists (`client_core::titan`), and being hit, bleeding, dying and flying as a ghost shown and felt (`harm.rs`), vehicles' lamps lighting the night (`lamps.rs`), and shots, strikes, blasts, hits and harm, vehicles' engines (`engines.rs`) and guns (`guns.rs`), things in flight and sirens (`flights.rs`), splashes (`splash.rs`), steps (`steps.rs`), guns worked (`handling.rs`), the echo off the land (`echo.rs`) and the wind, water, birds and crickets (`ambience.rs`) heard round the head (`sound.rs`), voice chat with the browsers on the channel (`voice.rs`, WebRTC and Opus; `node scripts/voice-check.mjs` checks it against Chrome running `voice.ts`), and what the browser's HUD and minimap tell on the left wrist (`wrist.rs`). `scripts/quest-run.sh` builds, installs and runs it on a headset over USB ([docs/QUEST.md](docs/QUEST.md#phase-0-the-spike)) |
| `client/src` | `kinds/` is how each vehicle kind is presented; `render/` holds the models and effects; `entities/presenters/` draws what the server replicates; `sim/` mirrors the shared tables; `net/` is the codec |
| `engine/` | The WebGPU renderer, a package of its own |
| `tools/vehicles`, `tools/character` | Blender scripts that build the `.glb` models in `client/public/models/`, which both clients draw: every vehicle (`build_drones.py`, `build_guns.py`, `build_raft.py`, `build_ship.py` and `build_submarine.py` in the game's own frame through `gameframe.py`), the prizes (`build_prizes.py`), `build_character.py` the people, crash-test dummies built in `dummy.py` (`player.glb`, [docs/CHARACTER-LOOKS.md](docs/CHARACTER-LOOKS.md)), `build_ape.py` the ape (`ape.glb`, [docs/APE.md](docs/APE.md)) |
| `worlds/<name>/` | A world's `area.json` (editor placements), `scenario.json` and its generated files |

## Generated files: the edit loop

The client's copies of shared data are generated from the Rust. Never edit a `*.generated.*` file by hand.

| You changed | Run | It writes |
|---|---|---|
| A `pub const` in `crates/shared/src/consts.rs` or `vehicles/*.rs` | `cd client && npm run gen:consts` | `client/src/sim/consts.generated.ts` |
| A `VehicleDef`, item or other table | `UPDATE_PARITY=1 cargo test -p shared` | `client/src/sim/tables.generated.json` |
| A message in `protocol.rs` or a component in `replicated.rs` | `UPDATE_PARITY=1 cargo test -p shared` | `client/src/net/*.generated.ts`, `client/src/entities/units.generated.ts` and the `__tests__/*.fixture.json` files |
| A kind's paint, slide, turret gun, hatch heads or lamps, blood, a particle budget, a prize's size lying about, a blast, a muzzle, the ground's thrown colours, a halo, a splash, a tracer, a tyre's mark, the people, a ragdoll, a tree or rock in `crates/looks`, or a colour or layer of the ground's cover in `worldmesh/src/ground/paint.rs` | `UPDATE_PARITY=1 cargo test -p looks` | `client/src/render/looks.generated.json` |
| A model (`tools/vehicles/build_*.py`, `tools/character/`) | `/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_<name>.py` | `client/public/models/<kind>.glb`, which both clients draw |
| The day and night (`client/src/render/daynight.ts`, a palette in `look.ts`, the engine's atmosphere) | `cd client && UPDATE_QUEST_SKY=1 npx vitest run src/__tests__/quest-sky.spec.ts` | `crates/vkengine/src/light/table.generated.rs` and `sky.generated.bin`, the Quest engine's baked day, the sunlight on its clouds with it ([QUEST.md](docs/QUEST.md#the-engine)) |
| A kind's engine or sound (`client/src/kinds/`, `kinds/engines.ts`), or the browser's `sound/enginesynth.ts`, `gritsynth.ts`, `sim/engine.ts` or `sim/groundsound.ts` | `cd client && UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts` | `crates/quest/src/engines.generated.json`, the Quest's table of each kind's engine, and `engines.checks.generated.json`, the browser's results its Rust port is held to ([QUEST.md](docs/QUEST.md#sound)) |
| The Quest's HUD font (`tools/hud/`), the browser's item icons (`client/src/hotbarIcons.ts`), or the characters `crates/vkengine/examples/atlas.rs` keeps | `cargo run -p vkengine --example atlas` | `crates/vkengine/src/hud/atlas.generated.png` and `glyphs.generated.bin`, the wrist's letters and icons ([QUEST.md](docs/QUEST.md#the-wrist)) |
| A vehicle's numbers, weapons or armour (or its model) | `VEHICLE_SHEET=1 cargo test -p server -- writes_the_vehicle_sheet`, then `node tools/vehicles/build_overview.mjs` (after a model change, `Blender -b -P tools/vehicles/render_overview.py -- --only <slug>` between them) | `docs/vehicles/vehicles.json` and the overview page, `client/public/vehicles/` ([VEHICLE-OVERVIEW.md](docs/VEHICLE-OVERVIEW.md)) |

- **The struct field order is the wire format.** After adding, removing or reordering a field of a message or component, bump `PROTOCOL_VERSION` in `consts.rs`.
- **A new field also needs three hand edits** that `UPDATE_PARITY=1` does not make: the struct literals in `crates/shared/src/protocol/tests.rs` and `replicated/tests.rs` (which has two literals listing every component), and the expected message in `client/src/__tests__/codec.spec.ts`, or for a snapshot or a component what `others.spec.ts` and `crates/client-core/src/entities/tests.rs` expect of the fixture's snapshot. A new field on a component the client builds in its specs (`seated`, or the presenters' `Placed`) also breaks literals in several specs: `npm run type-check` names each one.
- **A new server message also needs a line in `crates/client-core/src/messages.rs`** (`decode_server` and `handles`), the native client's decoder, which uses the Rust structs as they are. Its test names any `S_*` tag it misses.
- **A quantised field arrives decoded.** The client reads a `u8 as byte` field as 0..1 and an `i16 as mrad` field as radians, not as the raw integer.
- **Flag and kind constants are mirrored by hand** in `client/src/net/codec.ts` (`TURRET_*`, `KIND_*` exports and so on). `consts-parity.spec.ts` checks them.
- **`gen-consts` parses the Rust as text.** Write constant arrays as literals (`[0.0, 1.79, 1.65]`), not expressions built from other constants.
- **Rebuild the WASM before testing.** The client's prediction runs `crates/sim` and `crates/client-core` (the soldier's `predict.rs`, the driven vehicle's `drive.rs`) as WASM, and so do its replica and everyone else's blending (`client_core::entities`, `replica.rs`, through `crates/sim-wasm/src/others.rs`), which every spec feeding snapshots through `SceneFeed` runs. `npm test` and `npm run type-check` rebuild it first, but `npx vitest run` does not, so run `npm run build:wasm` before it after any change to the physics, the prediction, the replica or the blending.

## Two clients

The browser and the Quest play together, and most of what a client does exists in both: TS in `client/src`, Rust in `crates/client-core`, `crates/quest` and `crates/vkengine`. [docs/PARITY.md](docs/PARITY.md) lists each part: one copy both run, generated from the other, or still written twice.

- **Client logic that draws nothing goes in `crates/client-core`,** and the browser calls it through `crates/sim-wasm`. Don't write it in TS first and port it later.
- **A feature is done in both clients,** or PARITY.md says why one doesn't have it. When you change something the other client also has, change it there too, or add a line to PARITY.md's "Not on the Quest yet".
- **A number copied between the clients is checked by a test:** generated, or read from the other side's source (`include_str!`, as `quest/src/menu.rs` reads `profile.ts`). The Rust names the TS it follows ("as the browser's …"); grep for that name before you change a value.
- **Moving a written-twice part to one copy** follows `worldmesh`. Make the Rust give what the TS did, export it from `sim-wasm`, point the callers at it, and delete the TS. Measure it before and after if it is on the browser's hot path.

## Adding a field to the predicted soldier

Both clients predict the soldier with `client_core::predict::Predictor`; the browser runs it in the WASM (`crates/sim-wasm/src/predict.rs`) and reads `sim::Character` back as a `Soldier` of named fields. A new field of `Character` means all of these:

1. `Soldier` and its two `From`s in `crates/sim-wasm/src/predict.rs` (its round-trip test lists every field).
2. `CharacterState`, `stateOf` and `fillSoldier` in `client/src/sim/motor.ts`.
3. The starting state and `reconcile` in `client/src/game.ts`, and their twins in `crates/client-core/src/client.rs`. Reconcile must be able to rebuild the field from what the server replicates (a stance, a flag), or a correction cannot restore it.
4. The `CharacterState` literals in the specs, which `npm run type-check` names.

The predictor sets the sim's tick before each step it takes, so anything in the sim that reads the tick (waves do) sees the server's.

## Checking your work

CI runs all of these, and all must pass:

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cd client && npm run build:wasm && npm run type-check && npm run lint && npx vitest run
```

To iterate faster:
- The first workspace build takes minutes, so test one crate with a filter, e.g. `cargo test -p sim -- technical` or `cargo test -p server -- gunnery`. The server crate has no lib target, so `--lib` fails on it.
- **Run the crates you changed, filtered, before the whole workspace**, and run the workspace in the background. A test printing "has been running for over 60 seconds" is stuck, not slow: stop it and read it. A test that loops until something is hit (`while part(..) > 0`) spins for ever once what it shoots at moves out of reach, so cap such loops and assert after them.
- In the client, run one spec, e.g. `npx vitest run src/__tests__/car.spec.ts`.
- The client's real type check is `vue-tsc --build`. Running `tsc` on the root `tsconfig.json` checks nothing.
- Vehicle physics tests (`crates/sim/src/vehicle/tests.rs`) run on a small flat world that ends about 200 m out, so a long full-throttle run drives off it.
- Water in a test world has waves, and the surface depends on `Physics::set_tick`. Call `calm_waters()` for a test that needs still water.
- `crates/server/tests/stress.rs` starts the server binary and plays synthetic players against it for about 50 s; its 50-player test is `--ignored` and wants `--release`.
- A server test that feeds input with `press(...)` (`vehicles/tests.rs` and others) sees it acted on a couple of ticks later, since the jitter buffer holds two frames before it uses one. Idle two ticks after a one-tick press before asserting on what it did.
- A server test's world has a fixed seed (`Game::new` under `cfg(test)`), and the client's specs that draw from `Math.random` or animate by `performance.now` mock them, so a test passes or fails the same way every run. Keep it so: never assert on wall-clock time or on unseeded chance. For a test suspected of failing now and then, run the test binary that `cargo test -p server --no-run` names 50 times and read the failing assert.
- **Keep `target/` small.** Rebuilds slow down badly once it has grown (a `shared` edit took 37 s at 267 GB and under 2 s after a `cargo clean`). When rebuilds feel slow, check `du -sh target` and clean it. `cargo test -p <crate>` and `cargo test --workspace` build the dependencies with different feature sets, so each keeps its own copy.
- `npm run build:wasm` uses the `wasm-dev` profile (optimised, incremental, a second or two after an edit); only `npm run build` builds the release WASM. Performance runs (`--ignored`, `BENCH=1`) still want `--release`.
- In zsh, `grep --include=*.rs` fails with "no matches found". Quote the glob, or leave it out.
- Blender is at `/Applications/Blender.app/Contents/MacOS/Blender`. To build one car and look at it: `Blender -b -P tools/vehicles/build_car.py -- --only <kind> --preview <dir>`.

## Looking at a bug in the game

- **The user's screenshots are in `shots/`.** F2 in the game saves `shots/<world>-<x>_<z>-<time>.png` at the repo root (git-ignored), so when the user says they saved a screenshot, it is the newest file there. `node client/scripts/shot-info.mjs <png>` prints what it carries: the world, the time of day (`phase`), the camera, the player's position, and what the crosshair hit, with the building's tile and index.
- **Players dropping, rejoining or reloading** ("Out of step with the server", "Connection lost") are read off the live server's log first. Headless Chrome cannot connect to a server. Each session ends in a `session ended`, `player left` and, for a rejoin, a `client rejoining why=…` line, and NETWORKING.md's [Debugging](docs/NETWORKING.md#debugging-with-a-bad-network) says what their fields mean. The log is lost with the container at each deploy, so read it before deploying again:
  ```sh
  set -a; . ./.env.local; set +a
  ssh "$SSH_USER@$SSH_HOST" 'docker logs ragnarok 2>&1' | sed 's/\x1b\[[0-9;]*m//g' | grep -E 'client rejoining|player left|session ended' | tail -40
  ```
  Then reproduce it locally on a bad network (`RAGNAROK_SIM_LATENCY_MS`, `_JITTER_MS`, `_LOSS`).
- **A server that lags for everyone** says so itself: `tick load … over=n` in its log, every ten seconds of play, is what its ticks took, and a warning when any ran past the 16.7 ms a tick has. `target/release/loadtest --spawn worlds/<world>` fills a local server with fifty synthetic players to reproduce it ([LOAD-TEST.md](docs/LOAD-TEST.md)); build it and the server with `--release`.
- **To put a shot-up world back** without restarting the server, `scripts/reset-world.sh` (the server on this machine) or `scripts/reset-world.sh "$SSH_USER@$SSH_HOST"` (the live one). Everyone is dropped and joins again; a page left open keeps the old damage until it is reloaded.
- **Reproduce it in headless Chrome** before guessing at the cause:
  ```sh
  cd client && VITE_WORLD_BASE=/worlds/<world>/ npx vite --port 5287 --strictPort   # in the background
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new --enable-unsafe-webgpu \
    --use-angle=metal --remote-debugging-port=9333 --user-data-dir=<scratch dir> --window-size=1600,900 http://localhost:5287/
  node scripts/cdp.mjs eval "<js>"     # runs in the page; prints at most 3000 characters
  node scripts/cdp.mjs shot <out.png>  # a screenshot to read back
  ```
  Port 5199 belongs to another of the user's projects. WebTransport fails headless, so the game stays in SOLO, with no server behind it. The dev build exposes `window.__game`:
  - Move the player with `__game.predictor.place(x, y, z)`. Aim the camera with `__game.input.yaw` and `.pitch`; a yaw of -π/2 looks along +x.
  - Set the shot's time of day with `__game.scene.setTimeOfDay(phase)`. `?time=` does nothing in SOLO.
  - Act on the world as the server would: `__game.view.chipped(x, y, z, damage)` dents a building, and `__game.view.carved([...])` takes cells out of it (`CarvedBuilding` in `net/messages.generated.ts`).
  - Hide the "Click to play" panel before a screenshot, or it covers the middle of the view.
  - To narrow a fault down, find a mesh by walking `__game.scene.scene` and switch it off, or its `receiveShadow`, and screenshot again.
  - Stop Chrome and Vite when you are done.

## Working on the renderer

The engine (`engine/`) is judged by what the GPU spends per frame, and on the high-resolution laptops it
is played on that is pixels and memory traffic, not draw calls. [docs/GPU-PERFORMANCE.md](docs/GPU-PERFORMANCE.md)
has the numbers.

- **Measure with `node client/scripts/gpu-bench.mjs`** before and after a change: whole frames to the
  GPU's finish at Retina size, each variant timed alternately with the full frame (`--extra`, `--parts`,
  `--breakdown`). Don't trust the per-pass GPU timers on headless Metal, and don't compare against an
  older run. A change that doesn't measure faster is reverted.
- **The main thread is measured with `node client/scripts/frame-bench.mjs`** ([docs/FRAME-PERFORMANCE.md](docs/FRAME-PERFORMANCE.md)).
  One run of it is not enough: the same build's median frame differs by half a millisecond from run
  to run. Run before and after in turn, two or three times each, and compare the spreads.
- **The GPU is tile-based (Apple).** It skips hidden opaque pixels itself, so overdraw of opaque,
  non-discarding surfaces is nearly free, and a depth pre-pass only pays for materials that `discard`
  (`ShaderMaterial.depthPrepass`). Never store a multisampled attachment: resolve it in the pass that
  draws it. After the main pass, read the single-sample `sceneDepth` and draw at one sample a pixel.
- **Pixels cost more than triangles.** Solid trees are cheaper than impostors, and the pixel ratio is
  the biggest lever. `rgba16float` was faster than `rg11b10ufloat`.
- **Work that repeats across the screen goes in a texture made once a frame**, by compute where it can
  (the sky panorama the water mirrors), not in every pixel's shader.
- **Memory is measured with `node client/scripts/mem-bench.mjs`** ([docs/MEMORY.md](docs/MEMORY.md)):
  what the page, the workers and the GPU hold, and the garbage a frame makes. A big mesh or texture
  that nothing reads again is made with `uploadOnce`, so only the GPU keeps it; it must then be made
  again when the renderer is replaced (`Scene.onRendererReplaced`).
- **A cold start is measured with `node client/scripts/load-bench.mjs`** ([docs/LOAD-TIME.md](docs/LOAD-TIME.md)):
  each stage of `Game.start` and the time to the first frame, on a fresh build with an empty cache,
  optionally on a throttled line. Anything new the first frame waits for shows up there.
- [RENDERING.md](docs/RENDERING.md)'s "Measuring, and traps" lists the headless and WGSL traps.
- **The Quest engine (`crates/vkengine`) is on a different tiled GPU (Adreno 740).** Keep `discard`
  out of its opaque draws, texture reads out of its vertex shaders, and everything in its one pass.
  [QUEST.md](docs/QUEST.md#getting-more-out-of-the-tiled-gpu) says why and what is still to try.

## Deploying

The README's "Deploying" section has the full steps. In short: commit first, because the image is tagged with `HEAD`, then load `.env.local` and run `scripts/deploy.sh`.

- **Ship the world that is live.** `WORLD_DIR` defaults to `client/public`, which holds no world unless one was generated there. Find the live world by matching its manifest against the local ones, and pass it as `WORLD_DIR` unless the user asks for another:
  ```sh
  set -a; . ./.env.local; set +a
  ssh "$SSH_USER@$SSH_HOST" 'docker exec ragnarok md5sum /app/world.msgpack'
  for f in worlds/*/world.msgpack; do echo "$(md5 -q "$f") $f"; done
  WORLD_DIR=worlds/<live world> DOMAIN="$TARGET_DOMAIN" scripts/deploy.sh "$SSH_USER@$SSH_HOST"
  ```
  After a world format change the re-imported worlds no longer match the live one: ask which world is live if it isn't clear.
- **A failed deploy rolls itself back** to the previous container. Read the logs it prints before trying again, and check what is running with `ssh "$SSH_USER@$SSH_HOST" 'docker ps --filter name=^ragnarok$'`.

## How the code is written

- **No backward compatibility.** The game is in development and nothing outside this repo reads its formats, so a new format replaces the old one. Never read an old format next to the new one, and never add a fallback, a "written before" path, a field left out or defaulted "so old files read the same", a cache kept "so earlier downloads are found again", a conversion tool for old data, or a test of old data. Instead:
  - Regenerate the data in the same change. For a tile or manifest change, re-import every world in `worlds/` (`osm-import --area worlds/<name>/area.json --out worlds/<name>/world.msgpack`) and `fixtures/world` (`osm-import --synthetic --out fixtures/world/world.msgpack`). For the wire, run `UPDATE_PARITY=1`.
  - Bump the version (`WORLD_VERSION` in both `world.rs` and `client/src/world.ts`, `PROTOCOL_VERSION`), so a mismatch fails loudly.

- **Comments are full sentences** that say what a thing is in the game's terms, with units (metres, m/s, radians, ticks): "How far the gun kicks back along its line when it fires, metres". Spelling is British (armour, metres, colour). Match the density of the code around you; most `pub const` items and every type carry a doc comment.
- **Rust is the single source of truth.** Gameplay numbers live in `crates/shared`, and the client reads the generated copies rather than repeating them.
- **Vehicle definitions are plain `const` data.** A `VehicleDef` and its `Spec` list every field, with no `Default`. A new `Spec` field therefore means touching every file in `vehicles/`; give it a named constant for the old behaviour (as `Springs::FIRM` does).
- **Mechanics are generic over the data.** Arming a vehicle is a `MountDef` row, not new gunnery code. Read what a `Show`, `Aim` or `Fire` variant already does before adding one.
- **Tests describe behaviour in their names**, e.g. `a_technicals_gun_jams_when_hot_shows_it_and_clears`. Physics numbers such as ride heights are measured by tests, then written into the constants.
- **Write up a feature as you build it.** A new feature gets a write-up in `docs/` (e.g. `VEHICLES-IX.md`) and a line in the README's list. Wire changes also update `docs/NETWORKING.md`.

## Skills

- `.claude/skills/add-vehicle`: the checklist for adding a vehicle kind, end to end.
- `.claude/skills/animate-soldier`: adding or reworking a clip of the soldier (`tools/character/build_character.py`), how to check it, and the client side.
- `.claude/skills/add-orienteering-map`: putting an OCAD map and its render into a world, from `temp-maps/ocad/` to a deploy.
- `.claude/skills/ship-quest`: shipping a new Quest build to the testers on the Meta Horizon Store's ALPHA channel.
