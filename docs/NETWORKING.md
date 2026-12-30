# Networking

This is the wire protocol between the clients and the game server. Rust is the source of truth (`crates/shared/src/protocol.rs`, `replicated.rs`, `consts.rs`, `quant.rs`), and each message and component carries its full field-by-field doc comment there. This page is the map: what each message is for, who gets it and when, and how the pieces behave together.

Every message is one entry of the `messages!` list in `protocol.rs`. `UPDATE_PARITY=1 cargo test -p shared` generates the browser's types and decoders (`client/src/net/messages.generated.ts`), the bytes of one of every message (`client/src/__tests__/messages.fixture.json`) and the components' types (`client/src/net/components.generated.ts`) from it. `client/src/net/codec.ts` holds only the framing. A snapshot is the one message the browser's codec does not decode: it recognises the tag and hands the bytes to its WASM (`client_core::entities`, see [Delta snapshots](#delta-snapshots-and-interest)). The Quest decodes every message with the Rust structs themselves (`crates/client-core/src/messages.rs`).

[design.md §5](design.md#5-netcode) explains how the pieces fit together: prediction, the jitter buffer and interpolation.

## Session

1. **Connect.** The client opens WebTransport to `/transport`, with the player's settings as query parameters: `?name=Åsa&color=3&spawn=x,z&spawn=x,z&loadout=2,5,0,8,11`. All are optional, and unknown parameters are ignored, so a later setting is added the same way.
   - `name` is cut to 16 characters with control and direction-changing characters removed; an empty one becomes `Player <id>`.
   - `color` indexes the 12 outfit colours (`PLAYER_COLORS` in `client/src/profile.ts`).
   - Each `spawn` is a point in centimetres in the world's local frame. The server keeps up to 5, drops any outside the world, in water or within 1 m of a building, and uses the rest in turn.
   - `loadout` is the item id in each of the 5 hotbar slots, 0 for an empty one. Anything but all five, a golden egg or an item twice is dropped whole, which leaves the standard loadout.
   - `side=blue` or `side=red` asks for a side in a [battle](GAME-MODES.md#the-battle). Without it the server gives the side with fewer people.
   - `ape=1`, which a headset's client sends, makes the player an ape for good ([APE.md](APE.md#being-one)).
   - `account` is the session token of a player signed in with Google ([ACCOUNTS.md](ACCOUNTS.md)); one the server did not sign, or that has expired, is ignored.
   - Development: `https://127.0.0.1:8698/transport`. The browser pins the self-signed certificate through `serverCertificateHashes`, fetching the hash from `/local-certificate-hash`, which Vite proxies to the server's `:8699/certificate-hash`. `RAGNAROK_PORT` moves the WebTransport port (the hash is on the next port up).
   - Production: `https://<host>/transport` with an ACME certificate. UDP 443 carries HTTP/3.
2. **Origin check.** In production only `https://$RAGNAROK_DOMAIN` is allowed, and in development only `http://localhost:5173` and `http://127.0.0.1:5173`. A session with no `Origin` at all is let in: only a browser sends one, and the check is there to keep other sites' pages out, so a native client ([QUEST.md](QUEST.md)) joins without one.
3. **Admission.** At 64 players (`MAX_PLAYERS`) the room is full and the session is refused.
4. **Welcome.** The server sends `welcome` first on its reliable stream. The client ignores snapshots until it has one. A page whose protocol, build or world differs from the server's does not play: see [Same build, same world](#same-build-same-world).
5. **Play.** The client sends an `input` datagram every tick and a `ping` every second. The server sends a `snapshot` datagram every 2 ticks, holding what changed near that player since the snapshot they last acknowledged.
6. **End.** The session ends on a `bye`, close, error, or after 10 s without any datagram. The server removes the player, sends `leave` to everyone else, and logs a `session ended` line with the reason and what the session carried ([Debugging](#debugging-with-a-bad-network)). The client also ends a session that has gone dead or out of step and rejoins: see [Healing](#healing).

## Messages

Every message is a MessagePack array whose first element is a tag. The client→server and server→client tag spaces are separate (`C_*` and `S_*` in `protocol.rs`). Field names are never sent.

### Client → server (datagrams)

| Tag | Name | Shape | What it is |
|---|---|---|---|
| 0 | `input` | `[0, version, baseline u32, [frame, …]]` | The newest 1–4 input frames, oldest first, and `baseline`, the `server_tick` of the newest snapshot the client has rebuilt (0 for none). Taken at 75 a second on average and up to 30 at once (a token bucket, `INPUT_RATE`, `INPUT_BURST`), so a slow frame's several or a queue a hiccup delivers all count; past that they are shed |
| 1 | `ping` | `[1, nonce u32]` | Echoed as `pong`. Throttled to one per 100 ms |
| 2 | `rtc` | `[2, peer u32, kind u8, json string]` | Voice signalling for player `peer` ([AUDIO.md](AUDIO.md)). **Not a datagram:** sent on one unidirectional stream the client opens, each message behind a 4-byte big-endian length. The server drops more than 64 a second and payloads over 8 KiB |
| 3 | `hands` | `[3, lx, ly, lz, rx, ry, rz i16, flags u8]` | Where a Titan's pilot wants its fists, in its hull frame, every tick while piloting; none for half a second lets the arms hang. Throttled to one per 8 ms ([TITAN.md](TITAN.md)) |
| 4 | `bye` | `[4, reason u8, why u8]` | The page is closing its session: `BYE_LEAVING` or `BYE_REJOINING` (it heals the session, with `why`, a `WHY_*` the server logs). Sent 3 times. The server cannot see a WebTransport session close while the QUIC connection under it stays open, so without it the player would stand on until the idle timeout |
| 5 | `phone` | `[5, action u8, job u32]` | A tap on the delivery phone: take or give back a job, buy a vehicle at the dealer the player stands by, or call the air drop of the player's side (`PHONE_AIRDROP`, `job` 0) ([GAME-MODES.md](GAME-MODES.md)). Sent down the signalling stream, framed like `rtc`, so it is never lost |
| 6 | `aim` | `[6, x, y, z i16, yaw i16, pitch i16, speed u16]` | Where a player on foot holds their gun in their own hands, as the Quest does ([QUEST.md](QUEST.md#the-hands-and-the-gun)): the muzzle and the barrel's direction, fine enough that a scope's crosshair and the shot are one line. A shot then leaves that muzzle along that barrel, unscattered. The muzzle is taken as no further than 2 m from the eye, and as the eye itself when something solid stands between. With a grenade in hand it is the hand, and `speed` how fast it moves. Throttled to one per 8 ms; ignored in a seat. The browser sends none |

`frame` is `[seq u32, strafe i8, forward i8, yaw i16, buttons u32, pitch i16, view u16, slot u8, collective u8, hands]`:

| Field | Unit | Range |
|---|---|---|
| `seq` | per-connection counter, one per client tick | starts at 1 |
| `strafe`, `forward` | axes, + is right and forward | −127..127 |
| `yaw` | milliradians, 0 faces −Z | [−3142, 3141] |
| `buttons` | `BUTTON_*` bits in `consts.rs`: jump, run, use, fire, alt (aim held), crouch, slide, reload, and on to the skis, `BUTTON_FIRST_PERSON` (held while the player looks in first person: shots and bricks then leave the eye along the look, and a gunner's gun is laid from its sight), `BUTTON_SMOKE`, `BUTTON_SIREN`, `BUTTON_FOLD` (one press folds a machine with two forms, which its `kind` component then says: [VEHICLES.md](VEHICLES.md#folding)) and an ape's `BUTTON_GRAB_LEFT` and `_RIGHT` | |
| `pitch` | milliradians, + looks up. Aims a gunner's barrel and a held gun or grenade. A field mortar's gunner holding alt sends the tube's elevation here instead | about [−1200, 600] |
| `view` | the server tick the picture on screen showed, modulo 65536. The server rewinds other players to it to resolve a shot, at most 15 ticks and never forwards | |
| `slot` | the hotbar slot in hand. Fire, reload and use-item act on it | 0..4, or `SLOT_NONE` |
| `collective` | a helicopter pilot's collective lever, which the client moves while jump or run is held and leaves where it is let go; 0 in any other seat | 0..255 |
| `hands` | an ape's two hands, `[lx, ly, lz, rx, ry, rz]` i16 mm from the middle of its capsule along the world's axes; `nil` from everyone else | brought in to 1.4 m |

**In a seat** the same frame drives the seat. A driver's `forward` is the throttle (negative brakes, then reverses), `strafe` the steering and jump the handbrake; `yaw` is ignored. A helicopter's pilot works the cyclic with `forward` and `strafe`, the pedals with `yaw` and the lift with `collective`. A gunner aims with `yaw` and `pitch` (a world heading, which the turret turns to at its own rate whatever the hull does) and fires with the fire bit. A passenger's axes are ignored. Each kind's controls are in [VEHICLES.md](VEHICLES.md).

Each datagram repeats the newest 4 frames (`INPUT_REDUNDANCY`), so a single lost datagram loses nothing. The server ignores frames it has already seen. Use, like fire, is one-shot: the server ignores it on repeated frames.

### Server → client

**The reliable stream.** The server opens one unidirectional stream per session, when it has its first reliable message (`welcome`), and writes every reliable message to it in order: a 4-byte big-endian length, then that many bytes of MessagePack. A `kill` therefore never overtakes the `leave` of its victim, and a joiner's catch-up (`profiles`, `scores`, `destroyed`, `damaged`, `carved`, `dug`, `cratered`, `built`, `gates` and the rest) comes right behind the `welcome`. The client refuses a length over 4 MiB and drops the session on a malformed stream.

The server writes the stream from a task of its own, fed by a queue of up to 1024 messages, so a client slow to read it (a big catch-up on a busy first load) never holds up its datagrams. It drops a session whose stream accepts nothing for 5 s, whose reliable queue is full, or whose outgoing queue (64 messages, shared with snapshots) is full when a reliable message is due, rather than let it miss one: the client reconnects and gets the catch-up.

| Tag | Name | Channel | What it is |
|---|---|---|---|
| 0 | `welcome` | reliable | `[0, version, entity_id, tick_rate, snapshot_every, world_hash, build, rules, day_start, day_seconds]`: who the player is, the rates, what the server runs ([below](#same-build-same-world)), and how its days go (`shared::day::Day`) |
| 1 | `snapshot` | datagram | `[1, server_tick, baseline, ack, ride, [update…], [removed…], [shot…], [bullet…]]`: the world near the player ([below](#the-snapshot)) |
| 2 | `pong` | datagram | `[2, nonce]`, the round trip |
| 3 | `leave` | reliable | A player left the game |
| 4 | `kill` | reliable | Killer, victim, weapon, both new totals, and how the body goes (`DEATH_*`, and the way and strength it is thrown), so every client stages the death alike. `killer` 0 is the world (a fall). To everyone |
| 5 | `scores` | reliable | Every player's kills, deaths, seconds holding the backpack, cash and rank in a battle. Whole, to a joiner and to everyone when a player joins |
| 6 | `destroyed` | reliable | Trees, buildings, pieces of fences and walls and tombstones that are gone, with the way they fell and how violently, and how far each has grown back ([DESTRUCTION.md](DESTRUCTION.md)) |
| 7 | `damaged` | reliable | A building entering a worse damage stage (0 whole to 3 worst; a building never comes down whole) |
| 8 | `hit` | reliable | To one player: something they hurt (`role` 0, dealt) or something that hurt them (1, taken), summed once a tick per role and kind, with the bearing to the attacker and where the thing hit is. Drives the hit marker, sounds, flash and arcs |
| 9 | `rtc` | reliable | Voice signalling relayed from `peer`, which the server writes itself so it cannot be forged; kind 3, `RTC_JOIN`, says `peer` is on your channel |
| 10 | `carved` | reliable | Cells a blast took out of a standing building, and the cells that fell |
| 11 | `profiles` | reliable | Names, outfit colours, teams and whether each player is a bot |
| 12 | `notice` | reliable | What a world's scenario tells everyone: a message, the objective, or the scenario won or lost ([GAME-MODES.md](GAME-MODES.md)). At [the front](GAME-MODES.md#what-is-called-out) also what is called out to the player's side alone: what it sets out to do (`NOTICE_ORDER`), and what the enemy is up to (`NOTICE_ALARM`) |
| 13 | `built` | reliable | Placed cubes added, removed and fallen |
| 14 | `cratered` | reliable | Craters dug, in order, and how the shell that dug each struck, or that a Titan's foot did |
| 15 | `dug` | reliable | To a joiner: each tile's ground as its difference from the tile file's heights |
| 16 | `armor` | reliable | A round met a vehicle's armour: to whoever fired it and to its crew, what the armour made of it, the parts it hurt and the seats whose occupant it killed ([VEHICLES.md](VEHICLES.md)) |
| 17 | `marks` | reliable | The marks rounds left on vehicles' armour since the last snapshot, in each vehicle's own frame, to the players within `INTEREST_RADIUS` of any (at most `MAX_HULL_MARKS`) |
| 18 | `backpack` | reliable | The circle the backpack is somewhere inside, and who carries it ([GAME-MODES.md](GAME-MODES.md)) |
| 19 | `gates` | reliable | Gates opened or shut, by building and opening; a gate never named is shut ([BUILDINGS.md](BUILDINGS.md)) |
| 20 | `jobs` | reliable | One player's delivery phone: the board and their own jobs |
| 21 | `delivered` | reliable | Someone handed in a job, and what it paid |
| 22 | `healed` | reliable | These tiles' ground is the world file's heights again |
| 23 | `regrown` | reliable | Felled trees sunk into the ground, and those grown back a stage and broken fences, walls and tombstones mended where no player could see it |
| 24 | `washed` | reliable | These vehicles came out of a car wash mended, so every client takes the marks off them |
| 25 | `ordered` | reliable | Someone bought a vehicle at a dealer |
| 26 | `sold` | reliable | Someone sold a vehicle at a dealer |
| 27 | `front` | reliable | A battle ([GAME-MODES.md](GAME-MODES.md#the-battle)): what the sides are called, each place from blue's base to red's with where its flagpole stands, its owner and how far it is taken, the seconds left, the kills, the outcome, the vehicles of the player's own side with where they are, and the same of the enemy's that side has in sight (`seen`). Of [a front](GAME-MODES.md#the-front) also which half each place is in (`home`) and what threatens it (`alarm`, `ALARM_*` bits), what the player's side has going, each with who it is for, where they are and the seconds until they set out (`orders`, `ORDER_*`), the attack about to set out in words (`next`), and [the air drop](GAME-MODES.md#the-air-drop) of the player's side: how far it has come (`drop`, `DROP_*`), where it comes down and the seconds until it has. To each player twice a second, and when a point changes hands or the battle ends |
| 28 | `promoted` | reliable | A player has risen to a rank ([GAME-MODES.md](GAME-MODES.md#ranks)), an index into `shared::ranks::RANKS`. To everyone |
| 29 | `toll` | reliable | What a battle has cost: for each kind an army has, soldiers among them, how many blue and red have lost and how many of them were the player's own doing, and the player's merit. To each player with `front` |
| 30 | `earned` | reliable | The player has earned so much merit in a battle, and what for in words, as "Junction taken" ([GAME-MODES.md](GAME-MODES.md#ranks)). To that player alone |

### The snapshot

- `baseline` is the `server_tick` of the snapshot this one is a change from, or 0 when every entity in range comes whole. Each `update` is one entity's components: see [Entities and components](#entities-and-components).
- `ack` is the newest input `seq` of the receiving player already applied. The client drops pending inputs up to it and replays the rest.
- `ride` is the vehicle the receiving player stands on top of, or 0. The server carries riders with the car, so the client predicts them in the car's frame. Only the receiver's own is sent; other riders' positions already move with the car.
- What only the receiving player is told (their health and hotbar, and the motion of the vehicle they drive) comes as owner components: `vitals`, `hotbar`, `drive` and `swing`.
- `shot` is `[shooter u32, weapon u8, x, y, z i32, yaw i16, dip u8]`: something cosmetic that happened since the previous snapshot, at the point where it ended (cm). A burst says the heading and steepness of the shell that made it, which the client throws the blast's earth and sparks along; anything else sends `SHOT_NO_YAW` and `SHOT_NO_DIP`. `weapon` is a `WEAPON_*` and says what to draw: a burst, a spark where a vehicle gun's round or a pellet landed, a flying bullet ending (its `shooter` is the bullet's id), a glance off armour, a turret shot off, a disc thrown or in the chains, a pane of glass broken. A vehicle gun's tracers are drawn from its turret's shot counter, so a round that hits nothing sends no event. A shot goes only to players within 300 m of where it ended, at most `MAX_SHOT_EVENTS` (24) per snapshot, and is shed first.
- `bullet` is `[id u32, shooter u32, item u8, x, y, z i32, vx, vy, vz i16, tick u32, reach u16]`, cm and cm/s: a hand gun's round that left the muzzle on `tick`. `reach` is how far along its line the first wall or soldier stood when it was fired, in decimetres, or 0 for nothing within range: clients draw it leaving the gun straight towards there before its end is told. Its flight is deterministic, so it is announced once (in two consecutive snapshots, in case one is lost; clients ignore an id they have seen) to every player within 300 m of its line, nearest first, at most `MAX_BULLET_SPAWNS` (32), and never listed again. A client works out `p + v·n·dt − (0, g·dt²·n(n+1)/2, 0)` with `g` a quarter of 20 m/s² for `n` ticks after `tick` (`client_core::rounds`). It ends with a `shot` whose `shooter` is its id, or when its gun's range is flown.
- Projectiles in flight are entities with `projectile` (a `PROJECTILE_*`), `place` and `velocity`. Clients interpolate them and aim a rocket along its velocity. One that is removed has burst, and its burst arrives as a `shot`. Hand-gun rounds are not entities: see `bullet`.
- Items lying on the ground are entities with `pickup` and `place`: the nearest 24 within 300 m. A player takes the nearest within 2 m with the use bit, which the server considers before boarding a vehicle.

### What the reliable messages mean

- **`destroyed`** names each thing by its tile and its place in that tile's list (`ObjId`: `(col, row, index)`; for a piece of a fence or wall, the line in the high 16 bits and the piece in the low), which both sides agree on and a re-import renumbers. `kind` is 0 a tree, 1 a building, 2 a piece, 3 a tombstone. Only the fact is replicated: the fall, rubble and dust are each client's, and the thing stops colliding on both sides at once. A joiner gets one message with everything destroyed so far (`force` 0), before the first snapshot.
- **`damaged`** stages are entered at 66%, 33% and 15% of a building's health. A rifle's chips send nothing until they cross into a worse stage. A joiner gets the stage of every hurt building.
- **`carved`** names cells of a building's grid of 72 cm cubes (`crates/shared/src/carve.rs`, which the browser runs too through WASM), a cell by `(y · dims.z + z) · dims.x + x` over the building's bounding box, so a cell number means the same piece of wall to both sides (`cell_numbers_match_the_fixture`, `carve.spec.ts`). `blasted` are the cells within the blast's reach, roughened so the edge is ragged; `fell` the ones left with no chain of cells to the ground. `live` false is a joiner's catch-up, which animates nothing.
- **`cratered`** is each crater's centre, radius and depth in whole centimetres. Both sides dig the same bowl with integer-rounded arithmetic (`Ground::dig` in `crates/shared/src/terrain.rs`, mirrored sample for sample by `digCrater` in `client/src/sim/terrain.ts` and pinned by a fixture), in the order listed, so only these numbers travel. A joiner gets `dug` first (each changed tile's ground as runs of differences from the file's heights), then the recent craters with their ages, only to mark the ground. `healed` tiles drop their `dug` ground and dig only craters told after it.
- **`built`** names a cube by its place on the buildings' lattice (`crates/shared/src/construct.rs`), not by a building's cell, since a build can go past any building. Both sides collide with the cubes as boxes merged by one deterministic pass, a 16³ chunk at a time.
- **`profiles`** can arrive after the first snapshots, so a client draws a soldier in a colour chosen by id until its profile comes. `team` 0 is people, all against all.
- **`rtc`** goes only between players on the same voice channel. The voice itself is peer to peer, the lower id sending the offer; ICE uses STUN, plus TURN from `VITE_ICE_SERVERS` if set.

## Same build, same world

A page plays only against a server that runs its protocol, its build and its world. Anything else predicts against other rules or other ground, is corrected by every snapshot and feels like heavy input lag.

- **`welcome` says what the server runs.** `world_hash` is FNV-1a over `world.msgpack`, which lists every tile's hash, so it vouches for every tile. `build` hashes the client build the server hands out (its `build.txt`, `served_build` in the server's `main.rs`), 0 in development. `rules` hashes the rules themselves (`sim::RULES`: the source of `shared` and `sim` and the physics libraries' versions), for the native client, which has no build of the page to compare ([QUEST.md](QUEST.md#client-core)); the browser does not read it.
- **Builds are named.** Every client build gets an id (`client/vite.config.ts`), in the page as `__BUILD_ID__` and beside the files as `dist/build.txt`.
- **An old page finds out as it opens.** A service worker hands out the build it kept until it is told to switch, so the first page after a deploy is the old one. The client asks for `build.txt` past every cache beside the manifest (`otherBuild` in `build.ts`), and one that is not its own takes it straight to the new build, with "Updating to the new version" on the loading screen. When it cannot tell, it goes on, and `welcome` decides.
- **The world is always asked for.** The server sends `world.msgpack` and everything else that is not named by its content with `Cache-Control: no-cache` (`cache_policy` in its `main.rs`), so a browser revalidates it, and the client fetches the manifest with `cache: 'no-cache'`, so the service worker cannot hand back an old one. Tiles are named by their hash and never stale; so are map tiles, models, sounds and music (`?h=`), which are sent as `immutable` ([PERFORMANCE.md](PERFORMANCE.md)).
- **A native client fetches the world from the server it joins.** The server lists the world's files, the models and the sounds at `/files.json` with their hashes (`crates/server/src/files.rs`), and the native client keeps a mirror, fetching `<path>?h=<hash>` for each it lacks ([QUEST.md](QUEST.md#fetching-the-world)). A development server serves them on its certificate hash's port (`:8699`).
- **A mismatch stops the page and reloads it** (`Game.outdated`, `updateNow` in `pwa.ts`): it says `bye`, drops the service worker's `world` cache, switches to a waiting build if there is one and reloads. A tab reloads once for each thing the server runs, so a page that still does not match stays stopped and asks for a hard reload rather than reloading round and round.

## Healing

The client watches its session (`ConnectionHealth` in `crates/client-core/src/health.rs`, the browser's through `sim-wasm`) and ends it when it has gone wrong, then rejoins with a fresh welcome, catch-up, replica, clock and inputs: what reloading the page did. It says `bye` first, so the server removes the old player at once. It checks once a second:

| Trouble | Means | Done |
|---|---|---|
| No `welcome` 10 s after connecting, or nothing from the server for 5 s | the session is dead | reconnect |
| Of the last 4 s of reconciles (at least 40), 60% put the soldier or the vehicle they drive right by more than 0.5 m (or 2 ticks of its travel, `BIG_TICKS`, when that is more), or 4 snap them back more than 3 m (or 6 ticks, `SNAP_TICKS`) | the page and the server no longer agree about where the player is | reseed the prediction; resync if it goes on |
| An input sent 3 s ago is still not acknowledged while snapshots arrive | the server is not getting the inputs | resync |
| Snapshots arrive but none can be rebuilt for 3 s (their baselines are not held) | the replica cannot catch up | resync |

- **Settling.** Nothing is judged for 3 s after a welcome, and a check that comes over 2 s late (a blocked main thread, a tab put away) is skipped once, so what was queued meanwhile is read first. A tab that sends nothing has nothing unacknowledged.
- **Corrections are judged by speed.** When an input reaches the server late, the server repeats the last one (`jitter.rs`), which puts it a tick ahead of the page, and the next reconcile puts the player right by a tick of their travel: centimetres on foot, but 1.2 m at an Ion's 70 m/s. A fixed 0.5 m took a fighter on Wi-Fi for out of step. The driver's own snap (`client_core::drive`) scales the same way, so a fast vehicle's correction eases away rather than jumping.
- **Reseed first.** Corrections first reseed the prediction: the driven vehicle is dropped from the client's sim and started afresh from the next snapshot, keeping the session. They are judged again only on a full 4 s window after that, and a resync follows if they go on.
- **Limits.** A resync waits 30 s after the last one. After 3 within 3 minutes rejoining is not helping: for unacknowledged inputs or unrebuilt snapshots the page reloads once (`updateNow('resync')`) and after that only warns. Corrections never reload the page, since a reload predicts no better.
- **What it tells.** The `bye` says why (`WHY_*`), and the server logs it. The page's console prints `connection: …` with the window's corrections, what was driven and how fast, and the RTT. The HUD says "Connection lost: reconnecting…" or "Out of step with the server: rejoining…" until the next welcome, and the network pill (`netStats`) shows the monitor's verdict as `link`.

## Entities and components

Everything a snapshot shows of the world is an entity: a soldier, a creature, a vehicle, a projectile or an item on the ground, in one id space. An entity is the components it has, and a client tells what a thing is from them, never from a family. Every component is defined once, in the `replicated!` list in `crates/shared/src/replicated.rs`, with its fields, their units and its doc comment; the browser's types (`components.generated.ts`) and its reader of an entity in the game's units (`client/src/entities/units.generated.ts`) are generated from it, and both clients decode with the Rust itself (`client_core`).

An `update` is `[id u32, set u32, (cleared u32), fields…]`:

- `set` is a bit mask of the components whose fields follow, in wire-id order, each component's fields one after another with no array of their own.
- Bit 52 of `set` (`CLEARED`) says a `cleared` mask follows: the components the entity no longer has, such as a repaired hull's `damage`. Bit 52 is the highest a JavaScript number holds exactly, so components can go up to bit 51.
- MessagePack writes a mask in as few bytes as its value needs, so the bits are given by how often a component changes: what moves in most snapshots (`place` to `flags`) is in bits 0–6, for a one-byte mask; what changes tick by tick while something is in use (`drive` to `struck`) in 7–15; the rest above.
- A *diff* component is sent as the change from the receiver's baseline when the baseline has it, and whole when it does not (a new entity, or one that just gained it). Differences are of the same integers, so applying them is exact on both sides.
- An *owner* component is sent only to the player who owns the entity: themself, and the vehicle they drive. What a player owns is sent to them wherever it is. A rider with no `place` is sent to whoever is sent their vehicle.

| Bit | Component | Sent | What it is |
|---|---|---|---|
| 0 | `place` | diff | Position, cm: a soldier's capsule centre, a vehicle's chassis centre (+X east, +Z south, +Y up) |
| 1 | `heading` | diff | Facing, mrad, 0 faces −Z |
| 2 | `look` | diff | How far a soldier on foot, or a rider whose crew show, looks up or down |
| 3 | `motion` | diff | A soldier's vertical speed and knockback slide: what a predicted soldier resumes from |
| 4 | `orientation` | diff | The orientation quaternion's x, y, z × 32767; the sender makes `w ≥ 0` and the receiver rebuilds it |
| 5 | `steer` | diff | A vehicle's steering, how hard the driver works the engine (so everyone hears it rev) and how its tyres slip (so everyone sees the smoke and marks) |
| 6 | `flags` | set | `FLAG_*` bits (grounded, dead, crouching, aiming, reloading, crowing or clawing; on a vehicle its lamps, siren and being a burnt-out wreck), the `STANCE_*` and the item held |
| 7 | `drive` | set, owner | The exact motion of the vehicle a player drives, for the driver's prediction ([below](#drive)) |
| 8 | `vitals` | set, owner | The player's own health, the progress of a reload or bandage, stamina, knockdown and ski state, breath, ghost time, and how wanted by the police they are |
| 9 | `velocity` | diff | A projectile's velocity, cm/s |
| 10 | `turret` | set | A gun on a mount: its yaw from the hull and pitch, the shots fired modulo 256 (a client sees a shot as a change in it), how far the last shell flew, heat and `TURRET_*` flags (stowed, jammed, empty) |
| 11 | `thrust` | set | Air, fuel, battery or a rotor's speed as `air`, and what is firing, flying or slowing it as `THRUST_*` bits; the driver's prediction resumes from it |
| 12 | `titan` | set | A Titan's fists and feet, its hands' state, where it is in its walk and its head's turn ([TITAN.md](TITAN.md)) |
| 13 | `hotbar` | set, owner | The player's five slots, `[item, count, ammo]`. An FPV drone with a `count` of 0 is on its way back, in `ammo` seconds |
| 14 | `arms` | set | A plane's forward guns, heat, bombs and blip switch, a hen's eggs, or the rockets a HIMARS has left |
| 15 | `struck` | set | The last hit a soldier or animal took this life (count, part, amount, bearing, point), so everyone sees it flinch; absent until the first hit |
| 16 | `health` | set | A vehicle's health; 0 is a burning wreck nobody can board |
| 17 | `kind` | set | Which model it is drawn as (`KIND_*`) |
| 18 | `projectile` | set | What is in flight (`PROJECTILE_*`) |
| 19 | `pickup` | set | What lies on the ground (`ITEM_*`) |
| 20 | `seated` | set | Sitting in seat `seat` of `vehicle` (0 drives), and how far through getting in or out by the seat's door. The client learns its own seat from it |
| 22 | `damage` | set | A vehicle's sides, wheels and parts, a tracked kind's road wheels that are off (`DAMAGE_WHEELS_OFF`), and whether it is burning; absent while unhurt |
| 23 | `limbs` | set | The limbs a dead body lies without; absent while whole, as everyone alive is |
| 24 | `carry` | set | `CARRY_*`: the backpack, skis, a headlamp, poling, a parcel |
| 25 | `pintle` | set | A machine gun on a turret's roof |
| 26 | `fell` | set | How a wild animal lying dead was killed |
| 27 | `sub` | set | A submarine's tubes, periscope and mast |
| 28 | `lifted` | set | On chair `chair` of ski lift `lift`; no chair is replicated |
| 29 | `held` | set | Held in a Titan's fist; their own client stops predicting their walk |
| 30 | `doors` | set | A vehicle's doors (left, right and back) open and gone; left out while all are shut and on |
| 31 | `reach` | set | An ape's hands, which others draw its arms to and its own prediction resumes from |
| 32 | `gripped` | set | A soldier in an ape's hands; their own client does not predict their walk |
| 33 | `side` | set | The army a vehicle belongs to in a battle, whose emblem it wears; absent on any other |
| 34 | `bend` | diff | How the rear car of a vehicle built of two (the Bv 206) is turned against its front one, packed as `orientation` is ([VEHICLES.md](VEHICLES.md#built-of-two)) |
| 35 | `swing` | set, owner | How fast that rear car turns about the world's axes, mrad/s, for the driver's prediction |
| 36 | `canopy` | set | How far the parachutes a vehicle comes down under have filled; absent on any other ([VEHICLES.md](VEHICLES.md#dropped-by-parachute)) |

What each carries:

| Thing | Components |
|---|---|
| Soldier | `kind`, `place`, `heading`, `look`, `motion`, `flags`; `vitals` and `hotbar` for themself; `seated` too for a drone's pilot, who kneels where they stood; `limbs`, `struck`, `carry`, `lifted`, `held`, `gripped` or `reach` while they apply |
| Creature (rooster, deer and the rest) | `kind`, `place`, `heading`, `flags`; `struck` once hit; `fell` while a dead wild animal lies |
| Rider | `kind`, `seated` and no `place`, drawn at the kind's seat head point; where the crew show, also `heading`, `look` and `flags`; `vitals`, `hotbar` and `struck` as on foot |
| Vehicle | `kind`, `place`, `orientation`, `steer`, `health`, and whichever of `turret`, `pintle`, `thrust`, `arms`, `damage`, `doors`, `sub`, `titan`, `side`, `bend`, `canopy`, `flags` it has; `drive` for its driver, and `swing` with a `bend` |
| Projectile | `projectile`, `place`, `velocity` |
| Item on the ground | `pickup`, `place` |

Seats travel in the snapshot as each rider's `seated`, not as reliable events, so the client's view of its seat can never disagree with the snapshots it draws. Boarding and leaving use the use bit.

### drive

`drive` is `[vx, vy, vz, wx, wy, wz, steer, spin]` i16: the chassis's linear velocity (cm/s) and angular velocity (mrad/s, saturating) on the world's axes, the front wheels' angle (mrad; finer than `steer`'s fraction, which is too coarse to resume from), and the yaw rate a tank has ramped to. With `place` and `orientation` it is everything the client's vehicle needs to carry on from the server's state as of `ack`.

## Delta snapshots and interest

A snapshot is built per player from what is within `INTEREST_RADIUS` (300 m on the ground plane) of their soldier, then reduced to the change from a baseline (`crates/server/src/replication.rs`, from the scene `game/replicate.rs` reads out of the ECS). [design.md §5.8](design.md#58-interest-management-and-delta-snapshots) says why; this is the format.

- `[update, …]`: an entity not in the baseline comes whole; one that was and changed sends only the components that changed, and clears those it lost. Nothing at all for one that did not change.
- `[removed, …]`: ids that were in the baseline and are no longer listed: out of range, left, taken or gone. Out of range is not a `leave`: the server stops listing the thing, and the client drops it.

The client's scene after a snapshot is:

1. Start from the scene it rebuilt for snapshot `baseline` (empty if `baseline` is 0).
2. Remove every id in `removed`.
3. Apply each update: clear what `cleared` names, then set each component sent, adding a *diff* one to the baseline's value when the baseline has it. An update for an id the scene does not hold adds that entity.

Anything not mentioned is unchanged. A client that does not hold `baseline` drops the snapshot, though it still takes the snapshot's bullets, since a round is flown from its spawn alone. Clients keep the last 64 rebuilt scenes (`BASELINE_WINDOW_CLIENT`) and acknowledge the newest as every input's `baseline`; the server uses only baselines among the last 32 snapshots it sent that player (`BASELINE_WINDOW`), so one it offers is one the client still has. The server stores the scene the client will hold, with the same integer arithmetic, so both sides agree without an echo.

**Both clients rebuild with `client_core::replica`.** The browser hands each snapshot datagram to its WASM as the bytes that came (`OthersView.receive`, over `crates/sim-wasm/src/others.rs`), where it is decoded, rebuilt and kept for drawing between snapshots (`client_core::entities`), its bullets taken by the rounds in flight held there (`client_core::rounds`, which keeps the ids it has been told and claims the shots that end its rounds). What the game reads of it at once (the tick, `ack`, `ride`, the shots left unclaimed and the new bullets, the player's own entity, every vehicle's pose and whether it has a driver) comes back as numbers. The Quest decodes the datagram in Rust, has the same `Rounds` hear it and hands it to the same `Entities` (`Entities::take`).

**The server diffs against the newest baseline the client acknowledged,** not against the snapshot it sent last. Loss then costs nothing but a larger next update, and nothing is retransmitted. A baseline the server no longer holds (an acknowledgement over about a second old, or one never sent) gets a whole snapshot with `baseline` 0.

**Interest has hysteresis.** A thing enters at 300 m and stays until 340 m (`INTEREST_HYSTERESIS`), so something on the edge does not flicker. Items on the ground do not: only the nearest 24 within 300 m are listed. Scores, kills and `leave` go to everyone.

**The packet limit is kept by shedding:** effects (`shot`) first, then updates of projectiles, then of items on the ground, then bullets, then the farthest updates of everything else. Whatever was shed arrives in a later snapshot, nearest first. `removed` is never shed. A crowd in view degrades to "the nearest N are up to date", never to a dropped packet.

## Rates and limits

| | Value |
|---|---|
| Simulation tick | 60 Hz (`TICK_RATE`) |
| Snapshot rate | 30 Hz (every `SNAPSHOT_EVERY` = 2 ticks) |
| Input datagrams | 60 Hz, about 35 bytes each, so about 2 KB/s up; taken at 75 a second, up to 30 at once |
| Snapshot size | about 25 bytes of header, plus about 19 per new soldier or 7 per moving one, 25 to 40 per new vehicle or 10 to 15 per changing one, and 20 more for the driver. 30 players running in view is about 230 bytes, about 7 KB/s down. Standing still costs nothing |
| Max datagram | `MAX_PACKET`, 1100 bytes, which fits QUIC's smallest path (1200-byte packets, before path MTU discovery) with its overhead; bigger ones are dropped unread |
| Room size | 64 players |
| Interest radius | 300 m, left at 340 m |
| Idle timeout | 10 s without any datagram |

## Versioning

Bump `PROTOCOL_VERSION` in `consts.rs` on any incompatible change: the struct field order is the wire format. The server drops inputs with another version. The client refuses a `welcome` with another version, build or world, and reloads ([Same build, same world](#same-build-same-world)). `WORLD_VERSION` versions the world file separately.

## Debugging with a bad network

The server can simulate network conditions for every session, in both directions:

```sh
RAGNAROK_SIM_LATENCY_MS=60 RAGNAROK_SIM_JITTER_MS=30 RAGNAROK_SIM_LOSS=0.05 cargo run -p server
```

Each value applies one way, so the RTT grows by about twice the latency. Jitter is uniform in `[0, jitter)` and reorders datagrams. Reliable streams are not delayed.

When a session ends, the server logs what it saw, which tells a bad connection from a bad client:

```
client rejoining id=105 why="corrected all the time"
session ended id=105 reason="client rejoining" seconds=48 datagrams_in=2991 datagrams_out=1469 too_large=0 inputs_shed=0 reliable=4
player left id=105 frames_dropped=0 underruns=1 snapshots_skipped=0 vehicle_kind=Some(59) vehicle_speed=Some(68.0) players=0
```

- `client rejoining` is logged when a page heals its session, with `why` it did ([Healing](#healing)).
- `reason` is `client left` or `client rejoining` (a `bye`), `idle`, `closed`, `reliable stream stalled`, `reliable backlog full` and so on.
- `too_large` are datagrams QUIC refused as bigger than the path carries as it knows it then; they are dropped like lost ones and the session goes on. It should never happen while snapshots keep under `MAX_PACKET`.
- `inputs_shed` are input datagrams over the token bucket, `frames_dropped` input frames thrown away because the jitter buffer overflowed, `underruns` ticks with no fresh input to apply (the server repeated the last one, which the client then has corrected), and `snapshots_skipped` snapshots not sent because the session was not draining its outbox.
- `vehicle_kind` and `vehicle_speed` (m/s) are what the player was driving when they left, if anything.

While anyone is playing, the server also says every ten seconds what its ticks took, in milliseconds, as a warning when any of the 600 ran past the 16.7 ms a tick has (`over`), which makes the next one late:

```
tick load players=50 mean_ms=4.21 p99_ms=7.29 worst_ms=52.16 over=1
```

Sessions that all end at once with `reason="removed from the game"`, beside a `world reset` line, are a reset of the world (`scripts/reset-world.sh`, [SERVER-PERFORMANCE.md](SERVER-PERFORMANCE.md)): their clients join again.

Reading them together:

- **Many `underruns` with a fast `vehicle_speed`, and `why="corrected all the time"`:** a jittery connection. Each underrun puts a fast vehicle a tick of its travel off, more than a metre at 70 m/s. The watchdog allows for that by speed; if rejoins like this still happen, the allowance (`BIG_TICKS`, `SNAP_TICKS` in `crates/client-core/src/health.rs`) is too tight, or the jitter buffer's `TARGET` is too shallow for that connection.
- **Corrections or snaps with few `underruns`:** the page predicts something other than what the server simulates (a sim difference, a tile or building the page lacks). Reproduce it with the replay parity tests in `crates/sim/src/vehicle/tests.rs` (`*_replayed_from_what_the_wire_carries_*`).
- **`why="inputs not acknowledged"`, or many `inputs_shed` or `frames_dropped`:** inputs are not getting through, or come in bursts.
- **Trouble for everyone at once, with `tick load` warnings:** the server is not keeping up, not the network. The load test ([SERVER-PERFORMANCE.md](SERVER-PERFORMANCE.md)) reproduces a full room without the players.
- **`why="snapshots not rebuilt"`, or many `snapshots_skipped`:** the replica cannot keep up with what is sent.
