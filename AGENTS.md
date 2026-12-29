# Working on Ragnarok

A browser multiplayer game, with a native Quest 3 client that plays in the same rooms. A server-authoritative Rust server (Rapier physics, WebTransport) runs the game, and a Vue 3 + WebGPU client predicts and draws it. [README.md](README.md) covers running it and lists the docs, and [docs/design.md](docs/design.md) the architecture.

## Where things are

| Path | What |
|---|---|
| `crates/shared` | What the server, physics and clients agree on: constants (`consts.rs`), vehicle definitions (`vehicles/<kind>.rs`), mounts, armour, items, the wire messages (`protocol.rs`) and replicated components (`replicated.rs`) |
| `crates/sim` | The physics (Rapier), native for the server and WASM (`crates/sim-wasm`) for the browser |
| `crates/server` | The game: `game/` is the room, loop and replication; `mechanics/` is one module per feature, each a `Mechanic` |
| `crates/client-core` | Client logic that draws nothing, run by both clients: session, replica, prediction, everyone else's blending, rounds in flight, the people's gait, IK and ragdolls (`figure/`), what is heard of vehicles (`audible`), the Titan. The browser reaches it through `crates/sim-wasm`. [docs/PARITY.md](docs/PARITY.md) says what is shared and how |
| `crates/looks` | How things are drawn and heard, as numbers both clients read (the browser through `looks.generated.json`) |
| `crates/worldmesh` | What a world tile is drawn as (terrain, roads, water, buildings, ground rasters), for both clients |
| `crates/rig` | The people's skeletons and clips from a `.glb`, mixed into poses and skinning matrices |
| `crates/vkengine`, `crates/quest` | The Quest's renderer (Vulkan on `ash`) and app (OpenXR) ([docs/QUEST.md](docs/QUEST.md)) |
| `crates/osm-import`, `crates/editor` | The world importer and the map editor's backend |
| `crates/loadtest` | Synthetic players for the server ([docs/SERVER-PERFORMANCE.md](docs/SERVER-PERFORMANCE.md)) |
| `client/src` | The browser client: `kinds/` presents each vehicle kind, `render/` the models and effects, `entities/presenters/` draws what the server replicates, `sim/` mirrors shared tables, `net/` is the codec |
| `engine/` | The browser's WebGPU renderer, a package of its own |
| `tools/vehicles`, `tools/character` | Blender scripts that build the `.glb` models in `client/public/models/`, which both clients draw |
| `worlds/<name>/` | A world's `area.json` (editor placements), `scenario.json` and its generated files |

## Generated files: the edit loop

Never edit a `*.generated.*` file by hand. `cd client && npm run regen` rewrites every one of them that is made from the source alone (all the rows below but the models, the transcoder and the vehicle sheet), in order; the rows say what each step does.

| You changed | Run | It writes |
|---|---|---|
| A `pub const` in `crates/shared/src` (the files `scripts/gen-consts.ts` lists), or a buffer layout in `crates/sim-wasm` | `cd client && npm run gen:consts` | `client/src/sim/consts.generated.ts`, `client/src/sim/*-consts.generated.ts`, `client/src/net/protocol-consts.generated.ts` and `client/src/sim/layout/` |
| A `VehicleDef`, item or other table | `UPDATE_PARITY=1 cargo test -p shared` | `client/src/sim/tables.generated.json` |
| A message in `protocol.rs` or a component in `replicated.rs` | `UPDATE_PARITY=1 cargo test -p shared` | `client/src/net/*.generated.ts`, `client/src/entities/units.generated.ts` and the `__tests__/*.fixture.json` files |
| Anything in `crates/looks` (a kind's engine sound is in `looks/src/engines.rs`), or the ground cover's colours in `worldmesh/src/ground/paint.rs` | `UPDATE_PARITY=1 cargo test -p looks` | `client/src/render/looks.generated.json` |
| A model (`tools/vehicles/build_*.py`, `tools/character/`) | `/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_<name>.py` | `client/public/models/<kind>.glb`, and its baked surface's `.ktx2` where it has one |
| The surfaces' transcoder (`tools/basis/transcoder.cpp`) | `tools/basis/build.sh` (needs Emscripten) | `client/src/render/basis.generated.wasm` |
| The day and night (`render/daynight.ts`, a palette in `look.ts`, the engine's atmosphere) or the clouds (`engine/src/passes/sky.ts`) | `cd client && UPDATE_QUEST_SKY=1 npx vitest run src/__tests__/quest-sky.spec.ts` | The Quest's baked day and its cloud checks in `crates/vkengine/src/` |
| The browser's trees (`render/trees.ts`, `leafspray.ts`, `impostors.ts`, `treebake.ts`) | `cd client && UPDATE_QUEST_TREES=1 npx vitest run src/__tests__/quest-trees.spec.ts` | The Quest's tree solids, leaf sprays and impostor atlas in `crates/vkengine/src/trees/` |
| The browser's synths (`sound/enginesynth.ts`, `gritsynth.ts`) | `cd client && UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts` | `crates/quest/src/engines.checks.generated.json` |
| The browser's ground sampling (`client/src/sim/terrain.ts`) | `cd client && UPDATE_QUEST_GROUND=1 npx vitest run src/__tests__/quest-ground.spec.ts` | `crates/client-core/src/ground.checks.generated.json` |
| The Quest's HUD font (`tools/hud/`) or the item icons (`client/src/hotbarIcons.ts`) | `cargo run -p vkengine --example atlas` | `crates/looks/src/panel/atlas.generated.png` and `glyphs.generated.bin` |
| A Quest shader (`crates/vkengine/src/shaders/*.slang`, `crates/quest/src/shaders/scene.slang`) | `scripts/gen-slang.sh` (needs `slangc` on the PATH or in `SLANGC`, and `spirv-val`) | `*.generated.spv` and `sources.generated.txt` beside them |
| A vehicle's numbers, weapons, armour or model | `VEHICLE_SHEET=1 cargo test -p server -- writes_the_vehicle_sheet`, then `node tools/vehicles/build_overview.mjs` (after a model change, `Blender -b -P tools/vehicles/render_overview.py -- --only <slug>` between them) | `docs/vehicles/vehicles.json` and `client/public/vehicles/` |

- **The struct field order is the wire format.** After adding, removing or reordering a field of a message or component, bump `PROTOCOL_VERSION` in `consts.rs`.
- **A new field also needs hand edits** that `UPDATE_PARITY=1` does not make: the struct literals in `crates/shared/src/protocol/tests.rs` and `replicated/tests.rs`, and the expected message in `client/src/__tests__/codec.spec.ts`, or for a snapshot or component what `others.spec.ts` and `crates/client-core/src/entities/tests.rs` expect. `npm run type-check` names the spec literals it breaks.
- **A new server message also needs a line in `crates/client-core/src/messages.rs`** (`decode_server` and `handles`). Its test names any `S_*` tag it misses.
- **A quantised field arrives decoded.** The client reads a `u8 as byte` field as 0..1 and an `i16 as mrad` field as radians.
- **`gen-consts` parses the Rust as text.** Write constant arrays as literals (`[0.0, 1.79, 1.65]`), not expressions.
- **Rebuild the WASM before `npx vitest run`.** The browser runs `crates/sim` and `crates/client-core` as WASM. `npm test` and `npm run type-check` rebuild it first, `npx vitest run` does not, so run `npm run build:wasm` after changing any Rust the browser runs.

## Two clients

The browser and the Quest play together, and most of what a client does exists in both. [docs/PARITY.md](docs/PARITY.md) lists each part: one copy both run, generated from the other, or still written twice.

- **Client logic that draws nothing goes in `crates/client-core`,** and the browser calls it through `crates/sim-wasm`. Don't write it in TS first.
- **A feature is done in both clients,** or PARITY.md's "Not on the Quest yet" says so.
- **A number copied between the clients is checked by a test** (generated, or read from the other side's source). The Rust names the TS it follows ("as the browser's …"); grep for that name before you change a value.

## Checking your work

CI runs all of these, and all must pass:

```sh
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cd client && npm run build:wasm && npm run type-check && npm run lint && npx vitest run
```

- **Run the crates you changed, filtered, first** (`cargo test -p sim -- rg32`), and the workspace in the background. The server crate has no lib target, so `--lib` fails on it.
- **A test printing "has been running for over 60 seconds" is stuck,** not slow: stop it and read it. Cap any loop that runs until something is hit.
- In the client, run one spec: `npx vitest run src/__tests__/car.spec.ts`. The real type check is `vue-tsc --build`; `tsc` on the root `tsconfig.json` checks nothing.
- Vehicle physics tests run on a small flat world that ends about 200 m out. Water in a test world has waves; call `calm_waters()` for still water.
- A server test that feeds input with `press(...)` sees it acted on a couple of ticks later (the jitter buffer holds two frames).
- **A change to the netcode or to the world's reset** also needs the synthetic players, who play in real time for half a minute and so run only when asked: `cargo test -p server --test stress -- --ignored a_`.
- Tests are deterministic: a server test's world has a fixed seed, and client specs mock `Math.random` and `performance.now`. Never assert on wall-clock time or unseeded chance.
- **Keep `target/` small.** Rebuilds slow down badly once it grows. When they feel slow, check `du -sh target/*`, and with no server running from it clean the two folders that grow: `cargo clean --profile dev && cargo clean --profile wasm-dev`. **Never a bare `cargo clean`:** `target/quest` holds the Quest's APKs and Meta's upload tool, which cargo cannot make again.
- `npm run build:wasm` is the fast dev profile; performance runs want `--release`.
- In zsh, quote `grep --include=*.rs` globs.
- Blender is at `/Applications/Blender.app/Contents/MacOS/Blender`. `Blender -b -P tools/vehicles/build_car.py -- --only <kind> --preview <dir>` builds one car and renders it.

## Debugging, measuring, deploying

- **A bug in the game:** [docs/DEVELOPING.md](docs/DEVELOPING.md) has the screenshots in `shots/`, reading the live server's log, and reproducing in headless Chrome on port 5287 (never 5199, another project's). Stop Chrome and Vite when done.
- **The renderer and the main thread** are judged by measurement: [docs/PERFORMANCE.md](docs/PERFORMANCE.md) has the rules and the bench scripts. A change that doesn't measure faster is reverted.
- **Deploying:** commit first (the image is tagged with `HEAD`), then follow README's "Deploying". Ship the world that is live: match the server's `md5sum /app/world.msgpack` against `worlds/*/world.msgpack` and pass it as `WORLD_DIR`; ask if it isn't clear. A failed deploy rolls itself back.

## How the code is written

- **No backward compatibility.** Nothing outside this repo reads its formats, so a new format replaces the old one: no fallbacks, no reading old files, no conversion tools. Regenerate the data in the same change (re-import every world in `worlds/` and `fixtures/world` for a tile or manifest change; `UPDATE_PARITY=1` for the wire) and bump the version (`WORLD_VERSION` in `world.rs` and `client/src/world.ts`, `PROTOCOL_VERSION`).
- **Rust is the single source of truth.** Gameplay numbers live in `crates/shared`, and the client reads the generated copies.
- **Vehicle definitions are plain `const` data,** every field listed, no `Default`. A new `Spec` field touches every file in `vehicles/`; give the old behaviour a named constant (as `Springs::FIRM`).
- **Mechanics are generic over the data.** Arming a vehicle is a `MountDef` row, not new gunnery code.
- **Comments are full sentences** that say what a thing is in the game's terms, with units, in British spelling. Match the density of the code around you.
- **A test earns its place.** It guards something a player would miss, the wire format, or the two clients agreeing. Don't check a table against itself, a look, sound or balance that will be tuned, or code another test already goes through. A new vehicle joins the loop over kinds that is there, not a copy of another kind's tests.
- **Tests describe behaviour in their names** (`an_rg32s_gun_jams_when_hot_shows_it_and_clears`). Physics numbers such as ride heights are measured by tests, then written into the constants.
- **Docs describe how the game works now.** Add to the doc of the area (README lists them) rather than starting a new doc per feature. No history ("used to", "before vN"), no lists of test names, no dated measurements: git and the commit message keep those. Name modules and main types, not every function. Wire changes also update docs/NETWORKING.md.

## Skills

- `.claude/skills/add-vehicle`: adding a vehicle kind, end to end.
- `.claude/skills/low-poly-model`: building a low-poly model to a detailed reference, measured with its Blender scripts.
- `.claude/skills/bake-vehicle-surface`: giving a vehicle a normal map, ambient occlusion and roughness, and taking out the polygons they replace.
- `.claude/skills/animate-soldier`: adding or reworking a clip of the soldier.
- `.claude/skills/add-orienteering-map`: putting an OCAD map into a world.
- `.claude/skills/ship-quest`: shipping a Quest build to the ALPHA channel.
