# Server performance

How much of the 60 Hz tick the server uses with a full room, how it was measured, and what that
says about where optimisation would and would not pay.

**Short version:** a full room of 64 players, moving and firing, costs about 2 to 3.5 ms of the
16.7 ms tick on the largest world we generate, spread out or not. World size barely matters.
Nothing here needs optimising yet.

## What was measured

An ignored test builds a `Game` from a world file, joins 64 players, puts them on the ground,
and runs 600 ticks of input (everyone running, strafing, turning, and firing about every half
second). It times each mechanic's `on_tick` and the room's snapshot build separately, and prints
the average and the worst tick.

```sh
# the committed city (fixtures/world)
cargo test --release -p server -- --ignored --nocapture full_room

# a generated world: the server's own variable picks it
RAGNAROK_WORLD=client/public/dev/world.msgpack cargo test --release -p server -- --ignored --nocapture full_room
RAGNAROK_WORLD=client/public/world.msgpack     cargo test --release -p server -- --ignored --nocapture full_room

# one player per spawn point, as far apart as the world allows
SPREAD=1 RAGNAROK_WORLD=client/public/world.msgpack cargo test --release -p server -- --ignored --nocapture full_room
```

The test is `full_room_tick_cost` in `crates/server/src/game.rs`. Run it with `--release`:
debug builds are many times slower and say nothing about play.

Players are placed on the world's spawn points, in groups of eight a few metres apart (or one per
spawn point with `SPREAD=1`). With no spawn points they stand on a grid over 500 m.

### What it covers and what it does not

- **Covered:** the mechanics (spawn, pickups, vehicles, gunnery, movement, NPCs, combat), including
  Rapier's character controller against buildings and trees, and building every player's snapshot
  (interest filtering, diffing against the baseline, shedding to the packet limit, encoding).
- **Not covered:** the session tasks (QUIC and TLS, datagram reads and writes, msgpack decoding of
  input), which run on other tasks and scale with players rather than world size; the cost of a
  slow or lossy client; memory. Use `RAGNAROK_SIM_LATENCY_MS`, `RAGNAROK_SIM_JITTER_MS` and
  `RAGNAROK_SIM_LOSS` (see [NETWORKING.md](NETWORKING.md)) with real browsers for those.
- **The whole server, from outside:** [LOAD-TEST.md](LOAD-TEST.md) fills a running server with
  fifty synthetic players over real connections, and covers the session tasks, a bad network and
  a crowd in one spot.
- **Players are simulated, not real:** their input is synthetic, so fights are not as clustered as
  a real match might be around an objective. Interest radius is 300 m, so a crowd of 64 in one
  spot would cost more snapshot work than any layout here; see "Unmeasured" below.

## Results

Release build, one machine, so read the ratios rather than the absolute numbers. Tick budget is
16.7 ms.

| World | Half extent | Buildings | Trees |
|---|---|---|---|
| Fixture city | 300 m | 228 | 110 |
| Dev world | 1375 m | 1,992 | 56,543 |
| Big world | 4300 m | 13,633 | 575,093 |

Mechanics, average per tick, and the worst single tick:

| World | Layout | Mechanics avg | Movement avg | Worst tick | Snapshots per call |
|---|---|---|---|---|---|
| Fixture | grid, 70 m apart | 2.0 ms | 1.9 ms | 8.0 ms | 0.66 ms |
| Dev | grouped | 1.3 ms | 1.26 ms | 1.9 ms | 0.82 ms |
| Dev | spread | 1.9 ms | 1.87 ms | 2.6 ms | 0.91 ms |
| Big | grouped | 1.8 ms | 1.68 ms | 7.6 ms | 0.94 ms |
| Big | spread | 2.5 ms | 2.29 ms | 7.9 ms | 0.97 ms |

A snapshot call builds the snapshots for the whole room and runs every second tick, so the
per-tick cost of a full room on the big world, spread out, is about 2.5 + 1.0 / 2 = 3.0 ms.

Other mechanics, per tick, on the big world: vehicles 0.12 to 0.14 ms, combat about 0.013 ms,
everything else under 0.002 ms. Movement is over 90 per cent of the total in every run.

## What the numbers say

1. **Movement is the cost, and it is cheap.** About 30 to 36 microseconds per player per tick: two
   `move_shape` calls (a horizontal and a vertical pass) through the character controller against
   the static colliders. Everything else is lost in it.
2. **World size barely matters.** From 228 to 13,633 buildings the mechanics cost goes from 2.0 ms
   to 1.8 ms, and the dev world is the cheapest of the three. The fixture used a different layout
   (a 70 m grid, not spawn points), so the rows are not strictly comparable; the dev and big
   worlds are. Rapier's broad phase and the world being cut into per-building colliders keep
   queries local.
3. **Spreading players out costs 35 to 50 per cent more movement.** Each character touches
   different colliders and nothing stays in cache. It is still under 2.5 ms.
4. **Snapshots are 0.7 to 1 ms for the room**, which is 10 to 15 microseconds per player. Interest
   filtering (300 m, with 40 m of hysteresis) keeps each player's lists short, and an unchanged
   entity costs nothing on the wire, so the diff is mostly empty.
5. **Worst ticks reach about 8 ms** on the large worlds. That is half the budget and happens
   rarely. It is likely the first tick after the room fills, when every player gets a full
   snapshot rather than a delta, and it has not been isolated.

## Things that look expensive and are not

The audit of the server flagged these. Measured, none of them matter at this size:

- **Per-player snapshot assembly is O(players x world).** At 64 players it is under 1 ms for the
  room. A spatial grid would add code and gain almost nothing until the room is several times
  larger.
- ~~**The shed loop re-encodes after every removal.**~~ This one did matter, once bots crowded
  the room (see [Crowds](#crowds)).
- **32 scenes kept per player as baselines.** This is memory, not time, and was not measured; it is
  bounded by 64 players x 32 scenes of what is in range.

## One trap

A character buried in the ground or inside geometry is expensive. The controller depenetrates
every tick, and in an early run of this test, with players spawned at y = 0 under a hilly world,
movement cost five times as much (10 ms instead of 1.9 ms). Nothing in play should produce that
(spawns are open ground, and falls land on terrain), but a bug that leaves players stuck in
a collider would show up as a server-wide tick spike, not just a stuck player. The server now logs
its tick time every ten seconds of play, as a warning when a tick ran over (`tick load`,
[LOAD-TEST.md](LOAD-TEST.md#the-servers-tick-time)): when it warns, that is the first thing to check.

## Unmeasured

These are the cases most likely to move the numbers, in order of how much I would worry. The load
test ([LOAD-TEST.md](LOAD-TEST.md#what-was-measured)) has since measured all four together, with 50
players: a little over 4 ms a tick on average, nobody dropped, and a few ticks a minute of 50 to
57 ms, which nothing here explains yet. It does not say what each costs apart.

1. **Everyone in one spot.** All 64 inside each other's 300 m: every snapshot lists everyone, every
   entity changes every tick. The size cap and the shed loop start to matter. The test can do it by
   setting the spawn list to one point.
2. **A real match.** Grenades, rockets, tanks and planes in flight add projectiles, vehicle
   physics (a tank or plane is dynamic Rapier bodies stepped every tick) and destruction (a
   collapsing building rebuilds its colliders). The test only has the placed vehicles standing
   still.
3. **A slow client.** A full outbox now disconnects the player (the outbox holds 64 messages,
   shared by snapshots and reliable messages); how often that fires under real load is unknown.
4. **The network tasks.** Datagram encode and send for 64 sessions at 30 Hz is about 2,000
   packets a second.

## If it ever needs to go faster

In order of expected return:

1. Narrow the character controller's query filter (skip sensors, groups that cannot collide) and
   reuse the query pipeline across players within a tick. Movement is over 90 per cent of the
   cost.
2. Stop rebuilding snapshots for players whose view has not changed: a player standing still with
   nothing moving near them produces an empty delta, and the whole scan could be skipped by
   comparing a per-region version number.
3. A spatial grid for interest, replacing the linear scan of entities and vehicles per player.
4. Only then, parallelise snapshot building (the replicas are independent per player).

None of these is worth doing before the unmeasured cases above show a problem.

## Bullets

Guns (AK5, revolver, sniper) fire real, flying bullets. Measured with the same full-room test, every
player firing an AK5 ten times a second (about 120 bullets in the air at once), fixture city:

| How bullets reach clients | Snapshots per call, whole room |
|---|---|
| Hitscan (before) | about 1.0 ms |
| Listed as projectiles in every snapshot, every tick of flight | 45 to 75 ms (3 to 4 ticks of budget) |
| Announced once as a spawn, flown by the clients (built) | about 2.2 ms |

Stepping a bullet is cheap, one segment cast and one player test a tick; the cost was the wire. The
shed loop also now drops effects in bulk, by the excess over the packet limit, instead of one
re-encode per item. A synthetic room with every player firing full-auto is the worst case.

## Crowds

With bots (BOTS.md) a room holds 64 people and 64 bots, and the benchmark (`BOTS=64`) packs all 128
soldiers around the spawn points, running. Almost every one of them changes in every snapshot, so a
player's delta is about twice what fits in 1200 bytes, and the farthest half of it has to be shed.
The shed loop dropped one entity at a time and re-encoded the whole snapshot after each, so dozens
of encodes per player per snapshot:

| Shedding entities and vehicles | Snapshots per call, 64 people + 64 bots | 64 people, no bots |
|---|---|---|
| One re-encode per thing shed (before) | 8.1 ms | 0.85 ms |
| Halving to find how many fit | 3.3 ms | 0.86 ms |
| Size worked out from each item's size, then one encode (built) | 1.9 ms | 0.60 ms |

Each list is a MessagePack array, a header (1 byte below 16 items, 3 below 65,536) and then its
items back to back, so the size with the nearest `k` kept is the size with the lists empty plus the
kept items' sizes plus the header growth. That is exact, and a `debug_assert` checks it against
the real encode. Sorting the delta by distance also looked each distance up in a `HashMap` at
every comparison; it now looks each up once (`sort_by_cached_key`). Effects still shed first, in bulk.

## Demolition

Shelling a big house stuttered, on the server and worse on the clients: each cut cost more than the
one before, and a house with floors and stairs inside was the worst case. Two benches measure it on
one house, the one in the world with the most look triangles (in `home`, a 16 m block whose floors
and stairs are 632 triangles):

```sh
# the server: 40 bites the size a tank shell takes, 20 ticks of structure checks between them
DEMOLITION_OUT=/tmp/cuts.json RAGNAROK_WORLD=$PWD/worlds/home/world.msgpack cargo test --release -p server -- --ignored --nocapture demolition_cost
# the client's main thread, replaying those cuts (from client/)
BENCH=1 BENCH_WORLD=../worlds/home BENCH_CUTS=/tmp/cuts.json npx vitest run destruction.bench --silent=false
```

| Cost a cut | Before | After |
|---|---|---|
| Server: the building's new collider (`sim::building_solid`) | 27 ms | 4 ms |
| Server: worst structure-check tick | 36 ms | 5 ms |
| Client: `BuildingDamage.carve` (falling sections) | 27 ms, worst 117 | 4 ms, worst 16 |
| Client: the collider, through WASM (the server's code) | not measured | 5 ms, and only within 60 m |
| Client: the rubble heap, 1.1 s later | 17 ms | 4 ms |
| Client: broken panes (`Glazing.holed`) | 2.4 ms | 0.4 ms |
| Look worker: one redraw (off the main thread) | 118 ms | 80 ms |

In headless Chrome on the same house (the cuts replayed through `WorldView.carved` every 0.4 s, the
camera 25 m off), the old code dropped 13 to 15 frames past 50 ms, the worst 117 ms; the new code
none, the worst 33 ms in one run and 17 ms in the next.

What it was, and what was done:

- **Slicing on the whole grid.** A face with a hole anywhere near it was cut along every grid plane
  across all of it, and the cutting went through every piece for every plane, so a long wall or a
  floor slab with one hole in it became thousands of pieces at a cost that grew with their square.
  Now a face is halved on the grid plane across its longest side only while a removed cell lies
  within a cell of it (a summed-volume table answers that in a few lookups), so the work and the
  triangles grow with the holes' edges. The covered area is exactly what it was (a test holds the
  two against each other). The server and the client's physics share this (`shared::facade::standing`);
  the client's drawing does the same in `fracture.rs` in `crates/worldmesh` (`slice`, with each face's box kept once a facade).
- **Windows cut through every wall piece.** Each window cut every piece of its wall along four
  infinite planes, so the pieces multiplied with every window along it: 6 ms for one house, every
  cut. A piece clear of the window is now left whole (`cut_windows`).
- **One collider a building a tick.** The server rebuilt a building's collider at every cut (each
  broken cell of a burst, each blast). It now does so once, at the end of the tick
  (`World::flush_buildings`), so the hole is solid one tick longer than it was.
- **Far buildings wait.** The client gives its prediction's physics a cut building's new shape only
  within `RESHAPE_NEAR` (60 m) of the camera; one further off gets it when the viewer comes near.
- **Heaps made again whole.** Every heap rebuilt every mound from every cell gone; now only the
  squares a fall reached are made again (`rubbleSoup`'s memo).
- **Panes held against every cell gone.** Now each pane looks up the few cells round it.

Not done: the look worker's redraw is still about 80 ms for a ruined block, which is how long a new
hole takes to show. Its time is spread over the corners it writes (outline, shading, the soup), so
it would take drawing less, not a faster loop.

### Faces kept between cuts, and the first cut

Measured on `worlds/test` (Umeå), on a Windows desktop:

```sh
HOUSE=10 RAGNAROK_WORLD=$PWD/worlds/test/world.msgpack cargo test --release -p server -- --ignored --nocapture demolition_cost
RAGNAROK_WORLD=$PWD/worlds/test/world.msgpack cargo test --release -p server -- --ignored --nocapture first_cut_cost
TICKS=600 RAGNAROK_WORLD=$PWD/worlds/test/world.msgpack cargo test --release -p server -- --ignored --nocapture shelling_tick_cost
```

`demolition_cost` now also says how the collider's time splits: of 1.7 ms, the faces as they stand
(`facade::standing`) took 1.4 ms, the windows cut out of the walls only 0.04 ms, and the mesh made of the
faces the rest. So the faces are kept between cuts (`shared::facade::Standing`, in `Carving::standing`
and in the client's streamed tiles). What stands of a face depends only on the cells within two of it,
so a cut works out again only the faces near a cell that changed. The triangles are the same, in the
same order, as cutting them all afresh (`a_building_cut_face_by_face_is_the_building_cut_afresh`). A
building lets them go a minute after its last cut (`KEEP_FACES_TICKS`).

| A cut, average (worst) | Before | Kept faces |
|---|---|---|
| The long shed (`HOUSE=0`) | 0.65 ms (2.2) | 0.25 ms (1.5) |
| The house (`HOUSE=10`) | 0.66 ms (2.3) | 0.43 ms (2.0) |

The worst tick of `shelling_tick_cost` (120 shells a second over 300 m round the middle) was 36 ms, of
which 21 ms was Gunnery. `step_timed` now gives each mechanic's share, and `first_cut_cost` showed the
cause: the first shell to land on a big block cuts it into cells (`World::cut_building`), taking up to
37 ms. Most of that was `carve::furnished`, finding the cells a block's floors and stairs pass
through. It sampled them every 36 cm, three million points for the biggest, and pushed every point's
cell into a list. It now steps along each row of points from one cell to the next by adding rather than
dividing, and gives each cell once. The cells are the same
(`the_cells_a_floor_is_found_in_by_adding_are_those_found_by_dividing`), and the client's first hit of
a building is quicker the same way.

| | Before | After |
|---|---|---|
| The first cut of the dearest block | 37 ms | 15.6 ms |
| of which its floors' cells (`furnished`) | 25 ms | 4.6 to 9 ms |
| `shelling_tick_cost`, worst tick | 36 ms (Gunnery 21) | 24 ms (Gunnery 9) |
| Ticks over budget in 600 (big craters / autocannon) | 11 / 3 | 10 / 1 |

What is left of the worst shelling ticks is snapshots and movement with the room packed in under the
shells, not the buildings. `hold` (2 to 7 ms on a block's first cut) is the next thing in a first cut.

### Sturdier houses

Measured with the same bench (`HOUSE=n` picks the n-th biggest house with a look; 60 HE shells, five
seconds apart, on random spots of its walls), houses came down too easily: ten shells left an
ordinary house 15 to 17% standing, and the structure checks dropped more of it than the shells blew
out. Two numbers were changed:

- `CARVE_REACH` (`mechanics/combat.rs`) 0.6 → 0.45: a shell bites 3.2 m of wall, not 4.2 m.
- `LOAD_FACTOR_PERCENT` 200 → 250 and `LOAD_SLACK` 4 → 6 (`shared::carve`): a cell may carry more
  than it did in the whole house before it fails. 275 was tried and kept the roof of a house with
  three walls gone standing on its corners. `SPAN_SLACK` stays at 6, which keeps roofs from hanging
  far past their supports.

| House (`home`) | Standing after 10 shells, before → after | After 30 | Checks dropping 100+ cells in 60 shells |
|---|---|---|---|
| Biggest, 16 m block | 61% → 83% | 46% → 69% | 10 → 7 |
| 30th biggest | 15% → 55% | 9% → 40% | 1 → 2 |
| 150th biggest | 17% → 37% | 9% → 15% | 3 → 2 |

## Traffic

A world with traffic has two cars for every kilometre of lane they drive, of which only those near
a player are vehicles (TRAFFIC.md). On `worlds/home` that is 1200 cars. The worst room, 64 players
each beside a road of their own with about 380 cars shown and 34 of them physical, costs 1.5 ms for
it: 6.1 ms a tick against 4.6 ms without. It cost 2.8 ms before a car on rails was left out of
`plow_trees`, which asks the physics three times a tick what each moving vehicle is driving through.
What is left is mostly the physics' broad phase. TRAFFIC.md has the table and the commands.

The worst tick in that room is about 42 ms with traffic or without, 37 ms of it in `Combat`.

## Buses

A world with public transport runs up to twelve buses (`BUS_MAX`), each a vehicle the physics steps
every tick whether anyone is near it or not, with a driver whose input `Buses` writes (BUSES.md).
`buses_on_a_real_world` runs a real world's buses with nobody connected:

```sh
WORLD=$PWD/worlds/home/world.msgpack MINUTES=20 cargo test --release -p server -- --ignored --nocapture buses_on_a_real_world
NO_BUSES=1 WORLD=$PWD/worlds/home/world.msgpack MINUTES=20 cargo test --release -p server -- --ignored --nocapture buses_on_a_real_world
```

On `worlds/home` (three lines, twelve buses, thirteen placed vehicles standing still) a tick of the
whole room is 0.05 ms with no buses and 0.35 ms with them: about 0.025 ms a bus, or 1.8 % of the
16.7 ms tick for all twelve. Nearly all of it is the physics of twelve vehicles on the move; finding
its place on the line and steering costs a bus nothing that shows. Not measured: the same with a
full room of players, where each bus is also replicated to whoever is within 300 m of it.

## Physics (Rapier)

What Rapier's own settings and the shapes of the world cost, measured on three benches in `crates/sim`
(native, release, one machine; the client runs the same code as WASM):

```sh
cargo test --release -p sim --lib -- --ignored --nocapture a_car_park_step_cost         # 40 vehicles parked, 6 driven
cargo test --release -p sim --lib -- --ignored --nocapture running_through_a_wood_cost  # 64 soldiers and 64 rays a tick in a pine wood
cargo test --release -p sim --lib -- --ignored --nocapture a_crowd_of_ragdolls_step_cost # 20 ragdolls thrown at once
BENCH=1 npx vitest run sim.bench --silent=false                                         # (client/) the same paths in WASM
```

| Tried | Bench | Before | After | Kept |
|---|---|---|---|---|
| Ragdoll world: 3 solver iterations, not Rapier's 4 | ragdolls | 253 µs a step | 215 µs | yes |
| Ragdoll world: 2 iterations | ragdolls | 253 µs | 183 µs | no: elbows and knees pass their limits |
| A felled-able tree's trunk a capsule, not a cylinder | wood, rays | 125 µs a tick | 63 µs | yes |
| The same | wood, movement | 465 µs a tick | 465 µs | (no change) |
| Main world: 2 solver iterations | car park | 48 µs a tick | 48 µs | no: no faster, and the recorded drives change |
| Rapier's `simd8` feature | all three | | 5 to 18% slower | no |
| CCD on a ragdoll's pelvis and torso only | ragdolls | 215 µs | 203 to 215 µs | no: within the noise |
| Parked vehicles sleeping | car park | 48 µs a tick | 16 µs | no, see below |

- **Rapier is not where the time goes.** A vehicle is a ray-cast vehicle, so the solver has almost no
  contacts to work on: fewer iterations or SIMD batches change nothing. What costs is the queries
  (the character controller's shape casts and the rays), and a ray meets a capsule for half the price
  of a cylinder. Rocks keep their cylinders: a soldier stands on their flat tops.
- **A wheeled vehicle never sleeps.** Rapier puts a body to sleep under 0.05 m/s; a car at rest on its
  springs reads about 0.06 m/s, and the downforce (`assist`) wakes it every tick besides. Letting
  parked cars sleep made the car park three times cheaper, but a sleeping body joins the solver a tick
  after something touches it, which let a Titan's fist pass through a parked jeep, and a room has
  few parked vehicles (`home`: 13, 0.05 ms a tick in all). Not worth the waking it would need.
- **The client's prediction** replays every input the server has not yet acknowledged on each
  snapshot, a whole step of the world each (about 50 µs in WASM with 8 vehicles on the fixture world):
  some 0.15 ms a frame for a driver at 100 ms of ping.
