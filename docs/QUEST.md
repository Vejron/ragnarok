# Quest 3: a native client

A second client for the game, built to run natively on a Meta Quest 3, next to the browser client and
playing on the same servers, worlds and protocol. The browser client stays the main one. On a Quest a
browser cannot reach the frame budget: JavaScript and its garbage, no multiview, no foveation, no Space
Warp, and a WebXR/WebGPU binding that is still a draft.

**Where it stands.** The client's game logic without drawing (`crates/client-core`) is built: it joins a
real server over WebTransport, rebuilds its snapshots, predicts the soldier and is put right by the
server, as the browser does. A test drops a native client into the fixture world, lands it and walks it
(below). The tile meshing is Rust, shared with the browser (`crates/worldmesh`). On the headset, phase 0's
spike (`crates/quest`) runs on a Quest 3 at 90 Hz, foveated, with Space Warp (below). The engine
(`crates/vkengine`) draws a world's ground, buildings, sun shadow and the browser's sky and light at any time of day, on a Mac into a PNG and on the
headset in both eyes: Umeå's centre at 90 Hz in about 5 to 6 ms of GPU ([below](#the-engine)).

## The plan

The choices, each made for the fastest frame on the Quest 3's Adreno 740:

| Layer | Choice | Why |
|---|---|---|
| Language | Rust, all of it | `crates/shared` and `crates/sim` run natively, with no bridge |
| XR | OpenXR (`openxr` crate, Meta's loader) | The Quest's native runtime: direct swapchains, late-latched poses, the `XR_FB_*` extensions |
| GPU | Vulkan through `ash`, directly | `wgpu` hides subpasses, transient attachments, multiview, fragment density maps and Space Warp |
| App | `android-activity` (NativeActivity), built by `cargo-ndk` and packaged by `scripts/quest-run.sh` with the SDK's `aapt2`, `zipalign` and `apksigner` | No Java and no Gradle |
| Shaders | WGSL to SPIR-V with `naga` at first, the hot ones rewritten by hand as profiling asks | The existing look on the headset quickly, then tuned |
| Network | `wtransport` on tokio, the messages decoded straight into `shared::protocol` | Built: `crates/client-core` |
| Audio | AAudio through `oboe`, our own mixer and HRTF | |
| UI | egui drawn into textures, shown as OpenXR quad layers | Sharp text that costs no eye pass |

The frame, at 90 Hz (11.1 ms):

- **One render pass** draws both eyes at once (multiview). It is forward-shaded at 4× MSAA, and the
  samples are resolved in the tile. Depth and the multisampled colour are lazily allocated and never stored.
  Tone mapping is the last lines of each fragment shader, written straight to the sRGB eye image, so
  there is no HDR buffer and no full-screen pass at all.
- **Foveation**: `XR_FB_foveation` with a fragment density map.
- **Space Warp** (`XR_FB_space_warp`) is the safety net, not the plan. The first slice must hold 90 Hz without it.
- **Dynamic resolution** from GPU timestamps, about 0.8 to 1.2 of the recommended eye size.
- **A GPU-driven renderer**: one bindless set, mesh and material arenas as in `engine/src/gpu`,
  culling and LOD in compute, and indirect draws.
- **A look cut to the Quest**: a baked sky and ambient light per hour, one near sun shadow cascade and
  the browser's far shadows past it ([Far shadows](#far-shadows)), a
  Gerstner water surface, ASTC textures. None of the atmosphere's god rays or eye adaptation; the
  browser's clouds are there, drawn another way ([Clouds](#clouds)).

The world's meshes (terrain, roads, buildings, water, grass), which the browser makes in TypeScript in
its tile worker (`client/src/render/tileprep.ts`), move to one Rust crate. The Quest runs it natively and
the browser's tile worker runs it as WASM, so there is only ever one copy. Each part moves only when a
test shows the Rust gives what the TypeScript did.

Playing is full motion VR: hands hold and aim the guns, wheels and levers are grabbed, and you walk with the stick.
Aiming a gun from the hand rather than the eye needs the aim ray in the input frame, a protocol change.

The first milestone is a vertical slice: one world, on foot with the AK5, a car, a tank and the
Titan, against a real server, at 90 Hz.

| Phase | What | State |
|---|---|---|
| 0 | A spike on the headset: `ash` + OpenXR, multiview, MSAA resolved in the tile, foveation, Space Warp, measured with OVR Metrics | **Runs** on a Quest 3, foveated, at 90 Hz, with Space Warp measured (below) |
| 1 | `client-core`: the session, replica, clock, health and prediction on foot, natively | **Built**, with the reconnect loop and the rules hash `welcome` names |
| 2 | `worldmesh`: the tile meshing in Rust, shared with the browser through WASM | **Done for the tile worker but the painted cover**: everything `prepareTile` makes is Rust in both clients (below): the terrain mesh and relief map, the ribbons, the water, the buildings whole and hurt, the fences and power lines, and the ground's rasters. The painted cover stays a canvas in the browser. What the main thread places from those (trees, rocks, the grass's and the forest floor's chunks, the gardens' plants) comes with the engine, in phase 3 |
| 3 | The Vulkan engine, on a desktop (MoltenVK) and then on the headset | **Built** and measured on the headset: the arena, culled indirect draws, the ground, buildings and their glass, one shadow cascade, the browser's day baked per quarter hour, roads with their paint and worn paths, water with waves, trees with leafy crowns, rocks, and dynamic resolution ([below](#the-engine)). Left out on purpose, with the reasons below: a material table and culling in compute |
| 4 | VR play for the slice: on foot, the AK5, a car, a tank's sight, the Titan | **Started**: the headset joins a server and the player is a soldier on foot, the controllers are their hands, with a gun that fires from its own muzzle, gunfire and blasts are seen, the others on foot are drawn posed by the soldier's skeleton and clips with what they hold, creatures and vehicles as rigid models, and the player gets into a vehicle, looks out from its seat and drives it, predicted, and trains and fires a tank's gun by its sight, and pilots a Titan with their own hands as its fists ([below](#phase-4-on-foot)) |
| 5 | Sound and menus | **Menus built**: the fetch of a server's files is shown in the headset ([below](#fetching-the-world)), the day is the server's, and [the menu](#the-menu) chooses the name, colour, loadout, turning and voice channel, kept on the headset, joins with them and joins again when they change; the game holds still and silent off the head. **Sound's second pass written** ([Sound](#sound)): engines, vehicles' guns, a cabin's and the water's muffle, the echo, the heartbeat, things in flight and sirens, splashes, steps, guns worked and the ambience, none of it heard on the headset yet. **[Voice chat](#voice-chat) written**: WebRTC with the browsers on the channel, checked against Chrome running the browser's own `voice.ts`, not yet tried on the headset |
| 6 | Holding 90 Hz in the busiest place, 30 minutes without throttling | **No throttling**: 21 minutes at Umeå's centre under fire held 90 fps at thermal status 0 ([Holding 90 Hz](#holding-90-hz)), but on smaller eyes: the GPU's work in a frame is the limit there |
| 7 | Everything else | The weather (rain, snow, lightning, rainbows) and the music are left out of the headset on purpose. Begun: [lamps](#lamps) light the night (headlights, searchlights, fires, and the flashes of muzzles and blasts) |

## Phase 4: on foot

With `--server host:port` the app joins a development server through `client-core`'s `Link` and the
player is a soldier in its game (`crates/quest/src/world.rs`). It fetches the server's world, models
and sounds from it first ([below](#fetching-the-world)). With `--world` instead they fly through a
world pushed over USB alone, as before.

```sh
RAGNAROK_WORLD=worlds/umea/world.msgpack RAGNAROK_PORT=8798 RAGNAROK_BIND=0.0.0.0 RAGNAROK_TRAFFIC=0 RAGNAROK_EMERGENCY=0 cargo run --release -p server
scripts/quest-run.sh --at 300,-520 --server <the Mac's address>:8798
```

- **`RAGNAROK_TRAFFIC=0 RAGNAROK_EMERGENCY=0` keep the world still while the app is worked on**: no
  traffic to drive off in the car one meant to get into, and no police to shoot whoever fires.
- **The server must be reachable and the same.** A development server listens on its own machine
  alone; `RAGNAROK_BIND=0.0.0.0` lets the headset reach it over the network. It must run the rules the
  app was built with (`welcome` checks them, and the world, which the app fetched from it), so build
  both from one checkout. Its certificate is trusted by the hash it serves on the next port up, read anew at
  each connect, since a development server makes a new one every time it starts.
- **`--server <host name>`, with no port, joins the live server** at `https://<host>/transport`. Its
  certificate is checked against Mozilla's roots, built into the client (`webpki-roots`): on the
  headset rustls does not find Android's own, and every certificate was an `UnknownIssuer`. The live
  server must have been deployed from the checkout the app was built from. Its world, models and
  sounds are fetched from it over HTTPS, checked against the same roots.
- **Why there is no session yet is logged** (`link: no session, …`, from `Link::failure`): a
  certificate refused, a server not reached, or one that closed the session as an older build does.
- **The floor of the play area is at the soldier's feet.** The predicted soldier's place, blended
  between ticks, is where the middle of the floor is in the world; the head is wherever it really is
  over that. Leaning and stepping about move the view and not the soldier.
- **The left stick walks the way the head faces**, pressed it runs, and X (on the left controller) jumps. The right stick turns
  the play area in steps of 30°. The right trigger fires, A reloads and B takes the next thing of the
  hotbar in hand ([below](#the-hands-and-the-gun)). Y (on the left controller) gets into the nearest
  vehicle within reach, and out of it ([below](#in-a-seat)). The left stick pressed measures an ape's height again ([APE.md](APE.md)). Inputs are stepped at the server's 60 ticks a second whatever the
  display's rate, four in a frame at most.
- **The menu's "Sticks: Right only" is for a controller whose left stick is broken**: the right
  stick walks and runs (either stick's click runs), the left is not read, and the player turns with
  their body alone. It is kept with the player's other choices, so it is chosen once on a headset.
- **`--at` is asked for as the spawn.** The server uses it if it will do (not in water or a building).
- **The log says how the game stands** once a second: the link, where the soldier is, the round trip,
  the largest correction and the inputs not yet acknowledged.

Measured on a Quest 3 on Wi-Fi against a server on the Mac (2026-12-06): it was welcomed 0.3 s after
starting, dropped under the parachute and landed where it asked to. The round trip was 11 to 15 ms,
corrections under the parachute were under 9 cm and on the ground none, and 5 to 7 inputs waited for
their acknowledgement. The frame held 90 fps with none repeated, and the CPU's share went from 1.0 to
1.3 ms with the prediction in it. Walking with the sticks has not been tried by a person yet.

### Fetching the world

With `--server` the app fetches what it plays from the server it joins, before the world starts
(`fetch` in `crates/quest/src/lib.rs`, `client_core::files`). Nothing but the APK and its settings
goes over USB, and the world is always the one that server runs.

- **The server lists what it hands out at `/files.json`** (`crates/server/src/files.rs`,
  `shared::files`): the world's `world.msgpack`, `tiles/` and `maptiles/`, and the `models/*.glb` and
  `sfx/*.m4a`, each with its FNV hash (the one the manifest gives tiles) and length, made once when
  the server starts. The live server serves them from the client's built files, where the browser
  gets them. A development server serves them itself from the world's directory and
  `client/public`, over plain HTTP on the port after its WebTransport one, where its certificate
  hash is (`Server::files_base`).
- **They are kept in a mirror on the headset**, `files/servers/<host>[_<port>]/`, one for each server:
  the world's files in `world/`, and `models/` and `sfx/` beside it, where `world::run` reads them as
  it did files pushed over USB. A file the mirror has with its listed hash and length is kept; the
  others are fetched, four at once, as `<path>?h=<hash>` (which the live server lets be cached for
  good and sends brotli-compressed), checked against the hash, written beside where they go and moved
  there whole. Files an earlier list had that this one does not are removed.
- **A first fetch is the whole world**, 50 to 110 MB for the worlds in `worlds/`; after that, only what
  a deploy changed. Every start reads and hashes the mirror to know what it has, which costs a moment
  for a big world. The log tells the progress a twentieth at a time
  (`files: 312 of 1840, 120 fetched, 41.0 MB`).
- **The headset shows how it goes** (`crates/quest/src/loading.rs`). The XR session starts first, and
  while the fetch runs on a thread of its own a panel hangs 1.4 m ahead of the eyes over the bare
  sky: from which server, a bar of the files looked at, and how many were fetched and how many
  megabytes. It stays where it was hung as the head glances about, and is hung again in front of
  them once they turn or step well away from it. It is drawn by an engine made for no world, with no
  ground and an arena holding only the trees' shapes, which is let go once the files are all there;
  the world's own engine is then made from the manifest on the same device, into the same
  swapchains. A fetch that fails says why on the panel, broken over three lines at most, until the
  app is closed.
- `cargo run -p quest --example loading -- fetching /tmp/loading.lines` writes the panel for a fetch
  that has got so far (`asking`, `checking`, `fetching` or `failed`), and `cargo run --release -p
  vkengine --example shot -- --panel /tmp/loading.lines` pictures it on the Mac.
- **A server that cannot be reached leaves the mirror as it was**, and the app plays from it if it
  is whole: `welcome` still refuses a world the server no longer runs. With no mirror the app logs why
  and stops.

### The menu

Who the player is and how they turn are chosen in the headset (`crates/quest/src/menu.rs`), as the
browser's settings page has them chosen: a panel 0.9 × 0.82 m hung 1.4 m ahead of the eyes, used with
the right controller as a pointer (a dot where its aim meets the panel, a tick in the hand as it
comes onto something to press) and its trigger.

- **What is chosen**: a name, typed on the panel's own keyboard (the Swedish letters included, a
  word starting with a capital); one of the twelve outfits' colours (`PLAYER_COLORS`, the browser's
  list, which a test holds the Rust's to); what each of the five slots carries at the start of a
  life, a press stepping a slot through the items a player may start with that no other slot holds;
  whether the right stick turns in steps of 30° or 45° or smoothly (2.5 rad/s at most); the
  [voice channel](#voice-chat), four letters and digits typed on a keyboard of its own (*Done*
  shows once all four are in, *No voice* clears it), as the browser's settings page has it; and
  whether the microphone sends while the left hand is held to the mouth or always.
- **They go to the server as the join's query** (`Choices::query`: `ape=1`, the name escaped, the
  colour, the loadout, `--at`'s spawn and the voice channel), and are kept on the headset in
  `choices` beside `settings`, one `name=value` to a line.
- **When it opens**: at the first start, with nothing kept, before the game is joined, its button
  reading *Play*; and in the game with the left controller's menu button. There, a change of name,
  colour, loadout or voice channel offers *Join again as this*, which leaves the session as a player who leaves and
  joins at once with the new query (`Link::rejoin`; the world is forgotten and caught up again as for
  any new session); a change of turning or of how to talk alone takes at once. A test in `native_client.rs` joins a real
  server, joins again as another name and colour, and finds the new player wearing them.
- **The game is held still while it is open**: the sticks and buttons are the menu's, the hands are
  left where they were, and the trigger that pressed something fires nothing until it is let go.
- **Off the head** (the session out of focus, which the system's own menu also does) the game is
  sent nothing pressed, and the sound is hushed, the speakers paused, until the headset is on again.
- **A link that stops** (other rules, or joining again that did not help) opens the menu with why,
  and its *Play* tries again; a session lost and joined again says so for a moment ahead of the eyes.
- `--ride`, `--ape` and `--still` never open it by themselves, since nobody is there to answer it.
  `cargo run -p quest --example menu -- first /tmp/menu.lines` writes the panel (`first`, `changed`,
  `name`, `voice` or `stopped`) for `vkengine`'s `shot --panel` to picture on the Mac.

Not there yet: a ray drawn from the hand to the panel; the panel can stand inside a wall the player
is close to, since it is hidden by what stands in front of it.

### The hands and the gun

On foot the controllers are the soldier's hands (`crates/quest/src/hands.rs`).

- **The arms are the soldier's own outfit**, posed by the same rig as everyone else and drawn as one
  more figure. Every joint but the forearms' and the hands' is drawn down to a point at an elbow, as
  the browser's first person shows the arms alone (`ARMS_ONLY`), so a sleeve ends at the elbow and
  there is no body to look down at. Each arm rides its controller whole: the palm's joint is at
  OpenXR's grip pose, and an empty hand points its fingers the way the aim pose points, thumb on top.
  Nothing bends an elbow towards a shoulder. A controller that is not tracked has no arm.
- **A gun lies along the right controller's aim.** `build_character.py` models each gun along the
  model's own axes in its hold, so the hold's `idle` clip, turned half round, puts the hand round the
  grip and the barrel along the aim pose, with the palm at the grip pose. `BARREL_TIP` tips it down
  from there; it is 0 until someone who has held it says what feels right. The left hand is empty and
  free: it does not hold the handguard yet.
- **The shot leaves the muzzle.** Every tick with a gun in hand the app sends `aim`
  ([NETWORKING.md](NETWORKING.md)): where the `muzzle_<gun>` joint is from the middle of the
  soldier's capsule, and the barrel's heading and climb. The server fires from there along it
  (`held_barrel` in `mechanics/combat.rs`), no further than 2 m from the eye, and from the eye if a
  wall is between the two. The look in the input frames is still the head's, so the body others see
  faces the way the head does. The message is applied when it arrives and an input two ticks later
  (the jitter buffer), so a barrel swung fast is a couple of ticks ahead of the trigger.
- **A gun brought up to the eye is aimed.** While either eye is behind the sights (0.25 to 1.5 m
  back from the muzzle, within 9 cm of a line 8 cm over the barrel) the app holds `BUTTON_ALT`, which
  slows the walk as holding aim does in the browser. It always holds `BUTTON_FIRST_PERSON`.
- **A shot from the hands goes where the barrel points.** The server scatters no shot fired from a
  held barrel, aimed or not, and the barrel's line is sent to a tenth of a milliradian.
- **The sniper rifle and the AK5 have scopes** that magnify four times and twice: a lens on the gun
  that shows the world along the barrel, drawn by a pass of its own
  ([QUEST-SCOPES.md](QUEST-SCOPES.md)).
- **A round fired is felt.** `client-core` hands the frame loop the rounds each snapshot lists, once
  each (`Client::rounds`); one of our own is a 40 ms pulse in the right controller.
- **A round is seen leaving the gun as it is drawn.** The server fires from where its soldier was,
  which is not where the picture has them: someone else is drawn a little in the past, and our own
  soldier a little ahead, so a round drawn from where the server fired it starts beside the gun
  when anyone moves. Each frame notes where every drawn gun's `muzzle_<gun>` joint is
  (`Fire::muzzles`; our own from the hands), and a round leaves from its shooter's muzzle, with its
  flash, and closes on its true line over its first 25 m (`CLOSES` in `client-core/src/rounds.rs`,
  the browser's `bulletLeft`).
- **A grenade is thrown from the hand** (`crates/quest/src/throw.rs`). The trigger closes the hand
  round it and letting the trigger go throws it, the way and about as fast as the hand was moving:
  the controller's own velocity at the fastest of the swing in the last 0.15 s (`SWING_WINDOW`, the
  mean of the fastest three frames running, `SWING_FRAMES`), an ape's by its longer arm (`APE_ARM`),
  times `THROW_GAIN` (3.9, since nothing weighs in a controller: at the 1.3 first tried, hard throws
  on the headset left at 7 to 10 m/s and went 5 to 9 m, and the player asked for three times it). A hand lets go late, as the arm is
  already slowing: thrown at the velocity of the last three frames, every grenade went about 3 m
  however hard it was thrown. The log says each throw's speed and angle (`thrown at`). The app sends the hand as the `aim` message with its `speed` and
  presses fire for one tick; the hand as it let go is sent on for 0.2 s (`LATCHED`), as the press is
  acted on a couple of ticks after the hand that came with it. The server throws from the hand (from
  the eye if a wall is between) at that speed, at most 20 m/s (`GRENADE_THROW_MAX`), so a hand that
  only opens drops it at its feet. A right controller that is not tracked throws along the look, as
  the browser does. The right hand gives a 30 ms tick as it lets go. A rocket already left the
  launcher's muzzle (`muzzle_carl_gustaf`, `muzzle_at_rifle`), and a flare now leaves the pistol's
  along its barrel, with no loft.
- `cargo run -p quest --example arms -- client/public/models/player.glb 2 /tmp/arms.joints` writes the
  arms' joints with the hands held out in front of the chest, and `cargo run --release -p vkengine
  --example shot -- --up 1.6 --pitch -30 --model
  client/public/models/player.glb#body_soldier+weapon_ak5@=/tmp/arms.joints` draws them on the Mac,
  to look at a hold without a headset.

Not there yet: others see the body's usual clips, not where the arms really are. On foot the
player is an ape, so a soldier's crouching, lying down and steadying the gun with the left hand are
not asked for.

### Gunfire

Every gun's rounds are seen in the air, with a flash where one leaves and a spark and dust where it
strikes; rockets, shells and grenades are seen on their way, and what bursts is fire and smoke.

- **`client-core` flies the rounds** (`rounds.rs`, held in `Entities`; the browser runs the same
  copy through `sim-wasm`'s `Others`). The server says where a round left, how fast and on which
  tick, in a few snapshots running, and later where it struck, if it struck anything. `Rounds::hear`
  takes each snapshot's rounds, once each by their ids (the last 256, forgotten with the session),
  and claims the shots that end them, even from a snapshot dropped on a baseline not held. Between
  the two `Rounds::fly` puts it where the server's own stepping has it: `v * dt` a tick, falling
  under a quarter of gravity. A round whose end has been told is flown as far as there and struck
  there; one that strikes nothing is gone when its gun's range runs out. `Rounds::leaving` says,
  once, when a round leaves, unless it is already past its end or range by the first frame to reach
  it; and `fly` says where someone else's round went by the head within 6 m, once, never on its
  first frame. `Client::shots` hands the frame loop each snapshot's other `ShotEvent`s with the
  snapshot's tick, among them the end of a round this client never flew, which strikes where it
  says with nothing drawn on the way.
- **The shots the server flies itself** (a rocket, a shell, a grenade, a bomb: entities with a
  `projectile`) come from `others::in_flight`, blended between two snapshots as everything else is,
  each with the way it is going.
- **A vehicle's machine gun and its 20 or 25 mm cannon send no rounds at all.** The server flies
  each one and only counts it in the gun's component (`turret.shots`, a roof gun's `pintle.shots`,
  a plane's forward guns' `arms.shots`), and says where one hit. `guns::bullets` reads from the
  kind's mounts which of its guns fire such rounds (`Fire::Bullet`) and how far, and each round
  counted is flown from the muzzle it is drawn leaving (`client_core::mounted`, which the browser
  runs too, through `sim-wasm`'s `Mounted` and `render/rounds.ts`): at `BULLET_SPEED`, falling as
  a rifle's round does. Its arc is cast against the client's physics as it leaves, a straight
  piece of 0.05 s at a time (`mounted::arc`, `Physics::cast_ray`, which passes through the firing
  vehicle), so it stops on the first thing it meets (the ground, a building, a tree, another
  vehicle where the newest snapshot has it) and sparks there as it arrives (an autocannon's does
  not, its burst being the server's blast), or at the end of the gun's range. A hit the server tells of (`WEAPON_MG`, `WEAPON_BLASTER`, `WEAPON_AUTOCANNON`, from
  the vehicle) is matched, when the picture reaches it, to the round of that vehicle that is about
  there: one still on its way stops there and sparks as it arrives (an autocannon's does not, its
  burst being a blast, nor one into water), and each hit of a burst takes a round of its own; one
  already past it ends where it is, and the hit sparks at once; one that sparked there on its own
  arc a moment ago is not sparked again; and with none about it sparks at once. The strike is heard when the server says, as the browser hears it.
- **All of it is seen when those who fired are**, at the tick everyone else is drawn at, a little
  behind the newest snapshot. So a round leaves a soldier's gun as they are seen to fire, the word
  of where it struck has nearly always come before the round is drawn there, and a blast waits for
  the picture to reach its snapshot, which is when its shell is seen to arrive. Our own rounds are
  seen that much late too, which on a local network is a frame or two.
- **What is drawn** (`crates/quest/src/fire.rs`): a round's light is a streak
  (`vkengine::streaks`), what is solid is a body, the rest is particles (`vkengine::effects`, the
  browser's `explosion.ts` with about two thirds of each layer):

  | What | Drawn as |
  |---|---|
  | A round in flight, a rifle's or a vehicle's gun's | A streak of light behind it, as long as it has flown and at most as far as it flies in its ribbon's life (`looks::tracers`: a tenth of a second, 28 m at 280 m/s); an Ion's bolt a green one of 0.06 s |
  | A round leaving | A flash and its glow for 0.06 s, three sparks and a wisp of smoke, as big against a rifle's as its gun's flash (`looks::muzzles`: a soldier's by the item, a vehicle's turret gun by its kind), and the gun's light; a walker's beam and a blaster throw their light and a glow of its colour alone |
  | A round striking | A spark where it struck, four more thrown off, and three puffs of dust |
  | A rocket, a torpedo | A streak of 0.3 s of its flight, a torpedo's a long red-orange one of 0.5 s; a rocket leaves 40 puffs of its pale smoke a second behind its motor's light |
  | A tank's shell, a mortar's bomb | A streak of 0.28 s of its flight (39 m at 140 m/s), and a puff of grey smoke every 2 m that stands up to three seconds |
  | A 40 mm round, a Titan's | A streak of 0.16 s of its flight, and thinner smoke that is gone in under a second |
  | A grenade, a bomb | A body: a ball of iron, 5 or 15 cm in radius, and the faint smoke of its wake |
  | A flare | A light, a glare 3 m across, its hot streak, and the pale smoke it leaves hanging where it went up |
  | A blast | A glow, a fireball of billows that cool from yellow to ember red in under a second with a white-hot heart, sparks on arcs (a third bounce), embers, a ring of dust along the ground, dirt that is thrown up and bounces, smoke that stands four seconds and drifts with the wind, and a haze of dust that hangs low after it. The dust and dirt are the ground's own (`Under::of`, `looks::effects::thrown`): asphalt's grey, a track's brown, sand, mud darker the deeper; spray over water, with nothing left hanging. An autocannon's rounds throw theirs in a ragged spray with no haze, and a vehicle going up (`Blast::WRECK`) throws soot and metal under black smoke. A grenade's is some sixty particles; a shell's and a bomb's have more of each layer (`looks::blasts::Blast`, which weapon goes off as which in `WEAPON_BLASTS`). Its flash lights the ground, and its fire burns on in a dimmer, redder light (`FLASH`, `AFTERGLOW`) |

- **A streak is the browser's tracer** (`vkengine::streaks`, its `trails.ts` and `ribbons.ts`),
  drawn from each kind of round's hot ribbon (`looks::tracers`), the browser's colours, brightness and
  widths, and as long as the round flies in the ribbon's life at the speed it is going (a shot's from
  its two snapshots, `InFlight::speed`). It is one quad from the round back to the end of its light, turned to face each eye and as wide as its sheath: a core
  that goes from the head's colour to the tail's and dies away by the square of the way along, in a
  soft sheath of the tail's colour five times as wide and an eighth as bright. Its light is added to
  what is behind it and goes through `tone`, so a core bright enough burns white as the browser's
  does under `whiteHot`, with no bloom in either. The core is never drawn thinner than a few pixels
  (2 for a bullet, 6 for a shell), which is what keeps a round 300 m off from flickering away in the
  headset, and one drawn wider far off than it is is never wider than its ribbon, as the browser's, and each end reaches half its width past its point, so a round coming straight at the
  eyes is still a spot of light. All of a frame's streaks are one draw of at most 1024, after the
  particles, with no `discard` and no depth written. `shot --tracer <name>[:<speed>]` draws one kind
  six ways. The whole strip is turned once, to face the point between the eyes, and how far across it
  a pixel is comes from its metres and the width there: with each end turned for each eye and the
  share worked out at the corners, a tank shell's streak was twisted and its core bent along the
  quad's diagonal. On the headset (2026-12-12) a session of firing a rifle, a Pbv's 20 mm, a
  technical's machine gun and a tank's guns held 90 fps in every second with rounds in the air
  (eight at most); what the streaks alone cost in the eyes' pass has not been measured apart.
- **The engine's bodies glow and are scaled** for the marks of light. `Body::glow` is how many times over a
  body gives off its colour as light, whatever the day shines on it, and one that glows casts no
  shadow. `Body::scale` is its size: it rides in the length of the body's quaternion, which the
  shader's turn multiplies by, so a row is still eight floats.
- **The particles** (`vkengine::particles`) are made for the headset's GPU, not ported from the
  browser's compute pass:
  - *Nothing is simulated.* A particle is written to the GPU once, when it is born: where and how
    fast it started and how it looks over its life, 128 bytes. The vertex shader works out where
    it is from its age. Drag, gravity and the wind are one exponential; a stone's bounces are a
    loop of three hops; the air's churning is a few sines. `particles::place` is the same sums in
    Rust, and a test steps a particle a tenth of a millisecond at a time to check them.
  - *A frame's work is four bytes a particle*: the list of those alive and wide enough to see, the
    furthest first, so each is laid over what is behind it. A dead particle's slot waits three
    frames before it is used again, so the GPU never reads a record being written.
  - *One draw in the eyes' pass*, after the water and the glass: no pass of its own, nothing
    resolved or read back, the depth tested and not written. The colour comes out multiplied by
    its opacity (`Blend::Multiplied`), so smoke, which hides, and light, which only adds, are the
    same pipeline and sort together.
  - *Few pixels, cheaply shaded.* A particle is an octagon, a sixth fewer pixels than a square. Its
    shape is worked out, not read from a texture. The sun through the shadow map, the sky's fill
    and the haze are looked up once a particle, in the vertex shader; a pixel of smoke is rounded
    like a ball against the sun by one dot product, so smoke in a building's shade is dark and
    smoke in the sun has a lit side. One the eye is inside of fades out, so walking through smoke
    is not a wall across the view.
  - The pool holds 4096; a crowded one takes fewer of what an effect asks for (`effects::room`).
  - Measured on the headset: three grenades going off 40 m away, 160 particles at most, added
    0.3 to 0.8 ms to a 7 ms frame, at 90 fps with the eyes' size unchanged.
- `cargo run --release -p vkengine --example shot -- --blast 5:0.3` draws a shell's blast of 5 m
  radius 14 m ahead, 0.3 s after it went off, with a muzzle's flash and a round landing: the way to
  look at an effect on the Mac.
- `cargo run --release -p client-core --example walker -- <world> <host:port> <x,z> fire` is a
  stand-in that holds its rifle's trigger on its way east, and with `grenades` one that throws a
  grenade every second of it, and with `rockets` one that launches a Carl Gustaf's, to have gunfire
  and blasts to look at. With `shoot=<x>,<z>` it stands and fires its rifle at that place, and with
  `shoot=<x>,<z> rockets` it launches at it instead, its three rockets within seconds of landing: a
  parked vehicle to rock, and a second walker standing 6 m from it (which walks back to its place
  when thrown off it) to be knocked down by each blast without being hurt. Run the launcher in a loop
  under `timeout 75` for a fresh soldier with three more each time. Every ten seconds it says where it is and how much shooting it was told
  of: the server puts a soldier whose asked-for place it cannot use (`spawn_usable`) at one of the
  world's own, which may be kilometres away, and the headset's log line counts the rounds it was
  `told of`, so the two together show whether there is anything to see.

Not there yet: a strike leaves no mark but the chips of one's own rounds in a wall ([Destruction](#destruction)), and looks the same on steel as on stone;
a blast throws no solid debris; the wind is a fixed light air, not the game's; particles have no soft edge where they
meet the ground (the depth is not read back).

### In a seat

Y gets into the nearest vehicle within 4 m and out again; the server picks the seat, the one whose
door the soldier stands by or the first that is free.

- **The play area rides with the hull.** `client_core::others::seat` gives the seat our soldier is in
  and where it puts their head in the world, from the hull as `shown` draws it, a little behind the
  newest snapshot. The point of the play area the head was at on sitting down is held at that
  place, and the play area turns as the hull turns about +y, so sitting or standing in the room one
  sits in the seat, leaning moves the view in the cabin, and the cabin does not move round the head.
  The play area also leans and pitches as the hull does (`Seat::orientation` with its heading taken
  out), so the horizon tilts on a slope and over a kerb, and it is level again on getting out.
- **The stick drives.** The stick that walks is the wheel and the pedals (`CarControls::driven` reads
  the same two axes on the server), and X is the handbrake.
- **The hands drive a car** ([COCKPIT.md](COCKPIT.md#cars)). A grip closed on the rim of a car's
  steering wheel takes it, and the wheel turns as far as the hands go round it; let go, it springs
  back and the stick steers again. In a driver's seat with no gun of its own, the right trigger is the
  accelerator and the left the brake and reverse, each as far as it is pulled. The dash's
  speedometer reads the speed, with the figure printed under it, for everyone riding in the car.
- **B switches the lamps** in the driver's seat, as the browser's L does (`BUTTON_LAMP`; the
  server switches them on a fresh press). A is the next seat, and in a seat B leaves the hotbar
  alone. They are seen from inside and by
  everyone ([Lamps](#lamps)).
- **The driven vehicle is predicted** (`client_core::drive`, which the browser runs too through `sim/driver.ts`). In the
  driver's seat the server's own vehicle physics runs on the headset, in the world the soldier is
  predicted in, where the vehicle takes the place of its snapshot solid. Each tick's input drives
  it at once and is kept until acknowledged; each snapshot puts it where the server has it, with
  the exact motion only its driver is sent (`drive`), its damage, fuel and a Titan's feet, and
  drives the unacknowledged inputs again. Several snapshots read in one frame are one such replay.
  The six nearest vehicles within 30 m that can be are simulated beside it, driven as their
  snapshots show or with the handbrake on, so one it rams is shoved rather than standing like a wall.
  What a correction leaves is drawn away at 10 a second, and past 3 m (or six ticks of travel)
  it snaps. The hull is drawn, and the seat taken, from that pose (`others::seat`'s `driven`), and
  the tiles of the world are streamed round the vehicle. The session's health judges a vehicle's
  corrections by its speed, as the browser's does.
- **A wall it rams breaks at once** (`rams.rs`, the browser's `WorldView.rammed` and `forgetRams`).
  The holes the prediction breaks (`Driver::breaches`) are carved into the engine with the dust and
  the pieces thrown from where it hit, and their cells are kept until the server's `Carved` names
  them, which then throws nothing and raises no dust twice. When the prediction gives up on them
  (`Driver::forgotten`), the cells the server never named stand again (`Streamer::mend`); a pane
  they broke stays broken, as in the browser.
- **The car one sits in has no window panes.** The models' panes are a material, `glass`, seen
  through as the browser's are ([Paint, rim light and glass](#paint-rim-light-and-glass)).
  `Model::shape_of` reads a model's panes and the rest of it as two shapes, and the panes of the
  vehicle the player rides in are left out, so they see out unclouded.
- **Y is one press, however long it is held.** The server takes `BUTTON_USE` as a press for every
  tick's input that carries it, so the app sends it with one tick's input alone; held for every
  tick it got in and out again twelve times in a fifth of a second. The button that reloads moves
  to the next free seat while seated, and goes out the same way.
- **A turret and its gun are trained.** A model's `turret` node and the `gun` node under it are
  shapes of their own (`Model::part` takes nodes by what they hang under, `Model::origin` gives
  the point one turns about), and `quest::turret::Lay` places them for the `turret` component's
  yaw and pitch, blended between the two snapshots round the moment drawn the short way round
  (`Shown::turret`), as the browser's `render/tank.ts` turns the one about +y and nods the other about
  +x. That is every model with those nodes: the tanks, the Strf 90, the Pbv, the AMV, the
  technical, the gunship's chin gun. A tank whose turret is shot off has neither.
- **A roof gun is trained too.** A model's `mg` node (the mount, turning about +y) and the `mg_gun`
  under it (nodding about +x) are a `models::Roof` apart from the turret, placed for the `pintle`
  component's yaw and pitch (`Shown::pintle`, blended as the turret is) on what they sit on: on the
  T-55's and the Strv 122's turret they go round with it (`turret::Moved::on_top_of`), and on the
  Stridsbåt 90 they sit on the hull. Whoever works one sits outside, their head turning with the
  turret (`seat_head` with the turret's yaw), and the server lays it on their look from the mount's
  `eye`, as for the browser. A red mark is where its rounds would fall (`others::roof_gun`).
- **A tank's sight.** A sealed crew looks out from 1 m over the turret's pivot (`others::trained`,
  `SEALED_HEAD`), head out of the roof, with the turret turning under them; the play area rides
  with the hull, not the turret, or looking round would turn the view. The gunner, or the driver
  alone in the hull, trains the gun by looking, as the server has it: the input's yaw and pitch
  are the head's, and the server lays the gun on what the look meets from the sight's eye,
  `SIGHT_EYE_UP` over the pivot. Two marks of light are the sight: a yellow one where the look
  from that eye meets the world, and a red one where a round from the gun as it bears now would
  fall, its arc followed through the predicting physics (`fallen`). When the red one has come
  round to the yellow one the gun is laid, and the trigger fires it. A gun on a mount (`Aim::Mount`:
  a technical's, a helicopter's chin or door gun, the Pak's, a plane's rear gun) and a mortar's tube
  (`Aim::Lob`) have the same two marks, the yellow one from the gunner's own eye, since they have no
  sight (`Trained::sighted`). A mortar's tube turns with the look, and the stick that walks (the
  left, or the right with "Right only" sticks) pushed over half way up or down walks its range dial
  (`BUTTON_RANGE_UP` and `_DOWN`, the browser's W and S), until the red mark comes onto the yellow
  one; the wrist tells the range dialled. A red mark the eye cannot see where it lies (a bomb
  comes down behind trees or a rise) is drawn on what hides it, in the line to where it falls
  (`in_sight`), and a round's fall is followed for up to 12 s, which a mortar's steepest lob takes.
  The rays leave out the vehicle ridden, which a gunner's client holds as an obstacle and not as a
  car it simulates: an AMV's mortar turns about a point inside its hull.
- **The gun on the wrist.** In a seat that works a turret or a roof gun, the wrist tells under the
  vehicle's name what the browser's seat gauges do (`wrist::gun`): the round loaded (AP or HE) for a
  gun with two, how far off what the sight is laid on is (or a mortar's dial), a bar of the loading
  since the last round for a gun slower than 0.75 s between rounds (the whole reload when one loaded
  all at once is empty), timed from when the count of its rounds changed (`wrist::Loads`), or else
  of the barrels' heat, and "Jammed". `cargo run -p quest --example wrist -- gunner <out>` writes it.
  The left trigger loads the other kind of round (one `BUTTON_AMMO` press a pull, the browser's Q).
- **Everyone else who rides is drawn in their seat** (`others::riders`, the browser's
  `presenters/riders.ts`): a soldier with no place of their own, `seated` in a vehicle that is drawn,
  plays their hold's `sit` clip alone (`Seen::sitting`), turned with the hull, the model's origin
  `SIT_HEAD` (1.167 m) under and `SIT_HEAD_BACK` behind the point `seat_head` puts their head at, so
  their head lands on it; a mount's seat turns with the turret's yaw. The test measures the clip's
  head against `SIT_HEAD`. An ape sits in the ape's own `sit` clip (`Apes::sit`), turned with the
  hull too, with the middle of its head, 0.1 m along the head from its joint, on that point, and
  what it holds in its right hand along the hull. A crew sealed in (`seat_head` gives none) is not
  drawn, as in the browser. To look at one, park a vehicle with `RAGNAROK_PARK` and run
  `walker … <x,z> ride ape` beside it: it presses use every two seconds once down until it sits.
- **`--ape` is for a headset on a desk too**: once landed the app paddles along on its hands by
  itself. The player is always an ape ([APE.md](APE.md#on-the-quest)): it joins as one, and what
  this document says of the soldier on foot, its arms and its walking, is of an older app.
- **`--ride` is for a headset on a desk**: once landed the app presses Y itself, and in a seat it
  holds the stick ahead and a little to the left for six seconds in every twelve and pulls the
  trigger every four. With `RAGNAROK_PARK=<kind>:<x>,<z>` on the server, which parks a vehicle of
  that kind there, and `--at` beside it, a run gets in, drives off and fires unattended.

- **Flying** (`quest::flying`). The browser flies a helicopter, an aeroplane and the Ion by the
  mouse's look: a helicopter turns to it, and the others fly towards it. In the headset the look is
  the head's, and the cabin turns with the hull, so a look off the nose would turn the craft for
  ever after the look it carries round with it. In the pilot's seat of one (`flying::Way::of`: a
  `Lift::Rotor`, `Wing` or `Fighter`, seat 0), the look sent is the nose's own, moved off it only as
  far as a stick asks, so a stick is a rate, as a real one is, and the head looks round freely.
  Snap and smooth turning are off there.

  | Control | Helicopter | Aeroplane | Ion and Anvil |
  |---|---|---|---|
  | Right stick | The cyclic: ahead, nose down; to the side, bank | The column, the same | Turns the nose: to the side, and ahead for down |
  | Left stick, up and down | Moves the collective at 60% of its travel a second; it stays | Pushed over half way: full throttle, or cut | The throttle, up or down |
  | Left stick, to the side | The pedals | | Pushes it sideways |
  | Left grip held, hand moved up or down | Takes the collective with the hand, 0.3 m for its whole travel | | |
  | Left grip held, hand to the side | The pedals, full at 12 cm | | |
  | Left grip held, hand ahead or back | | Full throttle or cut past 5 cm | |
  | A grip closed on the cockpit's stick or a lever | | | Flies by them ([COCKPIT.md](COCKPIT.md)) |
  | X, and the run button | | Full throttle, and cut (the browser's Space and Shift) | Climb and sink |

  The left grip is a lever that is not there: it ticks in the hand as it closes and opens, it reads
  how far the hand has moved since it closed, along the hull's own axes, and a helicopter's lever
  stays where it is let go. It is how one flies with "Right only" sticks. The pedals' full travel puts the
  look `OVERREACH` (1.1) times as far off the nose as turns it at the tail rotor's fastest; the
  Ion's stick puts it as far off as its fastest turn. An aeroplane let go flies on level along its
  heading, as with no mouse. The helicopter's lever starts as the browser's does
  (`flying::Lever::take`): down on the ground, and at the hover in the air with the rotor turning.
  The wrist tells the pilot of a helicopter where the lever is and how fast the rotor turns, red as
  "Low rotor" when it droops (`wrist::Rotor`; `cargo run -p quest --example wrist -- pilot <out>`).
  A gunner's seat in any of them is trained by looking, as before.
- **Cockpits** (`quest::cockpit`, [COCKPIT.md](COCKPIT.md)). The pilot of the Ion, the Anvil, the
  triplane, the seaplane or a helicopter sits in a cockpit with a stick in the middle, levers to the
  left of the seat and two dials,
  speed and height over the ground, with their figures printed under the needles. A grip closed
  within 12 cm of the stick's handle or a lever's grip takes it, with a tick in the hand. The
  stick moved 10 cm ahead or to the side is the right thumbstick pushed right over, and springs back
  let go; the hand on it fires with its trigger, and its thumbstick is the stick's hat, pushing
  aside and climbing. The lever pushed ahead opens the throttle and stays where it is let go: the
  input sent is the rate that takes the predicted throttle to it. An aeroplane's lever clicks into
  three notches instead, cut, cruise and full, as its throttle has. The Ion and the Anvil also have
  a lift lever beside it, held up to climb and down to sink, which springs back let go; in a
  helicopter that lever is the collective, which stays where it is left, and there is no throttle.
  A helicopter's stick is its cyclic. The thumbsticks still work, and the levers follow what they
  set. Only the pilot sees the cockpit.
- **Boats and the submarine.** A boat (`Lift::Boat`) and the ship (`Lift::Sail`) are driven as a
  car is. A submarine's captain (`flying::Way::Dive`) drives it with the right stick and takes it up
  and down with the left grip held and the hand moved up or down past 5 cm, or the left stick past
  half way (the browser's jump and run; X and the run button still do it); held still it holds its
  depth. Its crew are sealed in, but do not look out from inside the hull: the captain stands on the
  bridge, half a metre over the hatch atop the sail (`others::conning`), and goes under with it; the
  weapons officer looks out of the periscope's head, as the browser's `periscope` rig does, turns it
  by looking round, and fires a missile with the trigger, which they then fly from its nose as a
  drone, by looking. The wrist tells either of them how deep its middle is and whether a missile can
  go from there ("Launch depth", `SUB_LAUNCH_DEPTH`; `cargo run -p quest --example wrist -- captain <out>`).
- **Under the water** the view closes in to the water's murk, as the browser's does
  (`Scene::under_water`, when the middle of the eyes is under the surface, waves and all): the sky is
  the murk, lit as the water's body is from above, without sun or moon, and the haze thickens to
  all but 5% murk at 22 m (`MURK_HAZE`). `cargo run --release -p vkengine --example shot -- --at
  700,-1015 --up 3 --pitch -35 --water under` draws a lake bed in Umeå that way. The surface is not
  drawn from below.

Measured on a Quest 3 (2026-12-06), in a Volvo 240 parked at the spawn: the soldier was in the
driver's seat 2 s after landing, the car drove off, and the frame held 90 fps with the GPU at 6.4 ms,
as on foot. Predicted, with six or seven inputs unacknowledged on a 12 ms round trip, each second's
largest correction was 4 to 23 mm, from standing to 10.6 m/s and into a wall, and the frame's CPU
time was 1.2 ms.

In a tank parked there (kind 2 at 300,-512, which fits; a metre to the side does not), driven
and fired by `--ride`: the turret and barrel followed the head, the round's fall was 0.0 to 0.4 m
from what the look met once the gun had come round, at ranges within the gun's 100 m zero, and
about 100 m short of a look into the sky, as the server leaves it for the gunner to make up. The
frame held 90 fps with the GPU at 7 ms. The tank's corrections reached 0.8 m in the seconds it
fired or ran into a tree: its recoil and what it breaks are not predicted.

Not there yet: the player's own body
and hands are not drawn in a seat, and a rider sits still, neither turning to look nor climbing in and out by the door; nothing is grabbed, the wheel least of all; and the sight has no magnification.

### The Titan

A Titan ([VEHICLES-XIV.md](VEHICLES-XIV.md)) is boarded from between its feet with Y, and its pilot's
own hands are then its fists.

| You | The Titan |
|---|---|
| Move a controller | That fist moves the same way from its shoulder, fifty times as far |
| Squeeze a grip | That hand closes: on a soldier or a vehicle it is on, or into a fist that punches |
| Let go of the grip | It opens: what it held is put down, or thrown if the arm was swinging |
| Right trigger | The cannon in its right fist fires, along its forearm |
| Left trigger | A missile goes up from its left shoulder, and you fly it where you look; the Titan stands meanwhile |
| Stick | Forward and back walk, left and right turn (with two sticks, either turns) |
| A | It leaps; held in the air its thrusters fire |
| X | The searchlight in its visor goes on or off; it shines where you look |
| Duck the head 25 cm | It crouches, which brings its fists to the ground |
| Y | Out again |

- **Every Titan is drawn with its limbs bent** (`client_core::titan::Animated`, which the browser
  runs too, through `sim-wasm`'s `TitanFrames`, one copy for both). The model's torso, head and
  each bone of its arms and legs are shapes of their own (`models::Giant`), and `titan::posed`
  places them: the arms by the shared two-bone `bend` from the shoulder to where the `titan`
  component has each fist, the legs from the hip to the ankle over each foot, the stepping foot
  lifted, the feet flat and pointing as they were put down (`Footing`), the head turned as its
  pilot looks, and the fingers open or closed. Another's limbs are blended between the two
  snapshots round the moment drawn (`Sampled::between`, `Sampled::limbs`). Its thrusters, its
  footfalls and the cannon's muzzle are at the feet and the fist as drawn, where the legs and the
  arm reach.
- **The cockpit** is `TITAN_EYE`, 0.7 m out of the visor (`others::seat`), and the head one looks
  out of is not drawn. On taking the seat the play area is turned so that the pilot faces the way
  the Titan does, and from then on it turns with the hull. It stays level while the Titan leans
  into its walk and its crouch.
- **The hands** (`titan::fists_from_hands`): each controller is
  measured from where the pilot's shoulder is taken to be, 19 cm out from the eyes and 22 cm down,
  along the way their body faced when they took the seat, and that reach times `TITAN_REACH` over
  a 0.6 m arm is asked of the fist from the Titan's shoulder, in its hull's frame. It goes out
  every tick as the `hands` message the browser sends, so the server knows nothing of the headset.
- **The pilot's own fists are predicted.** The fists are part of the vehicle physics the driver's
  prediction already runs (`sim`'s `step_limbs`), so each tick's hands are given to it too
  (`Driver::hands`, `Hand::asked`, which the server now shares) and the fists are drawn from it,
  blended between ticks, with no round trip in what the pilot sees their arms do. A snapshot says
  where the server has the fists but not how fast they go, so a replay of unacknowledged inputs
  must not move them: `Physics::fists` and `set_fists` keep them across it.
- **A fist the server stopped is put right.** The driver keeps where each input left the fists
  (`Driver::fist_history`), and a snapshot's `titan` fists are measured against the prediction as of
  the input it acknowledges. One more than 4 m off (`FIST_PUT_RIGHT`: a swing's hands arrive a few
  ticks before its inputs are acted on, so they differ by a few ticks of travel even when nothing
  stopped it) is moved by as much, at once, with what was predicted after it. A fist stopped by
  another Titan or knocked by a round comes back to where the server has it within a round trip.
- **Whoever is in the pilot's fist is drawn in it.** A soldier the server holds in a Titan's fist
  (`held`) is drawn moved by the gap between the predicted fist and the server's, blended between
  the same two snapshots, so they stay in the hand the pilot sees. A held vehicle is not marked in
  the snapshot, so it is still drawn where the server has it.
- **The cannon** fires along the right forearm, from the fist (`Muzzle::Fist`), on the mount's own
  trigger (`BUTTON_ALT`), so it is aimed by pointing the arm. A red mark of light is where a round
  from it would fall, as a tank's is.
- **The gun kicks** (`Animated::kick`, which the browser's `TitanModel.kick` calls too). Each round
  its `turret` component counts (`guns::Counts::fired`; at most four a frame, `client_core::mounted::MOST_ROUNDS`,
  which `Animated::kick` holds the browser to as well) kicks the fist back towards the elbow, as the
  frame before drew it, at 6 m/s, on a spring of 1.4 Hz that loses 0.3 of each swing, and the arm is
  bent to the fist where it is kicked to from the next frame; the three
  barrels (`barrels_R`, now a shape of their own) come round to the next about the forearm's line,
  most of the way in a tenth of a second. A Titan first seen has fired nothing.
- **Its walk is seen, heard and felt** (`titan::Stomping`, which the browser's `takeSteps` and
  `takeSlam` read too). A foot comes down when its step ends (not into a leap), and is heard as something
  landing at 12 m/s (`Sound::thud`, the browser's synthesised thud). Landing out of the air is heard
  by how fast the hull was coming down; from `TITAN_SLAM_SPEED` (8 m/s) up it booms, and a ring of
  dust runs out along the ground to the slam's radius (20 to 50 m) with a column of it over the spot
  (`effects::slam`, two thirds of the browser's `slamDust`). Its pilot feels each footfall in both
  hands (50 ms at 0.25) and a landing harder (300 ms, from 0.5 up to full for the hardest). The
  view does not shake. While its thrusters fire (`THRUST_LIFT` in its `thrust`) each sole throws a
  jet of flame and smoke straight down, and within 30 m of the ground it blows dust out along it
  (`effects::thrusters`, the browser's `thrusterFlame`, two thirds as many). A foot in water does not
  splash yet.
- **The missiles.** A pull of the left trigger is one `BUTTON_CHUTE` press, which sends up the
  next missile and puts the pilot at its controls ([VEHICLES-XIV.md](VEHICLES-XIV.md)). They are
  flown from its nose (its middle, `others::seat`, as for every drone), and the missile turns to
  where the head looks, so the world does not turn with it as it does with a hull, or it would chase
  the look round: the play area stays as it was and level. When the missile is gone the seat is the
  Titan's again, and the play area is turned to face the way the Titan does, as on boarding. The
  missile itself is not drawn, from inside or by anyone else, until the kinds the browser builds in
  code have models ([Everyone else](#everyone-else)).
- **The searchlight** is the Titan's lamps, switched by X as `BUTTON_LAMP`, a little ahead of the
  eye and below it (`titan::searchlight`). Its beam lights what the head looks at, the pilot's own
  view too: their own Titan's head follows their look at once (`titan::head_turn`, a snapping
  `Gaze`), as the server turns it ([Lamps](#lamps)).
- **Ducking** is the head 25 cm under where it was on taking the seat (up again at 15 cm), sent
  as `BUTTON_CROUCH`.
- **Getting out of a crouched Titan.** Its exit is a point a leg's length under its hull, which
  is under the ground once it crouches or leans, and a pilot set down there fell out of the
  world. The server (`vehicles::exit_position`) now sets nobody down lower than standing on the
  ground, ahead of the Titan or, with its lowered body in the way, behind it or out to a side.
  A headset taken off and put down is a ducked head, so the Titan crouches then.
- **`--ride`** walks to the nearest vehicle before it presses Y (a Titan is boarded from under
  its hull, and a soldier dropped beside one lands on its shoulder), and in a Titan it jabs the
  right fist out once every two seconds and holds the trigger for two seconds in six.

Measured on a Quest 3 (2026-12-06), a Titan parked by the spawn (`RAGNAROK_PARK=30:300,-512`, the
app started 20 m in front of it at `--at 300,-532`) and piloted by `--ride`: it walked under the
hull, boarded, and walked the Titan off at up to 5.8 m/s, jabbing and firing. The frame held 90 fps
with the GPU at 8.1 ms and the CPU at 1.1 ms. Each second's largest correction of the hull was 10
to 14 mm, and the predicted right fist was up to 3 to 4 m ahead of where the newest snapshot had
it in mid jab, which is the round trip the pilot no longer sees.

Not there yet: a vehicle held in the pilot's fist is drawn a round trip behind it; the searchlight's beam is
not drawn in the headset, and no flame or slam lights what is round it; a foot in water does
not splash or wade; the shoulders
are guessed from the head with no calibration.

### Being hit, blood and dying

The server already told the headset all of it, and the app threw it away: `Hit` (to the player it
concerns: dealt or taken, how much, the bearing to where it came from), `Kill`, and the replicated
`Vitals`, `Struck` and the dead and ghost flags. Now the player is told, without a word on the screen:

- **`client_core::feedback`** is the browser's `feedback.ts`: a hit taken is a flash of
  `min(1, 0.3 + amount/60)` gone in 0.65 s and an arc towards its bearing for 1.3 s (six at most), a
  hit dealt a marker for 0.17 s (0.48 s for a kill, hits within 0.45 s adding up), a heartbeat under
  a quarter of the health, and the count of `RESPAWN_TICKS` from when the soldier is seen dead.
  `Client::dead`, `ghost` and `vitals` read the soldier's own state.
- **The overlay** (`Overlay` in `engine.rs`, `overlay_fs` in `world.wgsl`) is one more triangle over
  the whole view, drawn last with no depth test, and only when something of it shows: red in from
  the rim (a hit, the heartbeat), one's own blood in blots low in the view for 4 s after each hit
  that drew it, arcs on a ring 22 degrees from the middle (up is ahead, down is behind), four ticks
  for a shot that landed (larger and red for a kill) where the gun in the hand points
  (`Overlay::aim`, the barrel's way turned into the head's frame; the middle of the view with no gun
  in hand, and nowhere for a gun pointed more than 87 degrees from the look; `--marker right,up` on
  the `shot` example draws it), the dark that closes on the dead with the seconds to rising as a
  digit of seven strokes, and a ghost's pale veil, red while
  `Vitals::block` forbids taking shape. It is placed by angle from where the *head* faces, between
  the two eyes' own forwards: a headset's eyes are turned outwards, and placed by each eye's own
  the arcs and the digit stood in two places at once. So it sits at infinity, the same in both eyes.
  Nothing shakes the view, but the dead sink: over 1.2 s (`DYING`, eased) the play area goes down by
  the height of the ape's middle (`APE_CENTRE`), to an eye over the ground where the body lies, while
  the dark closes in, and it is back at once with the ghost.
- **The hands feel it** (`harm.rs`): both controllers for a hit taken, by how hard (a second haptic
  action, `thump`, bound to both hands), a tick in the firing hand for a shot that landed and a
  longer one for a kill.
- **Blood** (`effects::blood`): drops thrown on along the way the harm was going (`Struck::yaw` is
  where it came from) that fall and lie on the ground, and a red mist, from the part struck as the
  figure is posed, for every soldier in sight whose `Struck::count` changes. `Struck` says where
  on the body from its middle, but the body is drawn where the picture has it and posed by its
  clips, so the wound is put on the struck part's bones (`gibs::wound`: the head, the torso, or the
  limb `Struck::part` names) at the point nearest where the server says, and out from them towards
  it by at most 12 cm. A stain is left on the
  ground past them and a pool where the body comes to rest (a ragdoll once it lies still, 4 s at most), three more thrown round for `DEATH_BLAST` and
  `DEATH_OVERKILL` (`Kill::style`, kept until the body is seen dead). Stains are flat ragged blots,
  bodies of two shapes, wet for 25 s and then dried, gone after 120 s, 160 at most.
- **Bodies come apart** (`gibs.rs`, the browser's `gibs.ts` and `gore.ts`). Each outfit is cut
  at load into ten rigid pieces, the head, the torso and each arm and leg split at the elbow and
  knee, every triangle going to the piece of the joint that moves it most and each piece about its
  own middle. A piece that is lost is folded out of the pose (its joints' matrices made nought) and
  thrown from where the pose had it, tumbling, shedding drops, landing on the ground under it with
  a stain, lying 9 s and shrinking away (60 at most). A headshot (`DEATH_HEAD`) takes the head and
  leaves the neck spraying for 1.6 s; overkill throws every piece; a limb the server says is lost
  (`Limbs`, which a blast or a car takes) is thrown off, and the gun goes with the right hand.
  The dead are thrown the way the blow went (`Kill::yaw`, as a look faces, and `power`), up to
  2.4 m over 0.45 s. One first seen already dead or maimed is drawn so, with nothing thrown.
- **Stumps bleed** (`gibs::Bleeds`, the browser's `bodies.ts` and `gore.drip`). Each limb's stump
  is the top of its upper arm or thigh as the rig was bound, carried by the joint above it, which
  stays with the torso, so it moves with the body. A limb that comes off leaves its stump spraying
  for 2.5 s, hard at first, with a pool under it at the end. While the server says the stump still
  bleeds (`Limbs::lost` above `LIMB_BLEED_SHIFT`), it drips three drops every 0.25 s
  (`effects::drip`, drops with no mist) and the ground under the soldier is spotted every 0.6 s.
  One with no legs left smears the ground as they crawl, a stain every 0.35 m. A bandage stops it.
  The stains' ring holds 160.
- **A round's strike** is earth thrown up (`effects::strike_dirt`) where it ends within 0.4 m of the
  ground, and sparks and chips (`effects::strike`) higher up, the browser's rule without its asphalt.
- **Ghosts** are no longer left out: each is a column of smoke, darker and thicker as it takes shape.
  One's own ghost flies as before, and Y (`BUTTON_USE`) takes shape.

`cargo run --release -p vkengine --example shot -- … --hurt 0.8:-60 --dead 3 --ghost 0` pictures the
overlay on the Mac. To be shot at, `walker`'s `shoot=<x>,<z>` stands where it lands and fires at that
place:

```sh
cargo run --release -p client-core --example walker -- worlds/umea 127.0.0.1:8798 288,-532 shoot=300,-532
```

On the headset, shot by it from 12 m: the hits are told as they land (two to five a second), the
health falls from 150 to nothing in about ten seconds, the view darkens and counts 3, 2, 1, and the
ghost's veil comes, red while the one who shot stands near. 90 fps throughout. In one run at the
smallest eye size (1512 × 1584) the GPU spent 6.6 ms standing unharmed, 7.0 ms as a ghost (the veil
covers the whole view: 0.4 ms), and 8.7 to 9.0 ms while being shot, most of which is the rifle's own
flashes and the dust of its rounds landing at the player's feet, which was there before: under the
veil alone with the shooting going on it was 8.4 ms. The overlay's shader skips what is not shown
(the blood's noise and the arcs' angles cost 1.4 ms more over the whole view before it did).

- **The dead fall as ragdolls** (`ragdoll.rs`, the browser's `sim/ragdoll.ts` and the ragdoll
  half of `render/character.ts`). Someone seen to drop is handed to a ragdoll in the sim's own
  world of eleven jointed capsules (`sim::Ragdolls`, the same Rust the browser runs as WASM), made
  from the pose they died in, with the limbs they have lost left out. The killing blow throws it
  (`Kill::yaw` and `power`): a round knocks the body back, chest first, a headshot snaps the head
  back harder, and a blast or a car adds nothing to how it was moving. It falls on the ground,
  buildings and trees the client's physics has, and once it has lain still for half a second it is
  frozen as it lies and costs nothing until they are up again. Every joint of the rig rides one
  part rigidly, as it did when the ragdoll was made, so what the hand holds goes with the forearm.
  Eight move at once at most; another death freezes the one dead longest. What bleeds from the
  body (its wounds, its stumps, the pool) goes with it, onto the ground under where it lies. Someone first seen
  already dead lies in the crawl's pose, on the ground under them.
- **The knocked down fall as ragdolls too** ([KNOCKDOWN.md](KNOCKDOWN.md)). Someone the server knocks
  down (`STANCE_DOWN`) is handed to a ragdoll made from the pose they were in, set off at the throw the
  server gives them (`Motion`'s knock and rise) and turning head over heels with it, and pulled along
  to where the server has them (`Ragdolls::set_target`), so that getting up does not jump. A knockdown
  gets one only while fewer than eight move; past that they lie in the crawl's pose. Dying while down,
  the ragdoll lets go of them and the killing blow lands on what was already moving. Once they are no
  longer down the ragdoll lets go: they are drawn as it left them for that frame, then get up with
  `getup_back` or `getup_front`, whichever side the chest faces (`ragdoll::lying`), facing the way
  the body lies (on the back away from the head, on the belly towards it), the clip played alone over
  `GETUP_TICKS` (1.1 s) while the look turns nothing (`Figures::rise`), and the first 0.3 s eased from
  where the ragdoll left each joint into the clip's pose (`Dolls::ease`). The player's own knockdown
  does not jolt the view, as the browser's camera does.

Not there yet: a round that ends
in a soldier still throws its sparks beside the blood; no blood on a vehicle's glass from one hit in
a seat; no numbers over what one hits. What is hurt or bleeding, the kills and the count to
rising are on [the wrist](#the-wrist).

### The wrist

What the browser's HUD tells (`client/src/hud/`) is on the back of the left forearm
(`crates/quest/src/wrist.rs`), as a watch is: a panel 14 × 9 cm and the map beside it, which show
when the wrist is turned to the eyes and are gone when it is not, so nothing is fixed in the view.
They fade in between 63° and 41° from square on (`FACING`). The panel's middle is 5 cm out past the
back of the hand and 6 cm back towards the elbow from the controller's grip (`ON_ARM`), reading
along the forearm towards the fingers; the map is beside it, towards the elbow.

- **The body**: a figure of strokes, each part in the colour of what is left of it, white when whole
  and through yellow and orange to red (`partColor` in the browser's `gauges.ts`); a limb lost is
  faint, and a stump still bleeding pulses red.
- **The health**: the torso's points large, with a bar, and the kills and deaths under it, the
  server's totals (`Scores` on joining, then each `Kill`).
- **What is in hand**: a gun's rounds over its magazine, amber at a quarter and red when empty, or how
  many of a thing, and its name; while a reload or a bandage goes on, "Reloading" or "Bandaging" and
  how far it has got. In a seat, the vehicle's name and what is left of its health in its place.
- **The hotbar**: the five slots, each its item's icon (the browser's, `hotbarIcons.ts`) and its
  rounds or count, the one in hand framed and the others dimmed.
- **Over the panel**: anything wrong with the link to the server (connecting, reconnecting and why,
  stopped), then the last three kills for eight seconds each, "killer > victim" with names from
  `Profiles`, those the player was in amber.
- **Dead**, the panel is its top half, with "Dead" and the count to rising; **a ghost**, "Ghost", the
  seconds it has left, and what taking shape waits on: Y, or an enemy near, no ground, or not yet.
- **The map**: a disc 7.2 cm across showing 480 m of the world round the player, from the importer's
  map tiles, the browser's minimap. It is held to the world, as a map is set to the ground: its north
  points to the world's north whichever way the arm is turned (`wrist::north`, from the panel's right
  and up laid over the ground), so what is to the left on the map is to the left in the world. On it
  are the player's arrow, the way the head faces; allies (`allies` in `profile.ts`: the same side,
  not side 0); where anyone else has fired from in the last four seconds, in their outfit's colour,
  one mark for shots close together; and the police and ambulances about that are not wrecks. N
  stands at its rim.

The panel is drawn by the engine's `hud` ([below](#the-engine)) in one instanced draw, after the
particles and before the overlay; it is hidden by what stands in front of it and hides nothing. Its
plates, bars, rings and the figure are shapes at a distance from a segment, their edges smoothed in
the pixel. Its words and icons come from an atlas (`crates/vkengine/src/hud/atlas.generated.png`, 1024
× 384, with its table `glyphs.generated.bin`) that `cargo run -p vkengine --example atlas` makes from
a rounded font (Nunito at weight 750, in `tools/hud/` with its licence, the nearest free face to the
browser's SF Pro Rounded) and the browser's icons:

- A letter is kept as how far each texel is from its edge, 0.5 on it, so the shader draws its edge
  sharp at any size, smoothed over one pixel. It holds printable ASCII, the Nordic and a few other
  letters and signs; anything else is drawn as `?`.
- An icon is kept as its picture, drawn 64 texels across.
- Every cell starts and ends on a whole eight texels, so the atlas's four levels (each half the last,
  made when the engine starts) never blend two cells, and words seen from further off do not shimmer.

A letter or an icon is one mark, where a letter of the earlier font of strokes was about eight: the
`hurt` panel, map and all, is 131 marks.

The map is a mark too. The engine keeps the nine map tiles round the player in a texture of nine
layers (`vkengine::map`, 512 texels square with their smaller levels, 12.6 MB): those of the level
nearest a metre a texel, 512 m across for Umeå, so the 240 m to the map's edge always lies within
them. A tile's layer is its column and row each modulo three, so a step into the next tile replaces
only the three left behind; they are read and decoded (WebP) on a thread of their own. The pixel
finds its tile from where it lies in the world, and is plain paper where the world has no ground or
a tile is not in yet. No pass of its own draws the map: it is read where it is shown.

`quest-run.sh` pushes the world's `maptiles/` with its tiles; without them the wrist has no map.

`cargo run -p quest --example wrist -- hurt /tmp/wrist.lines` writes the panel for a made-up player
(`whole`, `hurt`, `driving`, `gunner`, `dead` or `ghost`) at Umeå's 300, -528 with an ally, a police car and an
enemy's shot about, and `cargo run --release -p vkengine --example shot -- --at 300,-528 --panel
/tmp/wrist.lines` hangs it 40 cm before the eyes on the Mac, its map read from the world's tiles.

Not seen through the lenses yet: whether the smallest words (the 3.4 mm counts under the icons, and
the 4.2 mm feed, where Å's ring is two texels and reads as Ä's dots) can be read at a forearm's
length; where on the arm the panel and the map sit best; from which angle they should show; and
whether the map, held to the world, reads better than one turned the way the player faces. What it
all costs is not measured.

### Sound

`crates/quest/src/sound.rs` plays the browser's recordings (`client/public/sfx`, which
`quest-run.sh` puts in `files/sfx` beside the models) and makes its synthesised sounds the same way
the browser does (`VehicleSounds.burst` and `ping`), once, when the app starts. The recordings are
AAC, decoded by `symphonia` on a thread of their own (all 41 in 60 ms on the headset), so the
world is silent for no longer than that.

| Heard | When | What |
|---|---|---|
| A gunshot | A round leaves a gun, one's own included (`Fire::heard`) | `rifle`, `revolver` or `sniper` by the `ITEM_*`; a shotgun is synthesised |
| A strike | A round ends | `hit_dirt` within 0.4 m of the ground, else `hit_stone`; within 60 m |
| A blast | The picture reaches a `ShotEvent` that bursts | `blast` or `boom` by the weapon, as the browser's `BLAST_OF` |
| A vehicle's gun | Its count of rounds (`turret`, a roof gun's `pintle`, a plane's forward guns' `arms`) goes up since the frame before (`guns.rs`) | `cannon` for a tank (heavy) or an autocannon (lighter, higher), `mg` a twelfth of a second apart for each round of a machine gun, an Ion's or an Anvil's blaster and a walker's laser synthesised; from its muzzle, with a flash there sized to the gun |
| A launch | A rocket, a bomb or a grenade new in the air (`Fire::draw`) | A rocket's motor lighting, a bomb's clunk off its rack, a grenade's swish |
| A round going by | Someone else's round passes within 6 m of the head | A short snap from where it passed nearest (`fire::passing`) |
| A splash | Feet going into the water or out of it on the move, a vehicle driven or dropped in at 1.5 m/s or more after a quarter of a second out, a round ending in the water, or the server's `WEAPON_SPLASH` (`splash.rs`) | The recorded splashes, small or heavy by how big what went in was, deeper the bigger. Each is seen too (`effects::splash`, the browser's `splash.ts`): a crown of droplets thrown higher the harder it came down, and mist after a big one, within 120 m; the rings the browser's water runs out are not drawn |
| A glance | The picture reaches a `WEAPON_RICOCHET`, or a vehicle's hull mark that glanced | A ringing ping, and sparks |
| Armour pierced | A hull mark that went through | A clang, deeper for a shell |
| A turret torn off | The picture reaches a `WEAPON_TURRET` | A deep bang and a groan, in a cannon shell's blast |
| A crash | The picture reaches a `WEAPON_CRASH` | A bump, a crunch or a smash with glass, by the highest speed the vehicle had in the 0.3 s before (`Engines::impact_speed`, the browser's `impactSpeed`) |
| A door | The player gets in or out, alive | A door shutting, in one's own head |
| A step | A soldier's foot comes down where their stride passes a footfall (`figures.rs`, the browser's `FOOTFALLS`), or an ape's hand comes down on something, the player's own among them (`steps.rs`); within 40 m | The browser's `step`, made four ways for each footing: the heel's thump and what it lands on (tarmac's scuff, gravel's crunch, grass, sand, a squelch of mud, snow's squeak, ice, a splash wading, a hollow floor more than 0.35 m over the ground), the kit rattling at a sprint, louder the harder it came down. What the ground is made of is the browser's surface grid (below) |
| A gun worked | A reload runs past the moments its clip has a sound (`handling.rs`, the browser's `RELOAD_SOUNDS`): one's own as far as the server says it has got, another's from when `FLAG_RELOADING` came on; the trigger pulled on an empty gun | A magazine out and in, racked and let go; a shotgun's shells one by one and its pump; a revolver's cylinder; a dry click. Within 35 m, one's own in one's own head |
| A heartbeat | A quarter of health or less, each time the red over the view begins to pulse (1.1 s) | A low lub and a softer dub, in one's own head, louder nearer death. The browser has none |
| Birds, gulls and owls | By the time of day and what is about the listener (`ambience.rs`) | A songbird's trill, whistle or warble, a gull's cries, a tawny owl's hoots, each made a few ways, from 12 to 55 m off round the listener |
| A hit landed | `Hit` dealt | A bright tick in one's own head, with a low thump under it for a kill |
| Harm taken | `Hit` taken | A dull thump in one's own head, harder the more it hurt |

A sound in the world is placed where it was made (`sound::placed`). How late it arrives is fixed
when it starts; how loud it is in each ear and how dull follow the head, since the mixer is told
where the head is each frame (`Sound::listen`) and places every sound again each time it fills the
speakers, gliding its gains over 5 ms so a turn of the head does not click:

- **How loud**: the browser's two panners. A gun or a blast halves each time its distance doubles
  past 12 m and is heard to 800, 1100 or 1600 m; the rest fall away faster and are gone at 160 m.
- **Which side**: equal power between the ears by how far to the right it lies, and it reaches the
  far ear up to 0.65 ms later, which is what the ear places a sound by. Within a metre it draws in
  to the middle, so the gun in one's own hand is not all in one ear.
- **How far**: it starts late by the distance at 343 m/s, and the air takes its highs (the
  browser's `airCut`); one from behind keeps 0.6 of them, since the two ears alone cannot tell
  ahead from behind.
- **What stands between**: in a closed cabin, and more under water, the world outside is heard
  through one second-order low-pass and turned down (the browser's `MUFFLES`: 1400 Hz and 0.7 in a
  cabin, 380 Hz and 0.4 under water), easing into it over 0.12 s. What is in one's own head or seat
  (one's own engine, hits, harm, a door) is never dulled. A seat is a cabin unless its kind's crew
  sit in the open, the seat is on its turning mount (a tank's roof gunner) or it is a drone flown
  from afar (`Muffle::of`); the head is under water below the predicting physics' waves.

A step, a gun worked and a call give way: each starts only while five voices (two for a gun
worked) are left free, so they never keep out a shot.

**What the ground is made of.** The engine's tile worker rasterises each tile's surface as the
browser's physics does (`worldmesh::ground::surface::raster_surface`, a 2 m grid: the covers, the
tracks' ballast, the roads, and water deep enough) when it makes the tile's ground, and keeps it
with the tile drawn (`Streamer::surface_at`). Steps and wheels are heard on it as the browser's
`groundOf` hears it, in a winter world snow off the ploughed roads and ice on the marsh and frozen
lakes.

**The ambience** (`ambience.rs`, the browser's `ambience.ts`): four beds run on the audio thread,
made from noise each sample, and eased to what the game says ten times a second: the wind's roar
(brown noise through a low-pass that opens in a gust, stronger higher over the ground and less in
a wood), the leaves' hiss in a wood, water within 50 m (lapping in slow swells through a low-pass
by a lake, a steady band of noise by a stream running 0.8 m/s or faster), and crickets on summer
nights (a 4 s loop of chirps made at the start). Birds sing by day, most at the dawn chorus at
6:30 and again at dusk, and more in a wood; gulls call by still water by day; owls in a wood at
night. Each call's time is drawn as the browser's are, and it is played from a point round the
listener, 1.75 times as loud as the browser makes it, since the mixer's fall with distance is
steeper than the browser's panner's for calls. What is about the listener is looked for four times
a second: the trees within 30 m (`Streamer::trees_near`, 25 of them a deep forest), the nearest
water in rings out to 50 m and how fast it runs (`Physics::water_flow`), the height over the ground,
and a roof within 12 m overhead, which dulls the beds to 1500 Hz and 0.7 and quietens the calls.
The browser's rain, its drumming on a roof and thunder are left out with the weather, so the wind
blows as under a sky four tenths cloud.

The mixer (`Mixer::fill`) runs in AAudio's callback at 48 kHz, two floats a frame, in bursts of 192
frames (4 ms). It only adds up at most 24 voices and 12 vehicles it is sent over a channel, reading
each ear's place in the samples and a one-pole low-pass, and bends the sum over above 0.7 so it
never clips; nothing in it waits or allocates. A vehicle's voice is made on the game thread and
handed over boxed, and handed back to be let go once it has faded. The log's game line ends with how many sounds were started in the
second and the loudest sample the mixer made.

Measured on the headset being shot at from 12 m: 13 to 21 sounds started a second, the mix's
loudest sample 0.6 to 0.9, and the frame as before (90 fps, 0 repeated).

**Vehicles.** Every running vehicle within 160 m is heard as the browser hears it
(`vehicleaudio.ts`), the six nearest at once with the one the player sits in first, heard in their
own head. Four parts, each the browser's ported:

- **The table** (`engines.generated.json`): each kind's engine (how many cylinders fire and how,
  its pipe, its whine and roar, its revs, gears and top speed) and its chop's filter, written from
  `client/src/kinds/` by `client/src/__tests__/quest-engines.spec.ts`
  (`UPDATE_QUEST_ENGINES=1 npx vitest run src/__tests__/quest-engines.spec.ts`).
- **The synths** (`synth.rs`): `EngineSynth` (a pressure pulse each firing rung through a resonant
  pipe, with intake, valves, pops, whine, roar and an Ion's howl) and `GritSynth` (the crunch
  under the wheels), in `f64` as the browser's numbers are.
- **The revs and the mix** (`revs.rs`): `Revs` (an automatic gearbox, a snowmobile's belt, a
  governed rotor, a plane's propeller and so on) and `mixOf` with `rolling` (squeal, the ground's
  roll, the tracks' clatter, the blades' beat, a dying engine's hiss, a bad wheel's rattle).
- **The voice** (`hum.rs`), on the audio thread: the engine and the grit with the browser's noise
  layers round them (state-variable filters in place of Web Audio's biquads), eased to what it is
  told each frame. `engines.rs` follows each vehicle from where it is drawn, as `VehicleFx` does
  (its smoothed speed along the nose, acceleration, climb and turn), works out its Doppler shift
  against the listener's own motion, cuts a plane's engine on its blip switch, stutters a badly
  hurt one and crackles a burning wreck.

The browser's own results for the same inputs (`engines.checks.generated.json`: engines rendered
sample by sample, grit, and the revs and mix of a car pulling away through its gears, a snowmobile,
a tank turning on the spot, a helicopter, a plane on its blip switch, a boat, a submarine and an
engine switched off) hold the port to it: the synths within 1e-4 a sample, the revs and every
layer of the mix within 0.1%. Six engines take 8 ms of one of the Mac's cores a second of sound.

What a vehicle rolls on is water when it floats, and otherwise the ground's surface under its
middle (the browser hears each wheel's). Nothing grinds when a vehicle scrapes along a wall. A closed cabin dulls the vehicles outside, not the one
sat in. Not heard on the
headset yet.

**Held sounds** (`flights.rs`): what lasts while its source does, as the browser's `FlightVoice`
and `SirenVoice`. The four nearest things in flight within 200 m are heard: a rocket's or a
torpedo's motor as wide noise, a shell's whistle mostly as it comes, and a falling bomb's whistle
dropping with it, each noise through a band-pass whose pitch the closing speed shifts. The three
nearest sirens within 250 m (a police car's, an ambulance's, a police van's or helicopter's, while
`FLAG_SIREN` is on) sound the hi-lo, 435 and 580 Hz for 0.55 s each. The game thread follows each
one's speed from where it is drawn and tells the mixer each frame; a held sound fades out over
0.04 s once let go.

**The echo** (`echo.rs`): a gunshot, a blast or a cannon (a sound heard past 160 m) is also heard
off the land, more so the farther it is (the browser's `echoLevel`). The browser convolves it with
a 2.2 s impulse; that would cost the audio thread too much, so the echo is made from the impulse's
parts: four slaps 0.13, 0.31, 0.58 and 1.02 s on, each duller, a little apart between the ears
and smeared by three all-passes, and under them a roll from 0.1 s on that darkens and dies as
`exp(-2.4 t)` (four delay lines mixed by a Hadamard matrix, with a low-pass in the loop). Each
part holds the share of the energy it has in the browser's impulse (the slaps 49, 18, 15 and 11 %,
the roll 7 %), and the whole has unit energy in each ear, as the browser's does. It rests once
three seconds pass with nothing sent to it.

Not there yet: a robot rooster's charging eyes; a marsh's pools splashing underfoot. Weather's sounds (rain, thunder)
are left out with the weather itself ([phase 7](#the-plan)), and the music is left out on the Quest. None of the sounds of this pass (the
muffle, the echo, the heartbeat, flights and sirens, splashes, steps, the gun worked, the
ambience) has been heard on the headset yet.

### Voice chat

The headset talks with the browsers on its voice channel (`crates/quest/src/voice.rs`) the way the
browser's `voice.ts` does, so the two hear each other: everyone who joined with the same channel code
hears everyone else on it, wherever they are on the map, at full volume. The server introduces the
players on a channel to each other (`RTC_JOIN`) and relays their signalling (`Rtc`, on the client's
own reliable stream); each pair then holds a WebRTC connection of its own, so the voice goes peer to
peer and never through the server. Nothing on the server or in the browser changed for it.

- **WebRTC is webrtc-rs** (the `webrtc` crate, 0.21, pure Rust, on the app's tokio runtime) and the
  voice **Opus** (`opus-pure`, pure Rust, no C to build for Android): one channel at 48 kHz in 20 ms
  frames at 32 kbit/s, with in-band FEC, offered as payload type 111 as browsers offer it.
- **The handshake is the browser's**: the lower id offers and the higher answers; an offer on a live
  connection starts it afresh; a connection not up in 12 s is torn down and the offerer tries again;
  a player who leaves is forgotten, and a new session forgets the channel until the server introduces
  it again. Descriptions and candidates cross as the browser's JSON (`{"type","sdp"}`, and
  `{"candidate","sdpMid","sdpMLineIndex"}` with our audio section's mid). A candidate found before our
  description has gone is held back until it has, since the browser drops one for a connection it
  does not yet have. STUN is Google's, as the browser's default; there is no TURN yet.
- **What is said** comes from the headset's microphone (AAudio, the voice-communication preset, which
  cancels the speakers' echo and the room's noise) into a `Mic`, and a task encodes it every 20 ms
  and sends it down every connection that is up. While the microphone is off it sends silence, as a
  browser's disabled track does. The app asks the player's leave to record (`RECORD_AUDIO`, through
  JNI) once a channel is chosen, and tries the microphone again every 2 s until it is given;
  `quest-run.sh` grants it over adb, so a development install is not asked.
- **Talking**: while the left hand is held up to the mouth (within 16 cm of it, until taken 24 cm
  away), as a radio is, both hands feeling a tick as it comes on; or always, as chosen in the menu.
  Never with the menu open or off the head.
- **What is heard** is decoded per player, up to five lost frames filled in by the decoder's
  concealment, into a `Heard` that holds 60 ms before a voice starts and drops the oldest past
  240 ms, so a burst or a fast clock never leaves it behind for long. The mixer adds the voices into
  the dry mix after the muffle (one's own head: a cabin or water never dulls them), at 1.5 before the
  master level, about the browser's full volume. Neither the microphone's thread nor the mixer waits
  on a lock: each takes it only if it is free.
- **The wrist** says over its panel who is speaking on the channel, or *Talking on AB12* while the
  microphone sends, or how many are heard, or why the microphone is not heard.

`node scripts/voice-check.mjs` checks it against the browser: it bundles `client/src/voice.ts` into
headless Chrome (a fake microphone's beep, `--allow-loopback-in-peer-connection`), runs
`cargo run -p quest --example voicecheck` saying a tone, relays their signalling as the server does,
and passes when each hears the other, once with the Rust side offering and once with Chrome. Both
pass. `voice::tests` has two chats on the loopback connect and hear each other. On the Mac both stay
on the loopback, since the firewall asks about any new binary taking UDP from the network.

Not there yet: tried on the headset; a TURN server for the few networks STUN cannot get through
(the browser takes one from `VITE_ICE_SERVERS`); voices placed where the speaker stands, rather than
in one's head as the browser has them; Android's multicast lock, which the browser's `.local` host
candidates may need on a LAN (the headset's own candidates and STUN's get through without it).

### Destruction

What the server breaks is broken on the headset: a felled tree is gone, a blasted building has the
hole in it, one that comes down is gone, and a shell leaves its crater in the ground. The physics
the soldier is predicted in already took the trees and the buildings (`client-core`'s `World`); it
now takes the craters too, and the engine draws all of it.

- **The messages.** `Client` keeps handing every reliable message to the frame loop in `events`,
  which the app now reads each frame (it never did, so they piled up): `Destroyed` and `Regrown`
  for trees and whole buildings, `Carved` for cells blasted out of a standing building, `Cratered`,
  `Dug` and `Healed` for the ground. `Client::forgotten` counts the sessions forgotten, and when it
  has changed the app has the engine forget everything too, before the next session's catch-up.
- **The engine** (`vkengine::world::Streamer`: `fell`, `raze`, `carve`, `crater`, `dug`, `healed`,
  `forget`) keeps what is gone by tile, marks what it has drawn of the tile as stale, and has the
  worker make that part again with everything gone so far. What the worker hands back replaces
  what was drawn, in one frame, so nothing is seen half changed. A tile the worker was making
  for the first time had nothing drawn to mark, so what the worker hands back carries what was gone
  and dug when it was asked for. Anything said since then marks the new tile stale at once
  (`Streamer::behind`). Without that, a building listed as holed in the catch-up while its tile
  was being made stood whole, and its next hole drew it holed inside its whole walls.
  - *Trees.* A felled tree is left out of its grove; a sapling and a young tree stand at
    `TREE_SAPLING_SCALE` and `TREE_YOUNG_SCALE` of the tree, as the server has them (REGROWTH.md).
  - *Buildings.* One that came down is left out of the tile's shells and of its whole buildings,
    its windows' glass with it. One with holes in it is taken out of the tile's mesh and drawn by
    itself with `worldmesh`'s `fracture`, the code the browser draws it with: its own walls and
    roof sliced along the cells, the hole's edge ragged, sooted and with a depth, the rooms behind
    it seen. Its cells are the importer's, furnished with its rooms as the server furnishes them,
    so a cell's number means the same wall. Only the first hole makes the tile's mesh again; each
    later one redraws that building alone. Its glass stays with the tile's: each time it is
    redrawn, the worker says which of its panes its holes reach (`reached_panes`, the browser's
    `Glazing.holed`). Those within a cell of a hole break, quietly; those whose wall is gone from
    round them go altogether, teeth and all, as the fracture leaves out their frames. Only their
    block's glass is made again. Cells a ram was predicted to break and the server never did are
    put back (`mend`): the building is drawn with them again, by itself in the tile's mesh once it
    has no hole left, and a pane that went with its wall is drawn broken in its frame again where
    the wall stands, since the worker says again which panes have no wall round them.
  - *Chips.* A round of the player's own that ends on a wall chips it
    (`Streamer::chipped`, the browser's `WorldView.chipped`): the standing cell nearest where it
    ended (`shared::carve::nearest_standing`), of the nearest building within 1.6 m of the
    round's end, adds the round's damage. The building is then drawn by itself, like a holed one,
    with up to six ragged marks in that piece of wall, one for each sixth of the cell's 40 hit points
    it has taken (`fracture`'s chips). Nothing is said to the server or the other players: it
    breaks the cell out when its health is gone (`carve`), and the chips in it go with it. The
    engine keeps the tile's file while its buildings are drawn whole, to find the cell in it. Only
    a soldier's gun rounds chip on the headset, since vehicles' guns, pellets and the laser leave
    no strike there yet.
  - *Craters.* `shared::terrain::Dents` holds what a client hears of the ground (the tiles dug
    before it joined, the craters since, the tiles healed) and gives a tile's ground as the server
    has it, dug a tile at a time: `Patch::dig` is `Ground::dig` sample for sample, and a test holds
    a crater over a seam to the whole world's dig. `client-core` gives that ground to the physics
    (`set_tile_ground`), so the soldier walks down into a crater; the engine makes the tile's
    terrain from it, lays what is draped on it again, and paints the bowl bare earth in the
    ground's texture.
- **Dust.** A wall that breaks while the player is there throws dust and chips from where it was hit
  (`effects::crumble`), more for more cells.
- **Trees fall** (`vkengine::falling`, the browser's `falling.ts`). A tree has a lean, a quaternion
  about its foot that the tree shader turns it by (`Tree::lean`, nought for one that stands). One
  felled where it is seen is handed back by the worker standing, out of its grove, and falls by
  itself as a grove of one made again each frame: it gives a moment under a soft blow, tips over
  slowly at first and then fast, a hard blow (`force` over a half) snaps it and throws it along its
  fall, and it bounces on its crown and lies. Chips and dust fly from its foot as it splits, leaves
  shake off its crown, and dust rolls out where it lands. Once down it lies in its tile's grove, where
  it landed, as a tree leant over by `falling::LANDED`, and the grove of one is let go when that grove
  is drawn, so it is never seen twice or not at all. The first `Destroyed` of a session is the
  catch-up, and its trees lie at once. It is heard struck, splitting and landing (`tree_hit`,
  `tree_crack`, `tree_thud`, made as the browser makes them). At most 24 fall at once; more lie down.
- **What a blast breaks off a building** (`vkengine::debris`, the browser's pieces in `damage.ts`).
  `Carved` says which cells were blasted and which `fell`, held by nothing. The worker splits them
  into pieces (`Shell::clusters`, at most 14 cells a piece blasted and 108 a section falling), each
  with the ground under it. A section that fell is cut out of the building's own walls and roof
  (`Hurt::chunk`) and falls whole, leaning toward the gap that held it. What was blasted flies apart
  from where it burst as shards: a few flat lumps a building colour (`rubble::shard`), kept as
  shapes, and thin shingles off a tiled roof. They are bodies: they fly and tumble until their lowest
  corner meets the bare ground where they come down (the physics' `ground_under`, so not on a roof
  they pass over), a section on its edge topples flat onto its broad side, and each lies 10 s
  and then sinks out of sight over 20 s. One that goes into water on its way splashes there, seen
  and heard, and is not heard landing on the bed; what comes off a car does the same. A shard of a
  window keeps to the floor under the window, indoors or out. Dust rises where they broke away and where a section lands,
  heavy and rolling for a big one, and pieces landing are heard (`debris`, or `collapse` for one 2 m
  across, once a second or so from one place).
- **Rubble.** Under each building with holes lies a heap of what it lost (`rubble::heap`, the
  browser's `rubbleSoup`): a squashed lump half sunk into the ground for each 1.5 m square that
  fallen cells stood over, sized by how many, with plates of wall and roof on it. It is made by the
  worker with the building's holes, and after a live blast shown 1.1 s later, when what fell has landed.
- **Window panes break one by one** (the browser's `glazing.ts`). The server's collider has a
  window open, so a round flies on through it, and the server tells every client where it crossed
  the glass (a `WEAPON_GLASS` shot event; a round it flies itself tells it as the round gets there).
  That pane breaks when the picture reaches the event's tick, as a blast waits for it. So does a
  pane a round stopped on (the browser's rule: a round into a window marks nothing on the wall round
  it), and a blast breaks every pane within its radius and some out to 1.6 radii, fewer the
  further, none on the far side of the house. Which pane, the teeth it leaves and where its shards
  start are `worldmesh::buildings::glass` (`pane_struck`, `pane_blasted`, `teeth_of`,
  `glass_shards`), the browser's `glass.ts` to the bit, so both clients break the same glass the
  same way.
  - *Drawn.* The worker hands each block of whole buildings back with its panes (each a sheet and
    its window), and the main thread makes the block's glass from them: each whole pane its sheet,
    each broken one two to four clear, unlit teeth of glass along its frame. A pane breaking makes
    its block's glass again and nothing else, a few thousand vertices at most; the tile's walls are
    not touched. The broken panes are kept by tile with what else is gone, so a tile drawn again
    later, or one the worker was making as the pane broke, shows them broken.
  - *Shards.* Seven flat jagged triangles of glass fly from a pane a round broke, out of the frame
    the way the round went (in through the window when it came from outside), tumbling with a glint
    of the sun on them, and lie where they land: on the ground, or the floor of the room, under the
    window (a ray down through the physics). A blast throws them from its nearest six panes, 40 at
    most; the rest break quietly. They are `debris` pieces that are not heard landing.
  - *Holes.* A hole breaks the panes beside it and takes those whose wall went
    ([Buildings](#destruction)); the rest of the building keeps its glass.
  - *Heard.* The browser's glass recording, louder for more panes at once.
  - Only the panes of the buildings made whole (in the tiles within 100 m) break: a pane in a
    building drawn as a far shell stays whole, in this session, as it does in the browser.
- **Smoke.** A building just blasted smoulders from the top of what broke for a minute, thick and
  dark at first and thinning (within 160 m), and so does one the server says is about to come down
  (`Damaged` at its last stage), from the mark of the blast that hurt it.

`cargo run --release -p vkengine --example shot -- … --pane ahead[:seconds]` breaks the window straight
ahead of the eyes as a round from them would (`--pane x,y,z` the one nearest there), and pictures its
shards that long after. `--chip x,y,z:damage` is a round of one's own of that many hit points that
ended on a wall there, which chips it.

`cargo run --release -p vkengine --example shot -- … --fell x,z:yaw[:seconds]` fells the tree nearest
there (lying, or that long into its fall), and `--strike x,y,z:radius:seconds` breaks a wall once the
tiles are in and pictures what it threw that long after.

`cargo run --release -p vkengine --example shot -- … --strike x,y,z:radius --crater x,z:radius:depth`
draws a place with a blast's hole in a building and a crater in the ground, on the Mac.

Measured on the headset, a Titan firing its cannon into the town for a minute: the server told of
up to 59 cells, trees and craters a second, and the frame stayed at 90 a second (GPU 7.9 ms, CPU
1.1 ms), the remeshing being the worker's.

Not measured on the headset yet: a barrage's pieces and falling trees. Not there yet: a building that comes down all at once (`Destroyed`) goes without a
fall or a heap; placed cubes (`Built`) are not drawn; a crater has no scorch round it,
and the trees and buildings by it stand at the old ground; the tiles round a dug one keep their old
tone at the seam.

### Everyone else

Other soldiers, creatures and vehicles are drawn from the game's own `.glb` models, which the script
pushes beside the world.

- **The models need no material table.** They carry no textures: a surface's colour is its material's,
  times its vertices' own where they have one. `vkengine::models` reads a file into one mesh with a
  colour a vertex, every node where the file leaves it at rest. So the table phase 3 put off is not
  needed until something is textured.
- **A body is a shape with a place and a turn.** The engine keeps each model once (`add_shape`), and a
  frame hands it the bodies to draw (`record`'s `bodies`): a shape, where its origin is in the world
  and a quaternion. Each is culled against the eyes and the shadow map on the CPU, and all the bodies
  of one shape are one instanced draw, their rows a stretch of a buffer the frame owns (`body_vs`,
  `body_shadow_vs`). They are shaded as buildings are and cast shadows.
- **Where they are comes from `client_core::others`**: every entity with a place and a kind but our
  own, riders, shots in flight and things to pick up, at the clock's tick less its interpolation
  delay, as `client_core::entities` draws them for the browser too: the store is sampled at that tick
  once a frame (`EntityStore::sample`), each entity blended between its own two snapshots round it,
  every component by its unit (places and limbs lerped, angles the short way round, a chassis'
  quaternion as a whole, the rest the nearer snapshot's). One the newest snapshot no longer has is
  drawn until the picture reaches the moment it went, and a shot in flight is not drawn before the
  moment it was first seen. A vehicle is turned by its chassis' quaternion.
- **Which model a kind is** is a table in `crates/quest/src/models.rs`, as the browser's `kinds/` is
  for it. A soldier's file holds every outfit and weapon, so a kind names the one node it wears.
- `cargo run --release -p vkengine --example shot -- --model client/public/models/volvo_240.glb
  --model client/public/models/player.glb#body_soldier` stands models in front of the eyes on the
  Mac.

- **Someone on foot is a figure posed by the soldier's skeleton.** `vkengine::rig` holds the 39 joints
  and the 184 clips `build_character.py` bakes, samples clips at a time and mixes them by weight into
  one pose, as the browser's mixer does, and turns the pose into a 3 × 4 matrix a joint. A figure's
  vertex carries four joints and four weights after the place, normal and colour every vertex has, so figures have
  vertex and index buffers of their own (`add_figure`), and a frame hands the engine each figure's
  parts, place, turn and where its pose starts in the frame's joints (`Moving`). `figure_vs` moves
  each vertex by its joints' matrices and then as a body's. An outfit and the weapon in hand are two
  parts by the one pose: the weapons are skinned to the grip's joints in the same file. Each part is
  culled where its pose carries it: the ball round it as it was bound, moved by the joint most of its
  weight follows (`anchor_of`). A gun is bound in the hand at the soldier's side, 1.35 m up, so
  culled where it was bound the gun in one's own hand, whose figure stands at the eyes, was left out
  whenever one looked down at it.
- **Which clips play is `crates/quest/src/figures.rs`**, the middle of the browser's `character.ts`
  with the same numbers: the stride in four directions kept in pace with the ground, standing,
  crouched and lying; the jump, the freefall and the parachute; the strokes in the water; a zombie's
  shamble; each hold's own set of clips (rifle, pistol, one hand, shoulder, free hands); and the legs
  that stay put while the look turns less than a radian. Weights chase what is wanted at the browser's
  rates, so a change crossfades. `others::shown` gives each entity's speed over the ground between
  the two snapshots for it.
- `cargo run --release -p vkengine --example shot -- --model
  client/public/models/player.glb#body_soldier+weapon_ak5@run_fwd:0.2` poses a figure by a clip on
  the Mac, and `cargo run --release -p client-core --example walker -- worlds/umea 127.0.0.1:8798
  300,-528` joins a dev server as a soldier who walks and runs up and down a line, to have someone to
  look at.

**Wheels and rotors turn** (`crates/quest/src/spin.rs`). The app cuts each `wheel_*`, `rotor`,
`tail_rotor` and `prop` node out of its model as a shape about its own point (wheels alike share one)
and places it each frame. A wheel rolls by how far its side went forward: the speed along the hull
between the two snapshots, less or more the hull's turn times `track_half`, so a tank turning on the
spot rolls its tracks against each other. Front wheels steer by `Steer.steer` times the lock, and an
eight-wheeler's second axle by its share of it (`Spec::steer_axles`: as far as it is from the middle
of the axles that do not steer). A helicopter's rotor runs towards `Thrust.air` of 28 rad/s at
14 rad/s², its tail rotor 1.6 times as fast about x, as the browser's `rotor.ts` has them; a plane's
propeller follows its throttle, and stands while nobody flies it.

**A gun that fires runs back** (`recoil::Slide`, the browser's `TankModel.recoil` and its like).
Each round a vehicle's `turret` component counts puts its `gun` part back by the kind's stroke, and
it comes home over the kind's time: a tank's and the old Strv's 0.5 m, the Strv 122's 0.4, the Strf's
0.18, the CB90's 0.12 and the Pbv's 0.1, all over 0.35 s and fast at first; the AMV's tubes 0.25 m
over 0.35 s along their own line; a technical's gun 0.09 m over 0.12 s, a Hind's 0.08 over 0.06, a
plane's ring gun 0.05 over 0.05 and the police helicopter's 0.04 over 0.05, at one speed. A cannon
runs back level in its turret's frame, as the browser's does, not along its raised barrel. The
muzzle's flash and the aim stay where the gun rests. Not run back: a plane's forward guns, which
are not parts of their own here, the walker's, and the Pak's, the mortar's and the ship's gun, whose
files have the cradle and the barrel as one part.

**A tank's crew show in their hatches** (`hatch.rs`, the heads of the browser's `tank.ts`). A
driver and a gunner are sealed in and are not drawn as soldiers, but while the seat is taken a ball
0.2 m in radius, in the player's colour, shows in the driver's hatch on the hull and in the gunner's
on the turret, which goes round with it: on the tank, the Strf, the Strv 122 and the Pbv, and the
driver's alone on the old Strv. The player's own is not drawn. The browser has no hatch that opens
and no wheel that moves on its springs (the hull's own rocking is the server's physics, which both
draw), so neither is here.

**Tyres and tracks mark the ground and throw it up** (`tyres.rs`, the browser's `tyres.ts` and
`slip.ts`; the marks' colours and timings, how hard a tyre is seen to slide and what comes off it are
`looks::tyres`, and how wide a kind's mark is its `KindLook::marks`, both clients' one copy). Where each wheel meets the ground comes from the physics' own `Spec` (its axles, half
track and springs at full stretch; a track's two ends stand in for it), and how hard it slides from
how the vehicle is drawn to move: sideways past 1.8 m/s, locked when it brakes harder than 8 m/s²
above 5 m/s, spun when a driven wheel pulls away harder than 8.5 m/s², and what the server says of
it (`Steer.slip`: a burnout, the brake locked). A wheel on the ground then leaves:

| On | A mark | Thrown up |
|---|---|---|
| Asphalt | Black rubber while it slides | White tyre smoke |
| A track, sand, grass | The ground's own colour, darker: while it slides, behind any wheel over 8 m/s, and behind a tank's tracks always | Dust of that colour while it slides, and off a track or sand stones that fall and bounce |
| Marsh | A dark rut from anything that moves, darker the wetter | Clods of mud when it spins and behind anything quick |
| Water | None | Spray to both sides above 3 m/s |
| Snow, in a winter world | Packed blue-grey ruts | Powder; a frozen marsh and frozen water take and give nothing |

A helicopter under 14 m blows a ring of dust out from under it, of the ground's colour, or spray
over water. Particles stop 120 m from the eyes and marks 200 m.

The marks are the engine's (`vkengine::ruts`): strips of quads, one for each 0.35 m a wheel has
gone, 3 cm over the ground, that fade over 15 s. At most 2048 lie at once, and the oldest gives
way. They are kept on the CPU in the world's metres, and a frame writes those in range into its own
buffer, 64 bytes each, so nothing of them is shared between frames. They are one draw after the
roads (`rut_vs`, `rut_fs`), two triangles a quad made in the vertex shader, laid over the ground by
their alpha, lit and shadowed as the ground is, a little nearer in depth than any road, and they
write no depth. `shot --skid <colour>:<seconds>` lays two on the Mac. Left out: the pools of a
marsh, which splash in the browser (here a marsh is all mud), the snow a track throws in winter
(`snowroost.ts`), the exhaust's puffs and a sports car's backfire. Their cost on the headset has
not been measured yet.

**A hurt vehicle shows it.** Its paint dulls towards grey with the damage to its sides and wheels,
and a wreck's is charred black and loses its gloss, even one drawn in its file's own colours
(`Parts::worn`, the browser's `carwear.ts`). A car's wheel that has come off (`WHEEL_GONE`) is not
drawn. Under 40 % of its health it smokes from over the middle of its body, white steam turning
grey and then black as it dies (`effects::plume`, the browser's `vehiclesmoke.ts`), and so does one
whose engine is hurt or gone; a wreck, or one whose fuel is alight, burns with licks of flame,
embers thrown hard for six seconds after it caught and a flickering glow.

**Rounds mark where they struck it** (`hull.rs`, the browser's `hullmarks.ts` and `scars.wgsl.ts`,
[HULL-DAMAGE.md](HULL-DAMAGE.md)). The server's `S_MARKS` say where in the vehicle's frame a round met
its boxes and which way it went; the next time the vehicle is drawn the round's path is followed from
0.8 m before that point to 0.8 m past it into the triangles of the hull, the turret and the gun (the
turret's and gun's as they are trained), and the mark goes on the first it meets, in that part's own
frame, so it turns with the turret. A shell's hole is pressed in, black at the middle, ringed with
blued steel and glowing as it cools over 7 s; a stopped shell leaves a scorched dent, a glancing one a
gouge to bare metal, and a bullet a hole or a chip in the paint, sized by the round and by the
vehicle (`hull::size`). Eighteen marks of shells and six of bullets are kept on a vehicle, apart so
that a machine gun's hail never wipes out a shell's dent; a wreck put back as new loses them. The
smoke comes out of its newest hole whose round hurt something inside, or else its newest hole. All
of it is grimed with its hurt, a wreck most of all. A blast that goes off by a vehicle, which the
server marks only if it struck, soots the face of it nearest the blast, along the line to its middle,
when that face is within nine tenths of the blast's radius: wider the nearer it was, scaled by the
blast's radius over 7 m and by the vehicle's size (`HullMarks::scorch`, the browser's `scorchNear`).
In the engine each body's `Finish::scars` names
a stretch of the frame's `Moving::scars` (up to 1024), which `hull_fs` in `world.wgsl` works out per
pixel in the shape's own frame: the dents are in the shading alone, as the browser does where it
cannot press the vertices in, and a body with no scars and no grime costs one branch.
`shot --scarred <grime>` marks the models it stands up with one of each.

**And it rocks** (`flinch.rs`, the browser's `render/flinch.ts`). Each round that marks a vehicle and
each blast that soots it kicks a damped spring about the point on the ground under its middle
(`TITAN_RIDE_HEIGHT` under a Titan's), about the line square to where it was struck and the way the
blow went, so a shell high on its side tips it away, with a shove along the blow and a jolt of the
metal (2.5 cm at 24 Hz, gone in a tenth of a second) on top. A shell through it is the full blow, a
shell stopped by the plate 0.85 of it, one glancing off 0.35, a bullet's hole 0.15 and a bullet's
chip 0.03; a blast half of it at its nearest, less further off. A tank rocks at 3 Hz and is still again
within about half a second; a bigger vehicle rocks more slowly and steadies more, and none is tipped more
than 0.05 rad however many blows land. The spring is in the vehicle's own frame, so it rocks with it
as it drives and turns. The vehicle the player rides does not rock, since the view is never shaken.

**A car wears its crashes** (`wear.rs`, the browser's `carwear.ts`). At load a car's model is cut up
(`wear::cut`): its front and rear lamps (`lamp` and `red`), its panes, its bumpers (triangles whose
middles lie in a box at each end, under a fifth of its height), and its front doors, hung on the hinges
their nodes are at (`door_FL`, `door_FR`) or, on a car whose doors are not hung, cut out of its sides
as panels. Each is a shape of its own beside the body, with a broken lamp and cracked glass made by
recolouring. Following the server's `damage`: the lamps at an end break at 90, the panes crack at a
front's 120, a bumper comes off at 160 and an unhung door at 200; a hung door swings as `Doors` says
(easing towards it at 25 a second, about the hinge's upright or, for a gull wing, about the car's
length) and comes off when its bit of `gone` is set, left behind if it stood open, thrown with the car
if shut. A wheel leans out with its damage, up to 0.32 rad, and one lost rolls away. What comes off is
thrown into a `Debris` of the app's own (`Debris::toss`, in the car's paint), flies, lands, lies and
sinks, and is heard landing. Where a side's damage grows, a dent goes in (`HullMarks::dent`: a dent
scar, 0.9 m round and up to 0.3 m deep), about that side's middle and scattered along it, since the
Quest does not hear where the crash was. A car first seen battered is drawn so, with nothing thrown; one
put back as new is whole. Rounds are still followed into the whole body, doors and bumpers too, and
the bumpers wear the body's marks, the doors theirs about the hinge.

Still missing: a bullet through a pane marks what is behind it, and blood on a car.

What is missing of someone on foot: the item raised to the eye and a reload, the lean, sway and
breathing, feet fitted to the ground,
skis, golf, a zombie's green skin and dirt (its rags and a civilian's top are the browser's), packs and the
canopy of a parachute. A car's front doors swing as far open as the server says (`wear.rs`), its
steering wheel (the node `steering`) turns about its column four times as far as its front wheels,
and a snowmobile's and a snowracer's skis (`ski_F*`) steer on their pivots by the whole lock, all as
spinners (`spin.rs`); the car one drives turns them by its own predicted steering, not the server's
word of it, so the wheel in one's hands answers at once. Every car has its file's paint, not the colour the server gave it; glass is opaque.
Creatures may stand a little off the ground, since where their place is over their feet has not been
checked.

The drones, the missile, the towed guns, the ship and her guns, the raft, the submarine and the
prizes lying about are drawn from the same files as the browser draws them from, built in Blender by
`tools/vehicles/build_{drones,guns,raft,ship,submarine,prizes}.py` (shapes given in the game's frame
through `gameframe.py`). Each is at rest: no one aboard (the ship's sail furled, her flag hanging
still), guns laid ahead, a towed gun unfolded to fire. A gun's traverse is its `turret` and its
elevation its `gun`; the submarine's screw, the loiter's pusher and the raft's outboard's propeller are
named `prop`, so they spin with the throttle. What the browser adds in code (a glint, foam, flame, the
sail set and the flag fluttering) is not drawn. A backpack or parcel lying about is drawn
`looks::prizes` times its worn size, raised off the ground; it does not bob and spin as in the browser.
The towed guns' trails and the periscope stay as modelled.

On the headset the 60 models are read at the start. Six soldiers running about 10 m off, each an
outfit and a rifle, cost about 0.2 ms of GPU (6.3 to 6.5 ms at 1763 × 1847) and nothing the CPU's
1.6 ms shows, at 90 fps. They have been seen in the headset's screenshots, not yet through the lenses.

Still to come in this phase: the marks a strike and a blast leave, the parts of vehicles that move, seats,
the ghost and dying.

## Phase 0: the spike

`crates/quest` is the headset app. For now it is a spike that settles what a frame can afford before
the engine is designed to it: OpenXR and Vulkan through `ash`, drawing a field of boxes on a ground slab.

- **Both eyes in one pass** (multiview). Colour and depth are 4× multisampled, lazily allocated and
  never stored, and the samples are resolved into the swapchain's image at the end of the pass, in the tile.
- **Fixed foveation** through `XR_FB_foveation` and a fragment density map the runtime hands out with each
  swapchain image, when the runtime and the GPU offer it (the Quest 3 does).
- **90 Hz** (`XR_FB_display_refresh_rate`), with the CPU and GPU at their sustained high levels
  (`XR_EXT_performance_settings`).
- **Reversed depth with no far plane**, as the engine will draw it.
- **Measured**: GPU timestamps around the pass, the CPU's time from the frame's start to its end, and
  the frames the compositor repeated because ours came late. A line goes to logcat (tag `quest`) once a second.
- The shaders are WGSL (`crates/quest/src/shaders`), compiled to SPIR-V by naga in the build script.

The controllers change what is measured while it runs, so one session sweeps the budget:

| Button | Steps through |
|---|---|
| A | Foveation: off, low, medium, high, high and dynamic |
| B | Boxes along a side of the field: 16, 32, 64, 128, 256 (12 triangles each) |
| X | Made-up work in every pixel: 0, 8, 32, 128 turns of a loop, to find the fill budget |
| Y | The eye buffers' size against the size the runtime recommends: 0.7 to 1.3. The swapchain is made again at each step |
| Right stick, pressed | Space Warp on or off |

**Ask for OpenXR 1.1.** Under API version 1.0 the Quest's runtime (v210) makes the foveated swapchain
but never fills in the density maps chained onto its images: the structs come back untouched. Under
1.1 it does. If a runtime hands out no map, the spike draws without foveation and logs a warning.

**Draw with +y up.** Vulkan's clip space puts +y down the screen, but `naga` writes SPIR-V that turns
it over (its `ADJUST_COORDINATE_SPACE` flag, on by default), so a WGSL shader works in WebGPU's clip
space whatever it is compiled for. With y also flipped in the projection the world came out
upside-down, and moved up as the head looked up. The projection (`maths::projection`) therefore keeps
+y up, and faces counter-clockwise from outside stay counter-clockwise on screen. A shader that turns
clip space into a texture coordinate (the shadow map's) flips y there, as it would in the browser.

**No dynamically indexed tables in the vertex shader.** The boxes' corners first came from two local
arrays, one indexing the other (`corners[faces[vertex]]`). On the Adreno 740 that drew nothing at all,
with no error. The corners are now worked out from the vertex's index with arithmetic. Local tables
spill to memory on a tiled GPU anyway.

**One SPIR-V module for each entry point.** Once `scene.wgsl` held Space Warp's entry points too, the
Adreno 740's driver failed to build even the eyes' pipeline from the shared module
(`VK_ERROR_UNKNOWN`, nothing else in the log). The build script now writes one module for each entry
point (`scene-boxes.spv` and so on, through naga's `PipelineOptions`), and every pipeline builds.

### What a frame costs (first sweep, 2026-12-05)

`scripts/quest-run.sh --sweep` draws 4,096 boxes on 2,500 ground slabs from a fixed place (1.6 m up,
looking level along the field), so that where the head looks changes nothing. It holds every eye size,
foveation level and amount of made-up pixel work for 3 s, and logs the GPU's median time for the pass
over the last 2 s. Quest 3, runtime 210, 90 Hz, CPU and GPU at sustained high. No frame was repeated in
any setting, and the CPU took 0.6 to 0.9 ms a frame throughout. GPU medians, ms (p90 within 0.1 ms):

| Eyes (× recommended) | Turns | Off | Low | Medium | High |
|---|---|---|---|---|---|
| 1680×1760 (1.0) | 0 | | | 1.96 | 1.83 |
| | 8 | | | 2.52 | 2.26 |
| | 32 | | 4.81 | 4.59 | 3.91 |
| 1848×1936 (1.1) | 0 | 2.29 | 2.24 | 2.14 | 2.22 |
| | 8 | 3.52 | 2.91 | 2.69 | 2.70 |
| | 32 | 9.01 | 5.34 | 5.37 | 4.71 |
| 2016×2112 (1.2) | 0 | 2.69 | 2.52 | 2.43 | 2.32 |
| | 8 | 4.08 | 3.28 | 3.08 | 2.83 |
| | 32 | 9.15 | 6.59 | 6.26 | 4.78 |
| 2184×2288 (1.3) | 0 | 2.85 | 2.87 | 2.77 | 2.57 |
| | 8 | 4.34 | 3.77 | 3.54 | 3.21 |
| | 32 | 9.75 | 8.33 | 7.02 | 6.27 |

(The smaller sizes and the empty cells were lost from the device's log before it was read; the script
now follows the log live, so a run through it keeps every line.)

What it says:

- **The pass itself is cheap**: 2 to 3 ms with plain shading at any size, multiview, 4× MSAA and the
  resolve included. The transient attachments and the in-tile resolve work as planned.
- **The cost is in the shading of each pixel**, and that is where foveation pays: with heavy shading
  (32 turns) high foveation saves 35 to 50 % (9.15 → 4.78 ms at 1.2×). With light shading it saves little.
- **Size costs less than the pixel count suggests** at these loads (1.1× → 1.3× is 40 % more pixels,
  8 % more time with foveation off): the GPU's clock rises with the load under the sustained level, so
  read the table as what fits in a frame, not as cost per pixel.
- **The design target**: eye buffers at 1.2× the recommended size with high foveation (dynamic under
  load). Even the heavy shading fits there in under 5 ms, half the 11.1 ms frame, leaving room for the
  compositor, the shadow cascade and the effects.

### Space Warp

With `XR_FB_space_warp` the game draws at half the display's rate, and the compositor makes up every
other frame from the last one. It moves the image by the head's new pose and by motion vectors the game
draws, with their depth. In the spike (`crates/quest/src/warp.rs`):

- **Two swapchains of their own** at the size the runtime recommends (`XrSystemSpaceWarpPropertiesFB`:
  420×440 for each eye on the Quest 3, a quarter of the eyes' width and height): motion vectors in
  `R16G16B16A16_SFLOAT`, and depth in `D32_SFLOAT`, both eyes in two layers each.
- **A second, small pass** after the eyes', multiview at one sample, with the same reversed depth. It
  writes each surface's motion in normalised device coordinates: where it is now less where it was a
  frame ago, both seen with this frame's eyes, so the vectors carry only what moved in the world. The
  compositor makes up the head's own movement. Every eighth box slides to and fro, so there is motion to carry.
- **An `XrCompositionLayerSpaceWarpInfoFB` chained onto each eye's projection view**, naming its layer
  of both swapchains. Depth reads `near_z` = infinity at 0 and `far_z` = `NEAR` at 1 (reversed, no far
  plane). The runtime takes this without complaint. `app_space_delta_pose` is the identity until the
  player moves through the world.
- The scene's clock is the display's predicted time, so the vectors span exactly the time between the
  frames shown.

**The runtime halves the rate by itself.** Once a frame carries the Space Warp info, `xrWaitFrame` paces
the app at 45 Hz with no request from it, and it goes back to 90 Hz the frame after the info stops.

`scripts/quest-run.sh --sweep-warp` holds 1.2× eyes with high foveation, the design target, and steps
the pixel work with Space Warp off and on, twice through (2026-12-05). GPU medians for the whole frame,
ms, the two rounds:

| Turns | Off (90 fps) | On (45 fps) | Motion pass, when on |
|---|---|---|---|
| 0 | 2.49, 2.29 | 3.05, 2.89 | 0.41, 0.37 |
| 8 | 3.07, 2.79 | 3.72, 3.40 | 0.41, 0.37 |
| 32 | 5.18, 4.71 | 6.45, 5.75 | 0.41, 0.37 |
| 128 | 11.26, 11.19 (89 fps) | 14.28, 14.31 | 0.37 |

No frame was repeated in any setting, and the CPU took 0.5 to 0.8 ms a frame.

- **The motion pass costs about 0.4 ms**, at a sixteenth of the eyes' pixels.
- **The eyes' pass takes 20 to 30 % longer at 45 Hz.** Its work is the same, so this is the GPU's clock
  falling with half the load. Space Warp therefore buys less than twice the time: 128 turns, which
  overruns 90 Hz at 11.2 ms, takes 14.3 ms at 45 Hz, well inside the 22.2 ms frame.
- **It stays the safety net.** The game is designed to hold 90 Hz without it. With it, a scene twice as
  heavy still shows at 90 Hz, at the price of the made-up frames' artefacts on fast motion: whether the
  sliding boxes and the edges against the sky smear is judged by eye in the headset, with the right stick.

### Building and running it

Install once:

```sh
brew install openjdk@17
brew install --cask android-commandlinetools android-platform-tools
export JAVA_HOME=/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home
export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
sdkmanager --licenses
sdkmanager "platforms;android-34" "build-tools;35.0.0" "ndk;29.0.14206865"
rustup target add aarch64-linux-android
cargo install cargo-ndk
```

On the Quest, turn on developer mode (in the Meta Horizon app on the phone), plug it in over USB, and
allow the computer on the headset. `adb devices` should then list it.

`scripts/quest-run.sh` builds `libquest.so` for arm64, fetches the Khronos OpenXR loader from Maven
Central (kept in `target/quest/cache`), packages and signs the APK with the debug key, installs it,
starts it and follows its log. `--build` only builds `target/quest/ragnarok.apk`, and `--debug`
builds the Rust without optimising it. `--sweep` and `--sweep-warp` run the measurements above with
the headset on the desk. `--world <dir>` runs the engine in a world instead of the spike
([below](#on-the-headset)). Start them with the headset just taken off at the home screen: while it sleeps
the system cannot place the app, and the launch times out. The app then sits in the headset's library under "Unknown sources" as "Ragnarok Dev": a build the script installs is an app of its own (`com.ragnarok.quest.dev`), so it does not take the place of the store's "Ragnarok" (`com.ragnarok.quest`), and the two keep their own files.

What the script was asked is written to the file `settings` in the app's own directory on the headset
(`/sdcard/Android/data/com.ragnarok.quest.dev/files/settings`, one `name=value` to a line), which the app
reads when it starts. It outlasts a restart of the headset, so the app started from the library
plays as it did when the script last installed it: the same world and server. To
have an installed app that joins the live server, run the script once with `--server <host name>`.

`--bundle` (with `--server`) builds `target/quest/ragnarok-bundled.apk`, an APK to give to somebody
else. It carries the settings as an asset and copies them into its own directory at its first
start (`unpack` in `crates/quest/src/lib.rs`), then fetches the server's world, models and sounds
([above](#fetching-the-world)), so it needs installing and a network and nothing else. Their
headset needs developer mode, and the APK is installed with `adb install` or SideQuest. It joins only
a server of the same build: after a deploy that changes the protocol or the rules, build and hand
out a new one. A deploy that changes only the world needs none: the app fetches the new one.

### Shipping to the store

Friends get the app from the Meta Horizon Store's ALPHA channel, an invite-only release channel
that needs no review: invited, they find it in their library and under the store's My Preview
Apps, and it updates itself. Meta checks the packaging of every upload, alpha included, so
`--store` builds the bundle as the store wants it:

```sh
scripts/quest-run.sh --store --server <live host name>             # target/quest/ragnarok-store.apk
scripts/quest-run.sh --store --server <live host name> --upload    # and into the ALPHA channel
```

- **Not debuggable.** The store refuses a debuggable build, so it is linked without `--debug-mode`.
- **Target SDK 34**, which the store asks of apps made since March 2026 (the manifest says so for
  every build; the minimum stays 32). The launcher activity is kept out of the recent apps, as the
  store also asks.
- **Numbered by the commit.** The version code is `git rev-list --count HEAD`, which must rise with
  each upload, and the version name `0.<count>-<hash>`. The script refuses a tree with changes,
  so the build is a commit's.
- **Signed with the release key**, `~/.android/ragnarok-release.jks`, named in `.env.local`
  (`QUEST_KEYSTORE`, `QUEST_KEYSTORE_PASS`, `QUEST_KEY_ALIAS`). Every later upload must be signed
  with the same key: **keep a copy of the keystore and its password somewhere safe**, because
  without them the app can never be updated.
- **`--upload`** runs Meta's Platform Utility (`ovr-platform-util`, from the Developer Dashboard's
  downloads, on the `PATH` or in `target/quest/cache`) with the app's id and secret from
  `.env.local` (`APP_ID`, `APP_SECRET`, the dashboard's API page), for teens and adults.

An upload and a deploy go together: the app joins only a server of the same protocol and rules, so
after a deploy that changes either, upload the same commit. Testers are invited on the dashboard:
the app's Distribution → Release Channels → ALPHA, by their Meta account's email or the channel's
invite link (200 at most, 2,500 on request). The channel starts with nobody in it, not even its
owner.

Measure with the log's lines and with the OVR Metrics Tool's overlay (installed from the Meta Horizon
store), which shows the GPU's and CPU's levels and use, stale frames and the temperature.

The crate also builds on the Mac, so the workspace's tests and clippy cover it, but it only runs on the headset.

## `client-core`

The browser's `client/src/net` and the soldier's prediction, in Rust on `shared` and `sim` directly:

| Module | What | The browser's |
|---|---|---|
| `session` | The WebTransport session: datagrams, the server's reliable stream, the client's own stream | `net/transport.ts` |
| `messages` | Every server message, decoded by its tag into `shared::protocol`'s structs; the client's messages | `net/codec.ts`, `messages.generated.ts` |
| `frames` | The reliable stream's 4-byte lengths | `net/frames.ts` |
| `replica` | Snapshots rebuilt on the baselines they name, with `shared::replicated::apply` | The browser's own, through `sim-wasm` (`entities/others.ts`) |
| `entities` | Each snapshot rebuilt and kept per entity, every entity sampled at the render tick into numbers in the game's units, and for the browser what the game reads of each snapshot at once; the headset reads the numbers back through `others` | The browser's own, through `sim-wasm` (`entities/others.ts`) |
| `others` | What the headset draws of everyone else, read from `entities`' sampled numbers: those on foot and the vehicles, riders, shots in flight, the player's seat and the guns a seat trains by looking | `entities/presenters/` |
| `clock` | The server's tick as it arrives, the interpolation delay, the round trip | The browser's own, through `sim-wasm` |
| `health` | Whether the session is dead or out of step | The browser's own, through `sim-wasm` |
| `backoff` | Delays between reconnects | The browser's own, through `sim-wasm` ([PARITY.md](PARITY.md)) |
| `link` | A client kept in a game: it connects, and connects again when the session dies or falls out of step | `game.ts` (`checkHealth`, `onDisconnect`) |
| `predict` | The soldier stepped ahead and put right, the correction drawn away | The browser's own, through `sim-wasm` (`sim/predict.ts`) |
| `drive` | The vehicle the player drives, stepped ahead and put right the same way, a Titan's fists with it | The browser's own, through `sim-wasm` (`sim/driver.ts`) |
| `titan` | A Titan's limbs as they are drawn, its head, its gun's kick and its searchlight, and its fists as a pilot's own hands ask for them | The browser's own, through `sim-wasm` (`TitanFrames` in `render/titan.ts`, and `TitanGuard` for its fists under mouse and keyboard) |
| `world` | The manifest and the tiles round the player in the predicting physics, what the server says is gone kept for tiles streamed in later | `sim/motor.ts`, `stream.ts` |
| `files` | The world's files, models and sounds fetched from the server into a mirror on disk | `world.ts`'s `fetchTile`, the service worker |
| `client` | All of it as one session a frame loop drives: `tick` each tick, `pump` each frame | `game.ts` |

- **Nothing is generated.** The browser's codec is generated from the Rust structs. Here the structs
  are used as they are, so a new message only needs a line in `messages::decode_server`. A test fails
  for any `S_*` tag the protocol has and it does not decode, and the fixture's messages are decoded
  too.
- **Times are passed in**, seconds on the client's own clock, so a test can run the client at its own pace.
- **Tiles come from a `WorldSource`.** That is a directory (`DirSource`): on the headset the mirror
  of the server's files that `files` keeps ([Fetching the world](#fetching-the-world)).
- **The server lets in a session with no `Origin`.** Only a browser sends one, and the check is there to
  keep other sites' pages out (`Transport::origin_allowed`).
- **`welcome.rules` is checked, not `welcome.build`.** `build` is the hash of the browser build the
  server hands out, which says nothing to a native client. `rules` is `sim::RULES`: a hash, made when
  `sim` is built (`crates/sim/build.rs`), of the source of `shared` and `sim` without their test files,
  and of the versions of `rapier3d`, `parry3d` and `nalgebra` in `Cargo.lock`. A client built from
  other rules than the server's would predict against them and be corrected all the time, so it stops
  (`Status::Outdated`), as it does for another protocol or world. It is strict: a comment changed in
  `shared` is other rules, so the headset's app is built from the commit the server runs. The browser
  does not check it: its `build` covers the same and more.
- **A `Link` keeps the client in a game.** The frame loop calls its `pump` and `tick` and never waits:
  connecting runs on the tokio runtime. A session that closes, goes silent or falls out of step
  (`health`) is left with a `bye` that says why, everything it said is forgotten (the replica, the
  clock, the vehicles in the physics, what was destroyed, carved and dug, with the tiles that lost it), and
  it connects again after the backoff's wait: about 1 s the first time, doubling to 30 s, starting
  over once it is welcomed. The soldier stays where they were until the new session's first snapshot.
  It stops for good when the server runs other rules, another protocol or another world, or when
  rejoining three times in three minutes has not put it right. `Link::standing` says which, for the
  player to be told.
- **A session corrected all the time is reseeded first**, as in the browser (the health is one copy): the
  driver's prediction starts afresh from the next snapshot and the session goes on; only if the
  corrections go on after a full window does it rejoin.

### The test

`crates/server/tests/native_client.rs` starts the server binary on the fixture world, on a port of
its own (`RAGNAROK_PORT`; the certificate hash is on the next port up). A `client-core` client joins it
through a `Link`, with the dev certificate pinned by hash, asking for a spawn on a street that runs the
way it then walks. It drifts down under the parachute every new player gets, lands
and walks ahead for 4 s, and the test checks:

- it is welcomed and its pings come back;
- it walks a plausible distance (about 16 m in 4 s);
- the median correction each snapshot makes is under 5 cm, both gliding and walking. It measures
  3 to 5 mm.

A second test closes the session under the client a second into the game, and checks that it says it
is reconnecting, is welcomed again as a new player and has its snapshots rebuilt. Another fetches
the server's files into a mirror (`client_core::files`): the world it makes has the server's hash, a
second fetch fetches nothing, a spoilt tile is fetched again alone, and with the server gone the
mirror is played as it is.

They take about 25 s, most of it the parachute.

```sh
cargo test -p server --test native_client -- --nocapture
```

## `worldmesh`

The tiles' meshes, made in Rust for both clients. The browser runs them through the WebAssembly
module its tile worker already loaded (`crates/sim-wasm`, `terrain_mesh`), so nothing more is fetched.
Each part moves when it gives what the TypeScript gave, number for number, and the TypeScript is then
deleted.

| Part | State | Per tile, Umeå's 232 tiles at the finest level, median / p95 / max |
|---|---|---|
| The terrain mesh (`terrain.rs`: RTIN, cut back to the tile, skirts) | **Moved.** Identical to the TypeScript, every index, position, normal and UV, at every level, on the fixture world, on all of Umeå and on synthetic grids of ten sizes | TypeScript 8.3 / 11.4 / 31–38 ms; Rust 6.1 / 6.8 / 9–10 ms, mostly no garbage collection |
| The relief map (`relief.rs`: normals and the baked tone, carried into the neighbours) | **Moved.** Identical to the TypeScript, every byte, made fresh, alone and restitched when a neighbour comes, on the fixture world, all of Umeå and Holmön, synthetic ground and a synthetic fine slope map (no local world has one) | TypeScript 6.4 / 6.9 / 8–10 ms; Rust 1.3 / 1.5 / 2.1 ms with the nine grounds round it copied in. Restitching the edges: 1.0 against 0.28 ms |
| Roads, car parks, rails and ski tracks (`ribbons/`: `GroundShade`, `Layer`, `Reach`, roads, rails, ski) | **Moved.** Identical to the TypeScript, every array, colour, look and offset, summer and winter, on the fixture world and all of Umeå, Holmön and Vindeln (2,432 ribbons: 5,800 roads, 470 car parks, 42 tracks, 3 tram lines), and a synthetic tile for what no world has (ski trails, sharp bends). The track on bridges' decks stays in TypeScript: it follows the holes in the deck, which the main thread holds | TypeScript 6.1 / 18.7 / 39 ms; Rust 2.8 / 7.7 / 14.5 ms, the tile's lists flattened and the grounds round it copied in |
| Water (`water.rs`: the lake and river surface, cut finer for the waves, and the streams' ribbons) | **Moved.** Identical to the TypeScript on every tile of the fixture world, Umeå, Holmön and Vindeln (401 meshes: 318 tiles with lakes or rivers, 148 streams), and on a synthetic river with every foam, current and stir value and all 65,536 streak angles, at 1, 2 and 4 m cells. `libm`'s `cos` and `sin` gave V8's `f32` for every angle | Median over tiles with water: TypeScript 4.5–9.8 ms, Rust 0.6–1.6 ms |
| Buildings and bridges (`buildings/`: colours and styles, the facade with its windows cut, the rooms seen through them, eaves, frames, doors, chimneys and porches, a shelter's bed and fire ring, the corner boards' runs, the glass, and the welding) | **Moved.** Identical to the TypeScript, every array of the walls and the glass, their ranges and bounds, summer and winter, whole and with buildings left out, on the fixture world and every tile of Umeå, Holmön and Vindeln (296 tiles, 5,038 buildings). Where the windows go is `shared::windows` (`openings_exact`), as the server cuts them, and the rooms `shared::interior::rooms_of`: one copy each for the server and both clients | Median over tiles with buildings: Umeå 61 → 29 ms, Holmön 12 → 3.6 ms, Vindeln 9.7 → 4.5 ms; p95 Umeå 306 → 129 ms. Both include the rooms, which were already Rust |
| What a hurt building is drawn as (`fracture.rs`: the faces sliced round the holes, the ragged, sooted outline with its depth, rafters, splinters, cracks, loose shingles and chips, and the sections that fall), the colours and styles the main thread asks for, and where the windows are for its glass and gates | **Moved.** Identical to the TypeScript on 1,212 hurt buildings of the fixture world, Umeå, Holmön and Vindeln, each holed, dented and both, and its falling section; the styles of 9,606 buildings and 187,253 windows and doors identical too. The look worker loads the WebAssembly module and keeps a `HurtBuilding` for each building it is told. Only `openingStands` stays in TypeScript, asked of every pane and gate after a hit beside the building's cells; `hurtlook.spec.ts` holds it to the Rust's `stands` | Median per redraw, the facade worked out again each time: TypeScript 1.4–1.9 ms, Rust 0.6–0.9 ms; the worker keeps the facade between redraws |
| Fences, walls, guard rails and power lines (`lines.rs`: posts, poles and pylons, wall blocks with their capping, rails, the wires' ribbons and a game fence's netting, without the broken pieces) | **Moved.** Identical to the TypeScript, every array and bounding sphere, on every tile with lines of the fixture world, Umeå, Holmön and Vindeln (178 tiles, 386 lines of all seven kinds), whole, with every fifth piece broken, and on flat ground. The engine's `boxGeometry`, `cylinderGeometry`, `translate`, `rotate*` and `merge` are done as the engine does them, `f32` after each step. The materials and their shaders stay in `lines.ts`, with `Wires` for the ski lifts' cables. A broken piece redraws the tile's lines on the main thread through the same call | Median / p95 over tiles with lines: Umeå TypeScript 0.20 / 1.8 ms, Rust 0.07 / 0.33 ms; Holmön 0.10 → 0.03 ms; Vindeln 0.12 → 0.04 ms |
| The ground's rasters (`ground/`: the surface grid, the fray of natural covers, the wetness and rock masks, the forest's stands, the gardens, the grass mask packed as runs, the shore, the stony ground) | **Moved.** Identical to the TypeScript, every byte and number, on all 767 tiles of the fixture world, Umeå, Holmön and Vindeln (198 with gardens, 127 with marsh, 318 with a shore, 615 with trees, 3 with decked rails), with and without the forest's stands, the fray at two sizes, and a made-up stony layer on every tile with ground (no local world has one). One call a tile makes them all (`groundRasters`); the main thread's fallbacks and the cover painter ask through the same call. Where the gates are (`gatesOfTile`) was already the Rust's windows and rooms | Median / p95 per tile, all of them: Umeå TypeScript 12.7 / 23.8 ms, Rust 4.9 / 9.5 ms; Holmön 6.7 / 28.2 → 1.1 / 10.8 ms; Vindeln 13.5 / 20.8 → 5.3 / 8.8 ms |
| The painted cover (`paintCover`) | Stays a canvas in the browser, which paints it on the GPU. The Quest needs a rasteriser of its own, or the cover baked by the importer | |

- **Matching to the bit.** The Rust does the JavaScript's arithmetic: `f64` throughout, rounded to `f32`
  where the TypeScript stored into a `Float32Array`, JavaScript's `Math.round` (`js_round`) and V8's
  `Math.hypot` (`js_hypot3`), which `f64::hypot` does not always equal in the last bit.
- **V8's arithmetic, not the platform's.** `Math.cos` and `Math.sin` in Node are glibc's, and `Math.tan`
  and `Math.atan2` fdlibm's. Rust's `f64::cos` is the platform's (2–10% of results differ from V8 in
  the last bit), and the `libm` crate, the same on every target, differs in 0.04–0.3%. The discs' twelve
  directions are therefore V8's own values in a table, and the mitres use `libm`, the same in the
  browser and on the headset. `V8_MATH=<dump> cargo test -p worldmesh -- --ignored v8` compares them.
- **`Math.round` gives `-0`** for anything from -0.5 up to 0, and a normal rounded to `-0` does not
  weld with one rounded to `+0`. `js_round` does the same (and rounds 0.49999999999999994 down, as V8
  does), or a house keeps a quarter fewer vertices than the TypeScript did.
- **A hash with no `Math.sin` in it.** The buildings' curtains, lamps and broken glass were picked by
  `fract(sin(…) · 43758.5)`, which no other `sin` matches to the bit, nor did one browser's another's.
  It is now an integer hash of the numbers' bits (`hash` in `geom.ts` and `buildings/geom.rs`), the same
  everywhere. `Math.pow` (the sRGB colours) is a table of V8's 256 values; the round heads', fire
  rings' and chips' angles are few enough that a test checks `libm` against V8 on each. A crack's
  bends are any angle, through `libm`'s `cos` and `sin`; on every hurt building compared they gave
  V8's `f32`.
- **The look worker was told too little.** It got a building's own triangles but not its footprint or
  yards, so a hurt shelter lost its bed and fire ring there and a hurt house round a yard could move
  its door. The Rust is given both.
- **Rounding where the TypeScript rounded, and when.** `GroundShade` kept its values in `Float32Array`s
  as `this.means[at] = mean = ringMean(...)`: the first look at a point gave the `f64` worked out, every
  later one the `f32` kept. The Rust does the same, or one tone in five hundred is a bit off.
- **Where the time goes.** Natively, `terrain_errors` takes 3.7 ms of a 251-sample tile and the mesh
  0.3 ms. It looks at every sample under every triangle of the hierarchy. A cheaper way would change
  the rounding, so it waits until there is no TypeScript left to match. Keeping a tile's errors between
  levels of detail, rather than working them out again for each remesh, is the next saving.
  `cargo test -p worldmesh --release -- --ignored --nocapture` times it.
- **Cutting the windows was most of a tile's buildings.** Every piece of wall in a window's plane is
  cut along all four of its lines, also where the window is not, so the wall stays one mesh with no
  T-junctions and the window's sides stay edges (`fracture`'s `window_edge` reads them). The pieces
  therefore multiply with the windows along a facade, and each window looked at every piece, worked
  out its normal again and copied it through four cuts that left it whole: 85% of the time on Umeå's
  costliest tiles. Each piece now carries its normal, and a piece no line cuts (`uncut`: nothing
  beyond `EPS` on both sides, fewer than three corners on the line) goes on without a copy. The
  vertex welding hashes with Fx, as the redraw does. Every byte is the same on all 232 tiles of Umeå;
  the buildings of them all, in WebAssembly, went from 6.7 to 2.4 s, the costliest tile from 482 to
  131 ms (`tiles.bench`: median 5.4 → 3.0 ms, p95 114 → 43 ms; `prepareTile` p95 130 → 58 ms). The
  physics' copy (`shared::facade::cut_windows`) leaves a piece clear of the window whole instead,
  which is faster but makes T-junctions and edges that run past a window's side: the drawing cannot
  do that, and three specs of the hurt look say so. What is left is each window looking at every
  piece in its plane.
- **Packing a tile in Rust is not worth it yet.** `packPrepared` takes 1.0 ms of a tile's 23 (p95 3.8 of
  58), and the redraw found the Rust's packing about as fast as the JavaScript's in WebAssembly.
- **The grounds round a tile are copied in** for each relief map: the up to nine the client's `Terrain`
  holds there, with their own corners, since a height is rounded from its own tile's origin. That is
  about 2 MB, already counted in the times above. Keeping them in the module instead would save the copy,
  but every crater and reground would then have to reach that copy too.
- **A tile's errors are not kept between levels of detail.** Remeshing at another level works them out
  again (about 5 ms in the worker). Keeping them would cost about half a megabyte of the module's memory a
  tile, which never shrinks, for a remesh that comes only when a tile crosses 150 m or 320 m.
- **The module before the first tile.** The tile worker now awaits the module before every tile, not
  only those with buildings. That is the 46 ms the first tile with buildings already waited, now paid by the first tile.

## The engine

`crates/vkengine` is the renderer, on `ash` alone: it knows nothing of OpenXR or Android. It is handed
a Vulkan device and, each frame, the views of a two-layer image to draw the eyes into. The Quest app
hands it the runtime's device and swapchain (`Gpu::adopt`); the desktop tool makes its own device on
MoltenVK (`Gpu::desktop`) and reads the picture back. So the same passes, shaders and culling run on
both, and a fault in a shader is found on the Mac, with the validation layers on, before a headset is
picked up.

| Part | What it is |
|---|---|
| `gpu.rs` | The device and its memory: buffers that stay mapped, images, and the desktop's device with validation |
| `arena.rs` | One vertex buffer and one index buffer for every mesh. A mesh takes a range of each and gives it back two frames after it is removed. A vertex is 28 bytes: the place in metres from its tile's corner, the normal, an sRGB colour, and four 16-bit numbers that only a building's walls and roof use ([below](#walls-and-roofs)) |
| `passes.rs` | The eyes' pass (multiview, 4× MSAA resolved in the tile, the foveation map) and the shadow map's, and the pipelines |
| `engine.rs` | The frame: the meshes, culling, the ground's texture, recording and timing |
| `world.rs` | Streaming a world: a worker thread makes the tiles around the eyes with `worldmesh` and the engine takes them as they come |
| `light/` | The light at a time of day: the sun or the moon, the sky's fill, the sky itself and the exposure, read from the browser's day baked into `table.generated.rs` and `sky.generated.bin` |
| `trees.rs` | Each kind of tree's shape and each rock's at three levels of detail: leafy crowns and tiered spruces near, the browser's plain shapes further off |
| `streaks.rs` | The light behind a round in the air, a tracer: a frame's list of them, each a quad that faces the eye and adds its light ([gunfire](#gunfire)) |
| `ruts.rs` | The marks tyres and tracks leave on the ground: quads kept in the world's metres that fade, written into each frame's own buffer ([everyone else](#everyone-else)) |
| `hud.rs` | Panels the player reads, hung in the world: plates, bars and rings, each edge worked out in the pixel, letters and icons from an atlas, and the map ([the wrist](#the-wrist)) |
| `horizon.rs` | The far shadows past the shadow map: each tile's tops, and the sun's horizon over them marched on a thread of its own ([below](#far-shadows)) |
| `map.rs` | The world's map tiles round the player, nine kept in a texture, read and decoded on a thread of their own ([the wrist](#the-wrist)) |
| `resolution.rs` | Dynamic resolution: which of a ladder of eye sizes a frame is drawn at, from what the GPU spent on the frames before |
| `shaders/world.wgsl` | Every shader: the ground, what is draped on it, buildings, trees, water, the shadow map's casters and the sky |

**A frame** is two passes in one command buffer, and a third between them while a scope is looked through ([QUEST-SCOPES.md](QUEST-SCOPES.md#the-pass)). The shadow map first: one 2048² 16-bit cascade
50 m around a point 25 m ahead of the eyes, snapped to its texels so it does not crawl, carried on past it by the [far
shadows](#far-shadows). Then both eyes: buildings, trees, the
ground, what is draped on it, the sky as one triangle at the far end of depth, and then the water and the windows' glass, blended over it all. Depth is reversed and endless, as in the
browser. The fragment shaders light, haze and tone map (the browser's neutral curve) and write sRGB.

**Culling is on the CPU, drawing is indirect.** Each frame every mesh's ball is tested against both
eyes' planes and the shadow's box, and what passes goes into eight lists (ground, buildings, draped, water, glass, casters, trees and the
trees that cast) of `VkDrawIndexedIndirectCommand`, each drawn with one call and, but for the water and the glass, nearest first. A draw's place (its tile's corner from the
frame's origin, the layer of its ground texture) is a row of a storage buffer, read by
`instance_index`. The frame's origin is the eyes' place in the world as `f64`, so the shaders only see
small numbers. With some 70 meshes and 400 groves this is 1 ms with everything else on the thread.

**Culling is not moved to compute.** There are tens of meshes and hundreds of groves to cull, not
thousands, and the whole thread's frame is 1 ms. A compute pass would also have to write the draws'
counts on the GPU, which means `vkCmdDrawIndexedIndirectCount` and a list with every possible draw
in it, and long indirect lists are the one thing measured dear on this GPU (below). It would be
built if trees were culled one by one, and nothing asks for that yet.

**The ground** is `worldmesh`'s terrain mesh at the browser's three levels of detail and a fourth of
its own, drawn to 1200 m. The levels change much nearer than the browser's 150 m and 320 m: within
30 m of a tile the ground is true to 4 cm, within 120 m to 15 cm, within 480 m to half a metre, and
past that to 2 m, the same error for its distance as half a metre at 120 m (`GROUND_ERRORS`). A
tile that coarse hangs its skirt twice its error down, so a seam with a finer neighbour stays shut.
At the browser's distances the ground was over half the frame's triangles; from the same place it
went from 280,000 to 165,000, and what the shadow map draws from 240,000 to 134,000. The fourth
level took Umeå's road view from 157,000 to 122,000, with no change to be seen. Its colour comes from one texture array, a layer a tile and two
texels a metre: the cover as `worldmesh` paints it ([the ground's paint](#the-grounds-paint)), and in
alpha the relief tone `worldmesh::relief` gives. Snow is a flat colour, and so is water further off
than its surface is drawn.

**Buildings** are drawn to 700 m in two makes, each tile's in 64 m blocks (`BLOCK`), a building in
the block the middle of its footprint is in. Within 100 m of a block they are whole: windows,
frames and the rooms behind them (`NEAR`, and seen as shells again only 10 m further out, so a block
on the line does not flicker). Further off, and in the shadow map at any distance, they are shells:
the walls and roof in the look's two colours. Those triangles come from the world file, whose
collision mesh does not care which way a face looks, and many buildings are wound inside out: with
their backs culled they were open boxes from above, the far walls seen from inside, which showed
while coming down by parachute. A shell enclosing less than no volume over its lowest point
(`inside_out` in `world.rs`) is turned out whole. The streamer sets each block's meshes seen or not
every frame; a block with a holed building in it stays whole, since its shell would stand over the
holes. Before the shells, the windows of Umeå's centre were 800,000 triangles that nobody could
see, and most of the frame. With whole tiles in place of blocks, a tile any of whose edge came
within 100 m was whole, and its buildings were whole out to some 350 m: 168,000 of the 191,000
building triangles from Umeå's road, behind the trees. In blocks it is 31,000, and 60,000 in
place of 285,000 at the centre, and the pictures are the same.

**Roads, car parks, rails and ski tracks** are `worldmesh`'s ribbons, drawn within 300 m of a tile,
all of a tile's layers as one mesh. The browser lays a cross-section every metre so a road follows
the ground's bumps; that was 169,000 triangles from the test view. `Draped::step` now sets the
spacing, the browser passes 1 m and the engine 4 m, which is 23,000. Each layer's place in the order
they lie in (`Ribbon::offset`) goes in the fourth byte of the vertex's normal, and the vertex shader
draws the layer nearer by that share of its distance, in place of the browser's depth bias for each
material. Each vertex has its layer's colour and the ground's tone.

- **The lines on asphalt are triangles.** The browser works the paint out in every pixel of a road
  from four numbers a vertex. Here `paint_of` cuts each of an asphalt ribbon's triangles down to
  what of it lies in a line (`painted_lines`: the edge lines, the centre line and the lane lines,
  whole or broken, from the same packed profile) and lays the pieces over the road, one step nearer
  in the order. It costs no pixel anything and a few thousand triangles. Nothing is painted across
  a junction. The asphalt's patches, cracks and crumbling edge are not drawn.
- **A worn path's edge is ragged.** The fragment shader eats into the edge with two reads of the
  browser's own noise and fades the earth to green before it ends (`wornLook`, without its stones
  and damp patches). How far a vertex is from the middle is in its colour's alpha, and how ragged
  the layer is in two bits beside its order, so the vertex grows by nothing. The shader discards, for
  every ribbon, so ribbons are drawn after the ground.

**Water is flat, and its waves are in its light.** Its surface is drawn within 500 m of a tile, after the sky, blended over what
is under it: a mirror of the baked sky by the angle it is seen at (Schlick), over the water's own
colour, clear in the shallows and thinning to nothing at the shore. The fragment shader tilts the
mirror by the slopes of the five swells the boats ride (`shared::waves::SWELLS`, the two long ones at
a third, as a lake's short reach leaves them) and of three ripples of chop that fade out by 110 m,
and the sun glints off it. The surface itself does not rise and fall: a boat will sit on waves the
water round it only shades. `worldmesh::water` cuts the
surface every 1.5 m for the waves to bend, 153,000 triangles from the test view. The engine has no
waves that move it, so it makes its own surface (`surface_of`): a quad for each cell of the ground at the shore,
and one quad for a whole stretch of deep, level water, 17,000 triangles. The sky is read in the
fragment shader: read at the vertices, a quad a lake wide showed as streaks. Streams are
`worldmesh`'s ribbons as they are. Water takes no shadow and has no foam or current, and nothing is drawn differently from under it. A winter world's frozen water stays the ground's ice.

**Trees** are instanced, within 500 m of a tile. The tile lists every tree (116,000 in Umeå, at most
1,300 a tile): its place, height, crown and kind. Each kind's shape is in the arena once at three
levels (`trees.rs`), from the browser's numbers in `looks::trees`. Within 30 m a broadleaf's crown
is lumpy clumps of leaves round a dark core (the browser's leafy crown, built from the same seeds,
without its tufts, hanging strands and limbs, 500 to 2,100 triangles a tree) and a spruce is six
tiers of drooping boughs (522), laid as the browser lays them. To 120 m they are the browser's plain
shapes, 20-triangle crowns and 5-sided cones, and past that one 12-triangle crown or one cone, which
is also what casts the shadow. **Rocks** are among the tile's trees and are drawn the same way: a
ball cut by a few planes as `rocks.ts` cuts it from the same seeds, five carvings, 320, 80 and 20
triangles, a quarter of it under the ground. Which carving a rock is, its turn, how deep it sinks,
which of the four stones it is and how light are picked from its place by the browser's hash
(`looks::trees::hash_at`), and a tree is turned as the browser turns it (`tree_turn`). Rocks have no
tilt, stretch, moss, lichen or wet line. A tree is 48 bytes in a storage buffer: its place in the
world as floats (the frame's origin goes to the shader as floats and what they leave out, so nothing
is lost), its turn about the trunk, its size, how it leans once felled, and the shade and stone its
shape's colours are multiplied by (white and 1 for a tree). A tile's trees of one kind in one 64 m square are a grove, which
is culled and given its level as one.

- **Hundreds of draws are dear, triangles are cheap.** With a draw for each grove, 56,000 triangles
  of trees in 370 draws cost 5 ms and took the frame to 70 a second. With one grove a tile, 213,000
  triangles in 60 draws cost 1.1 ms. Sorting the draws nearest first changed nothing. Now each frame writes the trees to draw into an `order` buffer, kind
  by kind and level by level, and all the trees of a kind at a level are one draw: at most 27 for
  the eyes and 9 for the shadow map. The same 56,000 triangles then cost 0.4 ms.
- **A tree takes no shadow**, as the browser's take none (`receiveShadow` is off in `trees.ts`):
  not its own, not another tree's or a building's, and not the clouds'. Its far side is dark by how
  it faces the sun, and that is all. Trees have their own fragment shader for it (`tree_fs`), which
  reads neither the shadow map, the far shadows nor the cloud field. Taking shadows as buildings do
  cost 0.1 ms more at Umeå's centre with 93,000 triangles of trees in view (the eyes' pass 5.69
  against 5.61 ms, 5.69 against 5.58 and 6.42 against 6.31 in three runs, each a second of one and a
  second of the other in turn, 2016×2112 an eye). Rocks, placed as trees are, still take shadows, as
  the browser's do: they are a list and a pipeline of their own.
- **Trunks wear the browser's bark** (`bark` in `world.wgsl`, after `trees.ts`): furrowed ridges
  broken into plates on a brown trunk, and on a birch its peeling bands, dark dashes, scars and the
  dark fissured bark at its foot. It is arithmetic in `tree_fs`, with no texture. A trunk's corners
  say how far round it they are in their colour's spare byte, the first corner of a ring twice so the
  pattern closes on itself, and which bark in their normal's (`trees::bark_tube`); how far up the
  tree comes from the corner's height. It fades out from 18 to 40 m, as the browser's does. It cost
  0.03 to 0.06 ms at Umeå's centre (the eyes' pass 6.49 against 6.43 ms and 5.80 against 5.77, a
  second with and a second without in turn).
- **A tree casts by its far side** (the shadow pipeline culls front faces). Its shape is closed, so
  the shadow on the ground is the same.
- Not built: wind, limbs and their bark, and the fade between levels (a grove changes level at once, and at 30 m
  that is from clumps to a ball). Disc golf baskets, which the tile lists among its trees, are not
  drawn. A winter world's trees are as summer's.
- A grove takes its level as one, but a grove that reaches within 30 m gives each of its trees the
  near or the next level by the tree's own distance (measured below).

**The day is the browser's, baked.** The engine has no atmosphere. A spec in the client
(`quest-sky.spec.ts`) runs the browser's own day and night (`daynight.ts`, the soft look's palette and
its winter one) at every quarter of an hour and writes two files into `light/`: a table of the light
(where the sun and moon are, the light's colour, the fills, the sky's tint, the night's glow, the sun's
disc), and the sky itself as 96 pictures of 16 × 16 texels, 196 KB. A picture's columns run from the
sun's bearing round to opposite it, since the sky is the same on both sides of the sun, and its rows
from the horizon to straight up, crowded toward the horizon. The pictures lie one behind the other in a
volume texture, so one read gives the sky between two steps of the day, and counting the columns from
the sun keeps its glow in one place while the hours blend. The spec fails when the files no longer say
what the browser's day does; `UPDATE_QUEST_SKY=1 npx vitest run src/__tests__/quest-sky.spec.ts`
writes them again.

- **The sky has the light scattered many times.** The browser works that out on the GPU; the spec
  does the same sums in TypeScript. With single scattering alone the sky overhead at noon came out navy.
- **Surfaces are lit as in the browser**: the sun by the ground's share of it (`groundShare`, eight
  levels with straight lines between), the fill from the sky above and the ground below, the neutral
  tone curve. The curve is written as ramps added up, not as a table (see the spike's trap above).
- **The haze fades to the sky behind it**, read at the horizon in the vertex shader, so a far roof at
  sunset fades to the glow on that side and not to an average.
- **The exposure is baked too.** The browser's eye adaptation meters the picture; here its curve is run
  on the light that falls on open ground at each step, so the night is lifted as an eye would lift it,
  by at most the browser's 1.6. It does not open up in a dark forest.
- The sun's disc and glare are the browser's. The moon is a plain disc, and there are no stars. The
  clouds are the browser's ([Clouds](#clouds)).

**Glass** is `worldmesh`'s own mesh of the windows' panes, drawn with the whole buildings within
100 m, after the water: a tinted sheet lit as any surface, seen through by as much as it is clear,
with the curtains some windows have. After dark the lamps behind some of them come on (as the sun
goes under, `frame.disc.w`) and a lit pane is as solid as it is bright. As in the browser it mirrors
nothing. Panes break one by one ([Destruction](#destruction)).

**Dynamic resolution** is a ladder of three swapchains, 0.9, 1.05 and 1.2 of the recommended eyes,
each with its own foveation. A foveation map lies over a whole image, so drawing into a part of one
would put the sharp middle off centre; hence a swapchain a size. `resolution.rs` keeps a running
mean of the GPU's time for a frame and steps down a rung when it is over the budget (9 ms of the
11.1), and up when the frame would fit a larger rung with a fifth to spare, never twice within 45
frames. `--budget <ms>` sets the budget, so a low one shows the steps.

**There is no material table.** Everything drawn carries its colour in its vertices or in the
ground's array, and the few things a material would say (how ragged, which lamp, how deep) fit the
spare bytes of the vertex, so a table would have nothing to hold and every vertex would pay
for an index into it. It comes with the first textured model, the soldier or a vehicle in phase 4,
together with the bindless textures it would point at.

### Lamps

What is lit besides the sun and the sky (`vkengine::lamps`, the browser's `PointLights`): a
vehicle's headlights and searchlights, a burning vehicle's flickering fire, and the flash of every
muzzle and blast. They light every surface `shade_glowing` shades (the ground, roads, buildings,
trees, rocks, bodies and figures), by the browser's sum (`pointLight` in `lights.wgsl.ts`): a lamp's
light falls off as the square of the share of its reach left, is wrapped round a surface (0.6 of the
facing and 0.4 whatever the facing), and a beam's edge softens between two cosines. The water, the wires and
the particles are not lit by them, as in the browser. There are no shadows from them.

- **Eight a frame.** The browser bins up to 256 lamps into a grid over the ground; the headset's
  frame uniform holds `LAMPS` (8), three `vec4`s each, and every pixel looks at each of them. Those
  kept are the ones whose reach reaches into either eye's view, nearest the head first, nearness
  being the way to the edge of a lamp's reach (`lamps::pick`), so the lamp of the car one drives
  always comes first. A frame with none, any day with nothing firing, costs nothing.
- **Held and flashed.** A lamp that stays on is in the frame's `Moving::lamps`, given each frame.
  A flash is the particles' (`Pool::flash`): `effects::blast` and `effects::muzzle_sized` flash as
  they throw their particles, at the browser's strength, reach and life (a grenade's blast: 5 strong,
  40 m, 0.6 s; a rifle's muzzle 1.6 strong, 6 m, 0.07 s, growing with the gun's size to a cannon's
  7, 24 m, 0.15 s), fading as the square of what is left of its life.
- **The vehicles' lamps** (`crates/quest/src/lamps.rs`, the browser's `headlights.ts`) are on while
  the server sends `FLAG_LAMP`, until the vehicle is a wreck or a car's front lamps are smashed
  (`LIGHTS_BREAK`). They fade over a quarter second to their full strength at night and 15 % of it by
  day (`ambience::night_at`). A car's headlights shine from just ahead of the middle of its model's
  front `lamp` surfaces, dipped a little toward the road (warm white, 40 m, 0.5 rad); a gunship's
  searchlight from past its nose gun, along the gun (80 m, 0.25 rad), another helicopter's from
  under its nose, dipped; a Titan's from under its visor the way its head faces (cold white, 320 m,
  0.17 rad); anything else's from the middle of the front of its hull. A car's whole lamps glow while
  on, the white ones burning white and the red ones red.
- **A burning vehicle** lights its surroundings from where its smoke comes out, flickering in a time
  of its own (0xff7a24, 2.2 strong, 16 m), as the browser's `smoke.ts` does.
- `--compare lamps` leaves their light out, to measure what it costs; `cargo run --release -p
  vkengine --example shot -- --time 0 --lamp 3,0.8,beam --lamp 18,3` draws a headlight and a lamp on
  the Mac at night, and `--blast 5:0.1` a blast's flash.

Measured on the headset at night by the parked aircraft with `--compare lamps,panes` (2026-12-11):
a burning wreck's fire lamp and the helicopters' panes in view cost 0.3 ms of the GPU together
(9.0 against 9.3 ms, the eyes at 2016×2112); the two were not measured apart.

Not there yet: soldiers' headlamps
(`CARRY_LAMP`); a police car's flashing bar, the scanner's and the beacons' lights, a flare's and a
missile's motor's; a beam's cone in the air (the browser's beams pass); street lamps, which the
browser does not have either.

### Walls and roofs

A building's walls and roof carry the browser's patterns (`walls.wgsl.ts`, ported as `walls_look`
in `world.wgsl`): upright and lap boards with a board over each corner, brick in its bonds, cut
stone, mottled render, roofs of tiles, shingles, seamed sheet metal and felt, a footbridge's planks
and a railway bridge's ballast; each building's own tint, board width and age (paint worn grey in
patches, moss on old roofs, rust down old sheet), its concrete plinth, the damp over it, and the
darkening of a wall's foot. Every line is antialiased by the metres a pixel spans there
(`fwidth` of the place in the world) and evens out into its mean tone as it nears a pixel, so
nothing shimmers far off.

`worldmesh` already gave every vertex what the patterns need (`BuildingMesh::custom` and `uvs`),
and the engine used to drop it. `world::walled` now packs it:

| Where | What |
|---|---|
| The normal's spare byte | The pattern, 0 to 12, and sixteen times its corner boards' colour, 0 to 6 |
| The colour's alpha | The plinth's height in steps of 2 cm |
| `Vertex::extra[0]` | The building's seed, 1 to 65535, as the browser has it, so a house has the same tint and boards in both |
| `extra[1]` | How far over the foot of its walls the vertex is, centimetres, with 10 m added |
| `extra[2..4]` | How far along the wall its two ends are, centimetres: where the corner boards go |

That is what grew the vertex from 20 to 28 bytes, for every mesh (Umeå's centre: 20 MB of vertices
where it was 14). Only the buildings' pipeline reads the four numbers (`Pipeline::extra`,
`wall_vs`); a hurt building's pieces carry them too, so its pattern does not change when it is
holed. The patterns are laid out along the place in the world, not the tile, so they are where the
browser has them.

Measured on the headset at Umeå's centre with a wall across much of the view, at the full
1763 × 1847 an eye, with the patterns and without in turn (`--compare patterns`): 7.06 ms against
6.74 ms, so 0.3 ms, at 90 fps.

The far shells take their building's own tint too (`world::own_tinted`, the shader's `wall_own` in
the same floats, laid on the vertices' sRGB as the 2.2nd root of the linear factor), so a house's
colour no longer shifts as its shell gives way to it.

Not there yet: the far shells have no pattern, so a brick or boarded wall's mean tone still shifts a
little at the change; bullet dents, scorch and the stages of damage.

### Roads and paths

A paved road is the browser's asphalt (`asphalt.wgsl.ts`, ported as `asphalt_look`): the tarmac's
broad mottling, mended patches laid along the road with a sealed seam round them, cracks, some of
them sealed with tar, the tarred joint down the middle of a road with lines, grit close up, and an
edge that is dusty and crumbles unevenly into the shoulder. A bridge's asphalt deck has the same,
without the edge. A worn path (`worn_look`) is damp in its low patches and pale on the high ones,
with the odd stone, beside the ragged edge it had. The lines on a road stay triangles (`paint_of`),
and the dust the browser blows onto a road from the ground beside it is left out: the ground's
colour is not at hand in the road's shader.

An asphalt vertex carries what the patches and the edge go by (`world::road_extra`, read by
`ribbon_vs`):

| Where | What |
|---|---|
| The colour's alpha | How far from the middle of the paved or worn surface to its edge, 0 to 1 |
| `Vertex::extra[0]` | How far along its road, in steps of 10 cm, starting again every 6490 m (590 of the 11 m stretches the patches are laid by, so they lie the same after it) |
| `extra[1]` | How far right of the road's middle, centimetres, with 300 m added |
| `extra[2]` | The road's half width, centimetres |
| `extra[3]` | 1 on asphalt, and 2 more on a road with lines |

Measured on the headset standing on Umeå's four-lane road at 350,-532, the road across the lower
half of the view, at 1512 × 1584 an eye, with the roads' look and without in turn (`--compare
roads`): 9.2 ms against 8.7 ms at four samples a pixel, so 0.5 ms where the road fills the view,
twice what this stage was meant to cost. The walls' patterns and the glass cost nothing that one run
can tell there (`--compare patterns`).

The worn and crumbled edge is given back as no alpha and blended (the ribbons' pipeline is
`Blend::Over`, still writing depth), not discarded: a draw that discards is tested against the depth
late on the headset's GPU, after its shading, so the stretch of road behind a house was shaded and
then thrown away ([below](#getting-more-out-of-the-tiled-gpu)). On the Mac the picture is the same
but for a few dozen pixels along the ragged edges; on the headset it is not measured yet.

### Paint, rim light and glass

What moves through the world stands out from the ground behind it as in the browser (`lit.ts`,
`standard.wgsl.ts`): `body_fs` draws a hard band of the sky's and the sun's light round the outline
of every vehicle, animal and soldier, as wide on a far figure as on a near one, and one hard spot
where a vehicle's paint mirrors the sun toward the eye (a car's 0.7, an armoured vehicle's 0.15).
A `Body` says which with its `Finish`; a tracer or a bloodstain has `Finish::PLAIN`.

A vehicle wears its own paint. `models::load` marks the vertices of a model's `paint` material in
the normal's spare byte, and a body's row has the colour they are drawn in. Which of its kind's
paints a car wears goes by its id, from the same lists as the browser's (`crates/quest/src/models.rs`
repeats `KINDS` of `client/src/render/car.ts`, and the helicopter's, the aeroplane's and the
Titan's), so both clients see the same red Volvo. A tank's camouflage is a texture in the browser
and is left as modelled here, as are the seaplane's and the boats' paints.

A window's glass mirrors the baked sky (`glass_fs`): a little seen square on, and most along the
wall. The browser's glass does not.

People are dressed as the browser dresses them (`character.ts`'s `dress`): the model's `outfit`
material (white but for its shading) is marked as a vehicle's paint is, and a `Figure`'s `outfit`
tints it, so a soldier's bands are their player's colour (`Wrist::colour_of`, by their id until the
server's profiles say), a civilian's top is one of the browser's twelve and their cut one of its six,
both picked by their id with the browser's own hash (`models::pick`), and a zombie wears a civilian's
cut in rags. Police officers and medics wear their uniforms as modelled. What a blast or a round
tears off a body keeps its wearer's colour. `cargo run --release -p vkengine --example shot --
--outfit 0x3a86ff --model client/public/models/player.glb#body_soldier@idle:0.1` draws one so.

A vehicle's panes are seen through by as much as the browser's (`models::seen_through`): a car's are
0.4 solid (the jeep's, the snowmobile's, the golf cart's, the snow racer's and the AMV's stay as
modelled), the gunship's and the aeroplane's 0.45, the air ambulance's 0.3 and the police
helicopter's 0.35. A `Body` whose `Finish::clear` is over nought is drawn with the bodies' own
shaders in a list of its own (`PANES`), laid over what is behind it after the water and the
buildings' glass, from both sides, writing no depth and casting no shadow, so whoever sits in a car
is seen through its windows. `--compare panes` draws them solid, to measure what they cost. `cargo
run --release -p vkengine --example shot -- --glass 0.6 --model
client/public/models/volvo_240.glb` draws one so. A car's lamps glow while they are on
([Lamps](#lamps)), not otherwise: the browser draws its `lamp` surfaces unlit, so they read lit by
day too.

Measured with the lamps ([Lamps](#lamps)): together 0.3 ms of the GPU. Not there yet: a zombie's skin is the dummy's
yellow, not the browser's grey-green.

### The ground's paint

The ground was one flat colour a cell of the terrain's grid, 2 m or more across. It is now painted
as the browser paints it (`paintCover` and `paintOcclusion` in `client/src/render/terrainmesh.ts`),
by `worldmesh::ground::paint::paint_cover`, with the same colours, layers and hashes:

- each cover's colour inside its own outline, and over it the drifts and patches that vary it
  (richer and drier grass in a meadow, lichen and pink granite on rock, worn patches on a lawn),
  anchored to the world so that they run on across the edge of a tile;
- a wood's floor by the stand over it (pine heath, spruce moss, grass under birch), fading between
  the cells of the forest's grid, and what each tree drops round its foot;
- gravel round the houses of a garden, straw under standing crops;
- the frayed line where natural ground meets natural ground (`fray_moves`, which the browser
  already took from `worldmesh`);
- the ground darkened at the foot of every wall, more between two houses, and under each tree
  that stands outside a wood.

The browser fills and strokes paths on a canvas; here every texel is worked out by itself from the
cover painted last over it, so an edge is a texel's step and not a blended one. A layer's noise is
a 256-texel tile made once and kept, as in the browser. A garden's flower beds are left out (they
need the garden's plan, which the engine does not make yet), and in winter everything but asphalt
is snow, with the shade at the walls.

The colours and layers are one table with the browser's (`looks::paint`, which the browser reads
through `looks.generated.json`); a park's drifts are the meadow's round it, as in the browser, and
only trees shade the ground under them, not rocks, bushes, flags or baskets.

A tile's texture is 2 texels a metre (`looks::paint::TEXELS_PER_METRE`), half the browser's 4: Umeå's 256 m
tiles are 512 texels a side, 1.4 MB with their smaller levels, and the array's 128 layers 180 MB of
the headset's memory. Painting one takes 6 to 15 ms on the Mac, its rows shared out between four
threads; the worker that makes tiles does it, so the frame never waits.

Near the eye, where the paint is green, the ground's shader draws the browser's sward
(`sward.wgsl.ts`, as `sward_layer` in `terrain_fs`): two of its four layers of small strokes of
grass, a fine one (9 cm cells) and a coarse one (22 cm), each in its own grid turned to the other, rooted dark and yellower at the tip, each fading out once its
cells are a few pixels across and averaging to the colour it fades to. The browser draws it where
its grass mask says grass grows; here it goes by how much greener than red or blue the paint is,
which also puts it on a wood's moss.

Measured on the headset (`--compare grass`, two samples a pixel): 0.4 ms on Umeå's road at 350,-532
with the smallest eyes, and 1.65 ms at the forest's edge at 690,-700, 6.38 ms against 4.72 ms, with
the largest eyes (2016 × 2112) and the ground over most of the view. It is the dearest single look
measured so far. With all four layers it cost 0.94 ms at Umeå's centre (300,-520, the largest eyes,
8.03 against 7.09 ms); cut to two it costs 0.71 ms there (8.00 against 7.29). The coarse layer
reaches furthest and so covers the most pixels, which is why half the layers saves only a quarter of
the time. A shorter reach (leaving out the coarse layer, so the strokes end where 13 cm cells fade)
is the next cut if more is needed.

### Fences, walls and power lines

`worldmesh::lines` already made a tile's fences, walls, guard rails and power lines for the
browser, and the engine drew none of them. `world::lines_of` now takes its three meshes, within
300 m (`LINES_RADIUS`), as two draws a tile:

- What is solid (posts, poles with their crossarms, rails, walls) is a mesh of the buildings'
  kind with no pattern, seen but casting no shadow.
- What is strung (`Kind::Strung`, drawn after the glass, blended, writing no depth): a wire is a
  ribbon the vertex shader turns to face the eye, pushes out to 0.7 of a pixel where it would be
  thinner and then draws as see-through as it is thin, and swings in the wind between its poles
  (`strung_vs`, after `lines.ts`); a game fence's netting is panels the fragment shader draws the
  mesh on, its rows closer at the foot, a faint veil far off. A wire's vertex has the way the wire
  runs in place of a normal, its side and swing in the fourth, and its radius in the colour's
  alpha; a net's has where it is along the fence and how high in `Vertex::extra`.

The frame's uniform has the height of the eye's picture in pixels (`eye.w`) for the wire's width.
A piece of fence or wall the server says is broken (`OBJ_LINE` in `Destroyed`) is left out, and
put back when it is mended (`Regrown`): `Streamer::broke` marks the tile and the worker makes its
lines again. A joiner is told of what is broken as of what is felled.

Not there yet: the wires and the netting cast no shadow, and a broken piece only vanishes.
Not measured on the headset yet.

### Clouds

The clouds are the browser's (`engine/src/passes/sky.ts`, `materials/sky.wgsl.ts`): cumulus 1800 m up
with thin cirrus far above, lit by the sun and the moon, drifting with the wind aloft and slowly
boiling, and casting their shadows on the ground. They go by the server's clock (`Scene::clock`), so
they stand where the browser has them. The weather is left out on the headset, so the cover never
changes: four tenths (`clouds::COVER`), the fair day the headset's wind and birds are made for.

The browser traces a ray through the cloud layer for every pixel of sky, up to ten reads of the
cloud field each. Two eyes of 2016 × 2112 cannot afford that, so the headset traces the rays
somewhere else (`clouds.rs`, and the `cloud_*` shaders at the end of `world.wgsl`):

- **The cloud map** is the browser's noise, made once on the CPU, number for number (`clouds::map`).
- **The cloud field**, 512² with its mip chain, says how far each point of a 6 km tile is in from a
  cloud's edge. It is worked out from the map by compute in four steps (the density, smoothed along
  x, smoothed along z, the distances), one step a frame in the first four frames of every sixteen.
  The smoothing is the browser's 7 × 7 box done as two passes of seven taps. The smaller levels are
  blits.
- **The panorama**, 1024² of half floats, is the clouds all round the sky: the upper half of the
  sphere folded into a square (the browser's `skyPanoramaUv`), about twelve texels a degree. Compute
  traces the browser's rays into 64 rows of it a frame, so all of it is drawn again every sixteen
  frames, 0.18 s. The clouds are so far off that both eyes see the same picture of them, and in
  0.18 s the wind moves one a twentieth of a degree.
- **The eyes' sky** reads the panorama once a pixel and lays it over the baked sky, under the sun's
  and the moon's discs. The water's mirror and the glass's read it too.
- **The shadows** are one read of the field's third level for each lit pixel that the shadow map
  leaves in the sun (`cloud_shade`), 0.55 of the sun's light in summer and 0.3 on snow, as in the
  browser.
- **The sunlight on a cloud** is baked into the day's table with the rest of the light
  (`Light::cloud`).

Left out, with the weather: the overcast's grey over the whole sky, the rainbow and lightning. The
shaders keep the browser's overcast terms, which a cover of four tenths leaves at nothing.

Measured on the headset at Umeå's centre, noon, 2016 × 2112 an eye at 545 MHz, with and without in
turn (2026-12-11):

| | Frame |
|---|---|
| No clouds (`--compare clouds`) | 6.40 ms |
| Clouds | 6.67 ms |
| Clouds without their shadows on the ground (`--compare cloudshade`) | 6.57 ms |

- A strip of the panorama is 0.11 ms of compute every frame, and a step of the field 0.15 to 0.27 ms
  more in four frames of sixteen (the profiler's trace). The eyes' pass is 0.06 ms dearer, nearly all
  of it the shadows.
- The worst frame of a second was 6.9 to 7.0 ms against a mean of 6.65 ms.
- The first frame with clouds makes the whole field and panorama at once, about 2 ms. `--compare
  clouds` pays that every time it turns them on again, which is in its mean.

`shot --clouds off` leaves them out on the Mac, `--clouds plain` only their shadows, and `--clock
<seconds>` sets the server's clock they go by.

### Far shadows

Past the shadow map, which reached 96 m then, nothing cast a shadow, while the ground is drawn to 1200 m: hills, forest
edges and houses off in the distance stood in full sun. The browser's far shadows
([SUN-HORIZON.md](SUN-HORIZON.md)) carry the sun's shadow on past its near map with the sun's horizon
over a height map, and the Quest does the same, made differently (`horizon.rs`):

- **The heights are made on the CPU, not drawn.** The browser draws what holds still from straight
  above once a second, a frame that costs more than the rest, and in the headset such a frame is a
  dropped one. Here the tile worker works out each tile's tops as it makes the tile's terrain, shells
  or trees (`Tops::of`): a texel every 2 m, the ground's height raised to a building's roof over its
  footprint and to a tree's crown over its disc, the crown highest over the trunk and 60% of the tree's
  height lower at its rim. Buildings razed and trees felled are left out. A tile's tops are made again
  with it, so a crater, a fallen house or a felled tree comes into them once its tile is remade.
- **The march is on a thread of its own** (`Horizon`): the tops of the tiles round the eyes laid into
  one map 1024 texels (2048 m) a side, then from each texel toward the sun as the browser's
  `HorizonPass` does (a texel at first, 6% more of the way gone at each step, out to 400 m of relief
  over the sun's climb), stopping as soon as nothing further could stand over the line. It is made
  again when the sun has turned 0.004 radians (every 2.3 s of the hour-long day, about 150 ms of one core each time on the headset), when the eyes
  have gone 256 m from its middle, or 2 s after tiles last came in or were remade. On the Mac it takes
  60 ms at a sun 3° up over rough ground and 30 ms at 30°; the log says what it takes on the headset
  (`far shadows made round x,z from n tiles in t ms`).
- **The engine only copies it in** (`Engine::set_horizon`): `R16G16_UINT`, the height a point must
  stand at to see the sun in tenths of a metre over the map's lowest, nought where nothing hides it,
  and how far off what hides it stands, metres. 4 MB, copied once each time it is made.
- **The shader** (`sunlit` and `far_shadow` in `world.wgsl`) reads the four texels round a point,
  pushed off it by three metres along its normal, compares the point's height with each over a soft
  edge of 0.4 m and 1.5 cm a metre of distance to what casts, as the browser does, and fades to light
  over the outer 15% of the map. The shadow map now gives way to it from 60% of the way to its edge
  (30 to 50 m from its middle) rather than fading to light over the last 15%, so a near shadow melts
  into the far one. Inside that the far shadows are not read at all.
- **The shadow map shrank to the browser's** once the far shadows carried on past it: 50 m to each
  side of its middle (25 m ahead of the eyes) in place of 96 m, so its texels are under 5 cm and a
  shadow's edge steps half as far, and it holds fewer casters. Tree trunks 40 m ahead still cast
  sharp shadows; the far shadows take over 50 to 75 m ahead, where a 2 m texel is a few pixels.

`--compare far` leaves them out every other second on the headset, and `shot --far off` on the Mac.

Like the browser's, it knows only the tops of things: a roof is as high as its ridge all over, the
ground under a bridge sees the bridge standing on it, and what moves casts no far shadow.

Not measured on the headset yet.

### Holding 90 Hz

`scripts/quest-heat.sh [seconds] [minutes]` follows the headset plugged in over USB beside a run:
a line every few seconds of the GPU's clock and the most it may run at now (`kgsl-3d0`'s `gpuclk`
and `max_gpuclk`), its temperature, both CPU clusters' clocks and caps, and Android's thermal status
(0 none; the system throttles from 2). Its "hottest" column is the thermal service's cached figure
and stays put; the GPU's own temperature is read live.

Measured 2026-12-11 at Umeå's centre (`--still --at 300,-520`, the server's day), three stand-ins
(`walker` with `fire`, `grenades` and `rockets`, each rejoining every 75 s for a fresh loadout)
firing round it, for 21 minutes: 90 fps throughout with no frame repeated, the thermal status 0 in
every line, the GPU at 60 to 63 °C under its full 640 MHz cap and running at 492 to 545 MHz. The
big cores' cap went from 2361 to 2208 MHz in the first two minutes and stayed there, the session's
level and not heat. What gave way was the size of the eyes: dynamic resolution stepped down from
2016 × 2112 to 1763 × 1847 within the first minute and never climbed back, the GPU at 7.2 to 8.8 ms
a frame there. At the centre the limit is the GPU's work in a frame, not its heat.

With both eyes in one field of view and half floats in the fragment shaders
([below](#getting-more-out-of-the-tiled-gpu)) the same view, with nobody firing, is 6.4 ms at
545 MHz where it was 6.9 ms. Under the same three stand-ins (ahead of the view at 292,-535, 296,-542
and 300,-550) for 200 s at the 9 ms budget, a run of each on the same evening: the eyes stayed at
2016 × 2112 for 196 of 212 s and were at 1763 × 1847 for 16 (the GPU 6.85 ms a frame on average,
8.4 at most, 9 frames repeated), where with an eye's own view and whole floats (`--own-views`,
`VK_PRECISE=1`) they were at 2016 × 2112 for 2 s, at 1763 × 1847 for 196 and at 1512 × 1584 for 14
(7.7 ms on average, 14 frames repeated). The GPU ran at 492 MHz in both.

### Getting more out of the tiled GPU

What Meta's native guides, Qualcomm's Adreno best practices, the Vulkan guide's page on tiled GPUs
and Igalia's write-up of the Adreno's low-resolution depth (LRZ) say, read for the Quest 3's
Adreno 740 (about 2 MB of tile memory). The GPU draws the frame in tiles (bins). It first runs a
position-only copy of each vertex shader to sort the triangles into bins, and rejects hidden pixels
by a coarse depth before shading them. Where binning does not pay, it can draw straight to memory
instead ("direct" rendering, the driver's choice).

**Already as they advise**:
- One pass for both eyes (multiview). Each attachment is cleared on load, and depth and the
  multisampled colour are never stored, lazily allocated, and resolved in the tile by a resolve
  attachment. Meta profiles a pass that stores and loads instead at 1.5 ms for the colour's store
  alone, and says `vkCmdResolveImage` "could easily add 3 ms".
- Forward shading, and no full-screen pass after the eyes': one with no depth and no MSAA is drawn
  direct, without foveation.
- Opaque draws nearest first, blended ones after them, one depth direction throughout, and no depth
  written by a fragment shader.
- The second density map extension, and `SUSTAINED_HIGH` CPU and GPU levels (`xr::settle`).
- The frame's uniform is about 600 bytes, well under the 7372 Qualcomm says stay on chip (a test
  keeps it so).

**Tried and measured**, on the headset standing on Umeå's four-lane road at 350,-532 (`--still`),
each pair in runs taken in turn, two of each, which agreed within 0.05 ms:

| What | Frame on the GPU at 1512 × 1584 an eye | |
|---|---|---|
| Four samples a pixel | 9.2 ms | |
| **Two samples a pixel** | **7.15 ms** | the default now |
| Four samples, subsampled images | 9.2 ms | |
| Four samples, whole images | 9.12 ms | the default now |

- **Two samples a pixel** (`passes::SAMPLES`, `Config::samples`; `--samples 4` on the headset and in
  `shot` for four) save 2 ms of a 9 ms frame. At four the frame sat on the budget and dynamic
  resolution never left the smallest eyes; at two it climbs to the larger ones. Qualcomm calls 2× MSAA
  "practically free", and fewer samples make bigger tiles (288 × 320 at two, 288 × 160 at four). On
  the Mac the power lines and tree edges at 690,-700 look nearly the same at two, since the wires keep
  their 0.7 px width in the shader.
- **Subsampled eye images gain nothing.** With `XR_META_vulkan_swapchain_create_info` the foveated
  swapchains are made with `VK_IMAGE_CREATE_SUBSAMPLED_BIT_EXT`, kept at the foveation map's density
  and spread out by the compositor, and the pass's own colour and depth are made so too
  (`Config::subsampled`, which needs `maxSubsampledArrayLayers` of 2). It measured 0.08 ms slower, so
  it is off, and `--subsampled` asks for it to try again on a later runtime. MoltenVK has no density
  map, so only the headset runs this.
- **Roads blend their edge in place of discarding it** ([above](#roads-and-paths)), so a road's
  fragments are tested early against the coarse depth. The road still costs 0.5 ms where it fills
  the view (`--compare roads`), as with the discard: its cost is the asphalt's shading, not the test.
  The remaining discard is the overlay's, drawn last.
- **The tiles' size** is read for each rung with `VK_QCOM_tile_properties`, logged ("tiles of the
  …×… eyes"), and given to the runtime with `XR_META_tile_properties_hint`, which takes it. The
  tiles are the same at every rung, and the rungs are not yet whole tiles.

**What the profiler says.** `ovrgpuprofiler` is on the headset (`adb shell
/system_ext/bin/ovrgpuprofiler`): `-e com.ragnarok.quest.dev` before the app starts turns on the
detailed mode its trace needs (`-d` after), `-t 0.5` traces half a second of surfaces with the
stages of each, and `-r="2,4,8,…"` prints chosen counters once a second (`-m` lists them). At the
road at two samples, smallest eyes, 466,000 triangles:

| Surface | Mode | Bins | Binning | Drawing | Colour stored | All |
|---|---|---|---|---|---|---|
| Shadow map, 2048² | direct | 1 | | 0.56 ms | | 0.57 ms |
| Eyes, 1512 × 1584 × 2 | binned | 30 of 288 × 320, 20 drawn | 2.2 ms | 3.7 ms | 0.28 ms | 6.2 ms and the compositor's preemption |

- **Binning is a third of the eyes' pass**, and the same 2.2 ms at the larger eyes (1763 × 1847, 42
  bins, 24 drawn): it goes by triangles, not pixels. Every vertex of the frame is fetched twice, 28
  bytes interleaved, through both eyes. So the far ground got a coarser level and the buildings
  are whole by block, not by tile ([above](#the-engine)): 264,000 triangles in place of 466,000,
  and binning 1.5 ms at the largest eyes (2016 × 2112). With the time it gave, dynamic resolution
  climbed from the smallest eyes to the largest, at 8.65 ms a frame and 90 fps. A stream of positions
  alone for the binning pass is what could shrink it further.
- **The fragments are not waiting on textures**: 2 % of the time stalled on a fetch, the texture
  pipes 26 % busy, 1.1 fetches a fragment. They run 118 ALU instructions a fragment, the shaders
  are 58 % busy and the ALUs used to 55 % of what they could do, 17 % of the instructions half
  precision. Fragments are 88 % of the shaders' time, vertices 12 %.
- The coarse depth (LRZ) is busy 80 % of the time and kills 550 million pixels a second; it kills
  no whole triangles. The average triangle covers 56 pixels. The GPU ran at 545 MHz.
- The shadow map is drawn direct (one bin), which is what a depth-only pass with no MSAA is.

**One field of view for both eyes** (Meta's "symmetric projection", 2026-12-11). The Quest 3's eyes
each see 54° outward and 40° inward, so the same thing falls in different tiles for each. Both are
now drawn with the view that holds both (54° to each side), into an image 1.2425 times as wide
(`SHARED_WIDER`, 2505 × 2112 for the largest eyes), of which each eye sees a part as large as its own
image was: the left eye the left 2016 pixels, the right eye the right 2016 (`world::shared`, laid
out each frame from the headset's real fields of view). `VK_QCOM_multiview_per_view_render_areas`
gives the pass each eye's part (`Engine::view_areas`), and the GPU leaves the rest of each layer
undrawn; the compositor is given each part with the eye's own field of view, so it shows what it
did before, and a capture of the left eye is the same picture. `--own-views` goes back to an eye's
own view, to measure.

At Umeå's centre (`--still --at 300,-520 --time 0.5 --budget 20`), nine runs of each taken in turn:

| | Binning | Drawing | Colour stored | The app's timers, both passes | GPU cycles a frame |
|---|---|---|---|---|---|
| An eye's own view, 2016 × 2112, 49 bins | 1.78 ms | 3.53 ms | 0.44 ms | 6.82 to 7.12 ms | 4.01 to 4.15 million |
| **The shared view, 2505 × 2112, 63 bins** | 1.89 ms | 3.17 ms | 0.44 ms | 6.53 to 6.70 ms | 3.87 to 3.96 million |

- That is 0.25 ms by the profiler's stages and 0.35 ms by the app's timers, 4 to 5 % of the frame
  and the low end of the 5 to 15 % Meta states: binning costs 0.11 ms more (more bins, and a wider
  view to cull by), drawing 0.36 ms less. The rows are runs at 545 MHz with 319,000 triangles; the
  runs at 492 MHz and those with 325,000 (something of 6,600 triangles is there in some runs and not
  in others, whichever the view) differ by the same amounts.
- **The runtime's foveation map follows the part submitted.** Read back from the 2505 wide swapchain
  (79 × 66 texels of 32 pixels), the left eye's map has its pattern in the first 63 columns, sharp
  round the eye's own axis, and nothing in the last 16; the right eye's is the mirror of it. So the
  runtime's maps are used as they are. The pattern is written some frames after the swapchain's
  foveation is set: read straight after, every texel says full density.
- **The GPU's cycles a frame put runs on one footing**: `gpubusy` in `/sys/class/kgsl/kgsl-3d0`
  gives the microseconds the GPU was busy of those gone since it was last read, and that share times
  `gpuclk` over 90 is the cycles a frame costs, whatever the clock was. It counts the compositor's
  work too.
- Pin the time of day (`--time 0.5`) for runs that are to be compared: on the server's clock the
  sun moves, and the shadow map held 120,000 to 175,000 triangles from one run to the next.

**Half floats in the fragment shaders** (2026-12-11). naga writes no `RelaxedPrecision` (GLSL's
`mediump`), so `crates/vkengine/build.rs` adds it to the SPIR-V it makes for each fragment shader
(`relaxed`): to every 32-bit float a function works out, but for those that something needing every
bit is made from, however far back. Those are a place in a texture, a depth compared, a float cut to
its whole or its fraction or made an integer (the hashes), an angle, an exponent, a length, a dot
product and a slope across the screen. Metres, texture coordinates and hashes so stay whole, and
about 45 % of the floats, the arithmetic of colours and light, are half. `VK_PRECISE=1` at build
time leaves them all whole, to measure. Builds taken in turn at the centre, five of each:

| | Drawing at 545 MHz | at 492 MHz | GPU cycles a frame |
|---|---|---|---|
| Every float whole | 3.18 to 3.21 ms | 3.53 ms | 3.87 to 3.94 million |
| **Half where it is safe** | 3.02 to 3.03 ms | 3.32 ms | 3.73 to 3.90 million |
| Every float half (the picture broken) | 2.62 ms | 2.87 ms | 3.52 to 3.62 million |

- That is 0.18 ms, a quarter of what marking every float gives. With every float half the walls
  are black, the strokes of grass gone and the shadows' edges in blocks, so the rest of that
  0.6 ms is not to be had by a rule: it would take the shaders rewritten so that their metres are
  small before they are used.
- The headset's captures of the centre by day and of four of the server's spawn places (one at
  night) are the same picture with and without, 48 to 50 dB apart where two captures of one build
  are 50 to 52. Scars, wall patterns close up and lamps at night were not looked at closely: a fault
  seen there is tried first with `VK_PRECISE=1`.
- The desktop's `shot` draws the same shaders with validation on. MoltenVK takes no notice of the mark.

**Not tried yet**:
- Fewer triangles where they are too small to see, against the 1.9 ms of binning, and 16-bit indices.
- The grass's coarse layer left out, if more time is wanted: at the centre the strokes cost 0.55 ms
  with both layers and 0.27 ms with the fine one alone (`--compare grass` in a build of each), but
  the fine layer fades out where a pixel spans 3 cm, so the strokes would end a few metres from the
  feet and not at the 7.7 cm the 22 cm layer reaches to.

**Tried, and no faster**:
- ASTC for the ground's 180 MB of RGBA8 was not built, since it has no time to give (2026-12-11):
  with the ground's sampler held to its third level and coarser (`min_lod` 2, a sixteenth of the
  texels read), drawing took 3.33 ms against 3.30 to 3.33 ms at 492 MHz. The fragments do not wait
  on the ground's texture, as the profiler's counters said. ASTC would save memory and nothing else,
  and the cover is painted on the headset as tiles come in, so it would need an encoder there.
- Coarser levels for the ground (2026-12-11): a tile's terrain at its finest within 20 m, then 80 m
  and 320 m, against the 30, 120 and 480 m of `LEVELS`. At the centre that is 120,000 triangles of
  ground for 125,000, and the frame the same at either clock (6.83 against 6.84 ms at 545 MHz,
  binning 1.76 against 1.77 ms). The town is flat, and what the ground costs there is not its
  terrain's levels. Reverted.
- A position-only vertex stream for binning (2026-12-11): each mesh's positions in a buffer of their
  own and the rest of the vertex in another, so binning fetched 12 bytes a vertex instead of the
  whole. At Umeå's centre binning took the same 1.8 ms; the first runs looked slower only because
  the GPU's clock had dropped from 545 to 492 MHz between them (the profiler's `StoreColor` time
  follows the clock, so it puts runs on one footing). Binning there goes by the triangles, not the
  bytes fetched, and the change was reverted.

**For what comes next**:
- No texture reads in a vertex shader. They run twice, in binning and in drawing, and many of them
  tip the driver into direct rendering. `particle_vs` reads the shadow map once a corner; the eyes'
  pass is still binned with it (the profiler's "HwBinning"), so it stays.
- Triangles of at least 4 pixels.
- No `discard` in the opaque lists. Anything cut out (leaves, blades) goes after them or is made
  of geometry.

### On the desktop

```sh
brew install molten-vk vulkan-loader vulkan-validationlayers
cargo run --release -p vkengine --example shot -- --world worlds/umea --at 300,-520 --yaw 200 --out shot.png
```

`shot` streams the world in around `--at`, draws frames until the tiles are in, and writes the left
eye as a PNG, with the GPU's times, the triangle counts and the arena's use. `--up` is the eyes'
height over the ground in metres, `--yaw` and `--pitch` are degrees, and `--size` is the eye's
`WxH`, and `--time` is the time of day, 0 to 1 from midnight (0.5, noon, without it). The validation layers are on, and a complaint from them fails the run (`VK_VALIDATE=0` turns
them off). Its times are MoltenVK's on an Apple GPU and say nothing of the headset.

- **Homebrew's libraries are not on the loader's path.** `shot` starts itself again with
  `DYLD_FALLBACK_LIBRARY_PATH` holding `/opt/homebrew/lib`, or the validation layer is not found.
- **MoltenVK is a portability driver.** The instance needs `VK_KHR_portability_enumeration` and the
  device `VK_KHR_portability_subset`, with its features asked for and turned on: a multisampled
  image with two layers is one of them.
- **No lazily allocated attachments on MoltenVK.** With them the depth test failed everywhere and the
  picture was the clear colour. `Gpu::lazy` is off on the desktop and on for the headset.

### On the headset

```sh
scripts/quest-run.sh --world worlds/umea --at 300,-520           # fly it
scripts/quest-run.sh --world worlds/umea --at 300,-520 --still   # measure it, headset on the desk
```

`--world` copies the world's `world.msgpack` and `tiles/` to the app's files on the headset (only what
changed, after the first time) and starts the app in the world at `--at`, at 1.2× the recommended eyes
with high foveation. The left stick flies the way the head faces, the right turns in 30° steps and
rises or sinks. `--still` fixes the view, level and 1.6 m up, and ignores the sticks, so two runs
draw the same thing. `--time` pins the time of day, as for `shot`; without it a world joined on a
server is at the server's, as the browser has it (`shared::day::phase` of the tick others are drawn
at, an hour a day), and one flown alone at noon. `--compare trees` (or `ground`, `buildings`, `draped`, `water`, `patterns` for those on walls and roofs and the glass's mirror, `roads` for the asphalt's and worn paths' look, `grass` for the strokes of grass on the ground, several with commas) leaves those out every other second, to measure them. `--budget 6` lets a frame cost 6 ms on the GPU before the eyes are drawn smaller (9 without it). `--own-views` draws each eye with its own field of view and not the one both share ([above](#getting-more-out-of-the-tiled-gpu)). The log says once a second what a frame cost.

Umeå's centre from 300, -520, fixed view, 2016×2112 an eye, high foveation, 90 Hz with no frame
repeated (2026-12-05):

| | GPU, ms | Shadow map | Eyes | Triangles in the eyes | In the shadow map | CPU, ms |
|---|---|---|---|---|---|---|
| Every building whole | about 10 | 1.7 | 8.5 | 1,200,000 | 800,000 | 0.7 |
| Shells past 100 m and in the shadow map | 5.1 to 5.9 | 0.6 to 1.2 | 4.4 to 4.7 | 425,000 (235,000 ground) | 233,000 | 0.7 |

That is about 2 ms for the two passes with little in them and 5 to 6 µs for each thousand triangles,
through both eyes. The same view measured 5.1 ms and, later the same evening with the headset warm,
5.9 ms, so differences under a millisecond between runs mean nothing. Over half the triangles left are the ground,
at levels of detail chosen for a browser's screen.

**With the nearer levels of detail and the baked day**, which came after this table, the same view
measures 4.9 ms on the GPU (shadow map 0.45, eyes 4.5) at 90 frames a second, with 355,000 triangles
through both eyes (166,000 ground) and 133,000 in the shadow map, and 0.85 ms on the CPU. Dusk
(`--time 0.74`) measures the same, with 156,000 triangles in the shadow map as the low sun's map
reaches more buildings. The frame time held within 0.05 ms from second to second in both runs.

**With roads and water** the same view holds 90 frames a second with none repeated, at 398,000
triangles (draped 24,000, water 19,000), and they cost 0.3 ms. That is from `--compare draped,water`, which leaves
them out every other second and says in the log which a line is: over a minute, 6.23 ms without and
6.56 ms with. The split between the two passes is not to be trusted at this size (the shadow map read
0.4 ms less with them, though it draws the same): on a tiled GPU the passes' timestamps are not where
the work is. Add the two.

- **Compare in one run, never between runs.** That run's 6.2 ms is the view that measured 4.9 ms an
  hour before, unchanged, and a run in between wandered from 5.0 to 8.0 ms in twenty seconds: the GPU's
  clock moves under the sustained level, as the spike found.
- From under the river's surface at 600, -940, with blended water over the whole of both eyes, a
  frame is a steady 4.4 ms (139,000 triangles), so the water's blending and its read of the sky are
  affordable over a full view.

**With roads, water and trees**, everything so far, the same view is 6.8 ms at 90 frames a second with
none repeated: 454,000 triangles (56,000 of them trees) in 70 draws, against 5.0 ms for the ground and
buildings alone in the same run (`--compare trees,draped,water`). That leaves 4.3 ms of the frame.

**With everything in phase 3** (leafy crowns and tiered spruces, rocks, the roads' paint and worn
edges, glass, waves) the same view is 7.6 ms at 90 frames a second with none repeated: 500,000
triangles in 77 draws, against 5.8 ms for the ground and buildings alone in the same run. One at a
time (`--compare`, each its own run): trees 1.2 ms, the buildings with their glass 1.35 ms, what is
draped 0.25 ms, water 0.1 ms. That leaves 3.5 ms of the frame.

- **A near level of detail is chosen tree by tree.** With a whole grove taking the leafy level at
  once, a 64 m square of thousand-triangle crowns round the player, the trees cost 2.1 ms. With each
  tree of a near grove choosing by its own distance they cost 1.2 ms, which is what all-plain trees
  measured in the next run (1.0 to 1.45 ms): the leafy crowns within 30 m cost nothing that can be told
  from one run's drift to the next.
- **Dynamic resolution steps, and smaller eyes save less than their pixels.** With `--budget 5` the
  eyes went from 2016×2112 down to 1512×1584 with no frame repeated, and the frame from 7.6 to
  6.2 ms: 44 % fewer pixels for 18 % less time. Most of this frame is triangles and fixed cost, so
  the ladder is a safety net here, as Space Warp is, and not the way to buy time.
- **The system holds a launch back while one of its dialogs is open** ("Launch is blocked because: a
  Reprojected OS dialog is currently showing" in `adb logcat`), with nothing in the app's own log,
  and ends a session that has started when one opens.

- **Measure inside the boundary.** With the headset outside its boundary the system fades the room
  in under the picture and draws alongside the app. The bare view then read 8.5 ms, not 5.0, and the
  last commit's build read 9.1 ms. The system's own log line says so: `adb logcat -s VrApi:I` shows
  `LCnt=3` (three layers composited) and a second process's line, against `LCnt=1` when the app is
  alone. Check it before believing a number.
- **Many draws in an indirect list are dear.** Each mesh cut into eight draws (560 in all, the same
  triangles) took the frame from 8.7 to 13.4 ms through `vkCmdDrawIndexedIndirect`, and to 9.4 ms as
  560 direct draws, at 2 ms more on the CPU. At the 70 draws a frame has now the two are the same
  within 0.1 ms and the direct ones cost the CPU 0.3 ms, so the lists stay, and merging the tiles'
  meshes would gain nothing measurable. It is what made a draw for each grove of trees 5 ms. Keep
  the count of draws in the tens.

- **A pass with multiview starts with nothing bound.** The descriptor set, the vertex and index
  buffers, the pipeline and the viewport set before `vkCmdBeginRenderPass` are gone inside it. Bind
  them in each pass. Only the validation layers said so.
- **Tell the compositor the pose the picture was drawn for only if it is the head's.** The fixed view
  first gave the layer its made-up pose, and the compositor reprojected the picture to where the head
  really was: off to one side, so the eyes were black. It now gives the head's own pose, and the view
  is fixed to the head.
- **A screenshot of the eyes** comes from the headset's own capture, since `adb exec-out screencap` is
  black in VR:
  ```sh
  adb shell am startservice -n com.oculus.metacam/.capture.CaptureService -a TAKE_SCREENSHOT
  adb shell ls -t /sdcard/Oculus/Screenshots | head -1
  ```
- **`adb push` does not make directories on the headset.** The script makes `tiles/` with `adb shell mkdir -p` first.
