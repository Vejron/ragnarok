# The two clients

The game has two clients on the same servers: the browser's (`client/src`, TypeScript, WebGPU) and the
Quest 3's (`crates/quest` on `crates/client-core` and `crates/vkengine`, Rust, Vulkan). They play
together, but most of what a client does was written in the browser first and then again in Rust for
the headset, by hand. This page is where the two are held together: what each part is written as, and
what one client has that the other does not, and why.

## How a part is shared

From best to worst:

1. **One Rust copy both run.** The Quest calls it natively and the browser through WASM (`crates/sim-wasm`).
   - Physics, the soldier's moves and every vehicle's (`crates/sim`).
   - Tile meshing (`crates/worldmesh`).
   - The cockpit's layout (`shared::cockpit`) and a Titan's limb bend (`shared::vehicles::titan::bend`).
   - A Titan as it is drawn (`client_core::titan::Animated`): its limbs bent to where the server has its fists and feet, read from everyone else as sampled (`EntityStore::limbs`), the stepping foot's lift blended between the snapshots, its head turned (its own pilot's at once, `head_turn`), its arms knocked by the rounds striking them and its gun's fist kicked by the rounds leaving it, its barrels, its feet's pointing, its footfalls and landings, and its searchlight. The browser runs it as `TitanFrames` (`crates/sim-wasm/src/titan.rs`), which `render/titan.ts` places the model's nodes from; the Quest calls it in `world.rs`. And a Titan's fists under mouse and keyboard (`client_core::titan::Guard`, the browser's `TitanGuard`), beside the headset's hands (`fists_from_hands`).
   - The waits between reconnects, the server's clock and the round trip, and whether the session is dead or out of step (`client_core::backoff`, `clock`, `health`). The Quest gained the browser's reseed with it.
   - What a hit shows: markers, the red flash and the arcs towards whoever fired (`client_core::feedback`).
   - Snapshots rebuilt on their baselines (`client_core::replica`), and everyone else as the browser draws them (`client_core::entities`): each entity's recent snapshots kept, blended at the render tick as each field's unit says, and what the game reads of each snapshot at once (its tick and acknowledgement, shots and bullets, the player's own entity, the vehicles and who drives them). The browser's codec hands a snapshot datagram on as its bytes, `Others` (`crates/sim-wasm/src/others.rs`) takes it, and `entities/others.ts` reads the numbers into the objects its presenters draw, through the generated `readEntity`. The Quest feeds the same `Entities` each snapshot it has decoded (`Entities::take`), samples the store at its render tick each frame (`EntityStore::sample`) and reads the same numbers back in Rust (`EntityStore::sampled`), through `client_core::others`, which picks out what it draws: those on foot and the vehicles (`shown`), riders, the shots in flight and the seat the player is in. The two clients draw everyone else from one copy: the same ends, the same rule for a round, each entity converted once, every component blended by its unit. The Quest's vehicles' velocities for its predicting physics are the store's `latest_velocity`, as the browser's are.
   - The hand guns' rounds in flight (`client_core::rounds`): each flown from where the server says it left (`BulletSpawn`), told once by its id though listed in a few snapshots, ended where the server's `WEAPON_BULLET` shot says it struck, said once to leave its gun, and heard cracking by the listener. `Entities` holds them and has them hear every snapshot that decodes, a dropped one too. The browser's `Others` asks which rounds left (`roundsLeaving`) and flies them (`flyRounds`), and `events.ts` draws and hears what comes back; the Quest's `Client` has them hear each snapshot and `quest/fire.rs` flies them. The end of a round never flown is handed on as a shot in both.
   - A vehicle's gun's rounds in flight (`client_core::mounted`): each fired from the muzzle drawn as its gun's counter rises, its arc cast against the client's physics as it leaves (`Physics::cast_ray`, passing through the firing vehicle), stopped on the first thing it meets, with a spark unless it is an autocannon's, or without one at the end of its gun's range, and cut short where the server says one of that vehicle's rounds hit, each hit taking a round of its own, with no second spark where one already sparked on its own arc. The browser runs it as `Mounted` (`crates/sim-wasm/src/mounted.rs`), which `render/rounds.ts` draws; the Quest fires it in `world.rs` and flies it in `fire.rs`.
   - Prediction: the soldier's (`client_core::predict`, how fast an input walks and whether hands are full read from the hotbar and backpack at every step and replay) and the driven vehicle's (`client_core::drive`: the vehicles near it simulated beside it, walls it rams broken at once and closed again if the server never confirms them, a Titan's fists from what its pilot asks). The browser runs them inside `ClientSim` (`crates/sim-wasm/src/predict.rs`), and `sim/predict.ts` and `driver.ts` are thin wrappers. The Quest gained the neighbours and the rams with it, and draws the holes it predicts (`quest/rams.rs`).
2. **Rust tables, read by the Quest and generated into JSON for the browser** (`crates/looks`, `client/src/render/looks.generated.json`, through `render/looks.ts`).
   - Each vehicle kind's paint, its gun's slide, how its turret gun's shot looks, its crew's heads in their hatches and whether it has lamps. Every kind in `VEHICLES` must have a row.
   - Blood's colour, and the particle budgets each client keeps on purpose (`ByClient`).
   - Each kind of blast's layers (fire, sparks, smoke, dirt, chunks, ring, wreck), which weapon goes off as which and how wide, and a blast's two lights, the flash and the fire burning on after it (`looks::blasts`).
   - Each gun's muzzle: flash, flame, smoke, brake, sparks, dust, the barrel's smoking and the flash's light, and which hand-held gun goes off as which (`looks::muzzles`).
   - The colours the ground throws up in a blast and the dust that hangs after it, the halo round a light, and a splash's colours, range and most droplets (`looks::effects`).
   - The figure: the bodies, skin tones and tops each kind of person wears and how one is picked, each held weapon's mesh, each stride clip's pace, how hard feet come down, the gait's and the swimmer's blends, where a figure sits and lies, and where it is drawn coarser (`looks::figure`). The browser's `pickPerson` is held to the Rust's `pick` (`pickChecks`, `character.spec.ts`).
   - How a ragdoll carries a figure: the joints each of its parts runs between and drives, how many move at once, getting up, and how a killing blow throws the body and the head (`looks::ragdolls`; `deathThrow` is held to `throwChecks`, `ragdoll.spec.ts`).
   - Trees and rocks: each kind's parts and colours, how a near crown is made leafy and lit, a spruce's tiers, the bark, where each is drawn coarser, how a tree is turned, and the rocks' carvings, stones, shade and sink, all picked by one hash of the place (`looks::trees`; `treeTurn` and `hashAt` are held to `turnChecks` and `hashChecks`, `rocks.spec.ts`; the bark in `world.wgsl` is checked against it).
   - The ground's painted cover: each cover's colour and its layers of drifts and patches and what they are salted by, the stands' floors and what each tree drops, gravel, straw, flower beds, the shade at walls and under lone trees, and texels a metre (`looks::paint`, which re-exports `worldmesh::ground::paint`, the table the Quest paints with; `layerNoise` is held to `noiseChecks`, `groundcover.spec.ts`).
   How each client lays these out in particles is still its own: the Quest has fewer and cheaper layers, and a TS `blastLights` follows the Rust `BlastLight::of`.
3. **Rust, generated into TS.** A test fails when the copy is stale.
   - Gameplay constants (`consts.generated.ts`).
   - Item and vehicle tables (`tables.generated.json`).
   - The wire format (`messages.generated.ts`, `components.generated.ts`).
4. **TS, generated into Rust.** A vitest spec fails when the copy is stale.
   - The day and sky (`quest-sky.spec.ts`).
   - The engine sounds (`quest-engines.spec.ts`).
   - The HUD's icons (`vkengine --example atlas`).
5. **Written twice, by hand.** The Rust names the TS it follows ("as the browser's …"), and nothing
   fails when one side changes. Most of the code is still here.

A part moves up this list when it is touched: [Moving a part](#moving-a-part).

## Rules for new work

- **Logic that draws nothing** (netcode, prediction, what a hit or a round does on the client) is written
  once in `crates/client-core`. The browser calls it through `sim-wasm`. Do not write it in TS first and
  port it.
- **A feature is done when both clients have it**, or when this page says why one does not.
- **A number copied between the clients** (a colour, a size, a lifetime, a per-kind table) is checked by a
  test. Either generate it, or read the other side's source in a test, as `menu.rs` does for the
  player colours (`include_str!` of `client/src/profile.ts`).

## Moving a part

As with `worldmesh`: make the Rust give what the TS did, with the TS spec's cases carried into the Rust
tests; export it from `sim-wasm`; point the TS callers at it; delete the TS. A part on the browser's hot
path is measured before and after (`client/scripts/frame-bench.mjs`, `mem-bench.mjs`), and goes back if
it is slower.

The order planned:

| Step | What | State |
|---|---|---|
| 1 | `client-core` builds for `wasm32` (the session, the file fetch and tokio behind a `native` feature) | **Done**: `sim-wasm` links it without `native` (4.5 KB of WASM), its bindings in `crates/sim-wasm/src/client.rs` |
| 2 | A crate of looks: per-kind paint, lamps, recoil and hatches; effect colours and timings; tracers, ruts and tyre marks; the figure's paces and cuts; trees' colours. Generated into TS, read by `quest` and `vkengine` | **Done**: `crates/looks` holds each kind's paint, slide, turret gun, hatch heads and lamps, blood, the particle budgets, the blasts, the muzzles, the ground's thrown colours, halos, splashes, the tracers (`looks::tracers`: each round's ribbons, its hot streak and smoke, the sheath), the tyres (`looks::tyres`: each ground's marks and dust, the marks' timings, the slip, the ruts' depth, the smoke, dust, gravel, clods and spray off a wheel; each kind's mark width in its row), the figure (`looks::figure`), the ragdolls (`looks::ragdolls`), trees and rocks (`looks::trees`) and the ground's painted cover (`looks::paint`). The browser still paints its cover on a canvas: the Rust painter would make its cold start longer (below) |
| 2b | The models the browser built in code (drone, loiter, missile, mortar, Pak, raft, ship, ship's gun, submarine, parcel, backpack) built in Blender like the rest, and loaded as `.glb` by both clients | **Done**: `tools/vehicles/build_{drones,guns,raft,ship,submarine,prizes}.py`, in the game's frame through `gameframe.py`; the browser keeps in code only what moves or glows (spinning props, a pilot's light, flames, the ship's sail and flag cloth, the periscope's glint and foam). A prize's size lying about is in `looks::prizes` |
| 3 | `net/backoff`, `frames`, `clock`, `health`, `feedback.ts`, rounds and the Titan's hands from `client-core` | **Done**, but for `frames` and the few lines that draw the heartbeat, which stay TypeScript (below): the backoff, the clock, the round trip, the health and the hit markers are one copy. So is a Titan as it is drawn and its fists under mouse and keyboard: `client_core::titan` (`Animated`, `Guard`), run as `TitanFrames` and `TitanGuard` in `sim-wasm`, where the browser had `render/titan.ts`'s maths and `titanhands.ts`; `render/titan.ts` keeps only the placing of the model's nodes, and `render/bend.ts` the ape's `bend`. Over 8 Titans walking, leaping, punching and firing for 600 frames, fed as snapshots through `OthersView` (`titan.bench.spec.ts`, release WASM, median of 7 alternate passes, three runs), the TypeScript took 21.5 to 22.8 ms and the WASM 4.8 to 5.0 ms, about 4.6 µs a Titan a frame instead of 1.0; the fists under mouse and keyboard took 3.0 to 3.1 ms over 3600 ticks against 1.4 to 1.5 ms. Frame by frame the two drew the fists within 4 µm of each other, the feet not stepping within a micrometre, the same head, barrels and searchlight, the same 32 footfalls and 16 landings, and fists asked within a centimetre; the stepping foot differed by up to 0.21 m, its lift now blended between the snapshots. The browser now reads a Titan's limbs back from the store, so `sample_all` picks each Titan as `sample` picks everything: `replica.bench.spec.ts` sampled a frame in 16.9 to 17.4 µs against 16.7 to 17.2 before (picking every entity measured 17.4 to 17.6, so only Titans are picked). `frames` stays TypeScript after step 5: only snapshots, which come by datagram, go to the WASM, and every message on the reliable stream is still decoded by the TypeScript codec, so the framing alone would copy each into the WASM and out again. The hand guns' rounds are one copy too: `client_core::rounds`, held in `Entities` and so in the browser's `Others`, where it had `sim/ballistics.ts` and the rounds' half of `events.ts`, and the Quest's dedupe moved into it from `Client`. Over a fight of 40 soldiers firing 10 rounds a second each for 10 s, every round in two snapshots and 7 in 10 ended by the server (`bullets.bench.spec.ts`, release WASM, median of 7 alternate passes, three runs), the TypeScript took 16.3 to 16.8 ms and the WASM 6.2 to 6.3 ms: a datagram received in 4.2 to 4.4 µs instead of 14.2 to 14.9 (the TypeScript walked every id it had seen at each snapshot once it held 256), a frame drawn in 8.1 to 8.3 µs instead of 20.0 to 20.9. A frame with no round in the air costs 0.12 to 0.14 µs for its two calls. Frame by frame the two placed every round within 0.07 mm, with the same 4059 bangs and 2703 strikes; the WASM ends a struck round when it gets there, where the TypeScript drew it on until the snapshot telling of its end was played (1374 frames of a round over the fight, which heard 6 of its 738 cracks). Changed on purpose: a struck round's impact plays as it arrives, up to two ticks sooner; a round is drawn closing on its true line from where it left, not from where the first frame found it, so its path no longer depends on the frame rate (the ribbon is started at the muzzle); a shot whose shooter is not drawn is heard where it left, not a few metres downrange; and a snapshot dropped on a baseline not held still has its rounds flown and marked on the map. The Quest gained the browser's rules: no bang for a round already past its end or range, an impact for the end of a round it never flew, the crack along the true line and never on a round's first frame, and the ids told forgotten with the session, which a restarted server's ids had hit. `frame-bench.mjs` was not run for it: the vitest bench is the rounds' whole path, and a frame with none in the air costs next to nothing. A vehicle's gun's rounds are one copy too: `client_core::mounted`, run as `Mounted` in `sim-wasm`, where the browser had `render/rounds.ts`'s `arcTime` and `Rounds`; each round's arc is cast inside the WASM as it is fired, one crossing a round where it was a `castRay` crossing (and a new array each way) for every 0.05 s of its flight, and `render/rounds.ts` now only draws what one `fly` a frame writes. Over twelve guns firing 1356 rounds at the fixture world's houses and ground for 600 frames, 1223 of them meeting something and 1237 hits told by the server (`rounds.bench.spec.ts`, release WASM, median of 7 alternate passes, three runs), the TypeScript took 9.4 to 9.5 ms and the WASM 3.3 to 3.5 ms: firing and taking the server's hits 7.5 to 7.7 ms against 2.6 to 2.7, drawing 1.7 to 1.9 against 0.7. With no hit told the two drew every round in every frame within 0.06 mm of each other, with the same 1200 sparks in the same places. With the fight's hits they drew other rounds in 327 of the 600 frames, as they now take a hit differently on purpose: the TypeScript sparked 440 of the hits told at once, nearly all of them beside the spark its own round had just made at the same wall, and the WASM 24. Changed on purpose: a round passes through its own vehicle (the browser's met the firer's stand-in hull, where the newest snapshot has it ahead of the muzzle drawn, so a fast plane's guns sparked in the air) and stops on any other, which the Quest's never did; a hit is matched only to that vehicle's rounds, to the one nearest in time within 0.15 s and 1.5 m, and one already past the point ends where it is with the hit sparked at once, where the browser stopped it there and the Quest dropped it; a hit where one of that vehicle's rounds sparked on its own arc in the last 0.15 s sparks no second time, and a round the server has told of is matched to no second hit; an autocannon's round stops at its burst in the browser too, and stops with no spark where its own arc meets something, its burst being the server's blast, where the browser sparked it there; a round into water stops there with no spark in both; and the Quest sparks where its rounds meet something, and a matched hit as its round arrives, but hears only the server's hit, as the browser does. `frame-bench.mjs` and `mem-bench.mjs` were not run for it: the vitest bench is the rounds' whole path, and `frame-bench.mjs` has no scenario in which vehicles' guns fire. After review, with those last two rules and each hit timed by its round's arc as the comparison had it, the bench took 3.2 ms in three runs (3.16 to 3.24) over the same 1356 rounds and 1237 hits told, drawing 1086 sparks, the Pbvs' rounds no longer sparking |
| 4 | Prediction (`sim/predict.ts`, `driver.ts`) from `client-core`, after `drive.rs` catches up with the browser's | **Done**: `drive.rs` simulates the neighbours and breaks walls as the browser did, and `predict.rs` reads the hotbar at each replay and keeps the ticks a swimmer is drawn at; the browser runs both inside `ClientSim`, so a replay no longer crosses into the WASM once an input, and the soldier crosses as a `Soldier` of named fields, not a flat array. Measured before and after, in turn, three runs each: `predict.bench.spec.ts` (release WASM) the same or faster in every case (300 replays of 8 inputs of a jeep 11.7 → 9.9 ms, 200 of 60 of the soldier 84.6 → 82.9 ms), and `frame-bench.mjs --scenario drive` a median frame's CPU of 1.5 ms before and 1.3–1.4 ms after |
| 5 | The replica and everyone else's blending from `client-core`, if it measures no slower | **Done**: `client_core::entities` (the browser's `entities/store.ts` and `blending.ts`, and the generated `toGame` and `blend`) on `client_core::replica` (`net/replica.ts`, `replicated.ts`), run as `Others` in `sim-wasm`; a snapshot goes to it as the datagram's bytes, never decoded in JavaScript, and `entities/others.ts` reads what it writes. Over a recorded stream of 300 datagrams from a crowded room (`replica.bench.spec.ts`, release WASM, median of 7 alternate passes), the TypeScript took 70 to 78 ms and the WASM 22 to 23 ms: a datagram received in about 41 µs instead of 190, a frame sampled in about 17 µs instead of 23, with the same entities and fields frame by frame over 600 frames. The whole path as the game now takes it, with what `onSnapshot` reads of each snapshot (the player's own entity, the vehicles, shots and bullets) made into objects too, measured 24 to 26 ms over the same stream: about 49 µs a datagram and 16 to 17 µs a frame. An entity drawn afresh hands out again each component whose numbers are those of the object it had the frame before, as the TypeScript's blend handed on its snapshots' unchanged ones: over the same stream 199 component objects are made a frame where reading every one afresh made 619, at the same 16 to 17 µs a frame. One snapshot is now treated differently: a whole one so late that it is older than all of the 64 held is dropped as one on a baseline not held is, where the TypeScript rebuilt it and handed it on, and its shots were replayed and the prediction reconciled to a scene two seconds old. In the game, `frame-bench.mjs --scenario chaos --people 90 --cars 0` on `umea`, before and after in turn, three runs each, gave a median frame's CPU of 3.0 ms in every run before and 2.9 to 3.0 ms after; the frame's `frame.entities` span, sampling and presenting, took 465 to 473 ms over the 30 s before and 491 to 502 ms after, about 15 µs a frame more, while the decoding and rebuilding the TypeScript did on each snapshot (which that scenario left out, handing the store whole scenes) now costs a quarter of what it did |

## Written twice

| Part | Browser | Quest | Kept together by |
|---|---|---|---|
| Wire messages | `net/codec.ts` over `messages.generated.ts` | `client-core/messages.rs` over `shared::protocol` | The fixture both decode |
| Frames | `net/frames.ts` | `client-core/frames.rs` | Hand |
| Which vehicles' guns fly rounds, and how far | `presenters/guns.ts` (`cannonOf` and the presenters, the ranges named by hand) | `quest/guns.rs` (`bullets`, from each kind's mounts) | Hand; the ranges are the generated constants. Where the rounds go is `client_core::mounted` |
| The heartbeat and respawn countdown | `hud/aim.ts`, `hud.ts` | `client-core/feedback.rs` | Hand: a few lines in the drawing |
| Each kind's model | `render/car.ts`, `heli.ts`, `titan.ts`, `kinds/*` | `quest/models.rs` | Hand; the paint is `looks`, and where a Titan's parts go is `client_core::titan` |
| Turret, wheels and rotors | `render/tank.ts`, `car.ts`, `rotor.ts` and the rest | `quest/turret.rs`, `spin.rs` | Hand; the slide and hatch heads are `looks` |
| Lamps | `presenters/headlights.ts` | `quest/lamps.rs` | Hand; which kinds have them is `looks`, and a Titan's searchlight is `client_core::titan::searchlight` |
| Flinch, hull marks, wear | `render/flinch.ts`, `hullmarks.ts`, `carwear.ts` | `quest/flinch.rs`, `hull.rs`, `wear.rs` | Hand |
| Tyre marks, dust, spray: how they are laid | `render/tyres.ts`, `skidmarks.ts`, `sim/slip.ts` | `quest/tyres.rs`, `vkengine/ruts.rs`, `effects.rs` | The numbers from `looks::tyres` and `KindLook::marks`; `tyre_slip` is the Rust and `slip.ts`'s `tyreSlip` is held to its cases (`slipChecks`, `tyres.spec.ts`); where the wheels are and the particles' spreads by hand |
| Blasts, muzzles, splashes: the particles laid out | `render/explosion.ts`, `effects.ts`, `splash.ts` | `vkengine/effects.rs` | The data from `looks` (`blasts`, `muzzles`, `effects`); the layouts by hand, the Quest's with fewer layers |
| Tracers: how they are laid | `render/trails.ts` over the engine's `ribbons.ts` | `vkengine/streaks.rs` (the hot streak as one strip), `effects.rs` (`wake`, `trail`: the smoke as puffs), `quest/fire.rs` | The ribbons from `looks::tracers`; a streak is as long as its round flies in the ribbon's life, at its own speed; the sheath in `world.wgsl` is checked against `looks` |
| Gibs, blood | `render/gibs.ts`, `gore.ts` | `quest/gibs.rs`, `harm.rs` | Hand |
| The figure's clips | `render/character.ts` | `quest/figures.rs`, `vkengine/rig.rs` | `player.glb` shared; who wears what, the paces, the steps and the gait from `looks::figure`; the blending by hand |
| Ragdolls | `sim/ragdoll.ts`, `render/rigdoll.ts` | `quest/ragdoll.rs` | `sim` shared; the parts, the bones they drive and a killing blow's throw from `looks::ragdolls`; the drawing by hand |
| The ape | `render/ape.ts` | `quest/ape.rs` | Hand |
| Trees and rocks | `render/trees.ts`, `rocks.ts` | `vkengine/trees.rs` | The numbers from `looks::trees`; the shapes built from them by hand, to the same recipe and from the same seeds, so a near crown or a spruce's tiers come out alike; the lighting each client's own |
| The ground's painted cover | `render/terrainmesh.ts` (`paintCover`) | `worldmesh/ground/paint.rs` | The colours and layers from `looks::paint`; the painting by hand, the browser's on a canvas and the Quest's a texel at a time. Painting the browser's through `sim-wasm` was measured and left: on the busiest tiles of `umea` and `vindeln` the Rust took 30 to 150 ms a 1024² tile on one thread natively (17 to 50 ms on four), and WASM has one thread, against 6 to 23 ms on the canvas |
| Clouds | `engine/src/passes/sky.ts` | `vkengine/clouds.rs` | Hand |
| Shaders | `engine/src/**/*.wgsl.ts`, inline WGSL | `vkengine/src/shaders/world.wgsl` | Hand, and meant to differ (one pass on a tiled GPU) |
| HUD, minimap | `hud/*`, `blips.ts` | `quest/wrist.rs` | Hand |
| Settings | `profile.ts`, `settings/` | `quest/menu.rs` | The player colours are checked |
| Engine sound | `sound/enginesynth.ts`, `sim/engine.ts`, `kinds/engines.ts` | `quest/synth.rs`, `revs.rs` | Generated, checked |
| Vehicle sound, sirens, flights, echo | `vehicleaudio.ts` | `quest/engines.rs`, `hum.rs`, `flights.rs`, `echo.rs` | Hand (the Quest's echo is a cheaper one) |
| Sound effects, steps, splashes | `audio.ts`, `events.ts`, `surroundings.ts` | `quest/sound.rs`, `steps.rs`, `splash.rs` | Hand |
| Ambience | `ambience.ts` | `quest/ambience.rs` | Hand |
| Voice chat | `voice.ts` | `quest/voice.rs` | `scripts/voice-check.mjs`, by hand |

## Copies that differ

Found by comparing the two sides:

| What | Browser | Quest | Why |
|---|---|---|---|
| A Titan's paint | Armour and the colour under it | The armour alone | The Quest paints one coat |
| Camouflage (tanks, Strf, Pbv, CB 90, Strv 122) | Patches over a base coat (`render/camo.ts`) | As modelled | The Quest paints one coat |
| Blast particles thinned past | 800 / 1500 | 1500 / 2500 | On purpose: the Quest's particles cost less (`looks::effects::CROWD`) |
| Thrusters' puffs a second | 70 | 46 | On purpose, for the Quest's GPU (`looks::effects::THRUSTER_RATE`) |
| Pieces of tyre marks kept | 4000 | 2048 | On purpose (`looks::tyres::MARKS_KEPT`) |
| Where a wheel meets the ground | Each kind's `WheelLayout` (`slip.ts`); the walker, the hen, the drones, the loiter, the Pak, the mortar, the Titan and the Tupp take the jeep's, and its marks' width | The physics' own axles and springs (`Wheels::of`), the kind's own width | The Quest's are from the physics; the browser's for those kinds are the jeep's stand-in |
| A wheel in the air | Its contact over 0.3 m above the ground | Its wheel hanging over 0.15 m above it | The contacts differ: the browser's at ride height, the Quest's at the spring's full stretch |
| A helicopter's downwash in winter | Dust of the ground under the snow | Snow | Drifted |
| `gore.ts`'s spatter | Three reds | Blood's one | Drifted |
| A blast's particles | A fireball and smoke from the engine's books (flipbooks), 32 sparks, a ring of 12 | Billows, 22 sparks, a ring of 9 | On purpose: two thirds of each layer for the Quest's GPU; the layers' weights, colours and lights are one copy |
| A hot streak with no least width of its own (a bullet's, a rocket's, a torpedo's, a flare's) | Thinner than a pixel far off | Never under 2 pixels | On purpose: one that thin flickers in the headset (`looks::tracers::LEAST_PIXELS`) |
| A tracer's smoke | A ribbon that kinks and spreads by its `wander` | Puffs every 2 m, churned by turbulence | The Quest has no ribbons; the colours, opacity, life, width and drift are the ribbon's |
| A hot streak's taper | To a tenth of its width (a bullet's and a torpedo's a fifth) | To three tenths, in `world.wgsl` | The Quest's core is shaped by a smoothstep, not a hard edge |
| A colour taken to linear light (an outfit, a tree, a rock, the ground) | The sRGB curve | A power of 2.2 | The Quest's shader; darks come out a little darker |
| Where a figure is drawn coarser | 60 m, 120 m | 25 m, 70 m | For the Quest's GPU, as its trees are, though nothing said so before (`looks::figure::LEVELS`) |
| A sidestep's pace | 1.93 m/s walking, 3.74 running | 2.97, 5.6 | On purpose: the Quest turns no legs into the way it goes, so its sidesteps keep the strides' pace (`looks::figure::PACES`) |
| A swimmer's strokes | Against the water, the current taken off | Against the ground | Drifted |
| Sitting down in a seat | Blended into | Snapped to | Drifted |
| Where a tree and a rock are drawn coarser | Trees 80 m and 160 m, rocks 60 m and 150 m | 30 m and 120 m | On purpose: a grove of near trees cost the Quest 1.6 ms (`looks::trees::TREE_LEVELS`, `ROCK_LEVELS`) |
| A tree's and a rock's light | The foliage's own shader: light through the leaves, and sun on rock | The Quest's one ramp for both | Each renderer's own |
| A body's fall | From how it moved, knocked by the server's blow; none for a Kill not yet seen | From its ground speed alone, upward at 0.8 m/s with no Kill seen; a Kill arriving late is laid on the next death; a body first seen dead gets no ragdoll | Drifted |
| Blood pooling under a body | After 1.2 s | After 4 s | Drifted |
| A gib's life | 9 s from the throw | Its flight and 10 s | Drifted |
| A wound pinned on the head | 0.15 m up the head bone | 0.24 m | Drifted |
| Texels a metre of the ground's cover | 4 | 2 | On purpose: a quarter of the memory (`looks::paint::TEXELS_PER_METRE`) |
| A cover's edge | Blended | A texel's step | The Quest paints a texel at a time |
| The shade at a wall's foot | Nine bands, up to 6.4% darker | A smooth fall | The canvas's steps |
| Snow on the ground | `SNOW_COLOR` by the slope, in the shader; the summer cover under it | 0xe9edf2 over everything but car parks, in the texture | Drifted |
| Crater earth | `CRATER_EARTH` | `EARTH`, about half as bright | Drifted |
| A snapshot dropped on a baseline not held | Its shots are lost with it (its rounds are flown) | Its shots are played | The browser's news has no shots for a dropped snapshot; a shot is sent once |
| A vehicle's gun's round into water | Splashes there (`Surroundings.watery`) | Stops with no splash | The Quest's splashes are laid after its gunfire is drawn; where the round stops is `client_core::mounted` |
| An Ion's bolt sparking | Green (`Effects.blasterStrike`) | As a bullet does (`effects::strike`) | Drifted; `mounted::Ended` says which is a bolt |
| A hand gun's round striking | A sniper's round bursts, and water is looked for 0.45 m round it; the rest spark, 0.25 m | Every round sparks alike, 0.25 m | Each client's own effects; where and when it strikes is `client_core::rounds` |
| The limbs of the Titan the player pilots | The server's, blended between snapshots, under the predicted hull | Predicted with the hull (`Driver::limbs`) | The browser's `ClientSim` predicts the fists but does not draw them yet: drawing them changes the gun's sight (`titanSight`), which wants trying in play |

## What one client has and the other does not

### Left out of the Quest on purpose

- The weather (rain, snow, lightning, rainbows, the overcast), and with it rain's drumming and thunder.
- The music.
- The browser's atmosphere passes (god rays, eye adaptation), a material table, and culling in compute.

### Not on the Quest yet

- **On foot:** the item raised to the eye, reloads, the lean, sway and breathing, feet fitted to the ground, skis, golf, the looks' own colours, packs, a parachute's canopy.
- **Vehicles:**
  - A car's paint is its file's, not the server's colour.
  - The towed guns' barrels do not run back: the Quest draws their `gun` node as one shape, though their files now name what runs back `recoil` (`build_guns.py`).
  - A towed gun does not fold for towing, the ship's sail is never set nor her flag streamed, the submarine's periscope does not rise and its lids do not open: the Quest draws each as its file stands.
  - A backpack or parcel lying about does not bob and spin.
  - Glass is opaque.
  - A bullet through a pane does not mark what is behind it.
  - No blood in cars.
  - A Titan's arm is not knocked by the rounds striking it (`Animated::knock`): the Quest's hull marks do not say which part was struck.
- **Blasts:** the tumbling chunks and the fragments that trail smoke (`Blast::chunks`), the shockwave over the ground, and the earth, sparks and fire thrown ahead the way the shell flew (`lean`).
- **In the air:** a golf ball's and a disc's flight and their faint streaks.
- **Guns:** a muzzle's tongue of flame, the brake's jets, the dust it lifts, and the barrel smoking after (`Muzzle::flame`, `brake`, `dust`, `linger`); a blaster's green flash is its light and glow alone.
- **Destruction:**
  - A building that comes down whole has no fall or heap.
  - Placed cubes are not drawn.
  - A crater has no scorch, and what stands by it stays at the old ground.
  - Seams at dug tiles.
- **The ground:** road dust, garden flower beds, asphalt patches and cracks.
- **People:** a zombie's green skin and dirt.
- **Trees and rocks:** a rock tipped and stretched by its place, and its moss, lichen and winter snow; trees swaying in the wind and leaves shivering.
- **Not yet heard or tried on the headset:** sound's second pass, and voice chat (which has no TURN server).

### Only on the Quest

- Holding things by hand: the steering wheel gripped (`quest/wheel.rs`), the cockpit's stick and levers worked by the hands (`quest/cockpit.rs`).
- A grenade thrown by the hand's own swing (`quest/throw.rs`), and a soldier held and torn in the ape's own hands without waiting for the server (`quest/grip.rs`).
- The scopes looked through (`quest/scope.rs`, [QUEST-SCOPES.md](QUEST-SCOPES.md)).
- The wrist (`quest/wrist.rs`), for the browser's HUD and minimap.
