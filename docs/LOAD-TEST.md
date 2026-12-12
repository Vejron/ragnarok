# Load test

Whether the server holds a room of real connections: fifty synthetic players over WebTransport who
shoot, throw grenades, launch rockets and drive, a report of how the server fared, and a way to put
the world back afterwards.

**Short version:** it holds. Fifty players fighting inside each other's view on the Umeå world cost
about 4 ms of the 16.7 ms tick, nobody was dropped, and the tick rate never left 60. A few ticks a
minute run long (50 to 57 ms), which is the one thing here worth looking into.

```sh
cargo build --release -p server -p loadtest
target/release/loadtest --spawn worlds/umea
```

[SERVER-PERFORMANCE.md](SERVER-PERFORMANCE.md) has what a tick costs mechanic by mechanic, measured
in-process. This measures the whole server from outside: QUIC and the session tasks, the input rate
limit, the jitter buffer, and a snapshot built and sent for every player.

## The players

`crates/loadtest` is a library and a binary. Each player is a real session
(`client_core::Session`) that rebuilds its snapshots (`client_core::replica::Replica`), acknowledges
them, and sends a tick of input sixty times a second with the last four frames in each datagram and
a ping every second: what a browser or a headset puts on the wire. The server diffs each one's
snapshots against the baseline it acknowledged, as it does for a real client.

A player keeps no world and predicts nothing. It goes by what its snapshots show (where it is, the
soldiers and vehicles round it, its own hotbar), so fifty of them cost a laptop little beside the
server, and none of the world's files are needed to run them. Knowing nothing of the ground or the
buildings, a player walks into things, and turns aside or backs off when it has stopped moving.

Each has a role (`roles.rs`), dealt out so that 50 players are 20 riflemen, 8 grenadiers, 6
rocketeers and 16 drivers (`--mix riflemen,grenadiers,rocketeers,drivers` for another split):

| Role | What it does |
|---|---|
| Rifleman | Wanders within its ground, turns to the nearest soldier and fires in bursts, reloads when empty, jumps now and then |
| Grenadier | Joins with grenades (`loadout=3,2,0,0,0`), throws one a second at whoever is nearest, and takes to its rifle when they are gone |
| Rocketeer | Joins with a Carl Gustaf (`loadout=12,2,0,0,0`), launches at the nearest vehicle, or soldier, or the ground ahead, reloads, and then its rifle |
| Driver | Runs to the nearest vehicle with a seat free and gets in. At the wheel it holds the throttle down and steers a wandering course, with a handbrake turn every ten seconds, backing off when stuck, and gets out after 45 s to find another. In any other seat it trains the gun on the nearest soldier and fires. A rifleman while there is nothing to drive |

All of them come down under a parachute first, die, fly as ghosts and drop back in at their spawn
(`BUTTON_CHUTE`). Their chance comes from `--seed`, so two runs with the same seed ask the same of
the server; the server's own chance differs from run to run.

Everyone starts within `--spread` metres (120) of `--at x,z`, well inside the 300 m a client is told
of. Each player then sees all the others: the most a snapshot is asked to carry, and the case
SERVER-PERFORMANCE.md listed first among those it had not measured.

## Running it

```sh
# Starts a server of its own on a spare port, and stops it afterwards: nothing is left to reset.
target/release/loadtest --spawn worlds/umea [--players 50] [--seconds 120] [--at x,z] [--traffic 4] [--bots 20]

# A development server that is already running, whose world is then reset. From the repository's root.
target/release/loadtest --server 127.0.0.1:8698 --reset-after

# The live server.
target/release/loadtest --server <domain> --production
```

`--spawn` runs the `server` binary beside `loadtest` (build both with the same profile), with a
vehicle parked for every driver in rings round the players (`RAGNAROK_PARK`): jeeps and cars mostly,
with tanks and buses among them. Without `--at` the players start round the world's first spawn
point. `RAGNAROK_SIM_LATENCY_MS`, `_JITTER_MS` and `_LOSS` in the environment reach the server it
starts, for a run on a bad network ([NETWORKING.md](NETWORKING.md#debugging-with-a-bad-network)).

With `--server` and no `--at`, the server puts each player at one of the world's spawn points, and
each keeps to where it landed. Drivers then use whatever the world has parked.

`--each` says what every player did before the report, and `--json` prints the report as JSON. The
process ends with 0 when the server held and 1 when it did not.

**Use a release build.** A debug server runs past its tick as soon as a rocket carves a building,
and says nothing about play.

**The live server:** a run fills 50 of its 64 places and wrecks its world until it is reset, and the
reset needs a build with it in to be deployed first.

### As a test

`crates/server/tests/stress.rs` runs the same players against the server binary as Cargo built it:

- `a_handful_of_synthetic_players_join_shoot_and_drive` and
  `a_reset_puts_the_world_back_and_players_rejoin` run with every `cargo test`, on the fixture
  world, for about 50 s together. They assert what happened, never how long it took.
- `fifty_players_fighting_and_driving_hold_the_tick` is the stress test, and asserts the verdict
  below. It is asked for by name, on an optimised build:

```sh
cargo test --release -p server --test stress -- --ignored --nocapture
RAGNAROK_WORLD=worlds/umea/world.msgpack cargo test --release -p server --test stress -- --ignored --nocapture
```

## The report

```
50 players for 120 s (seed 1)
  joined 50, playing at the end 50, rejoins 0, sessions refused 0
the server, from outside
  ticks a second          60.00 (slowest for a player 60.00; 60 when it keeps up)
  snapshots a second      30.0 a player (of 30), 0 of 183769 not rebuilt
  between snapshots, ms   33.3 / 35.1 / 67.8 (middle / 99 in 100 / longest)
  ping there and back, ms 16.6 / 18.2 / 19.9 (up to a tick of it the player's own, which looks sixty times a second)
  a player's line         4.5 kB/s up, 23.8 kB/s down
what the players did
  41 of them fired: 19870 rounds in flight, 132 strikes and blasts, 53 kills, 54 deaths
  11 drove 4950 m in all, 6 rode; 15570 m walked
  the world: 0 buildings carved, 64 craters, 118 things brought down
the server, by its own log
  a tick, ms              mean 4.23, 99 in 100 within 7.29, longest 52.16 (a tick has 16.7); 3 ran over, in 12 reports
  inputs shed 0, frames dropped 0, underruns 48, snapshots skipped 0, players dropped for a full outbox 0
HELD
```

**From outside** is what the players measured, so it is there for any server:

- *Ticks a second* is the server's tick counter, as snapshots name it, against the clock, over each
  session. A server that cannot keep up falls under 60.
- *Between snapshots* is the time from one snapshot's arrival to the next. A player looks for what
  has arrived once a tick, so these come in steps of 16.7 ms, and the ping carries up to one such
  step of the player's own.
- *Not rebuilt* are snapshots whose baseline the player no longer held.
- *A player's line* counts the payloads of datagrams, without QUIC's own bytes.

**What the players did** is there to show the load was what was meant: a run in which nobody fired
or drove has tested little. What happened to the world is counted from the server's `Carved`,
`Cratered` and `Destroyed` messages.

**By its own log** is there when `loadtest` started the server itself, read from the server's
`tick load` lines (below) and from what it logs as each session ends
([NETWORKING.md](NETWORKING.md#debugging-with-a-bad-network) says what the counters mean).

The server **did not hold** when any of these is so (the thresholds are constants in `report.rs`):

- a player never got in, was not in the game at the end, or had a session end early;
- the server ticked at under 59 a second over a player's session;
- 99 in 100 snapshots did not come within 100 ms of the one before;
- with `--spawn`: 99 in 100 of the server's ticks did not keep within 16.7 ms, or it dropped a
  player whose outbox was full.

## The server's tick time

The running server now times every tick, and says so in its log every ten seconds of play
(`crates/server/src/game/load.rs`):

```
INFO  tick load players=50 mean_ms=4.21 p99_ms=7.29 worst_ms=52.16 over=1
```

`over` is how many of the 600 ticks ran past 16.7 ms, each of which made the next one late. The line
is a warning when there were any. On the live server:

```sh
ssh "$SSH_USER@$SSH_HOST" 'docker logs ragnarok 2>&1' | sed 's/\x1b\[[0-9;]*m//g' | grep 'tick load' | tail
```

## What was measured

Release build, one laptop with both the players and the server on it, 12 December 2026, so read
the ratios rather than the absolute numbers. The
Umeå world, 50 players within 120 m, 16 vehicles parked for them.

| Run | Tick mean | 99 in 100 within | Longest | Over | Snapshot gap, 99 in 100 | Down, a player | Verdict |
|---|---|---|---|---|---|---|---|
| 120 s | 4.2 ms | 7.3 ms | 52 ms | 3 | 35 ms | 23.8 kB/s | held |
| 90 s, 60 ms each way, 30 ms jitter, 5 % loss | 4.3 ms | 15.4 ms | 56 ms | 4 | 83 ms | 25.8 kB/s | held |
| 90 s, with `--traffic 4 --bots 20` | 5.2 ms | 8.0 ms | 57 ms | 2 | 35 ms | 24.9 kB/s | held |

- **Nobody was dropped in any run**, no input was shed as a flood, and no input frame was thrown
  away. On a clean line a player's inputs ran dry for about one tick in 8,000 (`underruns`). With traffic
  and bots, 44 snapshots of 139,000 were skipped for a player slow to take them.
- **A quarter of the tick is used.** The in-process bench has 64 players at 2 to 3.5 ms; a crowd in
  one spot with rockets, grenades and vehicles in it comes to a little over 4 ms.
- **A few ticks a minute take 50 to 57 ms**, three ticks' worth, in every run. Nothing visible came
  of it (the tick rate held and no snapshot was more than 85 ms late on a clean line), but it is the
  nearest thing to a limit here. SERVER-PERFORMANCE.md has a worst tick of 42 ms with traffic, 37 ms
  of it in `Combat`; `full_room_tick_cost` times each mechanic and is the place to find which.
- **A player's line down is about 24 kB/s** with 35 soldiers and 16 vehicles in sight and a fight
  going on, against the 7 kB/s NETWORKING.md gives for 30 players in view: rounds in flight and
  shots are most of the difference.
- **With 5 % loss a player still gets 28.5 snapshots a second** and rebuilds every one.

## Resetting the world

What players do to the world is kept only in memory: carved and fallen buildings, craters, felled
trees, built cubes, where vehicles are, scores and cash. No mechanic can undo its part, so a reset
builds the whole game again from the world's files, as a restart does, without the restart:

```sh
scripts/reset-world.sh              # the server running on this machine
scripts/reset-world.sh user@host    # the live one, in its container
```

The script sends the server `SIGUSR1`. Only someone on the server's own machine can, so a reset
needs no password and no route of its own. On this machine it signals the game server listening on
`RAGNAROK_PORT` (8698 when unset) and nothing else: the signal ends a program that does not expect
it. `loadtest --reset-after` runs the script for the port it played on. The loop (`game::run`) then:

1. takes every player out, saving the statistics of those signed in, which drops their sessions;
2. drops the game, so that two worlds are never held at once;
3. builds a new one (`build_game` in `main.rs`: the world read from disk, its scenario, traffic and
   emergency services, and whatever `RAGNAROK_BOTS`, `_TANKS` and `_PARK` add), and logs
   `world reset players=… seconds=…`.

The loop stands still while it builds, 0.8 s for the Umeå world, with nobody in the room to
notice. A world that can no longer be built ends the process, as one that cannot be at the start
does.

The new game's first entity id is the one after the last the old game gave out (`Game::starting_at`).
A session of the old game may still have a `Leave` or an input on its way when the new one starts,
and with ids that began at 1 again it could name a player of the new game.

Clients join again by themselves: their session ends, and they reconnect as after any lost
connection. Signed-in players keep their statistics; everyone's score, cash and hotbar start over.

**A page left open across a reset keeps the damage it knew of.** A rejoining client is told what is
broken in the new world (nothing), and has no way to be told that what it had broken is whole
again, so it draws and predicts against holes that are no longer there until it is reloaded. The
same has always been true of a server restarted without a new build. Mending it means telling
clients which run of the world a `welcome` belongs to, which changes the wire: something for the
next `PROTOCOL_VERSION` bump. Until then, reset a server that people are on only when they can be
told to reload.
