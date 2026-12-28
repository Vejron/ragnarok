# Audio: engines, the ground, footsteps, launches, water, destruction, the world about you, and voice

Each vehicle's engine is made firing by firing on the audio thread, from a description of the real machine, and revs with the driver's throttle through its own gearbox. Under the engine, the wheels, tracks or hull are heard on the ground they roll over. Soldiers' feet are heard on what they step on. Rockets, bombs and grenades are heard leaving and in flight, rounds crack past and strike, and splashes, breaking glass and falling buildings are heard. Players on the same voice channel hear each other everywhere.

## Where sounds come from

- **Recorded:** gunshots, machine guns, the cannon, explosions, splashes, glass, debris, a building coming down, and rounds striking earth or stone. These are CC0 recordings in `client/public/sfx`, made by `tools/sfx/build_sfx.py` and loaded by `client/src/sfx.ts` (`SampleBank`), with the sources in `client/public/sfx/CREDITS.md`. The tank music (`music.ts`) is recorded too.
- **Synthesised one-shots:** everything else in `vehicleaudio.ts` (`burst` and `ping`: filtered noise and gliding tones). Those the Quest makes too (hits, hurts, the shotgun, trees, thuds, crashes, the guns worked, the steps, the blaster and laser, launches, cracks, ricochets and pierces, a door) are recipes in `looks::sounds`, played by `VehicleSounds.recipe`. Every recorded sound also has a synthesised stand-in, played until its file has loaded or if it is missing.
- **On the audio thread:** only the engines and the crunch of the ground (`sound/engine.worklet.ts`).

### Building the recordings

`build_sfx.py` takes each source as an optional flag (`--firearms`, `--explosions`, `--impacts`, `--water`, `--breaking`) and writes only the sounds made from those given. It needs numpy and soundfile, which a throwaway virtualenv provides.

- A splash, a shatter or a fall is cut whole from its first onset (`whole`), not at its next transient as a gunshot is.
- The big splashes and the collapses are slowed and layered over their own low end (`deepen`) for weight.
- A splash is one sharp click over a quieter body of water. Normalised by its peak, as the guns are, the body would barely be heard, so splashes, glass, debris and collapses are normalised by their loudest 50 ms instead (`loud`), with a soft limit on the click.

## The engine

`sound/enginesynth.ts` is the `EngineSynth`, pure numbers with no Web Audio in it:

- **Crank.** The crank turns at `rpm`. Each cylinder fires at its point in the cycle: every other turn for a four-stroke, every turn for a two-stroke.
- **Firing.** A firing is a pressure pulse as strong as the throttle (`load`). It rises in a fraction of a millisecond and dies away over `pulse` ms, with the burn's roughness on it.
  - `imbalance` gives each cylinder a fixed strength of its own, so a V8 burbles below its note.
  - `jitter` varies each firing from the last.
  - `knock` adds a diesel's hard click.
- **Exhaust.** The pulses go down an exhaust pipe `pipe` metres long. The reflection from its open end comes back inverted, so the pipe rings at its odd modes, as strongly as `resonance` lets it. The result is muffled by a low-pass that opens with the revs and the throttle.
- **On top.** The intake's roar comes in time with the strokes, and `mech` adds the valves' tick.
- **Off the throttle.** On the overrun, high in the revs, firings miss and fuel `crackle`s in the pipe.
- **Pistonless layers.** `whine` is a turbo's, a turbine's or an electric motor's, at `whineRatio` times the crank's speed. `roar` is a turbine's exhaust or a rocket.

`crates/looks/src/engines.rs` holds the engines as `SynthSpec`s and each kind's `KindSound`: its engine, how its revs follow its speed, and the filter on its chop. Both clients read it, the browser through `soundOf` in `render/looks.ts`. Among them: `METEOR_V12` (the Centurion's petrol V12: deep, slow to rev, crackling off the throttle), `DIESEL_AND_TURBINE` (the Strv 103's diesel with its gas turbine whining over it), the diesels from `DIESEL_SIX` to `DIESEL_V12`, the petrol fours, sixes and V8, the two-strokes of the snowmobile and snowracer, `ROTARY_NINE` and `RADIAL_SEVEN` for the old planes, `TURBOSHAFT` for the helicopters, `DRONE_MOTORS`, `ROCKET`, the electric motors, `OUTBOARD`, `TWIN_DIESEL_JETS` for the Stridsbåt 90, and the Ion's and the Anvil's engines.

`sound/engine.worklet.ts` runs an `EngineSynth` on the audio thread as the `engine` processor, with `rpm` and `load` as parameters. It also runs a `GritSynth` (`sound/gritsynth.ts`) as the `grit` processor. `sound/worklet.ts` loads them once per context: Vite bundles the worklet through a `?worker&url` import. Until they have loaded, or in a browser without audio worklets, the engine and the crunch are silent and everything else plays.

The Quest synthesises the same engines from the same table, its synths held to the browser's by `crates/quest/src/engines.checks.generated.json`, the browser synths' results, which `UPDATE_QUEST_ENGINES=1` writes (AGENTS.md's edit loop).

## What is heard: `client_core::audible`

What is heard of the vehicles and of what flies is decided in Rust, once, for both clients (`crates/client-core/src/audible.rs`; the browser's through the WASM's `Audible`, the Quest's through `crates/quest/src/engines.rs` and `flights.rs`):

- `audible/revs.rs`: each kind's engine (`Motor`, from the generated table), the revs it turns at (`Revs`), the gas the driver gives (`gas_of`: pulling the stick against the way a vehicle rolls is the brake, not the gas), the ground's layers (`rolling`) and the mix of every layer (`mix_of`).
- `audible/engines.rs`: the vehicles heard, each a `Voice` record a frame, with Doppler on its revs and beat, a plane's blip switch, a hurt engine's dropouts and a wreck's crackles.
- `audible/flights.rs`: rockets, shells and bombs in flight, and sirens, each a `HeldSound` record a frame.

Each frame the browser's vehicles presenter reports every vehicle as its `VehicleFx` (`render/tyres.ts`) measured it: its smoothed velocity, speed along the nose, acceleration, climb, turn, slip, what it rolls on and whether its wheels touch. The projectiles presenter reports what flies and the beacons presenter which sirens sound. `VehicleSounds.hear` then asks for the frame: a record of numbers for each voice to start, tune or stop (`VOICE`, flags in `HEARD`) and for each held sound (`HELD`), which it turns into Web Audio writes.

- **Who is heard.** Vehicles within `HEARING` (160 m), at most `MAX_VOICES` (6), the listener's own first and then the nearest. `audible` keeps a `Revs` per vehicle in earshot, so a vehicle that comes into the nearest six is heard where its revs are; one that leaves earshot is forgotten.
- **The listener's velocity,** for Doppler, is handed in with the ear. The browser's is its seat's vehicle's velocity, or none on foot, since its ear is the camera, which swings round the player as the mouse turns it. The Quest's is how its head moves (`Follow`, a jump past 150 m/s ignored).
- **Chance** (a cut engine's blips, a hurt one's dropouts, a wreck's crackles) comes from one seeded generator. A scrape grinds for `SCRAPE` (0.22 s) after it is reported.
- **Writes are eased.** Each voice's params (the revs and load, every layer's level and filter, a siren's tone, a flight's band) are eased towards their targets with `setTargetAtTime`, and a target is written only once it has moved more than half a percent from the one last written (`Eased`, `RETARGET`). A panner and the listener are moved only where a coordinate changed. Each write is a Web Audio call on the main thread, and writing all of them every frame cost a noticeable share of a busy fight's frames.

### The throttle

The throttle is the driver's. Your own vehicle uses your newest input (`VehicleDriver.throttle`, `client/src/sim/driver.ts`), with no lag. Everyone else's comes on the wire in the `Steer` component's `throttle`, so a tank revving at a standstill is heard by everyone. A helicopter sends its collective there.

## The revs

A kind's `Motor` has its `synth`, its `idle` and `redline` rpm, how many seconds it takes to `spin` up out of gear, and how its revs follow (`name`, `Drive` in `revs.rs`):

- **`gears`.** An automatic gearbox with `shifts`.
  - It lifts off for 0.22 s at each upshift, and the revs fall to the next gear's.
  - Pulling away, the clutch slips, so the revs are the throttle's until the car is a third into first gear.
  - With the wheels spinning or in the air, the engine runs free.
  - Held flat at the redline, the limiter cuts it in a stutter.
- **`cvt`.** A belt drive (snowmobile, snowracer). With the throttle open, the revs leap to where the belt grips and hold there as the speed builds. Let go, they fall back to idle.
- **`electric`.** The revs are in step with the wheels, so it is silent at a standstill.
- **`marine`.** A boat's propeller or waterjet. The throttle sets the revs, and the speed through the water hardly changes them, since a hull rocking on the waves would otherwise wobble the note.
- **`rotary`.** A plane: the revs follow the throttle, whose middle is cruise, and the airspeed. The blip switch cuts the load (`CUT_LEVEL`, with `BLIP_EVERY` blips through it).
- **`rotor`.** A governed turbine. It spools up when the pilot gets in, then holds its speed while the collective changes how hard it works. The blades beat with the rotor's real speed, so a rotor spinning up, drooping, spinning down or autorotating is heard with no engine running.
- **`props`, `flat`.** Drones work harder to climb. A loitering drone and a missile are flat out.
- **`ion`.** An Ion's engines idle while it hovers and rise with the throttle and its speed, under a howl.

## The ground

`client/src/sim/groundsound.ts` hears a `SURFACE_*` as a `Ground` (`groundOf`); `looks::ground` lists the grounds both clients share:

- `tarmac`.
- `gravel`: dirt is the gravel of tracks and farm roads.
- `grass`, `sand` and `mud` (the marsh).
- `snow`: in a winter world, everything off the ploughed roads.
- `ice`: frozen marsh, and frozen lakes when the world's water is iced.
- `water`.

`VehicleFx.ground` is what the wheels last touched, or `water` while a hull sits in open water. A vehicle afloat counts as on the ground, not flying, so a plane down in the water hears the water and not the wind in its wires. A vehicle wholly under the surface (the `SUBMERGED` flag) hears only a low rush of water past it, with no waves to slap it.

`rolling(ground, speed, slip, tracked)` in `revs.rs` gives the layers for each ground:

- **Roll.** A low-pass roar.
- **Grit.** The crunch, made by the `grit` processor as short filtered grains at random moments:
  - gravel: many bright grains;
  - snow: squeaky ones;
  - mud: slow, low, wet ones;
  - water: a wave slapping the hull a few times a second, under the wash along it.

  Spinning wheels churn more grains. A tracked vehicle's crunch is heavier and lower.
- **Squeal.** How much of a skid squeals: all of it on tarmac, a scrub on gravel, nothing on ice or in water.
- **Clank.** How a track's clatter carries: ringing on tarmac and ice, dull on soil and snow, nothing afloat.

A tank turning on the spot squeals its tracks. The layers ease from one ground to the next over a tenth of a second or so, so a road's edge does not click.

## Footsteps

The gait (`client_core::figure::gait`) puts each foot down at a quarter and three quarters of the walk and run cycles, and reports each footfall as its cycle passes those points. There are none on skis, swimming, in the air, down or getting up.

- **Weight.** A step's weight is 0.25 crouched, 0.5 walking and 1 running. A zombie drags its feet down twice a shamble at 0.7.
- **Footing.** `Surroundings.stepGround` (`client/src/surroundings.ts`) says what the foot lands on: water over the ankles is a wade, a foot well above the terrain is on a floor (a house's storey, a deck), and otherwise it is the ground.
- **The sound.** `VehicleSounds.step` plays the heel's thump and what it lands on: a scuff on tarmac, a crunch of grains on gravel and snow, a swish on grass and sand, a squelch in mud, a click on ice, a splash in water, and a hollow knock on a floor. Every step is a little different, and kit rattles at a sprint.
- **Range.** Your own steps are heard in your head. Other people's are heard within 40 m.

## Launches and flight

The server sends no shot for a helicopter's rocket pods, a plane's bomb rack or a thrown grenade, so the client hears them leave when a new projectile first appears (`VehicleSounds.launch`):

- a rocket lights with a rush and a thump;
- a bomb comes off its rack with a clunk;
- a grenade is a pin's click and the swish of the throw.

A guided missile is a vehicle, and is heard leaving when it is first drawn: a Titan's shoulder tubes, and a submarine's, which also blast.

In flight, the four projectiles nearest the listener within 200 m each have a voice (`FlightVoice`): noise through a band-pass, with Doppler from how fast it closes.

- **A rocket's motor** roars.
- **A shell, a cannon round or a mortar bomb** whistles, loud as it comes and faint once past.
- **A dropped bomb's** whistle falls as it comes down.

The three nearest sirens are held the same way (`SirenVoice`): a vehicle's, a two-tone hi-lo, and an airfield's, which wails up and down on its flagpole for 38 s when bombers set out for it, and carries 900 m ([GAME-MODES.md](GAME-MODES.md#what-is-called-out)).

Someone else's round that passes within 6 m of the listener cracks once. `client_core::rounds` (`Rounds::fly`, which both clients run) tests the segment it truly flew each frame, since a round covers 10 to 15 m a frame; the browser hears it in `Events.drawBullets` (`client/src/events.ts`).

## Water

Every splash, whatever made it, goes through `render/splash.ts`, which tells `FxWorld.heard`. So there is one sound for all of them: a vehicle going in (`VehicleFx.splashIn`), a soldier jumping in (`Surroundings.wade`), rounds into water and blasts on it (`watery`), and a span of bridge into the river.

`VehicleSounds.splash` picks by the splash's size:

- under 0.35 m: a quiet `splash_small` that gives way like a step;
- under 0.8 m: `splash_small`, louder (a soldier);
- bigger: `splash_big` at full level, deeper the bigger it is. Every vehicle going in is at least this big.

## Impacts and destruction

- **Rounds striking.** A round, a pellet or a machine-gun round that strikes something heard within 60 m plays `hit_stone` off a road or anything standing above the ground (a wall, a rock), and `hit_dirt` on open ground (`Events.struck`).
- **Glass.** `Glazing` (`render/glazing.ts`) tells `heard` when panes break: one for a round, and one for a blast however many panes went, louder for more.
- **Buildings.** A piece landing on the ground, or a section of wall slamming down flat after toppling, is heard. Small pieces clatter (`debris`). A piece 2 m or more across crashes (`collapse` and a thud). Big landings within 12 m and 0.6 s of each other are one, so a house coming down is a few crashes in a rumble, not one for each piece.
- **Vehicle parts.** A part striking the ground harder than 4 m/s is heard. A shot-off turret thuds, and smaller parts clatter.

### Slots

There are fourteen one-shot slots (`MAX_SHOTS`). Footsteps, impacts, cracks and small splashes never take the last five, so a blast or a gunshot is always heard. A shot from beyond 160 m leaves six free for nearer sounds (`FAR_SPARE`).

## Working a gun

A reload is heard as it is played (see [PEOPLE.md](PEOPLE.md)): `VehicleSounds.handling` synthesises the clicks and clacks of a magazine out and in, a charging handle back and let go, a shell into a tube, a pump, and a revolver's cylinder out and shut, each at its phase of the reload clip, heard to 35 m. Another soldier's are placed where they stand; your own are in your head. A trigger pulled on an empty gun clicks. A recording named `gun_<sound>` in the sound bank is played instead when there is one.

## Far sounds, and the bus

Everything heard in the world goes through one bus (`audioBus` in `audio.ts`): the vehicle sounds, the one-shots, the ambience and the rooster. The bus is a muffle (a low-pass and a level) and one compressor. Music and voice chat bypass it: neither is a sound of the place you are in, and a teammate must be understood from inside a tank.

- **Muffled.** `setMuffle` dulls the world to 1.4 kHz at 70% in a closed seat, and to 380 Hz at 40% with the camera under water. A closed seat is one whose bit is set in its kind's `KindLook::enclosed` (`crates/looks`), read by both clients: the tanks' crews but not their roof gunners, the closed cars and vans, the bus, the submarine, the helicopters' cabins and the like. The listener's own engine, their hits, hurts and door, and the hiss of their skis go to the bus's `dry` side and are never dulled. A vehicle the listener gets into or out of has its voice made again on the right side.
- **Late and dull.** Every positioned one-shot arrives as late as sound takes from it (343 m/s, no cap) through a low-pass that air closes with distance (`airCut`: 18 kHz close by, 1.6 kHz at 500 m, 350 Hz at the floor). This holds for the synthesised sounds as much as the recorded ones.
- **Carried far.** Guns and machine guns (800 m), small blasts (1.1 km), cannon and vehicles blowing up (1.6 km) carry past the 160 m everything else stops at, on a panner that falls away more slowly.
- **The echo off the land.** Part of each far sound goes to a `ConvolverNode` over a made impulse (`echoImpulse`): a tenth of a second of silence, then four separate slaps off tree lines, houses and hills, each later one duller, over a low roll that swells and dies. More of it goes the farther the shot (`echoLevel`), so a fight a kilometre off is heard as late, dull rolling cracks. The impulse holds unit energy in each ear, so `echoLevel` is the echo's loudness against the shot: about a third for the listener's own gun, several times the shot far off. An unscaled impulse, or one that starts as dense bright noise, puts the echo far over the shot and makes a rifle outdoors sound fired inside a steel drum. The Quest's `crates/quest/src/echo.rs` makes the same impulse.

## Ambience

`ambience.ts` is the sound of the world when nobody is shooting. All of it is made from noise and tones, with nothing to load. The game tells it what is about the listener (`Surround`) every frame, and looks round for the costly parts every quarter of a second (`Game.hearSurroundings`):

- the time of day, cloud and rain, from the sky and the weather;
- how wooded it is: standing trees within 30 m, 25 of them making deep forest (`WorldView.treesNear`);
- how near water is, and whether it runs: the water level looked up in rings out to 50 m, and the current where it was found (`Game.nearestWater`). Still water that has frozen over is silent;
- the height above the ground, and whether the soldier is under a roof (the ray up from the head that `roomArm` uses).

| Layer | What it is | When |
|---|---|---|
| Wind | brown noise, its low-pass opening in gusts | always; stronger under cloud, in rain and higher up, less among trees and indoors |
| Leaves | a hiss that brightens in gusts | with the wind, among trees |
| Water | lapping in slow swells, or a steady brighter run for a stream | within 50 m of water |
| Rain | a wide hiss outdoors, a dull drumming on the roof under one | rain |
| Crickets | a made loop of a few chirping crickets in each ear | summer nights, in the open more than in the forest |
| Birds | a falling trill with a flourish, a two-note whistle or a warble, 12 to 55 m off and up in the trees | by day, most at the dawn chorus and again at dusk, more in the forest, few in winter, none in rain |
| Gulls | a few harsh falling cries | by still water by day |
| Owls | a tawny owl's "hoo, hu-hoooo" | at night in the forest |
| Thunder | a crack when near, then a long low roll in swells | each lightning strike, as long after the flash as sound takes |

Each layer runs only while it is heard, and stops its source after five silent seconds, so a quiet scene runs nothing. Under a roof everything outside is dulled to 1.5 kHz.

**Thunder** is the same for every player. Lightning strikes in the weather's slots (`strikeIn` in `render/weather.ts`), and each strike has a distance hashed from its slot (`strikeDistance`, 0.4 to 6 km, most of them far). Its thunder is sent on its way as the flash is seen, and is heard `distance / 343` seconds later. A strike more than two seconds past its thunder (a player who has just joined) is let go.

## Voice chat

Everyone who sets the same voice channel code hears everyone else on it, all the time, anywhere on the map, at full volume. There is no distance falloff and no limit on who is in range.

### Using it

- **The code.** On the settings page (`/settings.html`), under your name and colour, type a 4-character code of letters and digits (e.g. `AB12`). It is stored upper case with the rest of the profile. Leave it empty for no voice. It is read when the game connects, so a change takes effect the next time you join.
- **The microphone** is a toggle: V turns it on and off, or TALK on a touch screen. The first time it is turned on, the browser asks for the microphone. It stays on through death and respawn. Others on the channel are heard whether or not your own microphone is on.
- **The HUD** shows a pill while you are on a channel: `voice AB12 · mic off · V · 2 others`, green while the microphone is on.

### How it works

- The code goes on the session URL with the rest of the profile (`voice=AB12`; `Profile::voice` in `crates/server/src/profile.rs`, `parseVoiceCode` in `client/src/profile.ts`). Anything other than exactly four ASCII letters or digits is dropped, which means no voice.
- The server keeps each player's channel (`Game::voices`). When a player joins with a code, `join_voice` sends an `rtc` of kind `RTC_JOIN` with an empty payload to them for each player already on that code, and to each of those players for the newcomer. It goes on the reliable stream, since a lost introduction would leave a pair deaf to each other for good. A client cannot send `RTC_JOIN`: the session drops any `rtc` of kind above `RTC_ICE`.
- The server relays offers, answers and ICE candidates only between two players on the same code, so nobody off the channel can open a connection to you.
- Each pair on a channel holds one WebRTC connection (a full mesh, `client/src/voice.ts`). The lower entity id offers. A handshake that is not up within 12 s is torn down and tried again. The client keeps its channel mates from `RTC_JOIN` until their `leave`, and forgets them all on a fresh `welcome`, after which the server introduces the channel again.
- Each remote voice plays through a plain gain node straight to the speakers, bypassing the world's bus and its muffle.
- The Quest is on the same channels (`crates/quest/src/voice.rs`, WebRTC and Opus); `node scripts/voice-check.mjs` checks it against Chrome running `voice.ts`.

### Limits

- A full mesh sends your microphone once per channel mate, so upload grows with the channel. Opus voice is about 30 to 50 kbit/s per connection, which is fine for a squad but not for a whole server on one code.
- ICE uses STUN, plus TURN from `VITE_ICE_SERVERS` when set. Two players behind strict NATs with no TURN server cannot hear each other.

## On the Quest

The Quest hears the same world through its own mixer (`crates/quest/src/sound.rs`): engines (`engines.rs`) and things in flight and sirens (`flights.rs`) from `client_core::audible`, guns (`guns.rs`), steps (`steps.rs`), splashes (`splash.rs`), guns worked (`handling.rs`), the echo (`echo.rs`) and the wind, water, birds and crickets (`ambience.rs`). [QUEST.md](QUEST.md) has how.

## Listening without the game

```sh
cd client && npm run build:wasm && ENGINE_WAVS=/some/dir npx vitest run src/__tests__/engine.render.spec.ts --silent=false
```

This writes a WAV for every engine, plus `grounds.wav`, with the revs and the mix the WASM's `Audible` hears. Each engine idles, is blipped twice standing, pulls away flat out through its gears and coasts. Aircraft take off, cruise and blip the switch. `grounds.wav` is a car at 15 m/s over each ground for two seconds. The run prints each file's peak, its loudness second by second and where its energy sits, which is a quick check that nothing is silent, clipped or out of balance.

The specs share a fake Web Audio context, `client/src/__tests__/fakeaudio.ts`.

## Not done

- Levels and tones of the engines and the ambience are first guesses to tune by ear. There are no recordings for the ambience; `sfx.ts` could take them as it does the guns'.
- The mech walker's, hen's and Titan's feet keep their own clanks, thuds and boom, with no ground under them.
- Small actions are silent: a weapon switch, a pickup, a parachute opening, gates, and other players getting into vehicles.
- Deaths, gibs and knockdowns make no sound of their own.
- A round striking a tree is heard as earth.
- The recordings were chosen by their length, loudness and brightness, not by ear.
