# Server performance

How much of the 60 Hz tick (16.7 ms) the server uses, how that is measured from inside and from outside,
what has been learnt about where its time goes, and how to put a world back after a test. The client's
side is [PERFORMANCE.md](PERFORMANCE.md).

In short: a full room of 64 players moving and firing costs about 1.3 ms of the tick, a battle or a front
with all its bots about 1, and fifty real connections fighting in one spot about 2. World size barely matters, and snapshots are cheap once shedding works out sizes rather than encoding.
Always measure a `--release` build: a debug server runs past its tick as soon as a rocket carves a
building, and says nothing about play.

## The in-process benches

Ignored tests in `crates/server/src/game.rs` build a `Game` from a world file and time each mechanic's
`on_tick` and the snapshot build apart (every tick is timed part by part, `Game::parts`). `RAGNAROK_WORLD` picks
the world; without it they use the committed city (`fixtures/world`).

```sh
# 64 players, 600 ticks of running, strafing, turning and firing about every half second
RAGNAROK_WORLD=$PWD/worlds/umea/world.msgpack cargo test --release -p server -- --ignored --nocapture full_room
# one player per spawn point, as far apart as the world allows; and 64 bots among them
SPREAD=1 RAGNAROK_WORLD=... cargo test --release -p server -- --ignored --nocapture full_room
BOTS=64  RAGNAROK_WORLD=... cargo test --release -p server -- --ignored --nocapture full_room
# shelling: 120 shells a second over 300 m round the middle
TICKS=600 RAGNAROK_WORLD=... cargo test --release -p server -- --ignored --nocapture shelling_tick_cost
# one house cut by 40 shell-sized bites (HOUSE=n picks the n-th biggest), and the first cut of the dearest block
HOUSE=10 RAGNAROK_WORLD=... cargo test --release -p server -- --ignored --nocapture demolition_cost
RAGNAROK_WORLD=... cargo test --release -p server -- --ignored --nocapture first_cut_cost
```

`full_room_tick_cost` places players on the spawn points in groups of eight (or a grid without spawn
points) and prints the average and worst tick. It covers the mechanics, the character controller against
buildings and trees, and every player's snapshot (interest, diffing, shedding, encoding); not the session
tasks, a slow client or memory, which the [load test](#the-load-test) covers. `demolition_cost` with
`DEMOLITION_OUT=<file>` writes its cuts for the client's `frame-bench.mjs --scenario demolish` and
`destruction.bench`.

**A battle or a front** is the dearest thing the live server runs, and `a_battle_of_the_armies_alone`
(`battle/tests.rs`, [GAME-MODES.md](GAME-MODES.md#trying-the-balance)) measures whichever its world is set up for: the mean
of every part of the tick and its worst, the twelve slowest ticks with the three dearest parts of each, and how many
soldiers are on foot.

```sh
SEED=1 MINUTES=6 RAGNAROK_WORLD=$PWD/worlds/grubbe/world.msgpack cargo test --release -p server -- --ignored --nocapture a_battle_of_the_armies_alone
```

A change to the bots or the physics makes it another battle, and where the fighting happens to be moves the
mean by a fifth: compare several seeds, and the parts rather than the whole. Have nothing else running, or play what you
compare at the same time: beside a build the slowest ticks take more than twice as long, in parts that cost
nothing by themselves.

Other benches: `buses_on_a_real_world` (`mechanics/buses/tests.rs`, `WORLD=… MINUTES=20`, and `NO_BUSES=1`
for the comparison) runs a world's buses with nobody connected, about 0.025 ms a bus a tick; traffic's
are in [TRAFFIC.md](TRAFFIC.md).

## What the costs say

- **Movement is cheap**: some 2 to 3 µs a player a tick, two passes of [the walker](#a-soldiers-step) against the
  colliders near.
- **World size barely matters.** From a 228-building city to 13,633 buildings and half a million trees the
  cost hardly moves: Rapier's broad phase and per-building colliders keep queries local.
- **Snapshots are 10 to 15 µs a player.** Interest filtering (300 m, with 40 m of hysteresis) keeps each
  player's lists short, and an unchanged entity costs nothing on the wire, so the diff is mostly empty.
  A snapshot call builds the whole room's and runs every second tick.
- **Per-player snapshot assembly is O(players × world)**, and at 64 players under 1 ms for the room: a
  spatial grid would gain almost nothing until the room is several times larger.

- **In a battle** four tenths are the vehicles (over half of it Rapier's step, the rest mostly the rays of their wheels and what
  they drive over), a quarter to a third the bots' minds (nearly all of it rays: what they see, and what is in a driver's way), and a
  tenth the soldiers on foot. The slowest ticks are the first cut of a big building and the new colliders of one that is shot to pieces.
- **A front costs no more than a battle**, with nearly twice the bots and vehicles: about 1 ms a tick, and some 2.3 ms in the
  slowest hundredth of the ticks of either. About 95 of its 240 bots are on foot at a time, and most of those stand still,
  [at rest](#those-who-wait).
- **The live server's one core takes three to four times as long** as the Mac these were measured on.

### One trap: a buried character

A character buried in the ground or inside geometry is expensive: the controller depenetrates every
tick, and players spawned under a hilly world once made movement five times dearer. Nothing in play
should do that, but a bug that leaves players stuck in a collider shows as a server-wide tick spike, not
just a stuck player. When the server warns of ticks over (`tick load`, [below](#the-servers-tick-time)),
that is the first thing to check.

## What has been made cheap

### A soldier's step

A step sweeps the soldier's capsule over the ground and along the walls near it, and looks at what it stands on. Rapier's
`KinematicCharacterController` looks in the whole world for each of its half a dozen questions and has Parry answer them,
with its general solver on every triangle around and, for the ground, the whole contact between the two. The game has a walker of its
own (`crates/sim/src/walker.rs`), on the server and in both clients' prediction. It follows the same rules, and a test holds
the two to each other, but

- it looks up what is near once a step (`Around`), for both passes;
- `crates/sim/src/sweep.rs` rules out the triangles the body cannot reach and works out by plain geometry where it meets a
  face, an edge or a corner. Parry is asked only about a body that has gone through a triangle, and about a vehicle;
- whether it stands on something is the nearest points of its middle line and a triangle, and is asked once a step.

A step through Rapier's takes seven times as long.

### What is near a vehicle

A vehicle's wheels each cast a ray, up to fourteen of them, and all of those stay within a few metres. `step_cars` looks up what they may
meet once and lets them search only that. What a hull drives over is looked up once for its whole length, trees, fences and
tombstones only (`objects_like`): trying a ball against the walls of a building costs far more, and nothing asked about those.
A flier's height over the ground is looked for in the piece of the terrain it was over last.

### Whom a bot may see

Every bot looks for an enemy a few times a second. Who is alive, on which side and where is worked out once a tick for all of them
(`bots/people.rs`), and a look goes only through its enemies within its sight. The costly questions, whether a crop, smoke or a wall
is between, come last.

### Those who wait

Most of a front's soldiers guard a checkpoint or wait at an airfield, half a kilometre or more from any enemy. One who is
told to stay where they are, with nobody near, rests ([BOTS.md](BOTS.md#resting)): `Bots` leaves out their thinking and
`Movement` their step, and a look at who is near, twice a second, decides whether it stays that way. Without it the tick
of a front takes a fifth more, most of it movement.

### Ground the bots have not walked

A chunk of the walking grid takes about half a millisecond to build, as long as a search looking at several thousand
cells. A search pays for each as it builds it and is cut short when its budget is gone, to go on the next
tick ([BOTS.md](BOTS.md#finding-the-way)), and a battle has the ground round its points built before it starts
(`NavGrid::prepare`).

A front's ways across the whole country (`director/country.rs`) are searched for a part at a time as well, 6,000 cells a
tick. One such search looks at so much ground that it takes up to 7 ms, two platoons need one each, and it is done again for
every spot where the way it found turns out to be blocked.

### Buildings near a place

Every round in flight looks for windows it breaks, every tick, and a battle's director for ground clear of walls, a
hundred spots or more for one wreck to come back on. `game/squares.rs` sorts the buildings into 32 m squares, so
both ask only those near by and not every building in the world.

### The ground as it was

Craters are measured from the ground as the importer left it (`World::pristine`), a copy of the whole world's
heights. It is made as the world is built, since memory a process has not touched before is slow to come by on a small
virtual server: made as the first shell lands, it holds that tick up for a tenth of a second or more.

### AVX2

The `Dockerfile` builds the x86 server for processors with AVX2 (`x86-64-v3`), which takes 5 to 8% off a
battle's tick on the live server's processor. FMA is left out: it rounds otherwise, so the same seed makes another battle
and the two builds cannot be compared.

### Shedding snapshots

A player's delta that does not fit in 1200 bytes sheds its farthest entities and vehicles, effects first.
Each list is a MessagePack array (a header of 1 byte below 16 items, 3 below 65,536, then its items back to
back), so the size with the nearest `k` kept is the size with the lists empty plus the kept items' sizes
plus the header's growth: exact, checked by a `debug_assert` against the real encode, and then encoded
once. Re-encoding after each thing shed made a crowd of 64 players and 64 bots four times dearer. The
delta is sorted by distance with `sort_by_cached_key`. Effects shed in bulk, by the excess over the limit.

### Bullets

Guns fire real, flying bullets, stepped once a tick as a segment cast and a player test. Listing them as
projectiles in every snapshot cost several ticks of budget with everyone firing; they are announced once
as a spawn and flown by the clients, which costs the snapshots about as much as hitscan did.

### Demolition

- **Faces are sliced near holes only.** A face is halved on the grid plane across its longest side only
  while a removed cell lies within a cell of it (a summed-volume table answers that), so the work and the
  triangles grow with the holes' edges. The server and the client's physics share this
  (`shared::facade::standing`); the client's drawing does the same in `crates/worldmesh`'s `fracture.rs`.
- **A window cuts only the wall pieces it touches** (`cut_windows`).
- **Faces are kept between cuts** (`shared::facade::Standing`, on the server and in the client's
  streamed tiles). What stands of a face depends only on the cells within two of it, so a cut works out
  again only the faces near a cell that changed, giving the same triangles in the same order. A building
  lets them go a minute after its last cut (`KEEP_FACES_TICKS`).
- **One collider a building a tick.** The server rebuilds a cut building's collider once, at the end of the
  tick (`World::flush_buildings`), not at each cell of a burst.
- **The first cut steps by adding.** The first shell on a big block cuts it into cells
  (`World::cut_building`); finding the cells its floors and stairs pass through (`carve::furnished`) steps
  along each row of points from cell to cell rather than dividing every point.
- **Far buildings wait on the client.** Its prediction gets a cut building's new shape only within
  `RESHAPE_NEAR` (60 m) of the camera.

How easily houses come down is tuned by `CARVE_REACH` (`mechanics/combat.rs`, 0.45: a shell bites 3.2 m
of wall) and by `LOAD_FACTOR_PERCENT` (250), `LOAD_SLACK` (6) and `SPAN_SLACK` (6) in `shared::carve`,
measured with `demolition_cost` as how much of a house stands after 10 and 30 shells. A load factor of 275
left the roof of a house with three walls gone standing on its corners.

### Physics (Rapier)

Benches in `crates/sim` (`--release -p sim --lib -- --ignored --nocapture`): `a_car_park_step_cost` (40
vehicles parked, 6 driven), `running_through_a_wood_cost` (64 soldiers and 64 rays a tick) and
`a_crowd_of_ragdolls_step_cost` (20 ragdolls); `BENCH=1 npx vitest run sim.bench` in `client/` runs the
same paths in WASM.

- **Rapier's solver is not where the time goes.** A vehicle is ray-cast, so the solver has few contacts:
  fewer iterations or the `simd8` feature (slower) gained nothing. What costs is the queries.
- **The ragdoll world runs Rapier's 4 solver iterations**: at 3, elbows now and then bend far past their range.
- **A felled-able tree's trunk is a capsule**: a ray meets it for half a cylinder's price. Rocks keep
  cylinders, since a soldier stands on their flat tops.
- **A wheeled vehicle never sleeps**: a sleeping body joins the solver a tick after something touches it,
  which let a Titan's fist pass through a parked jeep.
- **The client's prediction** replays each unacknowledged input as a whole world step (about 50 µs in
  WASM): some 0.15 ms a frame for a driver at 100 ms of ping.

## The load test

`crates/loadtest` fills a running server with synthetic players over real WebTransport connections and
says whether it held: QUIC and the session tasks, the input rate limit, the jitter buffer, and a snapshot
built and sent for every player.

```sh
cargo build --release -p server -p loadtest
target/release/loadtest --spawn worlds/umea
```

### The players

Each player is a real session (`client_core::Session`) that rebuilds its snapshots
(`client_core::replica::Replica`), acknowledges them, and sends a tick of input sixty times a second with
the last four frames in each datagram and a ping every second: what a browser or a headset puts on the
wire. It keeps no world and predicts nothing, going by what its snapshots show, so fifty cost a laptop
little and need none of the world's files. Knowing nothing of the ground, a player walks into things and
turns aside or backs off when stopped.

Each has a role (`roles.rs`), dealt so that 50 players are 20 riflemen (they wander, turn to the nearest
soldier and fire in bursts), 8 grenadiers (`loadout=3,2,0,0,0`, a grenade a second at whoever is
nearest), 6 rocketeers (`loadout=12,2,0,0,0`, a Carl Gustaf at the nearest vehicle, soldier or the ground)
and 16 drivers (into the nearest free seat: at the wheel a wandering course at full throttle with a
handbrake turn every ten seconds, out after 45 s; in another seat the gun on the nearest soldier);
`--mix riflemen,grenadiers,rocketeers,drivers` deals another split. All come down under a parachute, die,
fly as ghosts and drop back in. Their chance comes from `--seed`, so two runs ask the same of the server.
Everyone starts within `--spread` metres (120) of `--at x,z`, so each sees all the others: the most a
snapshot is asked to carry.

### Running it

```sh
# A server of its own on a spare port, stopped afterwards: nothing is left to reset.
target/release/loadtest --spawn worlds/umea [--players 50] [--seconds 120] [--at x,z] [--traffic 4] [--bots 20]
# A development server already running, whose world is then reset. From the repository's root.
target/release/loadtest --server 127.0.0.1:8698 --reset-after
# The live server.
target/release/loadtest --server <domain> --production
```

`--spawn` runs the `server` binary beside `loadtest` (build both with the same profile), with a vehicle
parked for every driver in rings round the players (`RAGNAROK_PARK`); without `--at` the players start
round the world's first spawn point. `RAGNAROK_SIM_LATENCY_MS`, `_JITTER_MS` and `_LOSS` in the
environment reach the server it starts, for a run on a bad network
([NETWORKING.md](NETWORKING.md#debugging-with-a-bad-network)). With `--server` and no `--at`, the server
puts each player at one of the world's spawn points. `--each` says what every player did, and `--json`
prints the report as JSON. The process ends with 0 when the server held and 1 when it did not. A run on
the live server fills 50 of its 64 places and wrecks its world until it is reset.

`crates/server/tests/stress.rs` runs the same players against the server binary Cargo built:
`a_handful_of_synthetic_players_join_shoot_and_drive` and `a_reset_puts_the_world_back_and_players_rejoin`
on the fixture world, asserting what happened and never how long it took, and
`fifty_players_fighting_and_driving_hold_the_tick`, which asserts the verdict. They play in real time, half
a minute for the first two together, so none runs with `cargo test` or in CI until it is asked for. Run the
first two after a change to the netcode or the reset:

```sh
cargo test -p server --test stress -- --ignored a_
RAGNAROK_WORLD=worlds/umea/world.msgpack cargo test --release -p server --test stress -- --ignored --nocapture fifty
```

### The report

The report gives what the players measured, so it is there for any server (ticks a second by the tick
counter the snapshots name, snapshots a second and those not rebuilt, the gaps between them, the ping,
each player's line in payload bytes); what they did (rounds, kills, distance driven, and the world's damage
from `Carved`, `Cratered` and `Destroyed`), to show the load was what was meant; and, when `loadtest`
started the server, its `tick load` lines and what it logs as each session ends
([NETWORKING.md](NETWORKING.md#debugging-with-a-bad-network)). It ends `HELD` or not.

The server **did not hold** (thresholds in `crates/loadtest/src/report.rs`) when a player never got in,
left early or was not in at the end; the server ticked under 59 a second (`MIN_TICK_RATE`); 99 in 100
snapshots did not come within 100 ms of the one before (`MAX_P99_GAP_MS`); or, with `--spawn`, 99 in 100
ticks ran past 16.7 ms (`TICK_BUDGET_MS`) or a player was dropped for a full outbox.

### What it has shown

Fifty players within 120 m on the Umeå world, with 16 vehicles parked, held in every run: on a clean line,
with 60 ms each way, 30 ms of jitter and 5% loss, and with traffic and bots added. The tick averaged
about 2 ms, nobody was dropped and no input was shed. A player's line down is about 24 kB/s with 35
soldiers and 16 vehicles in sight and a fight going on; rounds in flight and shots are most of it. With 5%
loss a player still gets 28 to 29 snapshots a second and rebuilds every one.

## The server's tick time

The running server times every tick and says so in its log every ten seconds of play
(`crates/server/src/game/load.rs`):

```
INFO  tick load players=50 mean_ms=4.21 p99_ms=7.29 worst_ms=52.16 over=1 worst_in=Gunnery worst_in_ms=41.80
```

`over` is how many of the 600 ticks ran past 16.7 ms, each of which made the next one late; the line is a
warning when there were any. `worst_in` is the part of the worst tick that took longest (a mechanic, or
`Director`, `react`, `carved`, `sent` or `snapshots` after them), and `worst_in_ms` how long. On the live server:

```sh
ssh "$SSH_USER@$SSH_HOST" 'docker logs ragnarok 2>&1' | sed 's/\x1b\[[0-9;]*m//g' | grep 'tick load' | tail
```

## Resetting the world

What players do to the world is kept only in memory: carved and fallen buildings, craters, felled trees,
built cubes, where vehicles are, scores and cash. No mechanic can undo its part, so a reset builds the
whole game again from the world's files, as a restart does, without the restart:

```sh
scripts/reset-world.sh              # the server running on this machine
scripts/reset-world.sh user@host    # the live one, in its container
```

The script sends the server `SIGUSR1`. Only someone on the server's own machine can, so a reset needs no
password and no route of its own. On this machine it signals the game server listening on
`RAGNAROK_PORT` (8698 when unset) and nothing else, since the signal ends a program that does not expect
it. `loadtest --reset-after` runs the script for the port it played on. The loop (`game::run`) then:

1. takes every player out, saving the statistics of those signed in, which drops their sessions;
2. drops the game, so that two worlds are never held at once;
3. builds a new one (`build_game` in `main.rs`: the world read from disk, its scenario, traffic and
   emergency services, and whatever `RAGNAROK_BOTS`, `_TANKS` and `_PARK` add), and logs
   `world reset players=… seconds=…`.

The loop stands still while it builds, under a second for the Umeå world, with nobody in the room. A world
that can no longer be built ends the process. The new game's first entity id is the one after the last the
old game gave out (`Game::starting_at`), so a `Leave` or an input still on its way from an old session
cannot name a player of the new game.

Clients join again by themselves, as after any lost connection. Signed-in players keep their statistics;
everyone's score, cash and hotbar start over. **A page left open across a reset keeps the damage it knew
of**: a rejoining client is told what is broken in the new world (nothing), and draws and predicts against
holes that are no longer there until it is reloaded. Mending that means telling clients which run of the
world a `welcome` belongs to, a wire change. Until then, reset a server that people are on only when they
can be told to reload.

## Not done

- **A few ticks a minute take 50 to 57 ms** under the load test, three ticks' worth, and a worst tick of
  about 42 ms appears with traffic, 37 ms of it in `Combat`. Nothing visible comes of them, but they are
  the nearest thing to a limit; `full_room_tick_cost`'s per-mechanic times are the place to find which.
- **The worst shelling ticks** are snapshots and movement with the room packed under the shells; `hold`
  (2 to 7 ms on a block's first cut) is the next thing in a first cut.
- **If it ever needs to go faster**, in order of expected return: skip rebuilding snapshots for players
  whose view has not changed (a per-region version number); a spatial grid for interest; and only then,
  build snapshots in parallel (the replicas are independent per player). None is worth doing before a
  measurement shows a problem.
