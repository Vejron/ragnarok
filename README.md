# Ragnarok

A browser multiplayer game: goofy soldiers in a real city built from OpenStreetMap. There's a server-authoritative Rust game server (Salvo, WebTransport, Rapier) and a Vue 3 + WebGPU client (drawn by the [engine](engine/README.md)) with client-side prediction and snapshot interpolation.

The docs are in [docs/](docs/), one for each area of the game. Each says how that part works now; git history keeps how it got there.

**How it works**

- [design.md](docs/design.md): the architecture, who decides what, the tick, the netcode and the physics
- [NETWORKING.md](docs/NETWORKING.md): the wire: sessions, snapshots and deltas, healing, rates, and debugging a bad network
- [PARITY.md](docs/PARITY.md): the browser and the Quest: what is one copy, what is written twice, and how each pair is held together
- [QUEST.md](docs/QUEST.md): the native Quest 3 client: building, running and shipping it, and its renderer
- [DEVELOPING.md](docs/DEVELOPING.md): looking at a bug in the game, headless Chrome, and steps no test names
- [PERFORMANCE.md](docs/PERFORMANCE.md): measuring the browser (GPU, main thread, memory, cold start) and the rules that came of it
- [SERVER-PERFORMANCE.md](docs/SERVER-PERFORMANCE.md): the server's tick and the load test
- [ACCOUNTS.md](docs/ACCOUNTS.md): signing in, which is never needed to play, and the statistics kept

**The world**

- [WORLD.md](docs/WORLD.md): the importer: OpenStreetMap, the ground's heights, regions, railways and the dev world
- [TILE-STREAMING.md](docs/TILE-STREAMING.md): streaming a world's tiles in and out round the player
- [EDITOR.md](docs/EDITOR.md): the map editor
- [BUILDINGS.md](docs/BUILDINGS.md): houses by kind, churches, courtyards, floors and stairs, graveyards, fences and walls, ski lifts
- [DESTRUCTION.md](docs/DESTRUCTION.md): bitten buildings, bricks, bridges, craters, scorch and regrowth
- [GROUND-COVER.md](docs/GROUND-COVER.md): the ground's paint, turf, the forest floor, gardens, crops and roads
- [WATER.md](docs/WATER.md): shores, streams and rivers, their current, the open sea's waves, wakes and spray
- [ORIENTEERING.md](docs/ORIENTEERING.md): an orienteering map's symbols in the world

**Drawing and sound**

- [RENDERING.md](docs/RENDERING.md): the browser's renderer: the look, light, shadows, scars and glow
- [ATMOSPHERE.md](docs/ATMOSPHERE.md): the sky, clouds, fog and mist, weather, and the light they give
- [EFFECTS.md](docs/EFFECTS.md): blasts, gunfire and smoke
- [AUDIO.md](docs/AUDIO.md): engines, gunfire, the ground and the world as heard, and voice chat

**People and vehicles**

- [PEOPLE.md](docs/PEOPLE.md): the bodies, the clips and the gait, the near layer, ragdolls, the far crowd, herds and gun handling
- [SOLDIER.md](docs/SOLDIER.md): playing a soldier: body parts and wounds, knockdowns, swimming, ghosts, first person and gyro aim
- [APE.md](docs/APE.md): the ape
- [VEHICLES.md](docs/VEHICLES.md): what every vehicle shares: driving, flight, seats and doors, lamps, armour and damage, fuel stations and the car wash, drones, and the overview sheet
- [VEHICLE-KINDS.md](docs/VEHICLE-KINDS.md): each kind of vehicle in turn
- [TITAN.md](docs/TITAN.md): the Titan

**The game**

- [GAME-MODES.md](docs/GAME-MODES.md): scenarios, the battle and the front, the backpack, deliveries, dealers, the phone, golf, disc golf, zombies and winter
- [BOTS.md](docs/BOTS.md): the bots
- [TRAFFIC.md](docs/TRAFFIC.md): traffic, buses and the emergency services

## Requirements

- Rust 1.85+ (edition 2024), with the WASM target: `rustup target add wasm32-unknown-unknown`
- `wasm-bindgen` of the version `crates/sim-wasm/Cargo.toml` pins: `cargo install wasm-bindgen-cli --version 0.2.129 --locked`. The client's prediction runs the server's own physics (`crates/sim`) built to WASM; `npm run dev`, `npm test`, `npm run type-check` and `npm run build` build it first (`npm run build:wasm`). It is built with WebAssembly SIMD (`.cargo/config.toml`), which Rapier's solver uses through `wide`: vehicles step about a third faster than without it. `wasm-opt` was tried and left out: about 5% slower for 45 KB less gzipped.
- Node 22.18+ or 24.12+
- To rebuild models: Blender, and for a [baked surface](docs/VEHICLES.md#baked-surfaces) `basisu` (`brew install basis_universal`). To rebuild the browser's transcoder (`tools/basis/build.sh`): Emscripten. None of these is needed to run the game
- A browser with WebTransport: Chrome, Edge or Firefox

## Run locally

```sh
# 1. World (generated, not committed; scripts/world.sh does the same as the first lines here)
cargo run -p osm-import                       # default: 8.6 km square of central Umeå, Backen to Nydala, in 256 m tiles
cargo run -p osm-import -- --center 59.3167,18.0613 --half 600   # any lat,lon and half-side in metres
cargo run -p osm-import -- --bbox 59.3290,18.0600,59.3345,18.0705   # any south,west,north,east
cargo run -p osm-import -- --synthetic        # offline grid city, with hills
cargo run --release -p osm-import -- --fetch-osm sweden   # once: OpenStreetMap offline (Geofabrik), no Overpass
# Terrain and roofs come from Lantmäteriet (CC BY 4.0), water from OpenStreetMap, trees from Umeå's
# open data (CC0).
# Lantmäteriet needs a Geotorget account: put LM_USER and LM_PASS in .env.local (git-ignored) and
# load it. Downloads are cached in .cache/osm-import (--refresh, --clear-cache). See WORLD.md.
set -a; . ./.env.local; set +a
cargo run -p osm-import                       # terrain, roofs and trees
cargo run -p osm-import -- --dem m708_75.tif  # or from a DTM GeoTIFF you already have
cargo run -p osm-import -- --cell 0           # flat ground, no elevation (--cell is the sample spacing, 4 m)

# 1b. Or the small dev world (~7.6 km² around Mariehem, much faster; written to client/public/dev/)
scripts/world-dev.sh                          # --synthetic works here too; see WORLD.md, "Dev world"

# 2. Server (WebTransport on 127.0.0.1:8698, cert hash on :8699)
cargo run -p server

# 3. Client
cd client && npm install && npm run dev       # http://localhost:5173
```

Against the dev world, point both at it (unset both to go back to the big world):

```sh
RAGNAROK_WORLD=client/public/dev/world.msgpack cargo run -p server
cd client && VITE_WORLD_BASE=/dev/ npm run dev
```

Open http://localhost:5173 in two windows. Click to capture the mouse. Controls: WASD to move, Shift to run, Space to jump, Esc to release the mouse. Walk up to a car and press E to get in (the first to board drives, the next ones ride along) and E again to get out. Driving: W/S gas and brake, A/D steer, Space handbrake. Two tanks are parked among the cars: the first in drives (A/D turns it on the spot), the second takes the gun. The gunner aims with the mouse and fires with a click or F. On foot you start with empty hands: walk up to an item on the ground (revolver, AK5, grenade, bandage) and press E to take it. 1-5 or the mouse wheel pick a hotbar slot, a click (or F) uses what is in hand, R reloads; Tab shows the scores. Slot 5 holds bricks: a click puts a cube where the crosshair is (a ghost shows where), holding it keeps building, and right mouse held with a click digs a placed cube out; build up a wall, over a roof or out from the ground as far as you like ([DESTRUCTION.md#bricks](docs/DESTRUCTION.md#bricks)). It is a free-for-all: you die at zero health and three seconds later rise as a ghost: fly where you like and press E to take shape again, away from any enemy, or G to drop in at your entry point ([SOLDIER.md#ghosts](docs/SOLDIER.md#ghosts)). Grenades and tank shells also wreck vehicles. One helicopter is parked there too: its pilot leans with W/S, turns with A/D, climbs with Space and sinks with Shift, and one passenger takes the nose autocannon, aiming with the mouse and firing explosive rounds with a click or F. R swaps seats in vehicles, tank or helicopter. Two Sopwith Camels stand at the end of long straight roads: the pilot works the throttle with Space (more) and Shift (less, and the brake on the ground), steers with the mouse (the plane banks and turns towards where the view points, and a yellow cross shows where the nose is), and can take pitch and roll over by hand with W (nose down), S (nose up) and A/D while they are held; a click or F fires the two forward guns and C drops a bomb. Holding right mouse looks down the bomb sight: the plane flies itself level, A/D nudge it round on the rudder, a ring marks where a bomb would land, and a click drops one ([VEHICLES.md#bomb-sight](docs/VEHICLES.md#bomb-sight)). A seaplane, where the map editor has placed one, is flown and armed the same way, and the second aboard works the gun on the ring behind: it floats on its pontoons, taxis with A/D on a water rudder, takes off from and lands on open water, and has wheels for a road too. One Gullwing, a steel coupé on gull-wing doors, is parked with the cars: Shift fires its rear cold-gas thrusters for a huge shove, Space hops it straight up (hold Space in the air to hover, leaning with W/S/A/D), and C is its handbrake. The air tank shows bottom right and refills while it sits on its wheels.

The world is `client/public/world.msgpack` plus `client/public/tiles/`, git-ignored and generated by step 1 (`scripts/world.sh --synthetic` is the offline one, and the tests use the small committed `fixtures/world/`): the server reads all of it at start and the browser streams the tiles around the player. Restart the server after regenerating the world. The page warns if its world differs from the server's.

**Player settings:** open `/settings.html` (or use the link on the click-to-play screen) to set your name, outfit colour and up to 5 spawn points on the world's map. You start at the first and spawn at the next one each time you die. Spots in water or inside a building are skipped. Settings are kept in the browser and sent when the game connects, so return to the game (or reload it) after changing them.

**Debug screenshots:** press F2 in the game to save what you see. The PNG carries, in a `ragnarok` text chunk, the world, the camera's position, direction, field of view and its view and projection matrices, the player's position, and what the crosshair ray hits with the building there (its tile, index and footprint). On the Vite dev server it is saved as `shots/<world>-<x>_<z>-<time>.png` at the repo root (git-ignored); elsewhere it is downloaded. `node client/scripts/shot-info.mjs <png>` prints what it says, and its `looking.point` finds that house in the importer's roof survey (`ROOF_AT`, see [WORLD.md](docs/WORLD.md)).

**Map editor:** `cargo run -p editor`, then open `/editor.html` on the Vite dev server to paint which 256 m tiles of the map make up a world, see which of them are cached, and keep several worlds to switch between (see [EDITOR.md](docs/EDITOR.md) and [WORLD.md](docs/WORLD.md)).

## Test

```sh
cargo test --workspace          # protocol fixtures, deltas and interest, jitter buffer, physics, vehicles, game loop, importer
cd client && npm test           # codec fixtures, delta replica, tile streaming, instanced crowd, interpolation, clock, prediction, WASM-vs-native physics
cd client && npm run type-check && npm run lint
```

To try the netcode under a bad network:

```sh
RAGNAROK_SIM_LATENCY_MS=60 RAGNAROK_SIM_JITTER_MS=30 RAGNAROK_SIM_LOSS=0.05 cargo run -p server
```

The HUD shows the RTT, the players in view, the map tiles loaded, the interpolation delay, the last prediction correction and the count of unacknowledged inputs.

## Production

Set `RAGNAROK_DOMAIN` to serve the built client (`RAGNAROK_DIST`, default `client/dist`) over HTTPS with an ACME certificate on 443/80, with WebTransport on UDP 443. `RAGNAROK_ACME_CACHE` sets the certificate cache directory, and `RAGNAROK_ACME_STAGING` switches to Let's Encrypt staging. `RAGNAROK_WORLD` overrides the manifest's path; the server reads the tiles from the `tiles/` directory next to it.

```sh
(cd client && npm run build)
RAGNAROK_DOMAIN=game.example.com cargo run --release -p server
```

The first run issues the certificate and exits; start it again to load it.

### Deploying

`scripts/deploy.sh` builds the client and a `linux/amd64` image locally, ships it over SSH and swaps the container on the VPS, rolling back if the health check fails. The deploy target is kept in `.env.local` (git-ignored), which defines:

- `SSH_USER` and `SSH_HOST`: the SSH login of the VPS.
- `TARGET_DOMAIN`: the public hostname, passed to the script as `DOMAIN`.

```sh
set -a; . ./.env.local; set +a
DOMAIN="$TARGET_DOMAIN" scripts/deploy.sh "$SSH_USER@$SSH_HOST"
```

Accounts and their statistics are kept in `/var/lib/ragnarok/data` on the VPS (`REMOTE_DATA_DIR`), mounted as the container's `/data`. Google sign-in is on when `.env.local` also defines `GOOGLE_CLIENT_ID`. To make one, create an OAuth client of type *Web application* in the Google Cloud console (APIs & Services → Credentials). Its authorised JavaScript origins are `https://<your domain>` and, for local play, `http://localhost:5173`. Loading `.env.local` as above hands the ID to the deploy. Without it, nobody can sign in, and everyone plays as before ([ACCOUNTS.md](docs/ACCOUNTS.md)).

To ship a world other than `client/public`, set `WORLD_DIR`, e.g. `WORLD_DIR=worlds/ersboda-alidhem`; its `area.json` and `scenario.json` go in with it.

The deploy writes a brotli copy (`.br`) of every compressible file in `client/dist`, the world's tiles included (`client/scripts/precompress.mjs`), and the server sends it to any browser that accepts brotli. Only brotli is written: the server takes encodings in the order the browser lists them, and browsers list gzip first.

Commit first: the image is tagged with the current `HEAD`. A protocol bump shows players with the old page open the "reload" banner once the new container is up.
