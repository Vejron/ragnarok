# The two clients

The game has two clients on the same servers: the browser's (`client/src`, TypeScript, WebGPU) and the Quest 3's (`crates/quest` on `crates/client-core` and `crates/vkengine`, Rust, Vulkan). They play together. This page is where the two are held together: how each part is shared, how the parts still written twice are kept in step, where the copies differ and why, and what one client has that the other does not.

## How a part is shared

From best to worst:

1. **One Rust copy both run.** The Quest calls it natively and the browser through WASM (`crates/sim-wasm`), from a thin TypeScript wrapper.
2. **Rust tables, read by the Quest and generated into JSON for the browser.**
3. **Rust, generated into TypeScript.**
4. **TypeScript, generated into Rust,** or into checks the Rust is held to.
5. **Written twice, by hand.** The Rust names the TS it follows ("as the browser's …"). Held together only where a test reads one side's numbers from the other.

A part moves up this list when it is touched: see [Moving a part](#moving-a-part).

### One copy both run

| Part | The Rust | The browser reaches it through | The Quest |
|---|---|---|---|
| Physics, the soldier's moves and every vehicle's | `crates/sim` | `ClientSim` (`crates/sim-wasm/src/lib.rs`) | natively |
| Tile meshing | `crates/worldmesh` | the tile worker's WASM | `vkengine`'s streaming |
| The cockpit's layout, a Titan's limb bend | `shared::cockpit`, `shared::vehicles::titan::bend` | the WASM | natively |
| A cockpit's and a car's instruments: the dials' printed faces and figures, the screen's attitude, heading, climb and lever, laid out as panels; the panels' shapes and letters and their atlas | `client_core::instruments`, `looks::panel` | `dashMarks`, `speedoMarks`, `panelAtlas` (`crates/sim-wasm/src/instruments.rs`), drawn by `engine/src/passes/panels.ts` (the shader ported from `hud_fs`) | `vkengine::hud` re-exports `looks::panel`; `world.rs` hangs the sheet |
| Prediction: the soldier's and the driven vehicle's, its neighbours simulated beside it and walls it rams broken at once | `client_core::predict`, `client_core::drive` | `ClientSim` (`crates/sim-wasm/src/predict.rs`), wrapped by `sim/predict.ts` and `sim/driver.ts` | `client_core::client`; it draws the holes it predicts (`quest/rams.rs`) |
| Reconnect waits, the server's clock and round trip, whether the session is dead or out of step | `client_core::backoff`, `clock`, `health` | `crates/sim-wasm/src/client.rs`, read by `net/health.ts` | natively |
| What a hit shows: markers, the red flash, the arcs towards whoever fired | `client_core::feedback` | `client.rs` in `sim-wasm`, read by `feedback.ts` | natively |
| Snapshots rebuilt on their baselines; everyone else kept and blended at the render tick by each field's unit | `client_core::replica`, `client_core::entities` | `Others` (`crates/sim-wasm/src/others.rs`) takes the datagram's bytes; `entities/others.ts` reads the numbers back | `Entities::take` each decoded snapshot, `EntityStore::sample` at the render tick, picked out by `client_core::others` |
| The hand guns' rounds in flight, from their `BulletSpawn` to the server's `WEAPON_BULLET` shot | `client_core::rounds`, held in `Entities` | `Others` (`roundsLeaving`, `flyRounds`), drawn and heard by `events.ts` | `Client` has them hear each snapshot; `quest/fire.rs` flies them |
| Rockets, shells and bombs from the vehicle one drives, drawn leaving its drawn barrel | `client_core::shells`, held in `Entities` | `Others` (`carryShell`, `shellGone`), from `presenters/projectiles.ts` | `world.rs`, before `fire.rs` draws them |
| A vehicle's gun's rounds: fired from the muzzle drawn as the gun's counter rises, the arc cast against the client's physics, cut short where the server says one hit | `client_core::mounted` | `Mounted` (`crates/sim-wasm/src/mounted.rs`), drawn by `render/rounds.ts` | fired in `world.rs`, flown in `fire.rs` |
| Vehicles rocking from the blows that land on them | `client_core::flinch` | `Flinch` (`crates/sim-wasm/src/flinch.rs`), through `render/rocking.ts` | `world.rs` |
| A folding machine as drawn (how far it has folded, each part's place, its legs' walk and footfalls, its arms) | `client_core::fold` (`Rig`, `Folder`) | `FoldFrames` (`crates/sim-wasm/src/fold.rs`); `render/skua.ts` only places the model's nodes | `world.rs` |
| A Titan as drawn (limbs, head, the gun's line and barrels, the thrusters' nozzles, footfalls, searchlight), and its fists under mouse and keyboard | `client_core::titan` (`Animated`, `Guard`) | `TitanFrames` and `TitanGuard` (`crates/sim-wasm/src/titan.rs`); `render/titan.ts` only places the model's nodes | `world.rs`; the headset's hands through `fists_from_hands` |
| What is heard of the vehicles and of what flies: which are heard, revs, the mix of layers, Doppler, stutter and crackle, told once a frame as records ([AUDIO.md](AUDIO.md)) | `client_core::audible` (the kinds' engines from `looks::engines`) | `Audible` (`crates/sim-wasm/src/audible.rs`); `vehicleaudio.ts` turns the records into Web Audio writes | `engines.rs` and `world.rs` report, its mixer plays |
| The people's gait, and near the camera (`ik::LAYER_RANGE`) the layer on it: inertia, sway, feet on the ground, the kick, both hands' hold on the weapon ([PEOPLE.md](PEOPLE.md)) | `client_core::figure` (`gait`, `far`, `turns`, `ik`), mixed by `crates/rig` | `People` (`crates/sim-wasm/src/people.rs`), through `render/people.ts`; `character.ts` keeps only the skis and poles | `quest/figures.rs`, told what the server says of each soldier as the browser's `Soldiers` and `Riders` presenters do; feet on `World::ground_at` |
| The parachute over a soldier or an ape: filling, banking, cut away, falling on the ground ([SOLDIER.md](SOLDIER.md#falling-and-the-parachute)) | `client_core::figure::canopy` | the news of `People` (`CANOPY…`; `apeCanopy` for an ape), drawn by `render/canopy.ts` | `chutes.rs`, the player's own included |
| The parachutes over a vehicle that is dropped ([VEHICLES.md](VEHICLES.md#dropped-by-parachute)) | `client_core::cluster` | `Clusters` (`crates/sim-wasm/src/cluster.rs`), drawn by `render/cargochutes.ts` | `chutes.rs` |
| The ragdolls of soldiers and apes: who gets one (up to `looks::ragdolls::CAP`), the throw, freezing, getting up, the bodies laid instead (`Figure::lay`), and their physics (`sim::Ragdolls`) | `client_core::figure::ragdoll` (`Dolls`) | `People` (`fallen`, `kill`, `ragdolls`, `apeFallen`, `apePose`, `apeEase`); `Character.driveRagdoll` and `Ape.driveRagdoll` put the pose on the bones | `quest/figures.rs` (`Dolls::see`, `drive`, `ease`) and `quest/ape.rs` |

### Rust tables

`crates/looks` holds how things look and sound, read by the Quest as it is and generated into `client/src/render/looks.generated.json` (`UPDATE_PARITY=1 cargo test -p looks`), which the browser reads through `render/looks.ts`. Every kind in `VEHICLES` must have a row.

- `looks::kinds`: each kind's paint, gun slide, turret gun's shot, lamps, closed seats (`enclosed`), rotor, propeller or screw, searchlight and tyre mark width.
- `looks::spin`, `gear`, `hull`, `wear`: how fast rotors and propellers turn; how a plane's wheels fold away; the marks on a hull and a blast's soot; a car's wear, and the pieces a wreck throws (`WRECK_PIECES`) and how hard.
- `looks::ground`, `sounds`: the ground as heard; the synthesised one-shots as recipes (the browser plays one when asked, the Quest renders each once at the start).
- `looks::blasts`, `muzzles`, `effects`, `tracers`, `tyres`: each blast's layers, shape and lights, how far one differs from the next (`VARY`), which way it goes (`facing`) and what cooks off in a wreck (`COOK_OFFS`), each gun's muzzle, thrown colours, halos, splashes, blood, the particle budgets each client keeps (`ByClient`), each round's streak and smoke, and what tyres leave.
- `looks::figure`, `ragdolls`: who wears what, held weapons, stride paces, where a figure is drawn coarser; a ragdoll's parts and a killing blow's throw.
- `looks::trees`, `paint`, `prizes`: trees' and rocks' parts and colours, picked by one hash of the place; the ground's painted cover (re-exporting `worldmesh::ground::paint`); a prize's size lying about.

The TypeScript rules that stay are held to cases the Rust writes into the JSON: `enclosedSeat`, `rotorSpeed`, `propSpeed`, `followSpeed`, the engine's `SCAR_*`, `hullHit`, `sootCalibre`, `groundOf` and `surfaceWetness` (`looks.spec.ts`), `tyreSlip` (`tyres.spec.ts`), `pickPerson` (`character.spec.ts`), `treeTurn` and `hashAt` (`rocks.spec.ts`), `layerNoise` (`groundcover.spec.ts`); the tracer's sheath in `world.wgsl` is checked against `looks::tracers`. How each client lays these out in particles is its own: the Quest has fewer and cheaper layers.

### Generated either way

AGENTS.md's "Generated files" table has each command. A test fails when a copy is stale.

- **Rust into TS:** the gameplay constants (`consts.generated.ts`), the item and vehicle tables (`tables.generated.json`) and the wire format (`messages.generated.ts`, `components.generated.ts`, `units.generated.ts`).
- **TS into Rust:** the day and sky and the clouds' checks (`quest-sky.spec.ts`, which `vkengine`'s `clouds.rs` is held to); the ground's height at awkward places (`quest-ground.spec.ts`, which `World::ground_at` is held to bit for bit); each kind's engine and the synths' checks (`quest-engines.spec.ts`); the HUD's icons and letters (`vkengine --example atlas`).

## Rules for new work

- **Logic that draws nothing** (netcode, prediction, what a hit or a round does on the client) is written once in `crates/client-core`. The browser calls it through `sim-wasm`. Do not write it in TS first and port it.
- **A feature is done when both clients have it**, or when this page says why one does not.
- **A number copied between the clients** (a colour, a size, a lifetime, a per-kind table) is checked by a test. Either generate it, or read the other side's source in a test, as `quest/src/menu.rs` does for the player colours (`include_str!` of `client/src/profile.ts`).

## Moving a part

As with `worldmesh`: make the Rust give what the TS did, with the TS spec's cases carried into the Rust tests; export it from `sim-wasm`; point the TS callers at it; delete the TS. While both exist, a parity spec runs them side by side over the same frames and is deleted with the TS. Where the two had differed, settle one rule for both and name it in a Rust test.

A part on the browser's hot path is measured before and after, in turn and several runs each (`client/scripts/frame-bench.mjs`, `mem-bench.mjs`, `load-bench.mjs`; [PERFORMANCE.md](PERFORMANCE.md)), and goes back if it is slower. A part the browser runs every frame should cross into the WASM once a frame, with its numbers in a buffer of the module's memory, not once per entity or per field.

What has moved has measured as fast or faster in the WASM than it was in TypeScript. What is left written twice is drawing, sound and the HUD, merged only where that makes the browser faster or the code simpler.

## Written twice

| Part | Browser | Quest | Kept together by |
|---|---|---|---|
| Wire messages | `net/codec.ts` over `messages.generated.ts` | `client-core/src/messages.rs` over `shared::protocol` | The fixture both decode; `messages.rs`'s test names any `S_*` it misses |
| Frames of the reliable stream | `net/frames.ts` | `client-core/src/frames.rs` | Hand. Only snapshots go to the WASM; framing the reliable messages there would copy each in and out again |
| Which vehicles' guns fly rounds, from where and how far | `presenters/guns.ts` | `quest/guns.rs` (from each kind's mounts) | Hand; the ranges are generated constants, and where the rounds go is `client_core::mounted` |
| The heartbeat and respawn countdown | `hud/aim.ts`, `hud.ts` | `client-core/src/feedback.rs` | Hand: a few lines in the drawing |
| Each kind's model | `render/car.ts`, `heli.ts`, `titan.ts`, `kinds/` | `quest/models.rs` | Hand; the paint is `looks`; `models.rs` fails for a kind whose file it does not name |
| Turret, wheels and rotors | `render/tank.ts`, `runninggear.ts`, `car.ts`, `rotor.ts` and the rest | `quest/turret.rs`, `spin.rs`, `recoil.rs` | Hand; the slide and spin are `looks`, and how far a tracked vehicle's sprocket and idler turn is the `gearing` its model carries, which both read, as both swap its wheels for its `wheel_far` at `looks::tracks::FAR_WHEELS` |
| Where the rear car of a vehicle built of two is, and what it carries | `sim/rear.ts`, `carrier` in `presenters/riders.ts` | `client_core::others::rear_of`, `carrier` | Hand; `bv206.spec.ts` holds the browser's to the physics |
| Lamps | `presenters/headlights.ts` | `quest/lamps.rs` | Hand; which kinds have them and a helicopter's searchlight are `looks`, a Titan's is `client_core::titan::searchlight` |
| Hull marks, wear | `render/hullmarks.ts`, `carwear.ts` | `quest/hull.rs`, `wear.rs` | The numbers from `looks::hull` and `looks::wear`; the drawing by hand |
| Pieces shot off or blown off a wreck | `presenters/wear.ts`, `render/carwear.ts` | `quest/shed.rs`, `wear.rs`, `models.rs` (`Loose`) | The pieces and speeds from `looks::wear`, and every folding part (`Rig::nodes`); which part sheds which node by hand (`sheddable`, `models::shed_by`) |
| Tyre marks, dust, spray | `render/tyres.ts`, `skidmarks.ts`, `sim/slip.ts` | `quest/tyres.rs`, `vkengine/src/ruts.rs`, `effects.rs` | The numbers from `looks::tyres`; where the wheels are and the spreads by hand |
| Blasts, muzzles, splashes: the particles laid out | `render/explosion.ts`, `effects.ts`, `splash.ts` | `vkengine/src/effects.rs` | The data from `looks`; the layouts by hand, the Quest's with fewer layers |
| Tracers: how they are laid | `render/trails.ts` over the engine's `ribbons.ts` | `vkengine/src/streaks.rs`, `effects.rs`, `quest/fire.rs` | The ribbons from `looks::tracers` |
| Gibs, blood | `render/gibs.ts`, `gore.ts` | `quest/gibs.rs`, `harm.rs` | Hand |
| The word for a hit where it counts | `callouts.ts` | `quest/world.rs`, `notice.rs` | The words are `shared::anatomy::CALLED`; the browser lists them with the armour's callouts, the Quest shows them before the eyes |
| What a figure is told, and its drawing | `presenters/people.ts`, `riders.ts`, `bodies.ts`, `events.ts`, `render/character.ts` | `quest/figures.rs`, `world.rs`, `fire.rs` | The gait is one copy; what each client tells it is by hand, the seats stood in read from `kinds/*.ts` by a Quest test |
| The ape | `render/ape.ts` | `quest/ape.rs` | Hand |
| Trees | `render/trees.ts`, `leafspray.ts`, `impostors.ts` | `vkengine/src/trees.rs`, `trees/` | Generated from the browser: `quest-trees.spec.ts` writes its solids, leaf sprays and impostor atlas, and a test holds the Quest's files to them |
| Rocks, and what casts a tree's shadow | `render/rocks.ts`, `trees.ts` | `vkengine/src/trees.rs` | The numbers from `looks::trees`; the shapes by hand to the same recipe and seeds |
| The ground's painted cover | `render/terrainmesh.ts` (`paintCover`) | `worldmesh/src/ground/paint.rs` | The colours and layers from `looks::paint`; the painting by hand. The browser paints on a canvas: the Rust painter, single-threaded in WASM, took several times as long a tile |
| The ground's height under a place | `sim/terrain.ts` (`Terrain.sample`, `heightIn`) | `client-core/src/world.rs` (`World::ground_at`) | Checks generated from the browser's, bit for bit |
| Clouds | `engine/src/passes/sky.ts` | `vkengine/src/clouds.rs` | Checks generated from the browser's: the cloud map byte for byte, the drift within a centimetre |
| Shaders | `engine/src/**/*.wgsl.ts`, inline WGSL | `vkengine/src/shaders/*.slang` | Hand, and meant to differ (one pass on a tiled GPU; grass and bark read from textures worked out once) |
| A battle's flags and emblems | `render/flags.ts`, `presenters/emblems.ts` | `quest/colours.rs` | Which flag is up, how far and how it ripples is `client_core::flag`, one copy; where the emblems are is `looks::emblems`; both draw `battle.glb`. The drawing by hand |
| A battle's front: the bar, the maps' points and vehicles, a side's orders and what threatens it, the side picked, the air drop's button, countdown and mark | `front.ts`, `hud/panels.ts`, `hud/map.ts`, `phone/mapapp.ts`, `App.vue` | `quest/wrist.rs`, `menu.rs` | Hand; what they draw is the `front` message. An order that has not set out yet is dashed in the browser and faint on the Quest, whose bar has a front's halves in a row each. The browser calls the air drop from the phone, the Quest from its menu |
| What is called out to a side of a front | `notices.ts`, `hud/panels.ts` | `quest/world.rs`, `notice.rs` | Hand; the words are the server's (`notice`), the sounds `looks::sounds`' |
| What is painted on an airfield, its lamps and its windsock | `render/airfields.ts`, through `airfieldFittings` | `quest/airfields.rs` | What there is and where is `shared::airfield::fittings`, one copy; the drawing by hand |
| A battle's losses, ranks and insignia | `scoreboard.ts`, `hud/panels.ts`, `hud/paint.ts` | `quest/wrist.rs` | The ranks are `shared::ranks` and the insignia `looks::ranks`, one copy each; the table and the drawing by hand |
| What has just been earned in a battle | `notices.ts`, `hud/panels.ts` | `quest/world.rs`, `notice.rs` | Hand: the browser lists it under the rank, the Quest shows it before the eyes, but for what is worth only 1, as a bot killed. The words are the server's (`earned`) |
| HUD, minimap | `hud/`, `blips.ts` | `quest/wrist.rs` | Hand |
| Settings | `profile.ts`, `settings/` | `quest/menu.rs` | The player colours are checked, and the wrist's outfits are the same list |
| Engine sound | `sound/enginesynth.ts`, `gritsynth.ts` | `quest/synth.rs` | The kinds' engines are one table, `looks::engines`; the synths held by checks generated from the browser's |
| The voices of vehicles, sirens and flights, and the echo | `vehicleaudio.ts` (`Voice`, `FlightVoice`, `SirenVoice`) | `quest/hum.rs`, `flights.rs`, `echo.rs` | The records each voice is told are `client_core::audible`'s, their layout generated from `sim-wasm` (`client/src/sim/layout/`); the voices by hand, the Quest's echo a cheaper one |
| Sound effects, steps, splashes | `audio.ts`, `events.ts`, `surroundings.ts` | `quest/sound.rs`, `steps.rs`, `splash.rs` | The one-shots, the ground underfoot and the closed seats from `looks`; when each plays by hand |
| Ambience | `ambience.ts` | `quest/ambience.rs` | Hand |
| Voice chat | `voice.ts` | `quest/voice.rs` | `node scripts/voice-check.mjs`, by hand |

## Copies that differ

| What | Browser | Quest | Why |
|---|---|---|---|
| The vehicle the player is in, struck | Rocked, but for the Titan its pilot looks out of | Never rocked, though its spring moves on, so it rocks once they leave | On purpose: a rocked hull would shake the view and swing the cabin, the controls in the hands and the gun's sight off the player (`world.rs` `drawn`) |
| A Titan's foot coming down near the player | The view shakes (`Chase.kick`) | Both hands feel it | On purpose: a shaken view makes a headset's wearer sick |
| The listener's velocity, for Doppler (`Audible::hear`) | Their seat's vehicle's, none on foot | How the head moves (`audible::Follow`) | On purpose: the browser's ear is the camera, whose swing round the player is not the listener's motion; the Quest's ear is the head |
| The limbs of the Titan the player pilots | The server's, blended between snapshots, under the predicted hull | Predicted with the hull (`Driver::limbs`) | Drawing the predicted fists changes the gun's sight (`titanSight`), which wants trying in play |
| Camouflage (Strv 104, Strv S, Strv 122, Strf 90, CB 90) | M90 splinters over a base coat (`render/camo.ts`) | One coat, as modelled | The Quest paints one coat |
| Particle budgets: blast particles thinned past, thrusters' puffs a second, tyre mark pieces kept | 800 / 1500; 70; 4000 | 1500 / 2500; 46; 2048 | On purpose, for each GPU (`looks::effects::CROWD`, `THRUSTER_RATE`, `looks::tyres::MARKS_KEPT`) |
| A blast's particles | Books of frames for the fire and smoke, from the side or above; 32 sparks, a skirt of 12, fingers of 3 puffs | Billows; 22 sparks, a skirt of 8, two thirds of the fingers, of 2 puffs | On purpose: two thirds of each layer; the weights, shapes, colours and lights are one copy |
| A hot streak with no least width of its own | Thinner than a pixel far off | Never under 2 pixels | On purpose: one that thin flickers in the headset (`looks::tracers::LEAST_PIXELS`) |
| A tracer's smoke | A ribbon that kinks and spreads by its `wander` | Puffs every 2 m | The Quest has no ribbons; the colours, opacity, life, width and drift are the ribbon's |
| A hot streak's line | The points the round was at, so a shell's bends with its arc | Straight back from the round along the way it is going | The Quest keeps no points; the ribbon's life is too short for the bend to show |
| A hot streak's ends | Square, but for a bullet's rounded head | Round | A square end seen end on is a square of light in the headset |
| Where a wheel meets the ground | Each kind's `WheelLayout` (`slip.ts`); the walkers, drones, guns and the Titan take the jeep's | The physics' own axles and springs (`Wheels::of`) | The browser's for those kinds are a stand-in |
| A wheel in the air | Its contact over 0.3 m above the ground | Hanging over 0.15 m above it | The browser's contact is at ride height, the Quest's at the spring's full stretch |
| A colour taken to linear light | The sRGB curve | A power of 2.2 | The Quest's shader; darks come out a little darker |
| Where a figure is drawn coarser; a far soldier | 60 m and 120 m; posed every few frames past a distance | 25 m and 70 m; every frame | For the Quest's GPU (`looks::figure::LEVELS`); its figures are cheap enough to pose every frame |
| A lost limb or head | Hidden by the gait's scales and places on the bones | Folded away by `gibs::fold` on the joints' matrices | The Quest's pieces are finer (a hand, a foot) and its gibs are thrown from them |
| Where a tree and a rock are drawn coarser | Trees 80 m and 160 m, rocks 60 m and 150 m | Trees 10 m and 30 m, rocks 30 m and 120 m | On purpose, for the Quest's GPU (`looks::trees::TREE_LEVELS`, `ROCK_LEVELS`) |
| Where a building is drawn coarser | Each by itself: whole to 80 m, hollow to 200 m, a shell past that | In blocks of 64 m: whole to 100 m, a shell past that | The Quest has not taken the hollow level (`worldmesh::buildings::levelled_mesh`) |
| Where moss, damp and wear lie on a wall or a roof | From a map of random numbers that repeats every 256 cells (`noise.wgsl.ts`) | Worked out, and never repeating | One read is cheaper than four hashes there; the two agree on the look, not on each patch |
| How a leaf card and an impostor are cut | In every pixel, with a fade between levels | A card's inside in triangles traced from the same picture, its edges by the picture's own outline over it; an impostor in every pixel within 50 m, and past that solid in strips traced round the tree in its picture, with no edge; no fade | On purpose: a shader that discards is shaded in every layer on the Quest's GPU |
| A rock's light | The foliage's own shader | The buildings' | Each renderer's own |
| Texels a metre of the ground's cover; a cover's edge; the shade at a wall's foot | 4; blended; nine bands | 2; a texel's step; a smooth fall | On purpose: a quarter of the memory (`looks::paint::TEXELS_PER_METRE`) |
| A killing blow told after the body is seen dead, for its gibs | Staged as it arrives (`Gore.die`) | Taken only as the body is first seen dead (`gibs::Fates`) | Drifted: the ragdoll's throw is one copy, the gibs' style each client's own |
| Blood pooling under a body; a gib's life; a wound on the head; `gore.ts`'s spatter | After 1.2 s; 9 s; 0.15 m up the head bone; three reds | After 4 s; its flight and 10 s; 0.24 m; blood's one | Drifted |
| Snow: on the ground; under a helicopter's downwash | `SNOW_COLOR` by the slope, in the shader; dust of the ground under it | 0xe9edf2 in the texture, but on car parks; snow | Drifted |
| Crater earth | `CRATER_EARTH` | `EARTH`, about half as bright | Drifted |
| A snapshot dropped on a baseline not held | Its shots are lost with it (its rounds are flown) | Its shots are played | The browser's news has no shots for a dropped snapshot |
| A vehicle's gun's round into water | Splashes (`Surroundings.watery`) | Stops with no splash | The Quest's splashes are laid after its gunfire is drawn |
| A round striking | An Ion's bolt green (`Effects.blasterStrike`); a sniper's or an AT rifle's round bursts, water looked for 0.45 m round it | As a bullet; every round sparks alike, 0.25 m | Each client's own effects |
| The kill feed | 6 s, five lines | 8 s, three lines | On purpose: the wrist is small and read in a glance |

## What one client has and the other does not

### Left out of the Quest on purpose

- The weather (rain, snow, lightning, rainbows, the overcast), and with it rain's drumming and thunder.
- The music.
- The browser's atmosphere passes (god rays, eye adaptation), a material table, and culling in compute.

### Not on the Quest yet

- **On foot:** what the gait says is shown that the Quest does not draw (the magazine leaving the gun and a loose one in the left hand, skis and poles, a golf club and a disc, a pack and a parcel); the looks' own colours.
- **Vehicles:**
  - A car's paint is its file's, not the server's colour.
  - The CB 90 is drawn clean: the browser's weathering (chipped and rusted edges, streaks, dirt in creases; `looks::weathering`, `weathered.wgsl.ts`) is not drawn.
  - The Bv 206's baked surface (its bolts, seams, ambient occlusion and roughness; `render/baked.ts`) is not drawn: the Quest's vertices carry no uvs for it. Its hinges, handles, louvres, grille bars and bolts are in that surface alone, so there it is plain between its doors' and windows' rubber. Nor is the Strf 90's, which alone has its bolts, plate joints, hatch hinges, louvres, grille mesh, ladder and its gun sleeve's ribs; nor the Pbv 302's, which alone has its engine hatches, handles, hinges, lids, slats and the rims of its doors and roof hatches; nor the RG-32's, which alone has its hinges, bolts, wheel studs, tyre tread, grille and basket mesh and the ribs of its cans; nor the Strv 104's, which alone has the joints and bolts of its reactive armour, its clasps, hinges, handles, hatches, louvres, spare links' joints, tow cable and the bands of its gun; nor the Strv S's, which alone has its glacis's ribs, the bars along its sides, its bolts, plate joints, hinges, handles, hatches, louvres, exhaust mesh, spare links' joints, hoses and the bands of its gun; nor the Strv 122's, which alone has the joints and bolts of its skirts and its wedge, its hatches, handles, louvres, fan guards, locker lids, tow cables and the bands of its gun; nor the AMV's, which alone has the joints and bolts of its plates, its lids and rear door's panel, grille mesh, non-slip pads, wheel studs, tyre tread and the bands of its tubes; nor the HIMARS's, which alone has its bolts, rivets, doors and lockers, hinges, grille mesh, wheel studs and tyre tread; nor the transport plane's, which alone has its rivets and panel joints; nor the relief of the Titan's, the Huey's, the Pe-2's, the Camel's and the army jeep's, whose bolts (or rivets), joints, ribs, louvres and grilles are painted there, in the picture of their colours, but not raised.
  - A HIMARS's tube does not smoke after its rocket has gone, and a rocket or missile in flight leaves no exhaust.
  - A tracked vehicle's tracks are a plain band: the browser's moving links (`looks::tracks`, `render/tracks.ts`) need uvs, which the Quest's vertices do not carry.
  - A tracked vehicle's road wheels do not ride up and down, nor do its tracks bend with them (`RunningGear.setHeights`, `BendingTrack`): the Quest draws both as modelled, on a hull that sways the same.
  - A track that is shot off, and the road wheels lost with it (`RunningGear.setOff`, `LaidTrack`), stay on: the Quest's hull sinks and creeps as the browser's does, with everything still drawn on it.
  - The towed guns' barrels do not run back: the Quest draws their `gun` node as one shape, though their files name what runs back `recoil` (`build_guns.py`).
  - A towed gun does not fold for towing, the submarine's periscope does not rise and its lids do not open: the Quest draws each as its file stands.
  - A backpack or parcel lying about does not bob and spin.
  - The bombs a plane has dropped still hang on its racks.
  - A plane's ailerons, elevator and rudder do not move with the stick.
  - A bullet through a pane does not mark what is behind it.
  - No blood in cars.
  - A Skua's thrusters blow nothing from its feet, lifting it or slowing it, and a round leaves no mark on it (its parts have no `hull::Surfaces`).
  - A Titan's arm is not knocked by the rounds striking it (`Animated::knock`): the Quest's hull marks do not say which part was struck.
- **The scoreboard:** the Quest has no list of players, so in a battle only one's own rank is shown, and not how far the next one is.
- **Blasts:** the books of fire and smoke and their views from above, the tumbling chunks and the fragments that trail smoke (`Blast::chunks`), and the shockwave over the ground.
- **In a battle:** the marks in the view over friends and over the enemy's vehicles in sight; the wrist's map has the vehicles.
- **A live grenade:** the red mark over one within 10 m, or towards it when it is out of view (`hud/aim.ts`). Both clients draw its red blink (`looks::tracers::LIVE_GRENADE`).
- **In the air:** a golf ball's and a disc's flight and their faint streaks.
- **Guns:** the flash's cards from the baked book, its star and the glow on the screen (`MuzzleFlashes`, `Muzzle::star`), sparks as lines of light and the embers (`embers`), a muzzle's tongue of flame, the brake's jets, the dust it lifts, and the barrel smoking after (`Muzzle::flame`, `brake`, `dust`, `linger`); a blaster's green flash is its light and glow alone.
- **Destruction:**
  - Placed cubes are not drawn.
  - A crater has no scorch, and what stands by it stays at the old ground. A Titan's footprint is bare earth in the shape of its sole, without the browser's pressed walls, bars and squeezed soil.
  - Seams at dug tiles.
- **Buildings:** what is fitted to them (`Finish::Full` in `worldmesh::buildings`: window bars and sills, gutters and downpipes, parapets, ridge caps, balconies, roof boxes, shop signs, canopies and steps), the soft shade under eaves and in inner corners, and the baked relief of boards, brick and tiles (`worldmesh::surfaces::walls`). The Quest asks for `Finish::Plain` and works its patterns out as flat lines (`walls_look`).
- **Graveyards:** the tombstones (`render/graves.ts`), which stop a soldier there without being seen.
- **The ground:** its grain (`worldmesh::surfaces`: tufts, soil and stones at any distance), of which the Quest has only strokes of grass near the eye; road dust; turf blades and sedge; the forest floor's plants and timber; the gardens' plants and flower beds; wheat stalks and the crop lid; rock detail near the eye.
- **Water:** a river's look (its current, foam, stir and stain), the wave field and wakes, the refined water near the eye, and spray.
- **People:** a zombie's green skin and dirt, and the relief, shine and part of the shade baked for the soldiers' uniform (`player.normal.ktx2`, `player.surface.ktx2`; [PEOPLE.md](PEOPLE.md#the-soldiers-uniform)). Its colours, dye and seams are drawn.
- **Trees and rocks:** a rock tipped and stretched by its place, and its moss, lichen and winter snow; trees swaying in the wind and leaves shivering.
- **Not yet heard or tried on the headset:** sound's second pass, and voice chat (which has no TURN server).

### Only on the Quest

- Holding things by hand: the steering wheel gripped (`quest/wheel.rs`), the cockpit's stick and levers worked by the hands (`quest/cockpit.rs`).
- A grenade thrown by the hand's own swing (`quest/throw.rs`), and a soldier held and torn in the ape's own hands without waiting for the server (`quest/grip.rs`).
- A scope found by putting an eye behind it (`quest/scope.rs`, [QUEST.md](QUEST.md#scopes)); the browser moves the view in behind the lens while aim is held ([PEOPLE.md](PEOPLE.md#scopes)). The sights are one table (`looks::sights`); the lens and its crosshair are drawn twice (`render/scopelens.ts`, `hud_fs`).
- A scope looked through from a vehicle's seat: the browser narrows the whole view under a mask there.
- The wrist (`quest/wrist.rs`), for the browser's HUD and minimap.
