# Networking

This is the wire protocol between the browser client and the game server. Rust is the source of truth (`crates/shared/src/protocol.rs`, `consts.rs`, `quant.rs`). Every message is one entry of the `messages!` list in `protocol.rs`. The client's types and decoders (`client/src/net/messages.generated.ts`) and the bytes of one of every message (`client/src/__tests__/messages.fixture.json`) are generated from it by `UPDATE_PARITY=1 cargo test -p shared`, and the components' (`components.generated.ts`) from `replicated.rs`. `client/src/net/codec.ts` holds only the framing. A snapshot is the one message the browser's codec does not decode: it recognises it by its tag and hands the bytes to its WASM (`client_core::entities`, [Delta snapshots](#delta-snapshots-and-interest)).

[design.md §5](design.md#5-netcode) explains how the pieces fit together: prediction, the jitter buffer and interpolation.

## Session

1. **Connect:** the client opens WebTransport to `/transport`, with the player's settings from `/settings.html` as query parameters: `?name=Åsa&color=3&spawn=x,z&spawn=x,z&loadout=2,5,0,8,11`. All are optional. `ape=1`, which a headset's client sends, makes the player an ape for good ([APE.md](APE.md#being-one)). `name` is cut to 16 characters with control and direction-changing characters removed, and an empty one becomes `Player <id>`. `color` indexes the 12 outfit colours (`PLAYER_COLORS` in `client/src/profile.ts`). Each `spawn` is a point in centimetres in the world's local frame; the server keeps up to 5, drops any outside the world, in water or within 1 m of a building, and uses the rest in turn, one per spawn. `loadout` is the item id in each of the 5 hotbar slots, 0 for an empty one; anything but all five, a golden egg or an item twice is dropped whole, which leaves the standard loadout. Unknown parameters are ignored, so later settings (a class) can be added the same way. `account` is the session token of a player signed in with Google ([ACCOUNTS.md](ACCOUNTS.md)); one the server did not sign, or that has expired, is ignored and the player plays unsigned.
   - Development: `https://127.0.0.1:8698/transport`. The browser pins the self-signed certificate through `serverCertificateHashes`. The client fetches the hash from `/local-certificate-hash`, which Vite proxies to the server's `:8699/certificate-hash`.
   - Production: `https://<host>/transport` with an ACME certificate. UDP 443 carries HTTP/3.
2. **Origin check:** the server rejects any other origin. In production only `https://$RAGNAROK_DOMAIN` is allowed, and in development only `http://localhost:5173` and `http://127.0.0.1:5173`. A session with no `Origin` at all is let in: only a browser sends one, and the check is there to keep other sites' pages out, so a native client ([QUEST.md](QUEST.md)) joins without one. The development server's ports can be moved with `RAGNAROK_PORT` (WebTransport; the certificate hash is on the next port up), as the native client's test does.
3. **Admission:** at 64 players the room is full and the session is refused.
4. **Welcome:** the server sends `welcome` first on its reliable stream (below). The client ignores snapshots until it has one. A page whose protocol, build or world differs from the server's does not play: see [Same build, same world](#same-build-same-world).
5. **Play:** the client sends `input` datagrams every tick and a `ping` every second. The server sends a `snapshot` datagram every 2 ticks, holding what changed near that player since the snapshot they last acknowledged (below).
6. **End:** the session ends on a `bye`, close, error, or after 10 s without any datagram. The server then removes the player, sends `leave` to everyone else, and logs one `session ended` line with the reason and what the session carried (below, [Debugging](#debugging-with-a-bad-network)). The client also ends a session that has gone dead or out of step and rejoins: see [Healing](#healing).

## Messages

All messages are MessagePack arrays whose first element is a tag. The client→server and server→client tag spaces are separate.

### Client → server (datagrams)

| Tag | Name | Shape | Notes |
|---|---|---|---|
| 0 | `input` | `[0, version, baseline u32, [frame, …]]` | 1–4 frames, oldest first. Taken at 75 a second on average and up to 30 at once (a token bucket), so the several a slow frame sends together, or a queue a hiccup delivers at once, all count; past that they are shed. `baseline` is the `server_tick` of the newest snapshot the client has rebuilt, or 0 for none |
| 1 | `ping` | `[1, nonce u32]` | Echoed as `pong`. Throttled to one per 100 ms. |
| 2 | `rtc` | `[2, peer u32, kind u8, json string]` | Voice signaling for player `peer`. **Not a datagram**: sent on one unidirectional stream the client opens, each message behind a 4-byte big-endian length (as below). `kind` 0 offer, 1 answer, 2 ICE candidate (3, `RTC_JOIN`, only ever comes from the server); `json` is the session description or candidate. Server drops more than 64 a second, payloads over 8 KiB and frames over 8 KiB + 64 |
| 3 | `hands` | `[3, lx, ly, lz, rx, ry, rz i16, flags u8]` | Where a Titan's pilot wants its left and right fists, centimetres in its hull frame (+X right, +Y up, −Z ahead), sent every tick while piloting one; the newest wins, and a pilot who sends none for half a second lets the arms hang. `flags`: 1 and 2 close the left and the right hand, 4 and 8 say that hand is being moved at all. Throttled to one per 8 ms, and ignored from anyone who is not a Titan's pilot (protocol 77, [VEHICLES-XIV.md](VEHICLES-XIV.md)) |
| 4 | `bye` | `[4, reason u8, why u8]` | The page is closing its session: `BYE_LEAVING` (0, the tab is closing or reloading) or `BYE_REJOINING` (1, it rejoins to heal the session, [Healing](#healing)). `why` is what a rejoining page found wrong (`WHY_*`: silent, corrected, snapped, unacked, unrebuilt; protocol 114), which the server logs. Sent 3 times, as a datagram can be lost. The server cannot see a WebTransport session close while the QUIC connection under it stays open, so without it the player would stand on in the world until the idle timeout (protocol 91) |
| 5 | `phone` | `[5, action u8, job u32]` | A tap on the delivery phone ([DELIVERY.md](DELIVERY.md)): `PHONE_ACCEPT` (0) takes job `job` off the board, `PHONE_CANCEL` (1) gives back one not yet fetched; `PHONE_ORDER` (2) buys a vehicle of kind `job` at the dealer the player stands by ([DEALERS.md](DEALERS.md), protocol 103). Sent down the signaling stream, framed like `rtc`, so it is never lost (protocol 92) |
| 6 | `aim` | `[6, x, y, z i16, yaw i16, pitch i16, speed u16]` | Where a player on foot holds their gun in their own hands, as the Quest client does ([QUEST.md](QUEST.md#the-hands-and-the-gun)): its muzzle from the middle of their capsule, centimetres along the world's axes, and the way its barrel points, tenths of a milliradian (`yaw` 0 faces −Z, + `pitch` up; whole milliradians until protocol 122, which a scope showed as 20 cm at 400 m). Sent every tick while a gun is in hand; the newest wins, and one who sends none for half a second aims by their look again. A shot then leaves that muzzle along that barrel and is not scattered: not from the hip, under held fire or in one arm, since the hands that hold it are the player's own (protocol 122, [QUEST-SCOPES.md](QUEST-SCOPES.md)); a shotgun's pellets still spread round that line. The muzzle is taken as no further than 2 m from the eye, and as the eye itself when something solid stands between the two. Throttled to one per 8 ms, and it changes nothing in a seat. With a grenade in hand it is the hand: where it is, the way it moves, and `speed` how fast, cm/s (0 with a gun); a grenade thrown then leaves the hand that way at that speed, at most 20 m/s, and a flare leaves a held barrel along it (protocol 121). The browser sends none (protocol 116) |

`frame` is `[seq u32, strafe i8, forward i8, yaw i16, buttons u32, pitch i16, view u16, slot u8, collective u8, hands]`:

| Field | Unit | Range |
|---|---|---|
| `seq` | per-connection counter, one per client tick | starts at 1 |
| `strafe` | axis, + is right | −127..127 |
| `forward` | axis, + is forward | −127..127 |
| `yaw` | milliradians, 0 faces −Z | [−3142, 3141] |
| `buttons` | bits: 1 jump, 2 run, 4 use, 8 fire, 16 alt (aim held: the scope, a tighter spread, and on foot the gun up at the eye, [GUN-HANDLING.md](GUN-HANDLING.md)), 32 crouch, 64 slide, 128 reload, and on through `BUTTON_SKIS` (bit 15). Bit 16 (65536, `BUTTON_FIRST_PERSON`) is held while the player looks in first person: shots and bricks then leave the eye along the look, and a gunner's gun is laid from its sight's eye, or from their own head in a glass nose (the helicopter's, [HELICOPTER.md](HELICOPTER.md), protocol 112) ([FIRST-PERSON.md](FIRST-PERSON.md), protocol 108, which widened `buttons` from 16 bits). Bit 17 (`BUTTON_SMOKE`) throws a tank's smoke ([SMOKE.md](SMOKE.md), protocol 110). Bit 18 (`BUTTON_SIREN`) switches the siren of a vehicle that has one, from its wheel ([VEHICLES-XXXII.md](VEHICLES-XXXII.md)). Bit 19 is no longer used: who is an ape is said as they join (`ape=1`, protocol 119, [APE.md](APE.md#being-one)). Bits 20 and 21 (`BUTTON_GRAB_LEFT`, `BUTTON_GRAB_RIGHT`), held, have an ape's left and right hand grip what it is on | |
| `pitch` | milliradians, + looks up. Aims a tank gunner's barrel and a held gun or grenade. A field mortar's gunner holding alt sends the tube's elevation here instead (VEHICLES-V.md) | about [−1200, 600]; a mortar's elevation about [785, 1470] |
| `view` | the server tick the picture on screen showed, modulo 65536. The server rewinds other players to it to resolve a gunshot, by at most 15 ticks and never forwards | |
| `slot` | the hotbar slot the player has in hand. Fire, reload and use-item act on it | 0..4 |
| `collective` | a helicopter pilot's collective lever, which the client moves while jump or run is held and leaves where it is let go (protocol 90, [HELICOPTER.md](HELICOPTER.md)). 0 in any other seat | 0 (down)..255 (full up) |
| `hands` | an ape's two hands, left then right, `[lx, ly, lz, rx, ry, rz]` i16: each from the middle of its capsule along the world's axes, which are what move it (protocol 118, [APE.md](APE.md#the-movement)). `nil` from everyone who is not one, the browser always | millimetres, brought in to 1.4 m |

While driving, `forward` is the throttle (negative brakes, then reverses), `strafe` is the steering, `buttons` bit 1 (jump) is the handbrake, and `yaw` is ignored. A Roadster's driver boosts with run (bit 2), hops with jump (held in the air, it hovers) and pulls the handbrake with crouch (bit 32). A helicopter's pilot (seat 0) works the cyclic with `forward` (nose down and up) and `strafe` (bank), the pedals with `yaw` (the nose turns to it) and the lift with `collective`; jump and run only move the lever on the client. A passenger's axes are ignored. A tank's driver steers with `strafe`, which turns the tank on the spot, and its gunner (seat 1) aims with `yaw` and `pitch` and shoots with the fire bit. The gunner's `yaw` is a world heading: the turret turns to it at a limited rate, whatever the hull does.

Each datagram repeats the newest 4 frames, so a single lost datagram loses nothing. The server ignores frames it has already seen.

### Server → client

**Reliable stream.** The server opens one unidirectional stream per session, when it has its first reliable message (`welcome`), and writes every reliable message to it, in order. Each message is a 4-byte big-endian length and then that many bytes of MessagePack. Messages therefore arrive in the order they were sent: a `kill` never overtakes the `leave` of its victim, and the joiner's `profiles`, `scores`, `destroyed`, `damaged`, `carved`, `dug`, `cratered` and `built` catch-up come right behind the `welcome`. The client refuses a length over 4 MiB and drops the session on a malformed stream. The server writes the stream from a task of its own, fed by a queue of up to 1024 messages, so a client slow to read it (a big catch-up on a busy first load) never holds up its datagrams: inputs are still read and snapshots still sent. The server drops a session whose stream accepts nothing for 5 s, whose reliable queue is full, or whose outgoing queue (64 messages, shared with snapshots) is full when a reliable message is due, rather than let it miss one: it reconnects and gets the catch-up.


| Tag | Name | Channel | Shape |
|---|---|---|---|
| 0 | `welcome` | reliable stream | `[0, version, entity_id u32, tick_rate u8, snapshot_every u8, world_hash u32, build u32, rules u32]` |
| 1 | `snapshot` | datagram | `[1, server_tick u32, baseline u32, ack u32, ride u32, [update, …], [removed u32, …], [shot, …], [bullet, …]]` |
| 2 | `pong` | datagram | `[2, nonce u32]` |
| 3 | `leave` | reliable stream | `[3, entity_id u32]` |
| 4 | `kill` | reliable stream | `[4, killer u32, victim u32, weapon u8, killer_kills u16, victim_deaths u16, style u8, yaw i16 mrad, power u8 (0.2 m/s)]`; `style` is `DEATH_*` (body, head, blast, roadkill, overkill) and `yaw`/`power` are the way and how hard the body is thrown, so every client stages the death alike |
| 5 | `scores` | reliable stream | `[5, [[id u32, kills u16, deaths u16, held u16, cash u32], …]]`; `held` is the seconds carrying the backpack ([BACKPACK.md](BACKPACK.md)), `cash` what they have to spend: `STARTING_CASH` (1000) on joining, plus what they have earned delivering ([DELIVERY.md](DELIVERY.md)), less what they have bought ([DEALERS.md](DEALERS.md)). Sent whole, to a joiner and to everyone when a player joins, so all see the joiner's starting cash |
| 6 | `destroyed` | reliable stream | `[6, [[kind u8, col u16, row u16, index u32, yaw i16, force u8, stage u8], …]]`: `stage` is how far it has grown back (`GROWN_*`, protocol 99, [REGROWTH.md](REGROWTH.md)), `GROWN_LOG` (0) when it has just gone |
| 7 | `damaged` | reliable stream | `[7, [[col u16, row u16, index u32, stage u8, mark [x i32, y i32, z i32] or nil], …]]` |
| 8 | `hit` | reliable stream | `[8, role u8, kind u8, amount u8, weapon u8, bearing i16 or nil, x i32, y i32, z i32, target u32]` |
| 9 | `rtc` | reliable stream | `[9, peer u32, kind u8, json string]` |
| 10 | `carved` | reliable stream | `[10, live bool, [[col u16, row u16, index u32, [x i32, y i32, z i32], [blasted u32, …], [fell u32, …]], …]]` |
| 11 | `profiles` | reliable stream | `[11, [[id u32, name string, color u8, team u8, bot bool], …]]` |
| 12 | `notice` | reliable stream | `[12, kind u8, text string]` |
| 13 | `built` | reliable stream | `[13, live bool, [[x i32, y i32, z i32, color u8, material u8], …], [[x i32, y i32, z i32], …], [[x i32, y i32, z i32], …]]`: placed, removed, fell |
| 14 | `cratered` | reliable stream | `[14, live bool, [[x i32, z i32, radius i32, depth i32, yaw i16 (mrad), dip u8 (÷255), contact u8 (÷255), solid bool, age u16], …]]` |
| 15 | `dug` | reliable stream | `[15, [[col u16, row u16, [skip, count, value…, …] i32s], …]]` |
| 16 | `armor` | reliable stream | `[16, role u8, vehicle u32, result u8, hurt u8, gone u8, killed u8, x i32, y i32, z i32]`: a round met `vehicle`'s armour. Sent to whoever fired it (`role` 0, dealt) and to its crew (1, taken): what the armour made of it (`ARMOR_*`: ricochet, blocked, pierced, through a slit), the parts it hurt and the ones it finished off (bits by `armor::Part::slot`), and the seats whose occupant it killed (bits by seat); `(x, y, z)` cm is where it struck, for the callout ([ARMOR.md](ARMOR.md)) |
| 17 | `marks` | reliable stream | `[17, tick u32, [[vehicle u32, style u8, x i16, y i16, z i16, dx i8, dy i8, dz i8], …]]`: the marks rounds left on vehicles' armour since the last snapshot, as of `tick`, sent with each snapshot to the players within `INTEREST_RADIUS` of any (at most `MAX_HULL_MARKS`). `style` is `MARK_*` (glance, scuff, hole, pierced, with `MARK_VITAL` and `MARK_HEAVY` bits); the point is cm in the vehicle's own frame and `d*` the way the round was going in it, a unit vector × 127, so the client puts the mark on the vehicle wherever it has got to |
| 18 | `backpack` | reliable stream | `[18, x i32, z i32, radius u16, carrier u32, held u16]`, cm: in a world with the backpack ([BACKPACK.md](BACKPACK.md)), the circle it is somewhere inside, who carries it (0 when nobody) and their seconds with it. Sent to everyone when the circle moves or the backpack changes hands, once a second besides, and to a joiner |
| 19 | `gates` | reliable stream | `[19, live bool, [[col u16, row u16, index u32, door u16, open bool], …]]`: gates opened or shut ([BUILDING-STYLES.md](BUILDING-STYLES.md)). `(col, row, index)` is the building's `ObjId` and `door` the gate's number among the building's openings (`windows::openings_of`). Sent to everyone when a gate changes (`live` true, so it moves), and to a joiner with every gate that stands open (`live` false). A gate never named is shut |
| 20 | `jobs` | reliable stream | `[20, [[id u32, shop_x i32, shop_z i32, house_x i32, house_z i32, pay u32, par u16], …], [[id u32, stage u8, x i32, z i32, pay u32, left i16], …]]`, cm and seconds: in a world with deliveries ([DELIVERY.md](DELIVERY.md)), one player's phone. First the board, then their own jobs: `stage` is `JOB_FETCH`, `JOB_CARRY` or `JOB_LOST`, `(x, z)` where to go, `pay` what handing it in pays now and `left` the par time left (negative once over). Sent to everyone when the board changes, to a player when their own jobs change, once a second while they have one, and to a joiner |
| 21 | `delivered` | reliable stream | `[21, by u32, courier u32, job u32, pay u32, cash u32]`: `by` handed in `courier`'s job (someone else's when they took it from them) for `pay`, which makes `cash` in all. Sent to everyone, before the phones that change with it |
| 22 | `healed` | reliable stream | `[22, [[col u16, row u16], …]]`: these tiles' ground has healed back to the world file's heights (protocol 98, CRATERS.md "Healing"). Sent to everyone |
| 23 | `regrown` | reliable stream | `[23, [[kind u8, col u16, row u16, index u32, stage u8], …]]`: felled trees grown back a stage and broken pieces of fences and walls mended (`GROWN_*`; `GROWN_WHOLE`, 3, as they were), where no player could see it (protocol 99, [REGROWTH.md](REGROWTH.md)). Sent to everyone |
| 24 | `washed` | reliable stream | `[24, [vehicle u32, …]]`: these vehicles came out of a fuel station's wash this tick, mended, so every client takes the dents, holes, scorch and blood off them (protocol 102, [FUEL.md](FUEL.md) "The car wash") |
| 25 | `ordered` | reliable stream | `[25, by u32, kind u8, vehicle u32, cash u32, dealer u16]`: `by` bought vehicle `vehicle` of kind `kind` at dealer `dealer` (its index in the manifest's `dealers`), which left them `cash`. Sent to everyone, so the scoreboard's cash follows and that carport's door rolls up (protocol 103, [DEALERS.md](DEALERS.md)) |
| 26 | `sold` | reliable stream | `[26, by u32, kind u8, vehicle u32, pay u32, cash u32, dealer u16]`: `by` drove vehicle `vehicle` of kind `kind` in through the door of dealer `dealer` and sold it for `pay`, which makes `cash` in all. Sent to everyone, so the scoreboard's cash follows and that carport's door rolls up (protocol 104, [DEALERS.md](DEALERS.md) "Selling") |

- `baseline` is the `server_tick` of the snapshot this one is a change from, or 0 when it is not. Then every entity in range comes whole. Each `update` is one entity's components: see [Entities and components](#entities-and-components) and [Delta snapshots](#delta-snapshots-and-interest).
- `ack` is the newest input `seq` of the receiving player already applied to this state. The client drops pending inputs up to `ack` and replays the rest.
- `ride` is the id of the vehicle the receiving player stands on top of, or 0. The server carries riders with the car, so the client predicts them in the car's frame. Only the receiver's own value is sent: other riders are plain entities whose positions already move with the car.
- What only the receiving player is told (their health and hotbar, and the motion of the vehicle they drive) comes as their own entities' owner components: `vitals`, `hotbar` and `drive` below.
- `shot` is `[shooter u32, weapon u8, x i32, y i32, z i32, yaw i16 (mrad), dip u8 (÷255)]`: something since the previous snapshot, and where it ended (cm). A projectile's burst also says the way its shell was flying, as its crater does (`cratered` below): `yaw` its heading over the ground and `dip` how steeply it came in, which the client throws the blast's earth and sparks along. Everything else has no heading: `yaw` 0 and `dip` 255 (`SHOT_NO_YAW`, `SHOT_NO_DIP`). Weapons 38 and 39 are disc golf's and have a heading too ([DISC-GOLF.md](DISC-GOLF.md), protocol 106): 38 is `shooter` throwing a disc, where it left the hand and the way it went; 39 is a disc meeting a basket's chains, at their middle, the way it flew. It is only sent to a player within 300 m of where it ended. Weapon 13 (shotgun) is a muzzle blast with the sound, and each further pellet is 14, a spark where it landed; 15 is a flying bullet ending (its `shooter` is the bullet's id, see `bullet`). 16 is a shot glancing off a vehicle's armor (its `shooter` is the vehicle's id): sparks and a ping, no blast. 17 is a tank's turret being shot off (`shooter` is the tank): the turret flies away as debris. Weapons 0 (AK5) and 4 (revolver) are not sent as shots any more: their rounds are bullets. 1 (a tank shell), 6 (a helicopter autocannon round), 2 a rocket, 5 a grenade, 11 a plane's bomb, 20 a hen's egg, 19 an FPV drone's charge and 3 a vehicle wreck going up are a burst at the point. A drone shot down pops as a 6. 10 is a plane's machine-gun round that hit something, a spark at the point: every round's tracer is drawn by the clients from the gun's shot counter, so a round that hits nothing sends no event at all. 40 is an Ion's blaster bolt that struck something (`shooter` is the Ion), a green spark, its bolts drawn the same way ([VEHICLES-XXXIII.md](VEHICLES-XXXIII.md), protocol 113). It is cosmetic, so it rides the lossy datagram and is capped at `MAX_SHOT_EVENTS` (24) per snapshot, and dropped first if a snapshot would not fit.
- Projectiles in flight are entities like any other, with `projectile` (its `PROJECTILE_*`: a rocket (0), grenade (1), tank shell (2), autocannon round (3), plane's bomb (5), mortar bomb (6), hen's egg (7), flare (8), tank HE shell (9), round shot (10), golf ball (11), autocannon AP round (12), a Titan's rotary cannon's heavy round (13), a mortar carrier's bomb (14) or a disc golf driver (15) or putter (16), which lies where it lands with a velocity of zero ([DISC-GOLF.md](DISC-GOLF.md), protocol 106), or a tank's smoke canister (17), which lies where it lands and smokes until it is removed, with no burst ([SMOKE.md](SMOKE.md), protocol 110), or an Anvil's torpedo (18), which bursts as `WEAPON_TORPEDO` (41) ([VEHICLES-XXXIV.md](VEHICLES-XXXIV.md#torpedoes), protocol 117)), `place` and `velocity`. Clients interpolate them and aim a rocket along its velocity. One that is removed has burst, and its burst arrives as a `shot` event. Gun bullets (kind 4) are not listed: see `bullet`.
- `bullet` is `[id u32, shooter u32, item u8, x i32, y i32, z i32, vx i16, vy i16, vz i16, tick u32]`, cm and cm/s: a gun round that left the muzzle on server tick `tick`, sent once (in two consecutive snapshots, so a lost datagram does not lose it, and clients ignore an id they have seen) to every player within 300 m of its line out to its gun's range, nearest first, at most 32. It is not listed again: it moves `v*dt` a tick and then `v.y` loses `20 * 0.25 * dt`, so a client works out `p + v*n*dt - (0, 20*0.25*dt^2*n(n+1)/2, 0)` for `n` ticks after `tick`. It ends with a `shot` of weapon 15 and `id` in `shooter`, or when its gun's range is flown. Bullets are shed after pickups when a snapshot would not fit.
- Items lying on the ground are entities with `pickup` (the `ITEM_*`) and `place`: within 300 m, the nearest 24 only. One that is removed has been taken, or the player walked away from it. A player takes the nearest within 2 m by sending the use bit; the server hands it over before it considers boarding a vehicle.
- `kill` goes to everyone when a player dies. `killer` is 0 when the world did it (a fall). The totals are the new ones, so clients keep no tally of their own. `scores` is sent once to a player who has just joined.
- `profiles` names players and gives their outfit colour, their team and whether they are a bot. `team` is 0 for people, who are all against all; players on the same other team are one side. A player who has just joined gets everyone's, right after `welcome`; everyone else gets the joiner's, and a bot's when it is added. Snapshots can arrive before it, so a client draws a soldier in a colour chosen by id until its profile arrives.
- `notice` is what a world's scenario tells everyone (see BOTS.md, Scenarios). `kind` 0 is a message, shown for a few seconds; 1 is the objective, shown until the next one, and empty clears it; 2 and 3 are the scenario being won and lost. A player who has just joined gets the current objective with the catch-up. Text is at most 200 characters.
- `destroyed` is the only world state that changes: buildings, trees and pieces of fences and walls that are gone. `kind` is 0 for a tree, 1 for a building and 2 for a piece of a fence or wall; `(col, row, index)` names it by its tile and its position in that tile's list (`ObjId`; for a piece, the line's number in the tile's `lines` in the high 16 bits and the piece's along it in the low, see [BARRIERS.md](BARRIERS.md)), which both sides already agree on and which a re-import renumbers. `yaw` (milliradians, 0 faces -Z) is the way a tree falls or a piece's debris is thrown, or the direction a building's blast came from (its rubble is thrown the other way), and `force` (0..255 for 0..1) how violently it went: 0 for the catch-up. It goes to everyone when something falls, and a player who has just joined gets one message holding everything destroyed so far, before the first snapshot. Only the fact is replicated: the fall, the rubble and the dust are drawn by each client, and the trunk or the building's walls stop colliding on both sides at once. A building falls to rockets, grenades and shells (a rifle only chips it), and a tree to anything.
- `hit` is sent to one player only, once per tick per `(role, kind)` with `amount` (hp lost) summed. `role` 0 is *dealt* (you hurt something: kind 0 soldier, 1 vehicle, 2 a soldier this finished, 3 rooster) and 1 is *taken* (something hurt you, or the vehicle you sit in). For a taken hit `bearing` is the yaw in milliradians (0 faces -Z, as a look) from you towards the attacker or blast; nil means no direction (a fall, a crash). `weapon` is 0 for vehicle hits. `(x, y, z)` (cm) is where the thing hit is (chest height) and `target` is its id, for the damage number, debris and flash. It drives the hit marker, hit sound, screen flash and direction arcs; non-lethal damage otherwise reaches a victim only as a lower `hp`.
- `damaged` tells everyone that standing buildings are hurt, so they can look it. `stage` is 0 (whole) to 3 (worst; a building never comes down, its health stops at 1), entered at 66%, 33% and 15% of the building's health. An entry is sent when a building enters a worse stage, or when a blast of at least 5 damage hits it; then `mark` is where the blast landed, `[x, y, z]` in cm, and otherwise nil (clients no longer use it: charring comes from the removed cells). Rifle chips send nothing until they cross into a worse stage. A player who has just joined gets one message with the stage of every hurt building (never marked). The dust a building at the worst stage sheds is drawn by each client, and the burn around a hole is worked out from the `carved` cells; the holes themselves come from `carved`. Trees are not reported.
- `carved` tells everyone which cells a blast took out of a standing building. A building is cut into a grid of cells (`crates/shared/src/carve.rs`, which the client runs too, built to WebAssembly): 72 cm cubes on one lattice for the whole world, a cell being named by `(y * dims.z + z) * dims.x + x` over the building's bounding box (a `u32`). A cell is solid where the walls or roof pass through it, found by sampling them at points at most 36 cm apart, with integer arithmetic on centimetres, once, by the importer, which bakes the cells into the tile (WORLD.md); both sides draw and collide with the building's own walls and roof with the pieces in gone cells left out (`facade::standing`), or for a building without a look with its cubes merged into boxes by one deterministic pass (`Shell::boxes`), plus the building's floor, so a cell number means the same piece of wall to both (pinned by `cell_numbers_match_the_fixture` and `carve.spec.ts`). `[x, y, z]` (cm) is where the blast landed; `blasted` are the cells within its reach, roughened per cell so the edge is ragged, and `fell` the cells that were left with no chain of cells down to the building's lowest layer. Rockets, grenades and shells bite; a rifle only chips health. Only the cell numbers are replicated: the hole, the thrown pieces and the dust are drawn by each client, and the walls stop colliding in the removed cells on both sides at once (the server swaps the building's collider for the boxes of the cubes left plus the floor; the client does the same with the tile's building collider). `live` is true for a bite that just happened and false for the catch-up a joiner gets after `welcome`, which lists every removed cell under `blasted` and animates nothing.
- `cratered` tells everyone that a blast (anything explosive) dug a crater where it burst on the ground (CRATERS.md). An entry is the crater's centre on the ground plane, its radius and its depth at the middle, all in whole centimetres. Both sides dig the same smooth bowl into the samples within `radius` of the centre with integer-rounded arithmetic (`Ground::dig` in `crates/shared/src/terrain.rs`, mirrored sample for sample by `digCrater` in `client/src/sim/terrain.ts` and pinned by a fixture), so only the four numbers travel for the hole. No sample goes more than `CRATER_MAX_DEPTH` under what the world file has, however many land. The order matters: craters are dug in the order listed. `live` is true for craters just dug, which a client digs into every loaded tile it reaches, and into a tile that streams in later when it arrives; it gives the physics the dented tile and draws the terrain and the roads on it again. `live` is false for the catch-up a joiner gets after `welcome` and `dug`: the craters of the last `CRATER_FADE_SECONDS` (at most `CRATER_MAX_KEPT`), in order, each with its `age` in seconds (0 when live). These are only marked on the ground, fading with their age (SCORCH.md); their heights came in `dug`. The entry's other four fields say how the shell struck, and only the marks read them (SCORCH.md, "Strike"): `yaw` is the heading it flew along over the ground (0 faces -Z, as a soldier's yaw), `dip` how steeply it came in (0 skimming the ground, 1 straight down, or a charge with no heading such as a grenade), `contact` how squarely it burst on the ground (1 in it, falling to 0 at `CRATER_REACH` above it, and times `CRATER_DIRECT_CONTACT` when it struck a vehicle), and `solid` is set for a solid shot.
- `dug` is sent to a joiner before the craters, in batches: every tile whose ground craters changed, as its difference from the tile file's heights in whole centimetres. `runs` covers the tile's `side × side` samples row-major (as `Tile::ground`): `skip` unchanged samples, then `count` changed ones and their values, repeated. The client lays it on the tile's file heights when it streams in, before the craters dug since it joined, so a joiner's ground is the server's however many craters there have been.
- `healed` tells everyone that dug ground has healed (CRATERS.md, "Healing"): each tile listed is its file's heights again. The client drops the tile's `dug` ground, lays the file's heights on it if it is here, and from then on digs into it only the craters told of after the `healed`, as the server did; the marks of the craters centred on those tiles are forgotten, and the grass and the rest grow in them again. Tiles heal in patches joined by a crater over their seam, so no crater is left half-healed. A joiner's `dug` and `cratered` already leave healed ground out.
- `built` tells everyone what happened to the cubes players build with bricks ([BUILDING.md](BUILDING.md)). A cube is named by its place on the buildings' lattice of 72 cm cubes, `(x, y, z)` with its corner at `CELL` (72) cm times each (`crates/shared/src/construct.rs`), not by a building's cell number, as a build can go past any building's grid. `placed` are new cubes with their colour (the builder's, `PLAYER_COLORS`) and material (`construct::MATERIALS`, how tough it is). `removed` are cubes dug out, shot out, rammed or blasted, and `fell` are cubes left with nothing holding them up, which come down. Everything that changed in a tick is one message. Both sides keep the same cubes and collide with them as boxes merged by one deterministic pass, a chunk of 16³ cubes at a time (`chunk_boxes`, the WASM `setConstructChunk` on the client). `live` is false for the catch-up a joiner gets after `welcome`: every cube there is under `placed`, in messages of at most 32 768 cubes, with nothing animated.
- `rtc` relays voice chat signaling between players on the same voice channel ([VOICE.md](VOICE.md)), and nobody else. The server writes `peer` itself (the sender's entity id), so it cannot be forged, and drops it silently if the receiver's queue is full: WebRTC retries. The server also sends kind 3, `RTC_JOIN`, with an empty `json`, on its own: `peer` is on your channel. It goes to both sides when someone joins with a code another player already has, and reliably, so it is never shed. The voice itself goes peer to peer between every pair on the channel; the lower entity id sends the offer. ICE uses STUN, plus TURN from `VITE_ICE_SERVERS` if set.
- `world_hash` is FNV-1a over `world.msgpack`, and `build` over the client build the server hands out (its `build.txt`), 0 when it hands out none (in development). Either one differing means the page would predict against another world or other rules than the server's: see [Same build, same world](#same-build-same-world). `rules` is the hash of the rules themselves (`sim::RULES`: the source of `shared` and `sim`, and the physics libraries' versions), for the native client, which has no build of the page to compare ([QUEST.md](QUEST.md#client-core)); the browser does not read it.

## Same build, same world

A page only plays against a server that runs its protocol, its build and its world. Anything else
predicts against other rules or other ground, is corrected by every snapshot and feels like heavy
input lag, which is what a page kept from before a deploy did.

- **Builds are named.** Every client build gets an id (`vite.config.ts`): it is in the page as
  `__BUILD_ID__` and beside the files as `dist/build.txt`. The server hashes `build.txt` when it starts
  (`served_build` in `main.rs`) and names it in `welcome`; a page from another build is one a service
  worker kept.
- **The world is always asked for.** The server sends `world.msgpack`, `minimap.webp` and
  `worlds/active.json` with `Cache-Control: no-cache`, so a browser revalidates them (a 304 when they
  are unchanged), and the client fetches the manifest with `cache: 'no-cache'`, so the service worker's
  NetworkFirst cannot hand back an old one either. Tiles are named by their hash and are never stale;
  so are map tiles, models and sounds (`?h=`), which the server sends as `immutable`
  ([LOAD-TIME.md](LOAD-TIME.md)).
- **A native client fetches the world from the server it joins.** The server lists the world's
  files, the models and the sounds at `/files.json`, each with its hash, and a native client
  ([QUEST.md](QUEST.md#fetching-the-world)) keeps a mirror of them, fetching `<path>?h=<hash>` for
  each it lacks. A development server serves them on its certificate hash's port (`:8699`).
- **A mismatch stops the page and reloads it** (`Game.outdated`, `updateNow` in `pwa.ts`): it says
  `bye`, drops the service worker's `world` cache, switches to a waiting build if there is one and
  reloads. It reloads once for each thing the server runs, so a page that still does not match after
  that stays stopped and asks for a hard reload rather than reloading round and round.

## Healing

The client watches its session (`ConnectionHealth`, `crates/client-core/src/health.rs`, the browser's through `sim-wasm`) and ends it when it has
gone wrong, then rejoins with a fresh welcome, catch-up, replica, clock and inputs: what reloading the
page did. It says `bye` first, so the server removes the old player at once. It checks once a second:

| Trouble | Means | Done |
|---|---|---|
| No `welcome` 10 s after connecting, or nothing from the server for 5 s | the session is dead | reconnect |
| Of the last 4 s of reconciles (at least 40), 60 per cent put the soldier or the vehicle they drive right by more than 0.5 m (or 2 ticks of its travel, when that is more), or 4 snap them back more than 3 m (or 6 ticks of travel) | the page and the server no longer agree about where the player is | reseed the prediction; resync if it goes on |
| An input sent 3 s ago is still not acknowledged while snapshots arrive | the server is not getting the inputs | resync |
| Snapshots arrive but none can be rebuilt for 3 s (their baselines are not held) | the replica cannot catch up | resync |

- Nothing is judged for 3 s after a welcome, while the catch-up and the first snapshots settle the
  soldier, and a check that comes over 2 s late (a blocked main thread, a tab put away) is skipped once,
  so what was queued meanwhile is read before anything is judged. A tab that sends nothing has nothing
  unacknowledged.
- Corrections are judged by speed. When an input reaches the server late, it repeats the last one
  (`jitter.rs`), which puts the server a tick ahead of the page, and the next reconcile puts the player
  right by a tick of their travel. On foot that is centimetres, but at an Ion's 70 m/s it is 1.2 m, and
  a fixed 0.5 m took a fighter on Wi-Fi for out of step. The driver's own snap (`client-core`'s `drive.rs`) scales the
  same way, so a fast vehicle's correction eases away rather than jumping.
- Corrections first **reseed** the prediction: the driven vehicle is dropped from the client's sim
  and started afresh from the next snapshot, keeping the session. They are judged again only on a full
  4 s window after that, and a resync follows if they go on.
- A resync waits 30 s after the last one. After 3 within 3 minutes rejoining is not helping. For
  unacknowledged inputs or unrebuilt snapshots the page reloads once (`updateNow('resync')`), and
  after that only warns. Corrections never reload the page, since a reload predicts no better: the
  page plays on, and rejoins again once the old rejoins are out of the 3 minutes.
- The `bye` says why (`WHY_*`): the server logs `client rejoining` with it, and the `player left`
  line has the vehicle the player drove and its speed, next to their input `underruns` and
  `frames_dropped`. The page's console prints the window's corrections, the speed and the RTT.
- The HUD says "Connection lost: reconnecting…" or "Out of step with the server: rejoining…" until the
  next welcome, and the network pill (`netStats`) shows what the monitor makes of the session as
  `link`.

## Entities and components

Everything a snapshot shows of the world is an entity: a soldier, a creature (the Hedemora rooster),
a vehicle, a projectile or an item on the ground. They share one id space. An entity is the components
it has, and the client tells what a thing is from them, never from a family. Every component is
defined once, in `crates/shared/src/replicated.rs`; the browser's types (`client/src/net/components.generated.ts`)
and its reader of an entity in the game's units (`client/src/entities/units.generated.ts`) are generated
from it, and both clients decode with the Rust itself (`client_core`).

An `update` is `[id u32, set u32, (cleared u32), fields…]`:

- `set` is a bit mask of the components whose fields follow, in wire-id order. Each component's
  fields come one after another, with no array of their own.
- Bit 52 of `set` (`CLEARED`) says a `cleared` mask follows: the components the entity no longer has,
  such as a repaired hull's `damage`. Bit 52 is the highest a JavaScript number holds exactly, so there
  is room for components up to bit 51.
- MessagePack writes a mask in as few bytes as its value needs, so the bits are given by how often a
  component changes: what moves in most snapshots (`place` to `flags`) is in bits 0–6, for a one-byte
  mask, what changes tick by tick while something is in use (`drive` to `struck`) in 7–15, and the
  rest above (protocol 109).
- A component marked *diff* below is sent as the change from the receiver's baseline when the baseline
  has it, and as the value itself when it does not (a new entity, or one that just gained it).

| Bit | Component | Sent | Fields | Meaning |
|---|---|---|---|---|
| 0 | `place` | diff | `x, y, z` i32 | centimetres: a soldier's capsule centre, a vehicle's chassis centre (+X east, +Z south, +Y up) |
| 1 | `heading` | diff | `yaw` i16 | facing, milliradians, 0 faces -Z |
| 2 | `look` | diff | `pitch` i16 | how far a soldier on foot (since protocol 107, so their gun points there) or a rider whose crew show looks up (+) or down, mrad; their `heading` is where they look about, in the world |
| 3 | `motion` | diff | `vy, knock_x, knock_z` i16 | a soldier's vertical speed and the slide a car's knock left them in, cm/s: what a predicted soldier resumes from |
| 4 | `orientation` | diff | `qx, qy, qz` i16 | the x, y, z of the orientation quaternion, scaled by 32767. The sender negates the quaternion so that `w >= 0`, and the receiver rebuilds `w = sqrt(1 − x² − y² − z²)` |
| 5 | `steer` | diff | `steer, throttle, slip` i8 | front-wheel angle as a fraction of full lock (the kind's `*_MAX_STEER`), −127..127, + is right; how hard the driver works the engine, −127..127 (+ ahead, − astern or braking; a helicopter's collective lever, 0..127), 0 with nobody driving, so everyone hears it rev (protocol 89, [AUDIO.md](AUDIO.md)); and how its tyres turn against the ground, −127..127: + its driven tyres spinning (a burnout, or floored against a wall), − its wheels locked under the brake, so everyone sees the wheels spin or stop, the smoke and the marks (protocol 111, [VEHICLES-XXXI.md](VEHICLES-XXXI.md)) |
| 6 | `flags` | whole | `flags, stance, held` u8 | bit 0: grounded, or on a vehicle its lamps are on (`FLAG_LAMP`, protocol 83, [HEADLIGHTS.md](HEADLIGHTS.md)), bit 1: dead (lying where it fell until it respawns), or on a vehicle its siren and the beacons of its light bar are on (`FLAG_SIREN`, a police car, a police van or an ambulance, [VEHICLES-XXV.md](VEHICLES-XXV.md); a vehicle has `flags` only while its lamps or its siren are on or once it is a wreck, and dies by its `health`, never by this bit), bit 3: a soldier holds aim with a gun in hand (`FLAG_AIMING`, protocol 107, [GUN-HANDLING.md](GUN-HANDLING.md)), bit 4: a soldier is reloading (`FLAG_RELOADING`, protocol 107: clients play the reload from when it comes on, over the gun's `reload_ticks`), bit 2: crouching, or on a vehicle that it has gone up and is a burnt-out wreck (`FLAG_WRECKED`, protocol 105: its health went to 0 a few seconds before, while it burnt, and a client chars its paint only from this bit), bit 7: crowing (a rooster), or clawing (a zombie, `FLAG_CLAWING`, from its wind-up to the blow: [ZOMBIES.md](ZOMBIES.md)); `stance` is `STANCE_*` (standing, prone, under a parachute, knocked down, hands up, swimming, diving, a zombie climbing out of the ground: [ZOMBIES.md](ZOMBIES.md), or a ghost flying or taking shape: [GHOSTS.md](GHOSTS.md), protocol 86); `held` is the item in a soldier's hands (`ITEM_*`, 0 for none; a field of its own since protocol 106, when the items outgrew the four bits they had in `flags`): a swimmer or diver holds nothing ([SWIMMING.md](SWIMMING.md)) |
| 7 | `drive` | whole, owner | 8 × i16 | the exact motion of a vehicle a player drives, which its pose does not carry, for the driver's prediction (below) |
| 8 | `vitals` | whole, owner | `hp, progress` u8, `spent` u16, `winded` u8, `parts` 5 × u8, `down, strain, breath, ghost, block, wanted` u8 | the player's own torso health, 0 when dead (others only see dead or alive, in `flags`); how far a reload or a bandage has got, 0..255, or 0 when neither is going on; their stamina as their prediction steps it, the points spent (0 rested, `STAMINA_FULL` out) and whether they are winded; what is left of the head's health and each limb's (`LIMB_*` order, 0 for a limb lost, [LIMBS.md](LIMBS.md)); the ticks of knockdown left and how near skis are to catching an edge, for their prediction; the air they have left, 0..255 of `BREATH_FULL` (protocol 72); `ghost`, whole seconds left as a ghost, and `block`, why it may not take shape (`GHOST_BLOCK_*`, protocol 86, [GHOSTS.md](GHOSTS.md)); and `wanted`, how wanted by the police they are: the stars, 0 to 5, in its low three bits, and bit 7 set while no police see them (protocol 95, [EMERGENCY.md](EMERGENCY.md)) |
| 9 | `velocity` | diff | `vx, vy, vz` i16 | a projectile's velocity, cm/s |
| 10 | `turret` | whole | `yaw, pitch` i16, `shots` u8, `range` u16, `heat, flags` u8 | a gun on a mount (below). A plane's is the rear gunner's ring |
| 11 | `thrust` | whole | `air, flags` u8 | The air left in its tank, 0..255 of full, and the nozzles firing (bit 0 the rear boost nozzles, bit 1 the lift nozzles). Other clients draw the jets from `flags`; the driver's prediction resumes from `air`. A drone sends its battery as `air` and sets bit 2 while its pilot still flies it. A hen sends its wings' stamina as `air`; bit 1 is set while it leaps or flaps, bit 3 while it glides with its wings spread and still, and bit 4 while neither foot is on the ground. A helicopter sends its rotor's speed as `air` (255 is governed speed), which every client spins the rotor and beats the blades with and the pilot's prediction resumes from, and sets bit 5 while its rotor is low with a pilot aboard (protocol 90) |
| 12 | `titan` | whole | `lx, ly, lz, rx, ry, rz` i16, `flx, fly, flz, frx, fry, frz` i16, `flags` u8, `step` u8, `weight` u8, `head_yaw, head_pitch` i16 | a Titan's limbs, centimetres: its left and right fists in its hull frame, its left and right feet from its hull's centre along the world's axes, and `HANDS_*` flags (1 and 2: that hand is closed; 16 and 32: it holds something) (its searchlight is in its `flags` as any vehicle's lamps, protocol 83). A foot is given where it stands, or the ground it is over while it is in the air. `step` is where it is in its walk (`Step::to_byte`): 0 both feet planted, 1..=100 the left foot that far through its step, 101..=200 the right, 201 and 202 the weight coming off the left and the right for it to step, 203 both feet off the ground (protocol 79), when the feet are given where they hang. `weight` is the share the left foot carries, 0..255. The client bends the arms and legs to them and lifts the foot in the air; the pilot's client also walks its predicted Titan on from them A Titan also has a `thrust` component: its thrusters' fuel as `air`, `THRUST_LIFT` while they fire and `THRUST_AIR` off the ground `head_yaw` and `head_pitch` are how its head is turned from its hull to follow its pilot's look, milliradians, + to the left and + up (protocol 81). (protocol 77; `step` and `weight` protocol 78, [VEHICLES-XIV.md](VEHICLES-XIV.md)) |
| 13 | `hotbar` | whole, owner | `slots`: 5 × `[item u8, count u8, ammo u8]` | the player's own hotbar, `item` 0 for an empty slot (`ITEM_*`), `ammo` the rounds left in a gun's magazine. The item in another player's hands is `flags.held` |
| 14 | `arms` | whole | `shots, heat, rear_heat, bombs, flags` u8 | a plane's pilot weapons and engine, or a hen's eggs (below) |
| 15 | `struck` | whole | `count, part, amount` u8, `yaw` i16, `x, y, z` i16 | the last hit a soldier, a driver of the traffic or a wild animal took this life, so everyone sees it flinch: the hits so far modulo 256 (a new one is a change), the part struck (`PART_*`, a limb by its `LIMB_*` bit), how much it lost, the bearing it came from in the world (mrad), and where on the body it struck, cm from the point it is drawn from (its `place`, or its head in a seat); all zero when not known (a blast). Absent until the first hit of a life ([LIMBS.md](LIMBS.md)) |
| 16 | `health` | whole | `hp` u8 | a vehicle's health; 0 is a burning wreck nobody can board |
| 17 | `kind` | whole | `kind` u8 | which model it is drawn as: 0 = soldier, 5 = Hedemora rooster, and vehicles 1 = jeep (the Ford Bronco), 2 = tank, 3 = helicopter, 4 = sports car (the Opel Manta), 6 = plane, 7 = walker, 8 = Strv S, 9 = field mortar, 10 = Roadster, 11 = FPV drone, 12 = hen (5 is the rooster, an entity), and 24 = zombie, a soldier's body drawn in rags ([ZOMBIES.md](ZOMBIES.md)), 39 = a driver of the traffic (protocol 93, [TRAFFIC.md](TRAFFIC.md)), and 40–49 the period cars of the traffic (protocol 94, [VEHICLES-XXIII.md](VEHICLES-XXIII.md)), 50 = police car and 51 = ambulance, and 52 = a police officer and 53 = an ambulance medic, people drawn as the driver of the traffic is, on foot or in any seat ([VEHICLES-XXV.md](VEHICLES-XXV.md)), and 54 = police van ([VEHICLES-XXVII.md](VEHICLES-XXVII.md)), and 56 = Strv 122 ([VEHICLES-XXVIII.md](VEHICLES-XXVIII.md)). A driver of the traffic is, at the wheel, a `seated` in seat 0 of their car with no `place`, and on foot a soldier with nothing in hand, whose `stance` is hands up while they give the car up. A drone is listed only while it flies or falls: see [DRONES.md](DRONES.md) |
| 18 | `projectile` | whole | `kind` u8 | what is in flight, `PROJECTILE_*` |
| 19 | `pickup` | whole | `item` u8 | what lies on the ground, `ITEM_*` |
| 20 | `seated` | whole | `vehicle` u32, `seat` u8, `step` u8 | a player sitting in seat `seat` of `vehicle`; seat 0 drives. They have no `place` unless their body stays behind (a drone's pilot): clients draw them at the kind's seat head point. The client learns its own seat from it. `step` is how far they are through getting in or out by the seat's door, 0..255 for sitting to standing outside it (protocol 96, [DOORS.md](DOORS.md)). |
| 21 | `fuel` | whole | `level` u8 | what is left in a vehicle's fuel tank, 0..255 of full, rounded up: 0 is dry, and its engine gives nothing. Only on a kind that burns fuel (`Spec::fuel`). Its driver's prediction stops the engine by it (protocol 100, [FUEL.md](FUEL.md)) |
| 22 | `damage` | whole | `parts`: 11 × u8 | Absent while unhurt; front, rear, left, right, then wheels FL, FR, RL, RR, each 0..255 (a wheel at 255 is gone), then the parts' states, two bits each, engine to fuel (bytes 8 and 9, `DAMAGE_PARTS`), and `BURNING` in byte 10 while its fuel is on fire (`DAMAGE_FIRE`). A tank has no wheels to hurt, so its byte 4 (`DAMAGE_TURRET`) is 255 (`TURRET_GONE`) once its turret has been shot off |
| 23 | `limbs` | whole | `lost` u8 | the limbs a soldier has lost (`LIMB_*`, low four bits) and the stumps that still bleed (the same bits shifted up by `LIMB_BLEED_SHIFT`). Absent while whole ([LIMBS.md](LIMBS.md)) |
| 24 | `carry` | whole | `what` u8 | a mask of what a soldier carries and wears: `CARRY_BACKPACK` (1, the backpack; the client's own prediction walks twice as fast with it), `CARRY_SKIS` (2), `CARRY_LAMP` (4, the headlamp on), `CARRY_POLING` (8, poling hard on skis) and `CARRY_PARCEL` (16, a delivery's bag on its back, [DELIVERY.md](DELIVERY.md)). Absent when nothing. The backpack on the ground is an entity of `kind` 15 with a `place`, and a bag on the ground one of `kind` 36 |
| 25 | `pintle` | whole | `yaw, pitch` i16, `shots, heat, flags` u8 | a machine gun on a turret's roof (the T-55's and the Strv 122's): its yaw from the turret and its elevation (mrad), the rounds fired modulo 256, its heat (it jams at 255) and `PINTLE_*` flags |
| 26 | `fell` | whole | `style` u8 | how a wild animal lying dead was killed (`DEATH_*`), so clients draw it fallen or blown apart; present only while it lies there |
| 27 | `sub` | whole | `tubes` u8, `scope` i16, `flags` u8 | a submarine's launch tubes loaded (bit `n` for tube `n`), its periscope's yaw from the hull (mrad, + turns left), and `SUB_MAST_UP` (bit 0) while the periscope is raised ([VEHICLES-X.md](VEHICLES-X.md)) |
| 28 | `lifted` | whole | `lift` u16, `chair` u16, `seat` u8 | a soldier riding chair `chair` of ski lift `lift` (`Manifest::lifts`) in place `seat`, 0 on the left; the client sits them on the chair it draws at the server's clock, so no chair is replicated (protocol 76, [LIFTS.md](LIFTS.md)) |
| 29 | `held` | whole | `vehicle` u32, `hand` u8 | a soldier held in a fist of Titan `vehicle` (hand 0 is its left); their `place` is on that fist, and their own client stops predicting their walk until it lets go (protocol 77) |
| 30 | `doors` | whole | `left` u8, `right` u8, `gone` u8 | a car's doors (`VehicleDef::doors`): how far door 0 (the left) and door 1 (the right) stand open, 0..255 of their swing, which clients ease towards between snapshots (protocol 97), and bit `n` of `gone` for door `n` come off. Left out while every door is shut and on (protocol 96, [DOORS.md](DOORS.md)) |
| 31 | `reach` | whole | `lx, ly, lz, rx, ry, rz` i16, `flags` u8 | an ape's hands as its last tick left them, left then right, centimetres from the middle of its capsule along the world's axes, and bit 0 (`REACH_LEFT`) and bit 1 (`REACH_RIGHT`) for the ones on something: others draw its arms to them, and its own client's prediction resumes from them (protocol 118, [APE.md](APE.md#what-is-replicated)). Only on an ape, whose `kind` is `KIND_APE` |
| 32 | `gripped` | whole | `ape` u32, `left`, `right`, `anchor` u8 | a soldier in the hands of ape `ape`: what its left and its right hand hold of them (`PART_HEAD` 16, `PART_TORSO` 0, a `LIMB_*` bit, or `GRIP_NONE` 255 for a hand that holds nothing of them) and the hand they hang from (0 its left). Their `place` goes where that hand does, and their own client does not predict their walking (protocol 120, [APE.md](APE.md#tearing)) |

What each carries today:

| Thing | Components |
|---|---|
| Soldier | `kind`, `place`, `heading`, `look`, `motion`, `flags`; `vitals` and `hotbar` for themself; `seated` too for a drone's pilot; `limbs` once one is lost, `struck` once hit, `carry` while carrying or wearing something, `lifted` on a ski lift, `held` in a Titan's fist, `gripped` in an ape's hands, `reach` while an ape |
| Creature (rooster, deer) | `kind`, `place`, `heading`, `flags`; `struck` once hit; `fell` while a dead wild animal lies |
| Rider | `kind`, `seated`; where their crew show (jeep, sports car, Roadster, helicopter, triplane, mortar), also `heading`, `look` and `flags` (what they hold); `vitals` and `hotbar` for themself; `struck` once hit, a player's or a driver's of the traffic alike, its point measured from the seat's head point ([LIMBS.md](LIMBS.md)) |
| Vehicle | `kind`, `place`, `orientation`, `steer`, `health`, and whichever of `turret`, `pintle`, `thrust`, `arms`, `fuel`, `damage`, `doors`, `sub`, `titan`, `flags` it has; `drive` for its driver |
| Projectile | `projectile`, `place`, `velocity` |
| Item on the ground | `pickup`, `place` |

A component marked *owner* is sent only to the player who owns the entity: themself, and the vehicle
they drive. Everyone else is sent the entity without it. What a player owns is sent to them wherever it
is. A rider with no `place` is sent to whoever is sent their vehicle.

A jeep has 4 seats, and a sports car and a Roadster 2; a tank has 2, the second being the gunner; a helicopter has 2, the pilot and the nose gunner; a plane has 2, the pilot (who fires the forward guns and drops the bombs) and the rear gunner; a walker, a hen and a Strv S have 1, the driver, who also fires (a hen's driver lays its eggs) (the Strv S's gun is fixed in the hull, so its `turret.yaw` is always 0 and only `pitch` moves) |

`turret` is `[yaw, pitch, shots, range, heat, flags]`:

| Field | Unit |
|---|---|
| `yaw` | milliradians, turret angle relative to the hull, + turns left |
| `pitch` | milliradians, barrel elevation, + is up |
| `shots` | shells fired so far, modulo 256. A client sees a shot as a change in this counter, and draws the flash from the barrel it is drawing |
| `range` | decimetres: how far the last shell flew before it hit something (3000 means it hit nothing). A field mortar's is its range dial |
| `heat` | 0..255: how hot a machine gun on the mount is (a technical's), as `arms.heat`; 0 for a gun that never heats |
| `flags` | `TURRET_*`: bit 0 (`TURRET_STOWED`) is set while a field mortar is hitched to a car, and clients draw it folded for travel; bit 4 (`TURRET_JAMMED`) while its machine gun has overheated and jammed; bit 5 (`TURRET_EMPTY`) while a gun loaded all at once (the AMV's twin mortar) has fired its last round and is loading again |

`arms` is a plane's pilot weapons and engine, `[shots, heat, rear_heat, bombs, flags]`. A hen sends one too: `shots` counts the eggs it has laid (its tail flicks up on each), `bombs` is the eggs left, 0..6, and the rest stay 0:

| Field | Unit |
|---|---|
| `shots` | forward rounds fired so far, modulo 256; the left gun fires the even ones. Clients draw a tracer from the right gun for each step of the counter |
| `heat`, `rear_heat` | the forward guns' and the ring gun's heat, 0..255. At 255 they jam until they have cooled to 77 |
| `bombs` | bombs left on the rack, 0..4 |
| `flags` | bit 0: the blip switch is cutting the engine; bit 1: the forward guns are jammed; bit 2: the ring gun is jammed |

`drive` is `[vx i16, vy i16, vz i16, wx i16, wy i16, wz i16, steer i16, spin i16]`:

| Field | Unit |
|---|---|
| `vx, vy, vz` | linear velocity of the chassis, cm/s (world axes) |
| `wx, wy, wz` | angular velocity, milliradians per second (world axes), saturating |
| `steer` | front-wheel angle in milliradians, + is right. Not the `steer` fraction of the vehicle, which is too coarse to resume from. Zero for a tank and a helicopter; a plane's is its main wheels' |
| `spin` | the yaw rate a tank has ramped to, milliradians per second, + is clockwise. Zero for a helicopter and a plane, whose yaw rates are in `wy` |

The vehicle's `x, y, z` and `q*` give the rest of the state. Together they are everything the client's Rapier vehicle needs to continue the simulation from the server's state as of `ack`.

The client learns which seat it occupies from its own `seated`. There is no separate seat event, so the seat state can never disagree with the snapshot stream it is drawn from.

Boarding and leaving use the `use` button bit (4) in an input frame. It is one-shot, like fire: the server ignores both on repeated frames.

## Delta snapshots and interest

A snapshot is built per player from what is within `INTEREST_RADIUS` (300 m on the ground plane) of
their soldier, and then reduced to the change from a baseline. [design.md §5.8](design.md#58-interest-management-and-delta-snapshots)
says why; this is the format.

- `[update, …]`: an entity not in the baseline comes whole; one that was and changed sends only the
  components that changed, and clears those it lost.
- `[removed, …]`: ids that were in the baseline and are no longer listed: out of range, left, taken
  or gone.

The client's scene after a snapshot is:

1. Start from the scene it rebuilt for snapshot `baseline` (empty if `baseline` is 0).
2. Remove every id in `removed`.
3. Apply each update to the entity of that id: clear what `cleared` names, then set each component it
   sends, adding a *diff* one to the baseline's value when the baseline has it. An update for an id
   the scene does not hold adds that entity.

Anything not mentioned is unchanged. A client that does not hold `baseline` drops the snapshot, though
it still takes the snapshot's bullets: a round is flown from its spawn alone. Keep at
least the last 64 rebuilt scenes. Both clients rebuild with `client_core::replica`: the browser hands each
snapshot datagram to its WASM as the bytes that came (`OthersView.receive` over
`crates/sim-wasm/src/others.rs`), where it is decoded, rebuilt, kept for drawing between snapshots
(`client_core::entities`), its bullets taken by the rounds in flight held there (`client_core::rounds`,
which keeps the ids it has been told and claims the shots that end its rounds), and what the game reads
of it at once (the tick, `ack`, `ride`, the shots left unclaimed and the bullets not seen before, the
player's own entity, every vehicle's pose and whether it has a driver) comes back as numbers. The Quest
decodes the datagram in Rust, has the same `Rounds` hear it, and hands the snapshot to the same
`Entities` (`Entities::take`), and draws everyone else from the same store. It still acknowledges the newest rebuilt, as every input's `baseline`. The server uses only baselines among the last 32 snapshots it sent
that player, so one it still offers is one the client still has.

**The server diffs against the newest `baseline` the client acknowledged**, not against the snapshot it
sent last. Loss then costs nothing but a larger next update, and nothing has to be retransmitted. A
baseline the server no longer holds (an acknowledgement over about a second old, or one that was never
sent) gets a whole snapshot with `baseline` 0.

**Interest has hysteresis.** A thing enters at 300 m and stays until 340 m. Items on the ground do not:
only the nearest 24 within 300 m are listed.

**The packet limit** is kept by shedding: effects (`shot`) first, then updates of projectiles, then of
items on the ground, then bullets, then the farthest updates of everything else. Whatever was shed
arrives in a later snapshot, nearest first. `removed` is never shed.

## Rates and limits

| | Value |
|---|---|
| Simulation tick | 60 Hz |
| Snapshot rate | 30 Hz |
| Input datagrams | 60 Hz, about 35 bytes each, so about 2 KB/s up; taken at 75 a second, up to 30 at once |
| Snapshot size | about 25 bytes of header, plus about 19 per new soldier or 7 per moving one, 25 to 40 per new vehicle or about 10 to 15 per changing one, and 20 more for the driver. Only what is in range and has changed is sent: 30 players running in view is about 230 bytes, so about 7 KB/s down. Standing still costs nothing |
| Max datagram | `MAX_PACKET`, 1100 bytes, which fits QUIC's smallest path (1200-byte packets, before path MTU discovery) with its overhead; bigger ones are dropped unread |
| Room size | 64 players |
| Interest radius | 300 m, left at 340 m |
| Idle timeout | 10 s without any datagram |

## Versioning

Bump `PROTOCOL_VERSION` (Rust and TS) on any incompatible change. The server drops inputs with another version. The client refuses a `welcome` with another version, or another build or world, and reloads ([Same build, same world](#same-build-same-world)). `WORLD_VERSION` versions the world file separately.

## Debugging with a bad network

The server can simulate network conditions for every session, in both directions:

```sh
RAGNAROK_SIM_LATENCY_MS=60 RAGNAROK_SIM_JITTER_MS=30 RAGNAROK_SIM_LOSS=0.05 cargo run -p server
```

Each value applies one way, so RTT grows by about twice the latency. Jitter is uniform in `[0, jitter)` and reorders datagrams. Reliable streams are not delayed.

When a session ends, the server logs what it saw, which tells a bad connection from a bad client:

```
client rejoining id=105 why="corrected all the time"
session ended id=105 reason="client rejoining" seconds=48 datagrams_in=2991 datagrams_out=1469 too_large=0 inputs_shed=0 reliable=4
player left id=105 frames_dropped=0 underruns=1 snapshots_skipped=0 vehicle_kind=Some(59) vehicle_speed=Some(68.0) players=0
```

`client rejoining` is logged when a page heals its session, with `why` it did (`Bye::why`, [Healing](#healing)).

While anyone is playing, the server also says every ten seconds what its ticks took, milliseconds,
as a warning when any of the 600 ran past the 16.7 ms a tick has (`over`), which makes the next one late:

```
tick load players=50 mean_ms=4.21 p99_ms=7.29 worst_ms=52.16 over=1
```

Sessions that all end at once with `reason="removed from the game"`, beside a `world reset` line,
are a reset of the world ([LOAD-TEST.md](LOAD-TEST.md#resetting-the-world)): their clients join again.

`reason` is `client left` or `client rejoining` (a `bye`), `idle`, `closed`, `reliable stream stalled`,
`reliable backlog full` and so on. `too_large` are datagrams QUIC refused as bigger than the path
carries as it knows it then; they are dropped like lost ones and the session goes on (it never should
happen while snapshots keep under `MAX_PACKET`). `inputs_shed` are input datagrams over the token bucket,
`frames_dropped` input frames thrown away because the jitter buffer overflowed, `underruns` ticks with
no fresh input to apply (the server repeated the last one, which the client then has corrected), and
`snapshots_skipped` snapshots not sent because the session was not draining its outbox.
`vehicle_kind` and `vehicle_speed` (m/s) are what the player was driving when they left, if anything.
In the browser the console says `connection: …` whenever the client heals a session, with the window's
corrections, what was driven and how fast, and the RTT.

Reading them together:

- **Many `underruns` with a fast `vehicle_speed`, and `why="corrected all the time"`:** a jittery
  connection. Each underrun puts a fast vehicle a tick of its travel off, more than a metre at 70 m/s.
  The watchdog allows for that by speed. If rejoins like this still happen, the allowance (`BIG_TICKS`,
  `SNAP_TICKS` in `client-core/src/health.rs`) is too tight, or the jitter buffer's `TARGET` is too shallow for that
  connection.
- **Corrections or snaps with few `underruns`:** the page predicts something other than what the
  server simulates (a sim difference, a tile or building the page lacks). Reproduce it with the replay
  parity tests in `crates/sim/src/vehicle/tests.rs` (`*_replayed_from_what_the_wire_carries_*`).
- **`why="inputs not acknowledged"`, or many `inputs_shed` / `frames_dropped`:** inputs are not getting
  through, or come in bursts.
- **Trouble for everyone at once, with `tick load` warnings:** the server is not keeping up, not
  the network. [LOAD-TEST.md](LOAD-TEST.md) reproduces a full room without the players.
- **`why="snapshots not rebuilt"` or many `snapshots_skipped`:** the replica cannot keep up with what
  is sent.
