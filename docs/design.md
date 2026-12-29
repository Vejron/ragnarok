# Ragnarok — technical design

Ragnarok is a multiplayer online game that runs in the browser on any device, and natively on the Quest 3, in a goofy, low-poly version of a real place built from OpenStreetMap. Players are soldiers who run, jump and commandeer cars, tanks and helicopters together.

This document describes how the game is built and why. The wire format is specified in [NETWORKING.md](NETWORKING.md), how the two clients are held together in [PARITY.md](PARITY.md), and developer commands in [README.md](../README.md).

## 1. Pillars

- **Instant to join.** Open a URL to play, with no install or account, on a desktop or a touch device. A Quest 3 plays in the same games.
- **Feels local.** Your own soldier reacts the same frame you press a key, even at 150 ms ping. Other players move smoothly, never in jerks.
- **Fair by construction.** The server owns the truth. Clients send intent (inputs), never results (positions or hits).
- **A real place, made silly.** OSM gives every street and building. The art style makes it a toy.
- **Grows by modules.** Vehicles, pickups and game modes are added as data and mechanics, not by rewriting the loop.

## 2. Architecture

```
 Browser (Vue 3 + WebGPU)                         Server (Rust, single process)
┌──────────────────────────────────┐   WebTransport   ┌──────────────────────────────────────┐
│ InputController ─► Predictor     │  (HTTP/3, QUIC)  │ session task (one per player)        │
│   60 Hz fixed tick   │ Rapier WASM│ ── datagrams ──► │   decode, rate-limit, netem           │
│                      ▼           │   inputs, ping   │        │ Command (mpsc)               │
│ Transport ◄── snapshots, pong ── │ ◄── datagrams ── │        ▼                              │
│   │       ◄── welcome, events ── │ ◄── uni stream ──│ game task: owns World, 60 Hz fixed    │
│   ▼                              │                  │   JitterBuffer ─► Mechanics ─► Rapier │
│ ServerClock + Others (WASM)      │                  │   every 2nd tick: Snapshot per player │
│   │                              │                  └──────────────────────────────────────┘
│   ▼                              │                         ▲
│ Scene: tiles, soldiers, camera   │  world.msgpack + tiles/ ┘ (same files on both sides)
└──────────────────────────────────┘             ▲
                                         osm-import (CLI): OSM, DEM, laser ─► world.msgpack, tiles/
```

The Quest's client (`crates/quest`) is the same picture in Rust: `crates/client-core` is everything but the drawing (the session, prediction, the replica, the clock), and `crates/vkengine` draws it. The browser runs the same `client-core` through WASM.

| Crate or directory | Role |
|---|---|
| `crates/shared` | Everything the server, physics and clients agree on: constants, vehicle definitions, items, the wire messages and replicated components, quantisation, the world-file format, terrain sampling |
| `crates/sim` | The physics (Rapier): the character controller, the vehicles, the static world. Native for the server, WASM for the clients' prediction |
| `crates/server` | Salvo HTTP/3 server: WebTransport sessions, the authoritative game loop, mechanics, per-player replication (§5.8) |
| `crates/client-core` | The client without drawing, for both clients: session, prediction, replica, clock, health, the entity store and blending, the rounds in flight, the people's gait |
| `crates/sim-wasm` | The WASM module the browser calls `sim` and `client-core` through |
| `crates/worldmesh`, `crates/looks`, `crates/rig` | What a tile is drawn as, how things look and sound, and the people's skeletons and clips: for both clients |
| `crates/osm-import`, `crates/editor` | The world importer and the map editor's backend |
| `crates/vkengine`, `crates/quest` | The Quest's renderer and app ([QUEST.md](QUEST.md)) |
| `client`, `engine` | The browser's Vue 3 + Vite app and its WebGPU renderer |

AGENTS.md's table has each one in more detail.

**The clients predict with the server's own physics.** The soldier and the vehicle they drive are stepped by `crates/sim`, run by `client_core::predict::Predictor` and `client_core::drive::Driver`, which the Quest calls natively and the browser through `ClientSim` in `crates/sim-wasm` (wrapped by `client/src/sim/predict.ts` and `driver.ts`). Buildings are carved with the same Rust (`shared::carve`) through WASM. Everything else the browser needs from Rust is generated (§2.1). Physics checkpoints recorded from native (`crates/sim` ↔ `predict.spec.ts`, `vehicle.spec.ts`) fail when prediction and server drift apart. The few copies kept by hand say so at their tops, and PARITY.md lists them.

### 2.1 How the code is organised

**Server: entities and components.** Players, bots, creatures, vehicles, projectiles and pickups are entities in a `bevy_ecs` world (`crates/server/src/entities.rs`), used on its own: no Bevy app and no scheduler, since the ordered `Mechanic` list (§11) is the schedule. A thing is what its components say, not its kind: `Health` and `Hurtbox` make it shootable and blastable, `Respawn` and `Home` bring it back after it dies, `Trail` lets a shot be lag-compensated (§5.6), and `NetKind` only tells the client which model to draw. Behaviour is never picked by a kind id; vehicles carry their weapons (`shared::mounts`), body traits, armour and drone link as data. Static things (buildings, trees, terrain, carving) keep their own spatial structures. Query states are cached in `Entities`, so prefer `ids`, `ids_where`, `all`, `count` and `scan` to a fresh query.

**Server: one damage path, and events.** Anything with `Health` and a body is hurt through `life::damage_entity` (a vehicle through `combat::damage_vehicle`, which spares a crew's own side the same way), found by `life::first_hurtbox_hit` (the one hit test: standing capsule, seated body or armour, rewound by `Trail`) and blasted by the one blast loop. Mechanics say what happened as typed events (`crates/server/src/events.rs`: `Damaged`, `Died`, `Noise`) rather than building wire messages: `Mechanic::react` answers them at the end of the tick (`Scores` counts kills, `Bots` turns a hurt bot towards the attacker) and `game::feedback` turns them into the `hit` and `kill` messages. A reaction that must be seen later in the same tick (a bandage spoiled, a dead rider out of the seat) is a hook (`events::Hooks`). A new reaction to a death touches nothing under `mechanics/combat*`.

**One definition per vehicle kind.** A kind is its Rust definition in `crates/shared/src/vehicles/` (its constants, facts, crew, body, mounts, physics `Spec`, armour, drone), one presentation in `client/src/kinds/` (model, seats, sound, effects), its rows in `crates/looks`, and a model. The tables and constants reach the browser generated. A kind that moves in a new way adds a lift model and its system in `crates/sim`. `.claude/skills/add-vehicle` is the checklist.

**On the wire.** Entities are replicated as components (§5.8, `crates/shared/src/replicated.rs`). Components marked `[owner]` (`vitals`, `hotbar`, `drive`, `swing`) go only to the entity's owner. A rider is a soldier entity with `seated` and `look`; the vehicle does not list its crew. Every other message is one entry of the `messages!` list in `protocol.rs` ([NETWORKING.md](NETWORKING.md)). `PROTOCOL_VERSION` is bumped whenever the wire changes.

**Generated for the client.** Rust is the source; the browser's copies (the messages and components and their fixture, `units.generated.ts`, the item and vehicle tables, the constants, the looks) are written by Rust tests or a script, and parity specs fail when they are stale. AGENTS.md's "Generated files" table lists each, with the command that writes it, and what is generated the other way, from the browser into the Quest's Rust.

**Client: the local player.** `localplayer.ts` holds what the server tells the player of themself, with one `reset`. `Game.frame` is a list of stages reading one `Moment`. On a disconnect everything a server said goes (`WorldView.reset`, after `TileStreamer.reload`), because the next session's catch-up is complete and that server may have started over.

**Client: an entity store and presenters.** `client_core::entities`, in the WASM, holds the replicated components by id, and `entities/others.ts` reads what it samples into objects. A presenter per component or kind of thing (`entities/presenters/`: people, riders, seating, vehicles, projectiles, pickups, roosters, animals, guns, jets, smoke, wear and the rest) owns its per-entity state and its `onAdd` and `onRemove`. `seats.ts` and `cameras.ts` pick a camera rig and the HUD from a kind's seat data. `game.ts` wires them; `net/codec.ts` is only framing, and hands a snapshot on as its bytes.

**Numbers in hot code.** A class field with no initial value (`x: number`) makes V8 box every number written to it. Hot classes use `declare` and assign in the constructor (`engine/src/math/linear.ts`).

**Cost.** Changes to the server's tick are measured with `cargo test --release -p server -- --ignored --nocapture full_room`; a full room of 64 has cost a small fraction of the 16.7 ms tick. [SERVER-PERFORMANCE.md](SERVER-PERFORMANCE.md) has the method and the load test.

### 2.2 Adding things

Rust is the source of truth, so start there; the client's copies are regenerated and the parity specs say what is stale. Tests stay green and clippy clean at each step; measure `full_room` if a tick path changes. A feature is done in both clients, or PARITY.md says why one does not have it.

**A vehicle.** Follow `.claude/skills/add-vehicle`. Copy the nearest kind (`jeep.rs` for a wheeled one, `heli.rs`, `plane.rs`, `walker.rs`, `loiter.rs` for the others): the definition holds its health, seats, body traits, mounts, physics `Spec`, armour and drone link. On the client copy the nearest `kinds/` file and its model.

**A weapon.** On foot: a row in `crates/shared/src/items.rs` (an `ITEM_*` id and an `ItemDef`); a new way to fire is a new `ItemKind` handled in `mechanics/combat.rs`. On a vehicle: a mount row in `shared::mounts`. A projectile is an entity made of what it does (`Projectile`, `Velocity`, a fall, a fuse, a `Burst`; `mechanics/projectiles.rs`), so a new one is a new combination, a `PROJECTILE_*` id and, if it looks new, a branch in `entities/presenters/projectiles.ts`.

**An NPC.** A bundle of components (see `rooster()` in `mechanics/npcs.rs`): `NetKind`, `Transform`, `Health`, `Hurtbox`, `Home`, `Respawn`, `DropOnDeath`, `Trail`, plus a mind component of its own (`Wander` for the rooster). Being shot, dying, dropping an item and coming back are then `Life`'s. A mechanic places and moves it; give it a `KIND_*` id and a presenter (copy `roosters.ts`), registered in `game.ts`.

**A rule or reaction.** A mechanic that answers `Damaged`, `Died` or `Noise` in `react` (§2.1). Mechanics that count or score are like `Scores`; nothing in combat changes.

**A replicated component.** An entry in `replicated!` in `crates/shared/src/replicated.rs` with an id, a name, whether it is `diff` or `set`, `[owner]` if only its owner should be told, and fields with their units. Fill it where the server builds the entity's state (`game/replicate.rs`), regenerate, read it in a presenter, and bump `PROTOCOL_VERSION`. AGENTS.md lists the hand edits a new field needs.

**A message.** An entry in `messages!` in `protocol.rs` with its tags, fields and units. The browser's decoder and the fixture are generated; add the handling in `net/` or `game.ts` and in `crates/client-core/src/messages.rs`, update [NETWORKING.md](NETWORKING.md) and bump `PROTOCOL_VERSION`.

## 3. Authority model

The server is fully authoritative.

1. **Clients send inputs.** Each tick produces an `InputFrame`: sequence number, move axes, facing and buttons.
2. **The server simulates.** It applies exactly one input per player per tick in a single fixed-rate loop.
3. **The server publishes state.** Snapshots carry the state of the entities near the receiving player, as a change from the last snapshot they acknowledged (§5.8). Each one also carries the receiving player's `ack`: the newest input already included.

Clients never report positions, hits or pickups. Shooting uses server-side lag compensation (§5.6) instead of trusting the client. The one exception to "intent only" is where a headset's hands hold a gun or a Titan's fists, which the Quest sends as `aim` and `hands`; the server bounds both.

## 4. Tick model

| | Rate | Notes |
|---|---|---|
| Simulation | 60 Hz (`TICK_RATE`) | Fixed `dt`, the same on the server and in client prediction |
| Snapshots | 30 Hz (every `SNAPSHOT_EVERY` = 2 ticks) | One datagram per player |
| Client input | 60 Hz | Each datagram repeats the last 4 frames |
| Ping | 1 Hz | Uses a timer, so background tabs stay connected |

The server loop is a single tokio task. It owns the `World`, ticks on `tokio::time::interval` (missed ticks burst to catch up) and never shares state behind locks. Sessions talk to it only through channels.

## 5. Netcode

### 5.1 Input redundancy

Every input datagram carries the newest `INPUT_REDUNDANCY` (4) frames. A lost datagram costs nothing: the next one contains the missing frames. The server keeps only frames with a sequence number newer than any it has seen.

### 5.2 Server input jitter buffer

Inputs arrive unevenly, but the simulation consumes exactly one input per player per tick (`crates/server/src/jitter.rs`).

- **Priming:** consumption starts only after `TARGET` (2) frames are queued, about 33 ms of buffer.
- **Underrun:** the server repeats the last input with one-shot buttons stripped, and does not acknowledge the repeat. After `STARVE_LIMIT` (15) starved ticks the player stops.
- **Overflow:** beyond `MAX` (8) frames the queue drops back to `TARGET`. This happens when the client's clock runs fast or after a burst.

Repeats and drops cause small mispredictions, which reconciliation corrects without the player noticing (§5.3). A fast vehicle's correction is a tick of its travel, which is why the session watchdog judges corrections by speed ([NETWORKING.md](NETWORKING.md#healing)).

### 5.3 Client prediction and reconciliation

The local player is simulated on the client with the same rules and the same Rapier scene (`client_core::predict::Predictor`).

1. Each tick, the client samples input, quantises it exactly as it will be sent, applies it locally and stores it as *pending*.
2. On a snapshot, it drops pending inputs with `seq <= ack`, resets to the authoritative state and replays the remaining pending inputs.
3. The difference between the old and new predicted positions is not snapped. It is added to a visual error offset that decays exponentially (`ERROR_DECAY`, 15/s, about 100 ms). Corrections over 3 m are teleports and are snapped.
4. Rendering blends between the last two ticks for refresh rates above 60 Hz.

The driven vehicle is predicted the same way (§10).

### 5.4 Remote interpolation

Remote entities are drawn in the past, at `renderTick = estServerTick − interpDelay`, so there are almost always two snapshots to blend between.

- **The store.** `client_core::entities::EntityStore` (the browser's through `sim-wasm`'s `Others`, read by `entities/others.ts`; the Quest's natively) buffers every replicated entity's components per server tick, inserted in sorted order (datagrams can reorder) and capped at 32. A snapshot datagram goes to it as the bytes that came; it is decoded, rebuilt and kept there, and what the game reads of it at once comes back as numbers.
- **Blending.** Each field blends as its unit says (`UNITS` in `crates/shared/src/replicated.rs`):
  - positions and steering are interpolated linearly;
  - angles take the shortest arc, and rotations are normalised lerps;
  - counters, flags and gauges come from the nearer snapshot.

  The conversion into game units and the blend are Rust's, which writes every entity drawn as numbers once a frame. An entity drawn as one snapshot unchanged keeps its object from frame to frame, and the generated `entities/units.generated.ts` reads the rest, handing out again each component whose numbers did not change.
- **Past the newest snapshot** the entity holds its last state; there is no extrapolation.
- **Ending.** An entity the newest snapshot no longer has ends at that tick, and goes when the picture gets there.
- **Presenters** (`entities/presenters/`) draw what the store holds, each chosen by the components an entity has.
- **Around them**, `client/src/game.ts` keeps the loop and wires the rest together; `events.ts` plays shots, blasts and bullets when the picture reaches them.

### 5.5 Clock sync and adaptive delay

`ServerClock` (`crates/client-core/src/clock.rs`) estimates the newest server tick from snapshot arrivals: `serverTick ≈ localMs·rate/1000 + offset`.

- **Asymmetric smoothing:** early arrivals pull the offset quickly (weight 0.05) and late ones slowly (0.01). The clock tracks the fastest path, not the average delay.
- **Jitter:** the smoothed absolute deviation of arrivals, in ticks.
- **Interpolation delay:** `2 × SNAPSHOT_EVERY + 2 × jitter` ticks, clamped to 3–30. On a clean link this is about 67 ms. It grows only while the network is jittery.
- **Resync:** a deviation over 60 ticks (server restart, sleeping tab) resets the clock.

### 5.6 Combat and lag compensation

**Health and death.** Health is the `Health` component (a player's `vitals` mirrors it to its owner), and `life::damage_entity` is the only place it goes down (§2.1). At zero a player dies: the killer is credited by `Scores` from the `Died` event, a `kill` goes out on the reliable stream, and the body stays where it fell (flag `dead`) until `RESPAWN_TICKS` have passed. Then `Spawn::place` puts it at a spawn point with full health. Falling below `KILL_Y` is a death with no killer. The dead cannot fire, board a vehicle, be hit or be knocked. How a soldier's head and limbs are hurt and lost, knockdowns, ghosts and swimming are in [SOLDIER.md](SOLDIER.md).

**The hotbar.** Every player has five slots (the `hotbar` component, `[item, count, ammo]`) and starts each life with the loadout they chose on the settings page (`Player::loadout`), or `shared::items::STANDARD_LOADOUT`. The client says which slot is in hand in every input; fire then does whatever that item does. Items are defined once, in `shared::items` (the browser's table is generated from it): damage, cooldown, magazine, spread, falloff and so on, so a new weapon is a row in a table. Dying drops the lot. Changing slot drops a reload or a bandage in progress. Seated players use none of them: a gunner's trigger belongs to the gun.

**Bullets.** The hand guns fire `PROJECTILE_BULLET`s: real rounds, falling under a quarter of gravity, stepped once a tick as a ray over the segment flown against statics, vehicles, creatures and standing players (`mechanics/projectiles.rs`), so they cannot tunnel. They take time to arrive, so the shooter leads a moving target. A round's damage, falloff and weapon come from the gun it left, and the distance flown is what falloff reads (`shared::items::Falloff`: full damage up to `start`, falling to `min` of it at `end`). A vehicle a round meets is hurt only through what its armour lets past ([VEHICLES.md](VEHICLES.md)).

**Bullets are not replicated as entities.** A flight is deterministic, so the server announces each once as a `BulletSpawn` and the clients fly it themselves (`client_core::rounds`, one copy both run, tested against the server's stepping). Where it ended is a `WEAPON_BULLET` shot whose `shooter` is the bullet's id. Listing every live bullet in every snapshot was far too dear for a room at full fire.

**Lag compensation.** Every input frame carries `view`, the server tick its picture showed, which the client takes from its render tick. The server records where each body was at the end of the last 16 ticks (the `Trail` component, posture included). A hitscan shot (the shotgun's pellets, vehicle machine guns) tests players where they stood at `view`, at most 15 ticks (250 ms) back and never forwards, so a shooter hits what they saw. A bullet carries the `back` ticks the shooter's picture was behind, and each step meets soldiers where they stood `back` ticks before that step, so a shot on target on the shooter's screen at fire time, at a target that kept still, hits. Walls and vehicles are tested in the present, and rockets and shells are simulated forward on the server, so neither is rewound. This is the Source/Overwatch model: a shooter with a lot of lag can still be killed round a corner by the target's own view of events.

**Aiming.** Holding aim (`BUTTON_ALT`) scales the gun's spread by `AIM_SPREAD_SCALE` and slows walking by the gun's `aim_speed`, which the server reads from the input's slot and the prediction from its hotbar, so they stay in step. A gun with `scope` fires from the eye along the look with no spread, the centre of the scope's view.

**Thrown and fired things** are projectile entities that burst on what they meet or when their fuse or life runs out. While a grenade is in hand the client draws its path, stepped exactly as the server steps it (`sim/grenade.ts`, `render/trajectory.ts`).

**Blasts** (`combat::blast`) throw standing players away and hurt them, and shove and hurt vehicles, all falling off linearly to the radius. Ground, buildings and the like between a blast and a person shelter them ([SOLDIER.md](SOLDIER.md)). A hard enough throw knocks a soldier down.

**Vehicles** have health. At zero a vehicle is wrecked: everyone inside is thrown out and killed (credited to whoever last hurt it), it goes up in a blast that can take the next one with it, nobody can board it, and after `WRECK_TICKS` it is put back at its home with full health. Seated players take no direct damage unless a round finds them through the armour.

**Events.** The server sends cosmetic events (bursts, sparks, glass) in the snapshot's `shots` list. The client queues each until its render tick reaches the snapshot's tick, so an effect plays where the picture has things.

**Around combat.** Pickups are placed by the map editor and taken with use within 2 m (`mechanics/pickups.rs`, which consumes the use bit before `Vehicles`, so reaching for a gun beside a car does not board it). Bots are players with a `Bot` component and no connection, whose `InputFrame` the `Bots` mechanic writes first each tick ([BOTS.md](BOTS.md)).

### 5.7 Measured behaviour

With two headless Chrome clients at 60 ± 30 ms each way and 5% loss on both legs (about 160 ms RTT), local corrections peaked at 3.5 cm and a remote player's apparent speed never passed 8.4 m/s against a run of 7.5 m/s: the error offset (§5.3) and the adaptive delay (§5.5) are enough, with no extrapolation.

### 5.8 Interest management and delta snapshots

A room of 64 cannot be sent to everyone whole 30 times a second, and most of it is not in view anyway. Each player's snapshot is built from two filters (`crates/server/src/replication.rs`).

**Interest.** Only what is within `INTEREST_RADIUS` (300 m, on the ground plane) of the receiving player's soldier is sent: soldiers, creatures, vehicles, projectiles, the nearest items on the ground, and effects. Whatever the player already holds stays until it is `INTEREST_HYSTERESIS` (40 m) further out, so something on the edge does not flicker. 300 m is more than a rifle or a rocket reaches, and the fog hides most of the rest. Out of range is not a `leave`: the server stops listing the thing, and the client drops it. Scores, kills and `leave` still go to everyone.

**Components.** What is sent of each thing is the components it has (`crates/shared/src/replicated.rs`): `place`, `heading`, `turret`, `seated`, `damage` and so on, each with a bit of its own. A new kind of thing, or a new capability on an old one, is a new combination of components, or one new component in that one list. The client's types and decoder are generated from it, so nothing on the wire is written twice.

**Deltas.** The server keeps, per player, the scenes it sent in the last `BASELINE_WINDOW` (32) snapshots. Every input datagram carries `baseline`, the tick of the newest snapshot the client has rebuilt. The next snapshot lists only the difference from that scene, one update per entity:

- new entities, with every component they have;
- changed ones, with only the components that changed (position, heading, orientation and the like as differences, in cm and mrad; the rest whole), and the components they lost;
- nothing at all for something that did not change;
- ids that are gone or out of range.

The client keeps its last 64 rebuilt scenes (`client_core::replica`), applies the updates to the one the snapshot names and acknowledges the result. The server stores the scene the client will hold, with the same integer arithmetic, so both sides agree without an echo.

Loss needs no extra machinery. A snapshot that is lost is never acknowledged, so the server keeps diffing against the older one and the next delta is just a little bigger. If the acknowledged snapshot has left the window (a stall of more than a second) the server sends a whole one, with `baseline` 0.

**The datagram budget.** A snapshot has to fit `MAX_PACKET`. If it does not, the server sheds in this order: effects, projectiles, items on the ground, bullets, then the farthest updates of everything else, and a thing that was shed arrives in a later snapshot, nearest first. Removals are never shed. A crowd of 64 in view therefore degrades to "the nearest N are up to date", not to a dropped packet.

**What it buys.** Thirty players running flat out take about 230 bytes a snapshot as deltas, against about 645 whole. Standing players and parked vehicles cost nothing once acknowledged. The bigger win is the interest filter: bytes depend on how many players are near, not how many are connected.

## 6. Transport mapping

WebTransport over HTTP/3 (QUIC):

| Channel | Used for | Why |
|---|---|---|
| Datagrams (unreliable, unordered) | Inputs, snapshots, ping and pong, a headset's `hands` and `aim` | Latest state wins; retransmitting stale state only adds latency |
| One server-opened unidirectional stream (reliable, ordered) | `welcome`, the joiner's catch-up, and every event that must arrive: kills, world changes, hits, profiles, scores, voice signalling | Rare events that must arrive, in order |
| One client-opened unidirectional stream | Voice signalling and the phone's taps | They must not be lost |

Datagrams are capped at `MAX_PACKET` (1100 bytes, which fits QUIC's smallest path with its overhead). Interest management and delta compression (§5.8) keep a snapshot well inside that, and anything that still does not fit is shed farthest-first, so the cap holds for any room size.

Transport, TLS and deployment follow [flax3d](https://github.com/Vejron/flax3d). In development a self-signed certificate is pinned through `serverCertificateHashes`, and Vite proxies its hash. In production an ACME certificate comes from certon, and the same binary serves the built client.

## 7. Serialization and quantization

- Every message is a MessagePack **array** with a leading tag byte. Field names are never sent. Rust uses `rmp-serde` tuple structs; the browser decodes with its generated codec, or hands a snapshot's bytes to the WASM.
- Quantisation (`crates/shared/src/quant.rs`):
  - positions are `i32` centimetres;
  - angles are `i16` milliradians wrapped to [−π, π);
  - velocities are `i16` cm/s;
  - move axes are `i8` in −127..127.
- **The client predicts with the quantised input**, so the client and server feed the simulation identical values.
- Deltas are differences of the same integers, so applying them is exact on both sides (§5.8).
- `PROTOCOL_VERSION` is checked in `welcome` and in every input.

## 8. World pipeline (OpenStreetMap)

`osm-import` turns a place into a world: a manifest and a grid of tiles that the server, both clients and the map editor read. Every data source and licence, the credentials, the flags, the download cache and how to make or deploy a world are in [WORLD.md](WORLD.md); what is built on the ground is in [BUILDINGS.md](BUILDINGS.md), [GROUND-COVER.md](GROUND-COVER.md) and [WATER.md](WATER.md). This section covers what the output means.

1. **Fetch:** one OpenStreetMap read of the box (`osm::load`), from a local Geofabrik extract or from Overpass, plus the height model, the laser points and the tree register.
2. **Project:** to local metres from the world's centre (+X east, +Z south, +Y up), in the world's *frame* (`shared::world::Frame`, kept in the manifest): equirectangular for a Swedish world, Lambert-93 for a French one.
3. **Buildings:** footprints of at least 4 m² inside the world, with their yards (`Building::holes`), a height from the tags or the laser, and a floor at the lowest ground under them.
4. **Roads, cover and water:** roads stay 2D polylines, draped by the clients and used by the server to line parked vehicles up with the street. Cover (wood, park, farm, sand and the rest) is painted, not simulated. Lakes and rivers are carved into the ground, so the physics sees their beds.
5. **Spawns:** points along roads, clear of buildings, centre first. The map editor places vehicles, items and animals.
6. **Tiles:** squares of `tile_size` (256 m by default). A building goes whole into the tile its centre is in, with its collision triangles, so a tile never needs its neighbour; roads and cover are cut at its edge. Coordinates stay world-absolute. Every tile is written, since each carries its piece of the ground.
7. **Output:** `world.msgpack` (the *manifest*: the frame, extent, tile size, ground spacing, spawns and each tile with the FNV-1a hash of its file) and `tiles/{col}_{row}.msgpack`. The manifest's hash is sent in `welcome`, and since it lists each tile's hash it vouches for every tile.

### Streaming

- **Server:** loads every tile at start and builds one physics world of them. The simulation needs all of it.
- **Clients:** stream the tiles round the camera, nearest first, and drop those far off. The browser's `TileStreamer` (`client/src/stream.ts`) fetches them, a Web Worker prepares each off the frame (`render/tile.worker.ts` running `prepareTile`, `render/tileprep.ts`, with the meshing in `crates/worldmesh` through WASM), and prepared tiles are attached a few a frame within a time budget. Each tile also becomes colliders in the client's physics (`Physics::streamed`, `add_tile`), built by the server's own collider code; `crates/sim/src/stream/tests.rs` checks that a streamed city collides as the whole one does. [TILE-STREAMING.md](TILE-STREAMING.md) has the threads, the levels of detail and the costs.
- The ground slab and boundary walls belong to the whole world, not to a tile. A tile that is late means walking through a building for a moment, which the server then corrects, never falling out of the world.

### Terrain

The ground is a grid of heights from Lantmäteriet's 1 m height model (`crates/osm-import/src/dem.rs`), read over HTTP range requests from cloud-optimised GeoTIFFs, so only the blocks under the world are fetched.

- **Resampling:** the mean of the 1 m cells in each sample's cell (1, 2 or 4 m, which must divide the tile size). Heights are `i32` centimetres above the lowest sample, so the lowest ground is y = 0. A relief over `MAX_RELIEF` (1500 m) is refused: the boundary walls reach 1000 m above that, and every flier's ceiling is measured from the terrain under it.
- **Format:** each tile holds `tile_size / cell + 1` samples a side, the last row and column shared with its neighbour, so a tile stands alone. `Ground::height_at` (mirrored by `heightIn` and `Terrain.sample` in `client/src/sim/terrain.ts`) interpolates on the same triangles as Rapier's heightfield, so a spawn, a camera or a building base agrees with what the physics collides with.
- **Drawing:** each tile's ground is simplified by distance (RTIN), shaded from a relief map and painted with its cover ([TILE-STREAMING.md](TILE-STREAMING.md), [GROUND-COVER.md](GROUND-COVER.md)). Physics keeps every sample.

### Roofs

Lantmäteriet's laser data gives each footprint a roof (`lidar.rs`, a small COPC reader of its own that downloads only the octree nodes touching the world). `roof::fit` keeps single-return pulses (canopy returns more than once, a roof once), drops returns well above a first fit (trees, antennas), and fits a flat roof, one plane (*pulpettak*), a gable (*sadeltak*) or a hip (*valmat tak*) in the footprint's smallest enclosing rectangle, by re-weighted least squares so chimneys do not drag it. A richer shape has to fit clearly better, with a pitch of 9°–50°, and stay near the measured heights; a large footprint may be cut in two with a roof on each side. Too few returns leaves a flat roof at the OSM height. Churches are fitted as a nave and what stands against it (`church::fit`), and `roof::build` turns the result into planar pieces with walls run up to them. Each building is also baked into 72 cm cubes (`cells`), what a blast bites ([DESTRUCTION.md](DESTRUCTION.md)). [WORLD.md](WORLD.md) and [BUILDINGS.md](BUILDINGS.md) have the details. Not handled: dormers, chimneys, half-hips and mansards.

### Trees

Street and park trees come from Umeå kommun's open register (position and species), each species mapped by genus to one of seven archetypes (`TREE_*` in `crates/shared/src/world.rs`). Every other tree comes from the laser point cloud (`canopy.rs`): crowns by watershed on a canopy height model, and an archetype from the laser's intensity and the crown's shape ([WORLD.md](WORLD.md)). Each `Tree` is in its tile; its trunk is solid where `Tree::solid` (the register's, and trees within 20 m of a road or building; woods are scenery). The archetypes are rows of `TREE_KINDS`, read by the browser from the generated tables, and how each looks is `looks::trees`. Besides them are rocks, solid but never damaged, and bushes, never solid, scattered by the importer (`props.rs`).

## 9. Physics

Both sides use Rapier 3D through `crates/sim`: natively on the server, and built to WASM for the client's prediction (`crates/sim-wasm`), one world for the soldier and the vehicle they drive.

- **Static scene:** a ground slab (on a flat world it is the ground; on a terrain it is a safety net 12 m below y = 0, under the deepest water bed), a heightfield per tile (the same surface on both sides; a crater replaces the few it reaches), four boundary walls up to `MAX_RELIEF` + 1000 m, the buildings, trees, rocks, fences and walls.
- **Buildings that bite.** Every building is a shell of 72 cm cubes on one world lattice. A blast cuts a ragged hole of cells out of its walls and roof, and every cell left with no chain of cells to the ground falls. The building's collider is replaced by what is left, on the server at the next step and on each client when the `carved` message arrives, so a hole is a doorway for people, bullets and vehicles. Carved buildings are checked for structure now and then (`Shell::strain`, `mechanics/structure.rs`), so a cut wall brings down what it held, a round at a time, and what falls lands on whoever is under it. A building never collapses whole. Players' placed cubes are on the same lattice, in 16³ chunks of merged boxes (`shared::construct`). [DESTRUCTION.md](DESTRUCTION.md) has all of it.
- **Soldier:** a capsule (half-height 0.5 m, radius 0.35 m, 1.7 m tall) moved by `crates/sim/src/walker.rs`, which follows the rules of Rapier's `KinematicCharacterController` ([why it is our own](SERVER-PERFORMANCE.md#a-soldiers-step)): an offset of 2 cm, sliding, a 35 cm autostep and a 50° maximum slope. Characters are shape-cast, not colliders, so players do not block each other, and prediction never depends on where remote players really are.
- **Movement rules** (`crates/shared/src/movement.rs`, run by both sides through `Physics::step_character`):
  - Horizontal speed is set directly from input (`WALK_SPEED` 4 m/s, `RUN_SPEED` 7.5 m/s, `CROUCH_SPEED` 2 m/s), plus any knockback velocity, which keeps 92% of itself a tick on the ground and 99% in the air.
  - Gravity is 20 m/s². A rested jump takes off at 8.22 m/s, a winded one at 6.5 m/s.
  - **Stamina** is counted in whole points (`STAMINA_FULL`), so the server and the prediction agree exactly, and returns to its owner in `vitals` for reconcile. Out of breath, the aim wanders (`client/src/sway.ts`), added to the look the input sends, so the server needs no part in it.
  - **Stances.** Crouched or prone, the capsule keeps its size, so collision does not change; the hurtbox and the eye move, and `Trail` keeps the posture, so a lagging shooter hits what they saw ([SOLDIER.md](SOLDIER.md)).
  - The character is grounded only when not moving upward.
- **Two-pass move:** horizontal movement, then vertical, as separate controller calls. A combined pass makes the controller stall for a tick every few seconds on flat ground, in both native and WASM, and each stall is a misprediction.
- **Snap to ground** (`SNAP_DISTANCE`, 0.3 m) is on for the horizontal pass of a character that was standing and is not jumping, and off for the vertical pass, where it sinks the capsule slowly. Without it, running down a 20° slope is mostly airborne ticks, which stops jumping and slows the knockback decay.
- **Native against WASM:** the same Rust built twice. Native and WASM floats are not promised bit-exact, but the fixtures (`predict.spec.ts`, checkpoints recorded from native) agree to well under 1 mm, and reconciliation only ever replays about one RTT of ticks, so long-horizon drift never shows.

**Vehicles** are dynamic rigid bodies (`crates/sim/src/vehicle.rs`), stepped once a tick; the pipeline only does real work once a vehicle exists. Cars use Rapier's `DynamicRayCastVehicleController` with a box chassis and suspension rays, at 9.81 m/s² gravity (soldiers use 20); other kinds have their own lift models (a rotor, wings, legs, hulls on water). The character controller treats vehicles as obstacles, and the client's world holds a collider per vehicle at its newest snapshot pose, so a parked car blocks the predicted soldier exactly as it blocks the real one. [VEHICLES.md](VEHICLES.md) covers the driving model, the tuning and the tests.

## 10. Entities and vehicles

- **Entities:** players, creatures, vehicles, projectiles and items on the ground share one id space. Each is replicated as the components it has (§5.8): a soldier is a place, a heading, motion and flags; a vehicle adds an orientation, steering, health and whatever it carries (a turret, arms, thrust).
- **Seats:** each kind has a seat list in its definition. Seat 0 drives; the others are passengers or gunners.
  - `BUTTON_USE` boards the nearest vehicle with a free seat within `ENTER_RADIUS` (4 m), taking the lowest free seat. Pressing it again leaves, beside the vehicle on the seat's side, or wherever is free.
  - Seat state travels in the snapshot (each rider's `seated`), not as reliable events, so the client's view of its seat can never disagree with the snapshots it draws.
- **Input routing:** while seated, a player's input frames drive their seat instead of the soldier ([NETWORKING.md](NETWORKING.md#client--server-datagrams)). A seated player has no `place`; they are drawn at their seat.
- **Gunners:** the `Gunnery` mechanic works every weapon mount a kind lists in `shared::mounts`. A turret follows the gunner's world heading at its own rate, so turning the hull does not drag the aim. Shots are a counter in the mount's component, from which every client draws the flash and the rounds (`client_core::mounted`).
- **Knockback:** after the vehicles step, any standing player whose capsule overlaps one is thrown: a horizontal velocity of 1.1 × the vehicle's speed (at least 2.5 m/s, at most 20), mostly along its heading with some outward push, plus a hop, carried by `Character::knock`. It is added to walking and bleeds off per tick (§9). It is in the snapshot, so reconciliation replays it like any other state. A 12-tick cooldown makes one pass one hit.
- **Riding on top:** a soldier standing on a vehicle is carried by it. `Movement` probes below the feet for a vehicle (`Character::ride`), and the next tick `Vehicles` moves every rider by the vehicle's rigid motion before they walk; stepping off keeps its speed as knockback. The snapshot tells each player its own `ride`, and the client predicts a rider in the frame where the vehicle stands still at its newest snapshot pose, drawn carried to wherever the interpolated vehicle is.
- **Driver prediction:** the driver's own vehicle is predicted; everyone else's are interpolated.
  - The driven vehicle is a body in the client's own `sim` world, the one the soldier walks (`client_core::drive::Driver`, the browser's wrapped by `VehicleDriver` in `client/src/sim/driver.ts`), stepped by the server's `step_cars` with the server's `CarControls::driven`.
  - The vehicles within 30 m of it that stay on their wheels (six at most) are simulated beside it, rewound to the snapshot with it and driven on as their drivers last had them, so one it rams gives way; the rest are solid stand-ins at their newest snapshot pose. A wall it rams breaks at once, and closes again if the server never confirms it.
  - The snapshot carries the driver's `drive` motion. On each snapshot the sim is set to that state at `ack` and the pending inputs are replayed, as for the soldier. The leftover is a position and rotation offset that decays (10/s); more than 3 m, or six ticks of its travel, is a snap.
  - The WASM build lands on the checkpoints the native build recorded for every vehicle kind (`crates/sim/src/vehicle/tests.rs` ↔ `vehicle.spec.ts`).
- **The kinds:** cars, tanks, helicopters, planes, walkers, boats, drones, a Titan and the rest are described in [VEHICLES.md](VEHICLES.md) (the systems they share), [VEHICLE-KINDS.md](VEHICLE-KINDS.md) (one section a kind) and [TITAN.md](TITAN.md).

## 11. Modular mechanics

Game rules are `Mechanic`s (`crates/server/src/mechanics/mod.rs`):

```rust
pub trait Mechanic: Send {
    fn on_start(&mut self, world: &mut World) {}
    fn on_join(&mut self, world: &mut World, id: u32) {}
    fn on_leave(&mut self, world: &mut World, id: u32) {}
    fn on_tick(&mut self, world: &mut World, dt: f32) {}
    fn hooks(&self, hooks: &mut Hooks) {}
    fn react(&mut self, world: &mut World) {}
}
```

- The room runs an ordered list (`mechanics::default_mechanics`). The order matters: the minds that write inputs come first (`Bots`, `Zombies`, `Emergency`, `Civilians`, `Buses`, `Traffic`), then spawning and what the use bit reaches before boarding (`Spawn`, `Titans`, `Lifts`, `Pickups`, `Submarines`, `Drones`), then `Vehicles` (boarding, seats, driving, stepping vehicle physics) and what hangs off it (`Carwash`, `Dealers`, `Gates`), `Gunnery` (every weapon mount), `Ghosts`, `Movement` (the character controller), and after them the rules that read where everyone ended up (`Breath`, `Backpack`, `Deliveries`, `Life`, `Npcs`, `Wildlife`, `Combat`, `Golf`, `DiscGolf`, `Structure`, `Scores`, `Statistics` and the rest).
- `on_start` runs once when the room is created. `Vehicles` uses it to park the vehicles.
- New features are new mechanics. Each owns its own state and reads and changes `World`.
- Mechanics say what happened as events (§2.1). `react` answers them after every mechanic has ticked, and the game loop turns what is left into reliable messages (`game::feedback`), so mechanics never touch sessions.

## 12. Art direction

- **Goofy and readable:** flat colours under smooth light, candy-pastel buildings, green grass, pale roads with a darker edge and sandy paths, blue water, darker woods, a light-blue sky with distance fog, and one shadow-casting sun that follows the player. [RENDERING.md](RENDERING.md) and [ATMOSPHERE.md](ATMOSPHERE.md) have how.
- **People on foot** are men and women of MakeHuman's, 1.70 m tall: several bodies on one skeleton, dressed as soldiers, police officers, ambulance medics and civilians, each holding whatever is in its right hand, in one rigged `client/public/models/player.glb` built by `tools/character/build_character.py`. A soldier's coat is their outfit colour, in a battle their side's: scarlet with white trim or blue with yellow. Both clients pose them by one gait (`client_core::figure`), and a body killed is a ragdoll. [PEOPLE.md](PEOPLE.md) has the clips, the gait and the ragdolls.
- **Camera:** third person, about 5 m behind, mouse look with pointer lock, or first person ([SOLDIER.md](SOLDIER.md)).
- **Touch** (`client/src/TouchControls.vue`): when the primary pointer is coarse, tapping the canvas starts play in place of pointer lock. A floating stick appears under the left thumb, dragging on the right looks, and buttons jump, fire, reload and use; gyro aim turns the view as the phone turns. Everything feeds `InputController`, so prediction and the wire format do not know touch exists.
- **Budget:** static geometry is merged by colour, so a tile is a handful of draw calls. A player is one skinned mesh, and a hidden player (in a closed vehicle) costs nothing. [PERFORMANCE.md](PERFORMANCE.md) has the rules the renderer is held to.

## 13. Security

- **Origin checks:** in production only `https://<domain>` is accepted, and in development only the Vite origin. A session with no `Origin` (a native client) is let in.
- **Packet validation:** datagrams over `MAX_PACKET` are dropped unread. Malformed packets, wrong versions and oversized input batches are dropped.
- **Rate limits:** inputs through a token bucket (75 a second, 30 at once), pings at most every 100 ms, a headset's hands and aim at most every 8 ms, and voice signalling at most 64 a second per session.
- **Room limits:** 64 players per room. Sessions silent for 10 s are dropped, so closed tabs do not linger as ghosts.
- **Authority:** clients can only express intent. Speed, collision and spawning are server-side, so speed and teleport hacks are not possible. What a headset says of its hands is bounded.
