# Quest 3: the native client

A second client that runs natively on a Meta Quest 3, beside the browser client and playing on the
same servers, worlds and protocol. The browser stays the main client. On a Quest a browser cannot
reach the frame budget: JavaScript and its garbage collection, no multiview, no foveation, no Space
Warp, and a WebXR/WebGPU binding that is still a draft.

Most of the client is shared with the browser: the network, the replica, prediction, the gait, the
Titan, what is heard and the tile meshing run from one Rust copy the browser calls through
`crates/sim-wasm`. [PARITY.md](PARITY.md) says which part is shared, which is written twice and what
the Quest does not have yet. This document covers what is the Quest's own: the app, the engine, how to
run and ship it, and the rules for its GPU.

## The choices

Every choice is made for the fastest frame on the Quest 3's Adreno 740:

| Layer | Choice | Why |
|---|---|---|
| Language | Rust, all of it | `crates/shared` and `crates/sim` run natively, with no bridge |
| XR | OpenXR (`openxr` crate, Meta's loader) | The Quest's native runtime: direct swapchains, late-latched poses, the `XR_FB_*` extensions |
| GPU | Vulkan 1.3 through `ash` | `wgpu` hides subpasses, transient attachments, multiview, fragment density maps and Space Warp |
| App | `android-activity` (NativeActivity), built by `cargo-ndk`, packaged by `scripts/quest-run.sh` with the SDK's `aapt2`, `zipalign` and `apksigner` | No Java and no Gradle |
| Shaders | Slang, compiled to SPIR-V 1.6 by `scripts/gen-slang.sh` and checked in | Real 16-bit floats, optimised SPIR-V, code shared between shaders, and a build that needs no shader compiler |
| Network | `wtransport` on tokio, decoded straight into `shared::protocol` | No generated codec |
| Audio | AAudio through `oboe`, our own mixer | |

The frame, at 90 Hz (11.1 ms):

- **One render pass** draws both eyes (multiview), forward-shaded, MSAA resolved in the tile. Depth
  and the multisampled colour are lazily allocated and never stored. Tone mapping is the last lines of
  each fragment shader, written straight to the sRGB eye image: no HDR buffer, no full-screen pass.
- **Fixed foveation** through `XR_FB_foveation` and the density map the runtime hands out.
- **Dynamic resolution** from GPU timestamps over a ladder of eye sizes.
- **Space Warp** is a safety net the game does not use: it is built to hold 90 Hz without it.
- **A look cut to the Quest**: a baked day instead of an atmosphere, one near shadow cascade with far
  shadows past it, the browser's clouds traced into a panorama, flat water with its waves in the light.

Left out on purpose: the weather (rain, snow, lightning, rainbows, the overcast) and the music.

## The crates

| Crate | What it is |
|---|---|
| `crates/quest` | The headset app: OpenXR, the frame loop, hands and seats, the wrist, sound and voice |
| `crates/vkengine` | The renderer on `ash`, with no OpenXR or Android in it ([The engine](#the-engine)) |
| `crates/client-core` | The client without drawing, shared with the browser ([client-core](#client-core)) |
| `crates/worldmesh` | What a tile is drawn as, shared with the browser ([worldmesh](#worldmesh)) |
| `crates/looks`, `crates/rig` | How things look and sound, and the people's skeletons and clips, shared with the browser |

### `crates/quest`

| Module | What |
|---|---|
| `lib.rs` | `android_main`, the `Settings` the script wrote, the fetch of the server's files, `unpack` for a bundled APK |
| `xr.rs` | The device made through the runtime, the eyes' swapchains with their foveation maps, the display's rate, the buttons |
| `world.rs` | The game's frame loop: a world alone (`--world`) or joined (`--server`), the play area hung on the player, the eyes' shared field of view |
| `spike.rs`, `gpu.rs`, `warp.rs` | The spike that measures what a frame can afford, and its Space Warp ([The spike](#the-spike)) |
| `loading.rs`, `menu.rs`, `notice.rs` | Panels hung before the eyes: the fetch's progress, the menu, a word to the player |
| `wrist.rs` | The browser's HUD and minimap on the left forearm |
| `hands.rs`, `throw.rs`, `scope.rs`, `grip.rs` | The gun in the hand, a grenade thrown by the swing, the scopes, a soldier held in the ape's hands |
| `ape.rs` | The player's own ape arms and everyone else's ape ([APE.md](APE.md#on-the-quest)) |
| `turret.rs`, `recoil.rs` | A turret and gun trained, a barrel running back |
| `flying.rs`, `cockpit.rs`, `wheel.rs` | What a pilot's controllers ask of what they fly; a cockpit's stick and levers; a car's steering wheel |
| `rams.rs` | Walls the driven vehicle breaks before the server says so |
| `models.rs` | Which model each kind is drawn as, its paints, how see-through its panes are |
| `figures.rs`, `gibs.rs`, `chutes.rs` | Everyone on foot or in a seat posed by the shared gait; bodies coming apart; the parachutes, the player's own over their head |
| `fire.rs`, `guns.rs` | Rounds, shots in flight and blasts seen; a vehicle's guns' rounds counted and heard |
| `harm.rs` | Being hit, bleeding, dying and the ghost, shown and felt |
| `spin.rs`, `tyres.rs`, `wear.rs`, `hull.rs`, `lamps.rs` | Wheels and rotors, tyre marks, a car's wear, hull marks, vehicles' lamps |
| `sound.rs`, `synth.rs`, `hum.rs`, `engines.rs`, `flights.rs`, `echo.rs`, `ambience.rs`, `splash.rs`, `steps.rs`, `handling.rs` | [Sound](#sound) |
| `voice.rs` | [Voice chat](#voice-chat) |

### `crates/vkengine`

| Module | What |
|---|---|
| `gpu.rs` | The device and its memory: mapped buffers, images, the desktop's device with validation |
| `arena.rs` | One vertex and one index buffer for every mesh; a range is given back two frames after its mesh goes. A vertex is 28 bytes: place from its tile's corner, normal, sRGB colour, and four 16-bit numbers that walls, roofs, roads and nets use |
| `passes.rs` | The eyes' pass, the shadow map's and the scope's, and the pipelines |
| `engine.rs`, `parts.rs` | The frame: meshes, culling, the ground's texture array, recording, timing, the overlay; a big mesh cut into parts culled on their own |
| `world.rs` | Streaming: a worker thread makes the tiles round the eyes with `worldmesh`, and `Streamer` keeps by tile what the server breaks |
| `light/` | The browser's day baked per quarter hour (`table.generated.rs`, `sky.generated.bin`) |
| `trees.rs`, `trees/`, `models.rs` | Tree and rock shapes at their levels, from the browser's solids and pictures; the game's `.glb` models as shapes and figures |
| `particles.rs`, `effects.rs` | Particles written once and moved by age in the vertex shader; what a blast, muzzle, strike, blood or tyre throws out |
| `debris.rs`, `falling.rs` | Pieces a blast throws off a building; trees falling |
| `streaks.rs`, `ruts.rs`, `lamps.rs` | Tracers, tyre marks, the eight lamps a frame |
| `clouds.rs`, `horizon.rs` | The clouds by compute; the far shadows marched on a thread |
| `hud.rs`, `map.rs` | Panels (`looks::panel`, which the browser draws too): shapes, letters and icons from an atlas, and the map tiles round the player |
| `resolution.rs` | Dynamic resolution's ladder |
| `shaders/*.slang` | The shaders, a file a family: `frame.slang` is what all share (the frame's numbers, the buffers and textures, the light), then `terrain`, `tree` and `bark`, `walls`, `roads`, `bodies`, `sky`, `effects`, `hud` and `clouds` |
| `sward.rs`, `bark.rs` | The textures the grass's strokes and the trunks' barks are worked out into |

## Building and running it

### Install once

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

On the Quest, turn on developer mode (in the Meta Horizon app on the phone), plug it in over USB and
allow the computer on the headset; `adb devices` then lists it. The crate also builds on the Mac, so
the workspace's tests and clippy cover it, but it only runs on the headset.

### `scripts/quest-run.sh`

It builds `libquest.so` for arm64, fetches the Khronos OpenXR loader (kept in `target/quest/cache`),
packages and signs the APK with the debug key, installs it, starts it and follows its log. Its header
lists every flag:

| Flag | What |
|---|---|
| `--build`, `--debug` | Only build `target/quest/ragnarok.apk`; build the Rust unoptimised |
| `--server host:port` | Join a development server ([Joining a server](#joining-a-server)) |
| `--server <host name>` | Join the live server at `https://<host>/transport` |
| `--world worlds/<name>` | Copy the world over USB and fly through it alone |
| `--at x,z` | Where to start, metres; on a server, asked for as the spawn |
| `--still` | Draw from that place, level and 1.6 m up, whatever the head does, to measure on the desk |
| `--time 0.5` | Pin the time of day, 0 to 1 from midnight (else the server's, or noon alone) |
| `--compare kinds` | Leave out `ground`, `buildings`, `draped`, `water`, `trees`, `patterns`, `roads`, `grass`, `far`, `lamps`, `panes`, `clouds`, `cloudshade`, `bark`, `impostors`, `edges` (the alpha edges of the trees' leaves), `soft` (the shadow map's soft edges) or `cut` (the nearest impostors cut pixel by pixel) every other second (`parts` draws every mesh whole those seconds); the log says which a line is |
| `--budget ms` | What a frame may cost on the GPU before the eyes shrink (`world::BUDGET`, 9) |
| `--samples 4`, `--foveation low`, `--subsampled`, `--own-views` | Undo a GPU choice, to measure it ([the tiled GPU](#getting-more-out-of-the-tiled-gpu)) |
| `--ride`, `--ape` | Play by itself on a desk ([Helpers](#helpers-for-a-headset-on-a-desk)) |
| `--sweep`, `--sweep-warp` | The spike's measurements |
| `--bundle`, `--store`, `--upload` | An APK to give away, or for the store ([Shipping to the store](#shipping-to-the-store)) |

- **Start it with the headset just taken off at the home screen.** While it sleeps the system cannot
  place the app and the launch times out. A system dialog also holds a launch back ("Launch is blocked
  because: a Reprojected OS dialog is currently showing" in `adb logcat`, nothing in the app's log).
- **A development install is its own app**, "Ragnarok Dev" (`com.ragnarok.quest.dev`) under "Unknown
  sources", beside the store's "Ragnarok" (`com.ragnarok.quest`), each with its own files.
- **What the script was asked is kept on the headset** in `settings` in the app's directory
  (`/sdcard/Android/data/com.ragnarok.quest.dev/files/settings`, one `name=value` a line). It outlasts
  a restart, so the app started from the library plays as the script last ran it. To have an
  installed app join the live server, run the script once with `--server <host name>`.

### Joining a server

```sh
RAGNAROK_WORLD=worlds/umea/world.msgpack RAGNAROK_PORT=8798 RAGNAROK_BIND=0.0.0.0 RAGNAROK_TRAFFIC=0 RAGNAROK_EMERGENCY=0 cargo run --release -p server
scripts/quest-run.sh --at 300,-520 --server <the Mac's address>:8798
```

- `RAGNAROK_BIND=0.0.0.0` lets the headset reach a development server. `RAGNAROK_TRAFFIC=0
  RAGNAROK_EMERGENCY=0` keep the world still while working; `RAGNAROK_DROP_FROM=20` has players drop in
  from 20 m up rather than 100; `RAGNAROK_PARK=<kind>:<x>,<z>` parks a
  vehicle there.
- **The server must run the same rules** (`welcome.rules`, [client-core](#client-core)): build the
  server and the app from one checkout, and the live server deployed from the app's commit.
- **Certificates.** A development server's is trusted by the hash it serves on the next port up, read
  at each connect. The live server's is checked against Mozilla's roots built in (`webpki-roots`): on
  the headset rustls does not find Android's own, and every certificate was an `UnknownIssuer`.
- **The log** says why there is no session (`link: no session, …`, `Link::failure`), and once a second
  the link, the player's place, the round trip, the largest correction, the unacknowledged inputs and
  what the frame cost.

### A build to give away

`--bundle` (with `--server`) builds `target/quest/ragnarok-bundled.apk`. It carries the settings as an
asset, copies them into its own directory at its first start (`unpack`) and fetches the server's
files, so it needs installing (`adb install` or SideQuest, with developer mode) and a network. It joins
only a server of the same build: after a deploy that changes the protocol or the rules, build a new
one. A deploy that changes only the world needs none.

### Helpers for a headset on a desk

- **`--ride`**: once landed the app walks to the nearest vehicle and presses Y, then drives with the
  stick ahead and a little left six seconds in twelve and fires every four; in a Titan it jabs and
  fires. With `RAGNAROK_PARK` and `--at` beside it a run gets in and drives off unattended.
- **`--ape`**: once landed the app paddles along on its hands.
- **`cargo run --release -p client-core --example walker -- <world> <host:port> <x,z> [mode]`** joins
  a stand-in to look at: a soldier walking a line; `fire`, `grenades` or `rockets` on its way east;
  `shoot=<x>,<z>` (with `rockets` to launch) firing at a place, which is how to be shot at; `ride ape`
  getting into a parked vehicle; `ape` paddling. It says where it is every ten seconds, since a spawn
  it cannot use puts it at one of the world's own, which may be far away.

### Looking at it on the Mac

`vkengine`'s `shot` example draws with the same passes and shaders on MoltenVK, validation on, and
writes the left eye as a PNG with the GPU's times and triangle counts:

```sh
brew install molten-vk vulkan-loader vulkan-validationlayers
cargo run --release -p vkengine --example shot -- --world worlds/umea --at 300,-520 --yaw 200 --out shot.png
```

`--up`, `--yaw`, `--pitch`, `--size` and `--time` place the eyes; a validation complaint fails the run
(`VK_VALIDATE=0` turns it off). Its times are an Apple GPU's. Its other flags picture one thing each
(`--model <file>[#node][@clip:seconds]`, `--blast`, `--tracer`, `--hurt`, `--strike`, `--scope`,
`--panel <lines>` and more; `shot.rs` lists them), and the `quest` crate's examples (`loading`, `menu`,
`wrist`, `arms`, `figures`) write the panels and poses it reads. MoltenVK's traps:

- **Homebrew's libraries are not on the loader's path**: `shot` restarts itself with
  `DYLD_FALLBACK_LIBRARY_PATH` holding `/opt/homebrew/lib`.
- **It is a portability driver**: the instance needs `VK_KHR_portability_enumeration` and the device
  `VK_KHR_portability_subset` with its features on, a multisampled two-layer image among them.
- **No lazily allocated attachments**: with them the depth test failed everywhere, so the desktop's
  device turns them off (`Gpu`'s `lazy`).

### Measuring on the headset

- **The log** gives each second GPU timestamps round the passes, the CPU's time, frames the
  compositor repeated and the eye size. The OVR Metrics Tool's overlay (Meta Horizon store) shows the
  GPU's and CPU's levels, stale frames and the temperature.
- **Compare within one run, never between runs** (`--compare`, `--still`, `--time`). The GPU's clock
  moves under the sustained level, so the same view measured 4.9 and 6.2 ms an hour apart. Pin the
  time of day, since the sun's height changes what the shadow map holds.
- **GPU cycles a frame put runs on one footing**: `gpubusy` in `/sys/class/kgsl/kgsl-3d0` is the
  share of time the GPU was busy since last read; that share times `gpuclk` over 90 is the cycles a
  frame, whatever the clock. It counts the compositor's work too.
- **The profiler**, `adb shell /system_ext/bin/ovrgpuprofiler`: `-e com.ragnarok.quest.dev` before
  the app starts turns on detailed mode (`-d` after), `-t 0.5` traces half a second of surfaces with
  their stages (binning, drawing, colour stored), `-r="2,4,8,…"` prints chosen counters each second
  (`-m` lists them).
- **On a tiled GPU the passes' timestamps are not where the work is.** Add the passes together.
- **Measure inside the boundary.** Outside it the system draws the room alongside the app, and a bare
  view read 8.5 ms in place of 5.0. `adb logcat -s VrApi:I` then shows `LCnt=3`, against `LCnt=1`.
- **Heat**: `scripts/quest-heat.sh [seconds] [minutes]` beside a run logs the GPU's clock and cap
  (`gpuclk`, `max_gpuclk`), its temperature, both CPU clusters' clocks and caps, and Android's
  thermal status (the system throttles from 2). Its "hottest" column is a cached figure.

### Holding 90 Hz

Under long fire at Umeå's centre the headset stays at thermal status 0 and 90 fps; what gives way is
the eye size, which dynamic resolution steps down. At the busiest places the limit is the GPU's work in
a frame, not heat, which is why the [tiled-GPU rules](#getting-more-out-of-the-tiled-gpu) matter.

### The spike

`spike.rs` measures what a frame can afford: a field of boxes in one multiview pass at 4× MSAA, with
foveation, 90 Hz (`XR_FB_display_refresh_rate`) and sustained-high levels
(`XR_EXT_performance_settings`). A steps the foveation, B the number of boxes, X made-up work in every
pixel, Y the eye size, the right stick pressed Space Warp; `--sweep` and `--sweep-warp` step through
all of it. It showed the pass itself is cheap (2 to 3 ms at any size with plain shading), the cost is
each pixel's shading, and foveation pays only for heavy shading.

**Space Warp** (`warp.rs`): two swapchains at the runtime's recommended size (a quarter of the eyes'
width and height) for motion vectors (`R16G16B16A16_SFLOAT`) and depth (`D32_SFLOAT`); a small
multiview pass writing each surface's motion, both ends seen with this frame's eyes so the vectors
carry only what moved in the world; and an `XrCompositionLayerSpaceWarpInfoFB` on each eye's view.
Once a frame carries it, `xrWaitFrame` paces the app at 45 Hz by itself. The eyes' pass then runs 20
to 30 % longer as the GPU's clock falls, so Space Warp buys less than twice the time.

### Traps found on the headset

- **Ask for OpenXR 1.1.** Under 1.0 the runtime makes the foveated swapchain but never fills in the
  density maps chained onto its images. With no map the app draws unfoveated and logs a warning.
- **Draw with +y up.** The shaders work in a clip space with +y up, and `gen-slang.sh` has the
  compiler turn it over for Vulkan (`-fvk-invert-y`). `maths::projection` keeps +y up; a shader that
  turns clip space into a texture coordinate (the shadow map's) flips y there, as in the browser.
- **No dynamically indexed local tables in a shader.** One array indexing another drew nothing on the
  Adreno 740, with no error. Use arithmetic.
- **One SPIR-V module for each entry point.** With several in one module the driver failed to build a
  pipeline (`VK_ERROR_UNKNOWN`, nothing in the log). `gen-slang.sh` writes `<entry>.generated.spv`.
- **The runtime names Vulkan 1.2 as the newest it was tried with** (`XrGraphicsRequirementsVulkanKHR`)
  and takes 1.3, which the GPU has: the name is not a limit, and the app only checks the oldest.
- **A vertex attribute a shader does not read is left out of its SPIR-V**, and the validation layers
  complain of a pipeline that feeds one. `passes::inputs` reads which a shader takes, and the pipeline
  is given those.
- **A texture of whole numbers needs its format named** (`[[vk::image_format("rg16ui")]]` on the far
  shadows' map): Slang otherwise writes a 32-bit one, which is not what is bound.

## Shipping to the store

Friends get the app from the Meta Horizon Store's ALPHA channel, invite-only and with no review:
invited, they find it in their library and under My Preview Apps, and it updates itself. Meta checks
the packaging of every upload, so `--store` builds the bundle as the store wants it:

```sh
scripts/quest-run.sh --store --server <live host name>             # target/quest/ragnarok-store.apk
scripts/quest-run.sh --store --server <live host name> --upload    # and into the ALPHA channel
```

- **Not debuggable**: linked without `--debug-mode`, since the store refuses a debuggable build.
- **Target SDK 34** (minimum 32), and the launcher activity kept out of the recent apps, as the store
  asks.
- **Numbered by the commit**: the version code is `git rev-list --count HEAD`, which must rise with
  each upload, the version name `0.<count>-<hash>`. The script refuses a tree with changes.
- **Signed with the release key**, `~/.android/ragnarok-release.jks`, named in `.env.local`
  (`QUEST_KEYSTORE`, `QUEST_KEYSTORE_PASS`, `QUEST_KEY_ALIAS`). Every later upload must be signed with
  it: **keep a copy of the keystore and its password somewhere safe**, or the app can never be updated.
- **`--upload`** runs Meta's `ovr-platform-util` (from the Developer Dashboard, on the `PATH` or in
  `target/quest/cache`) with `APP_ID` and `APP_SECRET` from `.env.local`.

An upload and a deploy go together: after a deploy that changes the protocol or the rules, upload the
same commit. Testers are invited on the dashboard (Distribution → Release Channels → ALPHA) by their
Meta account's email or the channel's link; the channel starts empty, its owner included. The
`ship-quest` skill has the steps.

## Fetching the world

With `--server` the app fetches what it plays from the server before the world starts
(`client_core::files`), so the world is always the one that server runs.

- **The server lists what it hands out at `/files.json`** (`crates/server/src/files.rs`,
  `shared::files`): `world.msgpack`, `tiles/`, `maptiles/`, `models/*.glb` and `sfx/*.m4a`, each with
  its FNV hash and length. The live server serves them from the client's built files; a development
  server serves them over plain HTTP on the port after its WebTransport one (`Server::files_base`).
- **They are kept in a mirror**, `files/servers/<host>[_<port>]/` (`world/`, `models/`, `sfx/`). A
  file with its listed hash and length is kept; others are fetched four at once as `<path>?h=<hash>`
  (cached for good and brotli-compressed by the live server), checked, and moved into place whole.
  Files the list no longer has are removed. A first fetch is 50 to 110 MB; later ones only what a
  deploy changed.
- **The headset shows how it goes** (`loading.rs`): the XR session starts first, and a panel over the
  bare sky shows the server, a bar and what was fetched, drawn by an engine made for no world. The
  world's engine is then made on the same device into the same swapchains. A failed fetch says why.
- **A server that cannot be reached leaves the mirror as it was**, and the app plays from it if it is
  whole. With no mirror it stops.

## Playing

The player is always an ape on foot ([APE.md](APE.md#on-the-quest): its hands, the anchor the play
area hangs on, the grips). Inputs are stepped at the server's 60 ticks a second whatever the display's
rate, four a frame at most.

| Control | On foot | In a seat |
|---|---|---|
| Left stick | Walk the way the head faces; pressed, measure the ape's height again | The wheel and pedals, or a flying control |
| Right stick | Turn by 30° or 45° steps, or smoothly (2.5 rad/s) | A flying control |
| Right trigger | Fire; round a grenade, let go to throw | Fire; in a car with no gun, the accelerator |
| Left trigger | | The other round (`BUTTON_AMMO`); in a car, brake and reverse; in a Titan, a missile |
| A / B | Reload / the next hotbar slot | The next seat / the lamps (`BUTTON_LAMP`) |
| X | Jump | The handbrake, or a flying control |
| Y | Get into a vehicle within 4 m | Get out |
| Grips | Take hold | The steering wheel, a cockpit's stick or lever |
| Left menu button | The menu | The menu |

Y is sent with one tick's input alone, since the server takes `BUTTON_USE` as a press for every tick
that carries it. The menu's "Sticks: Right only" is for a broken left stick: the right one walks and
the player turns with their body.

### The menu

`menu.rs`, as the browser's settings page: a panel hung 1.4 m ahead, pointed at with the right
controller and its trigger. It chooses a name on its own keyboard, one of the twelve outfit colours
(`PLAYER_COLORS`, held to the browser's list by a test), each slot's starting item, the turning, the
sticks, the [voice channel](#voice-chat) and how the microphone sends. They go as the join's query
(`Choices::query`, with `ape=1`) and are kept in `choices` beside `settings`. It opens at the first
start and with the left menu button; a changed name, colour, loadout or channel offers *Join again as
this* (`Link::rejoin`). At the front a button calls [the air drop](GAME-MODES.md#the-air-drop), at a
second press. The game is held still while it is open, and off the head it is sent nothing pressed
and the speakers pause.

### The hands and the gun

What the player holds is in the right hand as the soldier's rig holds it (`hands.rs`): the stance's
`idle` clip, turned half round, puts the grip in the palm (OpenXR's grip pose) and the barrel along
the aim pose, and the fingers close on it by the weapon's own hold ([PEOPLE.md](PEOPLE.md#how-each-weapon-is-held)).

- **The shot leaves the muzzle.** Every tick with a gun in hand the app sends `aim`
  ([NETWORKING.md](NETWORKING.md)): the `muzzle_<gun>` joint from the middle of the capsule and the
  barrel's heading and climb in tenths of a milliradian (whole milliradians put a shot 20 cm off at
  400 m). The server fires from there (`held_barrel` in `mechanics/combat.rs`), no further than 2 m
  from the eye. The look is still the head's, so others see the body face the way the head does.
- **A shot from the hands is not scattered** (`combat::aim`), as no player's is. A shotgun's pellets
  still spread.
- **A gun brought to the eye is aimed**: an eye behind the sights holds `BUTTON_ALT`.
- **A grenade is thrown by the swing** (`throw.rs`): letting go of the trigger throws it at the
  controller's velocity at the fastest of the last `SWING_WINDOW` (0.15 s), not the last frames,
  because a hand lets go as the arm slows; scaled by `THROW_GAIN` (3.9, since nothing weighs in a
  controller), sent as `aim` with its `speed`, the hand sent on for `LATCHED` (0.2 s) since the press
  is acted on a couple of ticks later. The server throws none faster than `GRENADE_THROW_MAX`
  (26 m/s), which lands about 36 m off.

## Scopes

The sniper rifle, the AK5 and the Carl Gustaf are aimed through their own sights: a lens on the gun
shows the world along the barrel, larger, with a crosshair, while the world round it stays life-size.
The browser draws the same lenses for a player on foot, with the view moved in behind them
([PEOPLE.md](PEOPLE.md#scopes)).

### The scope in the hand

`looks::sights` has a `Sight` for each, which both clients read, and `crates/quest/src/scope.rs` has
what the headset does with one (`Mounted`):

| Gun | Lens | Magnifies | Zeroed at | Crosshair |
|---|---|---|---|---|
| Sniper rifle | The eyepiece, 0.895 m behind the muzzle, 7 cm over the barrel, 25 mm radius | 4× | 100 m | Hair lines, three posts, marks for 200, 300 and 400 m |
| AK5 | The eyepiece of its low scope, 0.706 m behind, 8.1 cm over, 24 mm radius | 2× | 50 m | Hair lines and three posts |
| Carl Gustaf | The back of its side sight, 0.37 m behind, 5 cm over, 11.5 cm left, 28 mm radius | 2× | 100 m | A red dot turned in to where the rocket is at 100 m |

The sights are modelled wider than real ones (half as wide again: `guns.py`'s `SCOPE_WIDER`, and the
Carl Gustaf's in `build_character.py`), since an eye in a headset has to find them. The places are measured from `muzzle_<gun>`, and a test holds each
lens to its tube in `player.glb`. The crosshair's lines are a tenth of a millimetre (`HAIR`), about a
pixel.

- **The lens is always there**, as dark glass. While an eye is 2 to 50 cm behind it near its line
  (`Sight::through`) it shows the picture, of the eye nearer the line, and `BUTTON_ALT` is held.
- **The magnification is true.** The picture spans the angle the lens spans at the eye divided by the
  magnification, so an eye further back sees less of the world in it, as through a real scope.
- **The camera is 5 cm ahead of the muzzle** on the scope's line, so the gun is not in the picture.
- **The crosshair is zeroed.** The round leaves under the scope and drops (280 m/s under a quarter of
  gravity: 0.3 m at 100 m, 1.3 m at 200 m), so the camera is tipped down from the barrel
  (`Sight::tip`, 4 mrad on the sniper) to meet it at the zero.

### The scope pass

`passes::scope_pass` draws what a scope sees between the shadow map and the eyes' pass, only in a
frame whose `Scene::scope` is set:

- **One view, 512 pixels square** (`SCOPE_SIZE`), two samples resolved in the tile into a picture that
  is stored and read on the lens.
- **The same shaders in a second set of pipelines** (`Looks`), since a pipeline is made for one pass
  and the scope's has one view where the eyes' has two; its own uniform and descriptor set.
- **Its own draw lists** (`SCOPED`): `cull` tests everything against the scope's view too, and level of
  detail goes by distance over the magnification. Trees are tested one by one against it
  (`TREE_REACH`), since a grove is far wider than a scope's view and the pass's cost goes by its
  triangles, not its pixels.
- **The lens** is a round `Line` of a panel filled with `hud::Fill::Scope` (`Sheet::lens`); `hud_fs`
  shows the picture darker towards its rim.

`Times::scope` and `Stats::scoped` report the pass; the log prints both each second a scope is up
(about 1 to 1.3 ms in a wood). Dynamic resolution counts it, so the eyes step down while a scope is up
where the frame was at its budget.

Limits: far buildings are the shells chosen by where the player stands; the shadow map ends 28 m out;
the lamps are picked for the eyes; the left hand does not steady the gun; the AT rifle has no lens.

## In a seat

- **The play area rides with the hull.** `client_core::others::seat` gives the seat and where it puts
  the head; the point of the play area the head was at on sitting is held there and turns, leans and
  pitches with the hull (`Seat::orientation` without its heading), so leaning moves the view in the
  cabin and the horizon tilts on a slope.
- **The driven vehicle is predicted** (`client_core::drive`) and drawn unrocked by hits (`world.rs`'s
  `drawn`), since a rocked hull would swing the cabin and the sight marks. Walls it rams break at once
  (`rams.rs`): the prediction's holes (`Driver::breaches`) are kept until the server's `Carved` names
  them, and stood again (`Streamer::mend`) if the prediction gives them up.
- **The hands drive a car** (`wheel.rs`, [VEHICLES.md](VEHICLES.md)): a grip on the rim turns the
  wheel, by the predicted steering, so it answers at once. The panes of the vehicle ridden are left
  out (`Model::shape_of` reads panes and body apart).
- **Turrets and roof guns are trained**: a model's `turret` and `gun` nodes are placed by
  `turret::Lay`, a roof gun's `mg` and `mg_gun` (`models::Roof`) for the `pintle` component, going
  round with a turret they sit on.
- **A gunner trains by looking.** A sealed crew looks out from `SEALED_HEAD` over the turret's pivot
  while the play area rides the hull. The input's yaw and pitch are the head's, and the server lays the
  gun on what the look meets from `SIGHT_EYE_UP`. A yellow mark of light is where the look meets the
  world and a red one where a round would fall as the gun bears now, its arc followed through the
  predicting physics; red on yellow is laid. Mounted guns (`Aim::Mount`) and mortars (`Aim::Lob`) have
  the same marks from the gunner's eye (`Trained::sighted`); a mortar's dial is walked with the
  walking stick pushed over half way. A mark hidden from the eye is drawn on what hides it.
- **The wrist** shows the seat's gun (`wrist::gun`), a helicopter's lever and rotor (`wrist::Rotor`) or
  a submarine's depth.

### Flying

The browser flies by the mouse's look. In the headset the cabin turns with the hull, so a look off the
nose would turn the craft for ever. In a pilot's seat (`flying::Way::of`) the look sent is the nose's,
moved off it only as far as a stick asks, so a stick is a rate and the head looks round freely.

| Control | Helicopter | Aeroplane | Ion and Anvil |
|---|---|---|---|
| Right stick | The cyclic | The column | Turns the nose |
| Left stick up and down | Moves the collective, which stays | Past half way: full throttle, or cut | The throttle |
| Left stick to the side | The pedals | | Sideways |
| Left grip held, hand moved | Up and down the collective, to the side the pedals | Ahead or back past 5 cm: full throttle or cut | |
| X, and the run button | | Full throttle, and cut | Climb and sink |

The left grip is a lever that is not there, reading the hand's move along the hull's axes since it
closed; it is how one flies with "Right only" sticks. The helicopter's lever starts as the browser's
(`flying::Lever::take`). **Cockpits** (`cockpit.rs`, [VEHICLES.md](VEHICLES.md)) give the pilot a
stick and levers taken by a grip within 12 cm; a throttle lever stays where it is let go, the input
sent being the rate that takes the predicted throttle there. A submarine's captain
(`flying::Way::Dive`) dives with the left grip or stick and stands on the bridge (`others::conning`);
its weapons officer looks from the periscope and flies the missile they fire. **Under the water**
(`Scene::under_water`) the sky is the murk and the haze closes in by 22 m (`MURK_HAZE`); the surface is
not drawn from below.

## The Titan

A Titan ([TITAN.md](TITAN.md)) is boarded from between its feet, and the pilot's hands are its fists.

| You | The Titan |
|---|---|
| Move a controller | That fist moves the same way from its shoulder, `TITAN_REACH` times as far |
| Squeeze a grip / let go | That hand closes on what it reaches or into a fist; opens, putting down or throwing |
| Right trigger | The cannon beside the right forearm (`Muzzle::Fist`), with a red mark where it would fall |
| Left trigger | A missile (`BUTTON_CHUTE`), flown where you look |
| Stick, A, X | Walk and turn; leap, and thrusters held in the air; the searchlight, shining where you look |
| Duck the head 25 cm | Crouch (`BUTTON_CROUCH`) |

- **The cockpit** is `TITAN_EYE`, 0.7 m out of the visor; on boarding the play area turns to face the
  Titan's way, then turns with the hull and stays level as it leans.
- **The hands** (`titan::fists_from_hands`) are measured from where the shoulder is taken to be (19 cm
  out from the eyes and 22 cm down) and sent as the browser's `hands` message, so the server knows
  nothing of the headset. A soldier in a fist is drawn moved by the gap between the predicted fist and
  the server's, so they stay in the hand.
- **A missile** turns to the look while the play area stays put, or the world would chase the look.
- **Footfalls and landings are felt in the hands**, a footfall by anyone near as well as the pilot; the view does not shake. A headset taken off and
  put down is a ducked head, so the Titan crouches.

## Being hit, blood and dying

- **The overlay** (`Overlay` in `engine.rs`, `overlay_fs`) shows what the shared
  `client_core::feedback` says: one triangle over the view, drawn last with no depth test and only
  when something shows: red from the rim, one's own blood, arcs towards a hit's bearing, hit ticks where
  the gun points (`Overlay::aim`), the dark and the count to rising, a ghost's veil. **It is placed by
  angle from where the head faces**, between the two eyes' forwards, so it sits at infinity in both: a
  headset's eyes are turned outwards, and by each eye's own forward the arcs stood in two places.
- **The dead sink** over `DYING` (1.2 s) by the ape's middle; nothing shakes the view. **The hands
  feel** hits taken and dealt (`harm.rs`, a second haptic action `thump`), and one dealt where it counts is told
  before the eyes (`notice.rs`), as "Heart".
- **Blood** (`effects::blood`) comes from the struck part as posed (`gibs::wound`), and **bodies come
  apart** (`gibs.rs`): each outfit is cut at load into ten rigid pieces by the joint that moves each
  triangle most, and a lost piece is folded out of the pose (its joints' matrices made nought) and
  thrown. **Ragdolls** are the shared ones ([PEOPLE.md](PEOPLE.md)), run in the client's physics
  (`figures::ragdolls`), eight at once at most. **Ghosts** are a column of smoke.

## The wrist

The browser's HUD (`client/src/hud/`) on the back of the left forearm (`wrist.rs`), as a watch: a
panel 14 × 9 cm and the map beside it, fading in as the wrist turns to the eyes (`FACING`, 63° to 41°
from square on), so nothing is fixed in the view. It shows the health, kills and deaths, what is in hand, the hotbar with the browser's icons, the seat's
vehicle and gun, the link's trouble, the last kills, who speaks on the voice channel, and death or the
ghost. In a battle it also has one's rank with its insignia, the front, and under that what each side has
lost; what one has just earned comes before the eyes for a moment (`notice.rs`), as "+5 Junction taken", and so
does what is called out to one's side at [the front](GAME-MODES.md#what-is-called-out). The front's fourteen
places are too many for one row as wide as an arm, so each side has a row of its own (`front_rows`).
**The map** is a disc showing 480 m round the player, held to the world (`wrist::north`) so
left on the map is left in the world.

The panel is one instanced draw of the engine's `hud`, its plates, bars and strokes worked out per
pixel from their distance to a segment. Letters and icons come from an atlas
(`crates/looks/src/panel/atlas.generated.png`, `glyphs.generated.bin`) made by
`cargo run -p vkengine --example atlas` from Nunito at weight 750 (`tools/hud/`, the nearest free face
to the browser's SF Pro Rounded) and the browser's icons: a letter as each texel's distance from its
edge, so it is sharp at any size, each cell on whole eight texels so the levels never blend two cells.
`vkengine::map` keeps the nine map tiles round the player in a nine-layer texture, a tile's layer its
column and row modulo three, so a step into the next tile replaces only three.

## Sound

`sound.rs` plays the browser's recordings (`sfx/`, fetched with the world, decoded by `symphonia` on a
thread) and makes the synthesised ones from the recipes both clients read (`looks::sounds`) at start.
What is heard and when is the browser's; a heartbeat under a quarter of health is the Quest's alone.

**Placing a sound** (`sound::placed`). How late it arrives is fixed when it starts (343 m/s); the gain
in each ear and its dullness follow the head, since the mixer is told the head each frame
(`Sound::listen`) and places every sound again each time it fills the speakers, gliding over 5 ms. The
loudness is the browser's two panners; the side is equal power with the far ear up to 0.65 ms later;
the air takes the highs (`airCut`), and one from behind keeps 0.6 of them. In a closed cabin
(`KindLook::enclosed`) and under water the world outside is low-passed and turned down (the browser's
`MUFFLES`); what is in one's own head or seat never is. A step, a gun worked and a call start only
while five voices are free, so they never keep out a shot.

**The mixer** (`Mixer::fill`) runs in AAudio's callback at 48 kHz in 4 ms bursts, adding at most 24
voices and 12 vehicles sent over a channel, bending the sum over above 0.7 so it never clips. Nothing
in it waits or allocates: a vehicle's voice is made on the game thread, handed over boxed and handed
back to be let go.

**Vehicles and what flies** are decided by `client_core::audible` for both clients. The Quest's own
part is `synth.rs` (`EngineSynth`, `GritSynth`: the browser's worklets in `f64`, held to within 1e-4 a
sample by `engines.checks.generated.json`), `engines.rs` (each vehicle followed as drawn, as the
browser's `VehicleFx` does), `hum.rs` (the voice, with state-variable filters for Web Audio's biquads)
and `flights.rs`.

**The ambience** (`ambience.rs`): wind, leaves, water and crickets as beds made from noise on the
audio thread, and birds by the hour and place, looking four times a second for trees
(`Streamer::trees_near`), water (`Physics::water_flow`) and a roof overhead. What the ground is made of
for steps and wheels is the browser's surface grid, made with each tile (`Streamer::surface_at`).

**The echo** (`echo.rs`): the browser convolves a far sound with a 2.2 s impulse, too dear for the
audio thread, so it is built from the impulse's parts: four slaps at 0.13, 0.31, 0.58 and 1.02 s and a
roll dying as `exp(-2.4 t)` from four delay lines mixed by a Hadamard matrix, each holding its share
of the impulse's energy.

## Voice chat

The headset talks with the browsers on its voice channel (`voice.rs`) as `voice.ts` does
([AUDIO.md](AUDIO.md)): the server introduces the players (`RTC_JOIN`) and relays their signalling
(`Rtc`), and each pair holds its own WebRTC connection.

- **webrtc-rs** (`webrtc`) and **Opus** (`opus-pure`), both pure Rust so nothing in C is built for
  Android: 48 kHz, 20 ms frames, 32 kbit/s, in-band FEC, payload type 111 as browsers offer it.
- **The handshake is the browser's** (the lower id offers, JSON as the browser's). A candidate found
  before our description has gone is held back, since the browser drops one for a connection it does
  not have. STUN is Google's.
- **The microphone** is AAudio's voice-communication preset, which cancels the speakers' echo;
  `RECORD_AUDIO` is asked for through JNI. It sends with the left hand at the mouth, or always.
- **What is heard** is buffered per player (`Heard`: 60 ms before a voice starts, nothing older than
  240 ms kept) and mixed in one's own head. Neither the microphone's thread nor the mixer waits on a
  lock.

`node scripts/voice-check.mjs` runs `voice.ts` in headless Chrome against
`cargo run -p quest --example voicecheck` and passes when each hears the other, either side offering.

## What is drawn of the game

Most of it is the browser's look ported to the engine; each module's header names the browser's twin.

- **Models** are the game's `.glb` files, read by `vkengine::models` into a colour a vertex (a
  material's colour times its vertices'), so no material table is needed. Which model a kind is, and
  which node of the soldier's file, is the table in `crates/quest/src/models.rs`. Each is kept once
  (`add_shape`); a frame hands the engine its bodies (shape, place, quaternion, `Finish`), culled on
  the CPU, all the bodies of one shape one instanced draw (`body_vs`, `body_fs` with the browser's rim
  light). `Body::scale` rides in the length of the quaternion, so a row stays eight floats. A vehicle
  painted by pictures (the gunship's airframe and cabin, the Skua's skin, the Spitfire's camouflage, the Pe-2, the Camel, the army jeep, the Titan), like the flags and emblems of a battle (`battle.glb`), has them in the layers of `pictures` after the people's
  (`VEHICLE_PICTURES`), and its vertices name where in it they are (`models::PICTURED`), which
  `hull_fs` reads.
- **Someone on foot is a figure** skinned by `crates/rig` (`add_figure`, `figure_vs`), posed by the
  shared gait and its near layer ([PEOPLE.md](PEOPLE.md)), which `figures.rs` tells what the browser's
  presenters tell. Each part is culled where its pose carries it, by the joint most of its weight
  follows (`anchor_of`): culled where it was bound, the gun in one's own hand vanished when looked at.
- **Paint**: the `outfit`, `uniform` and `paint` materials are marked so a player's colour or a vehicle's paint,
  picked by id with the browser's lists and hash (`models::pick`), tints them, and both clients see the
  same red Volvo. Of a uniform only the coat is dyed, as its picture says (`dyed` in `bodies.slang`), and a piece
  thrown off keeps the mark on its coat alone (`models::bake`). Vehicles' panes are as see-through as the browser's (`models::seen_through`), a list
  of their own (`PANES`) after the glass, writing no depth, and they and the windows' glass mirror the
  sky and glint as the browser's glass does (`glazed`; `Finish::clear` marks what is glass).
- **Moving parts** (`spin.rs`): `wheel_*`, `rotor`, `tail_rotor`, `prop`, `steering` and `ski_F*` nodes
  are shapes about their own points, turned by `KindLook::rotor`, `KindLook::prop` and `looks::spin`,
  a tracked vehicle's sprocket and idler by the `gearing` their nodes carry in the model; from further
  than `looks::tracks::FAR_WHEELS` a tracked vehicle's wheels are its model's still `wheel_far` instead;
  a gun runs back by its kind's stroke (`recoil::Slide`).
- **Tyres** (`tyres.rs`, `looks::tyres`): marks are `vkengine::ruts`, quads kept on the CPU in the
  world's metres and written into each frame's own buffer, so nothing is shared between frames.
- **Harm on vehicles**: worn paint (`Parts::worn`), smoke and fire (`effects::plume`), a car's parts
  cut at load to break and come off (`wear::cut`), and hull marks (`hull.rs`): the server's `S_MARKS`
  path is followed into the part's triangles, and each body's `Finish::scars` names marks that
  `hull_fs` works out per pixel in the shape's frame, so a body with none costs one branch.

### Gunfire

- **Rounds** are flown by the shared `client_core::rounds` and `mounted`, and leave from the
  shooter's muzzle as drawn (`Fire`'s `muzzles`), closing on their true line by where they end, so
  each is drawn on one straight line from the muzzle.
- **A streak** (`vkengine::streaks`) is one quad round the line from the round back to the end of
  its light. The line is laid on each eye's own screen and widened there, and the fragment shader
  works out the ribbon at each pixel as the browser's `ribbons.ts` does at each point: how old the
  light is there, so how far it has cooled, narrowed and faded, its width up close and its least
  pixels far off, a bullet's soft light, rounded head and fading near the eye, a shell's hard core
  and sheath. The ends are round, so a shell seen from behind its gun is a round spot of light and
  not a square that turns as it flies. It is added through `tone`, so a bright core burns white with
  no bloom. A round that stops leaves its streak hanging (`Fire`'s `hung`), going out from its tail
  over the ribbon's life. A frame's streaks are one draw with no `discard` and no depth.
- **Particles** (`vkengine::particles`) are made for the tiled GPU. Nothing is simulated: a particle
  is written once at birth, 128 bytes, and the vertex shader works out where it is from its age (drag,
  gravity and wind as one exponential, bounces as three hops), the same sums as `particles::place`,
  held by a test. A frame's work is four bytes a particle, the list of those alive, furthest first; a
  dead slot waits three frames so the GPU never reads one being written. They are one premultiplied
  draw (`Blend::Multiplied`), octagons whose shape is worked out, lit once a particle in the vertex
  shader. The pool holds 4096 and a crowded one takes fewer (`effects::room`).

### Destruction

What the server breaks is broken on the headset ([DESTRUCTION.md](DESTRUCTION.md)). `Streamer` keeps
what is gone by tile, marks the tile stale and has the worker make it again, the result replacing what
was drawn in one frame. A tile being made carries what was gone when it was asked for, and anything
said since marks it stale at once (`Streamer::behind`): without that, a building holed while its tile
was made stood whole. A holed building is drawn alone by `worldmesh`'s `fracture`; craters come from
`shared::terrain::Dents`, given to the physics too (`set_tile_ground`); trees fall by a lean about their
foot (`vkengine::falling`); pieces are bodies (`vkengine::debris`); panes break one by one by
`worldmesh::buildings::glass`, remaking only their block's glass. When `Client`'s `forgotten` count
changes, the engine forgets everything before the next session's catch-up.

## `client-core`

The client without drawing, in Rust on `shared` and `sim`; the browser runs most of it through
`crates/sim-wasm`, and [PARITY.md](PARITY.md) says what each module shares. What the Quest relies on:

| Module | What |
|---|---|
| `session`, `messages`, `frames` | The WebTransport session, every message decoded into `shared::protocol`'s structs |
| `replica`, `entities`, `others` | Snapshots rebuilt, everyone sampled at the render tick, what the headset draws of them |
| `clock`, `health`, `backoff`, `link` | The server's tick, the session's health, keeping a client in a game |
| `predict`, `drive`, `titan` | The soldier and the driven vehicle predicted, a Titan's fists |
| `world`, `files` | The tiles round the player in the predicting physics and `World::ground_at`; the server's files in a mirror |
| `feedback`, `rounds`, `mounted`, `flinch`, `audible`, `figure` | What a hit shows, rounds in flight, rocking, what is heard, the people |
| `client` | One session a frame loop drives: `tick` each tick, `pump` each frame |

- **Nothing is generated**: a new message needs only a line in `messages::decode_server`, and a test
  fails for any `S_*` tag it does not decode. **Times are passed in**, so a test runs the client at its
  own pace. **The server lets in a session with no `Origin`** (`Transport::origin_allowed`).
- **`welcome.rules` is checked, not `welcome.build`** (the browser build's hash). `rules` is
  `sim::RULES`, made when `sim` is built (`crates/sim/build.rs`) from the source of `shared` and `sim`
  without their tests and the `rapier3d`, `parry3d` and `nalgebra` versions in `Cargo.lock`. A client
  on other rules would be corrected all the time, so it stops (`Status::Outdated`). It is strict: a
  comment changed in `shared` is other rules.
- **A `Link` keeps the client in a game** without the frame loop ever waiting: a session that closes,
  goes silent or falls out of step is left with a `bye`, forgotten, and connected again after the
  backoff (1 s doubling to 30 s), stopping for good on other rules, protocol or world, or after three
  rejoins in three minutes (`Link::standing`).

`crates/server/tests/native_client.rs` starts the server binary on the fixture world and joins it:
landing and walking with a median correction under 5 cm, rejoining when the session is closed under
it, joining again as another name and colour, and fetching the server's files into a mirror
(`cargo test -p server --test native_client -- --nocapture`).

## `worldmesh`

What a tile is drawn as, in Rust for both clients: terrain (`terrain.rs`, RTIN with skirts), relief
(`relief.rs`), roads, rails and ski tracks (`ribbons/`), water (`water.rs`), buildings, glass, hurt
buildings and rubble (`buildings/`), fences and power lines (`lines.rs`), and the ground's rasters and
painted cover (`ground/`). The browser runs it through its tile worker's WebAssembly module
([TILE-STREAMING.md](TILE-STREAMING.md)); the engine's tile worker runs it natively.

Each part replaced TypeScript that gave the same numbers to the bit, and the rules that made it so
still hold:

- **Do the JavaScript's arithmetic**: `f64` throughout, rounded to `f32` where the TypeScript stored
  into a `Float32Array`, and at the same moment.
- **V8's maths, not the platform's.** `f64::cos` differs from V8's in the last bit for some inputs;
  `libm`, the same on every target, less. Angles that must match exactly are V8's values in a table;
  `V8_MATH=<dump> cargo test -p worldmesh -- --ignored v8` compares the rest. `js_round` is
  `Math.round` (which gives `-0`, and `-0` does not weld with `+0`), `js_hypot3` V8's `Math.hypot`.
- **No hash with `sin` in it**: picks are an integer hash of the numbers' bits (`buildings/geom.rs`).
- **Windows are cut along all four lines of every wall piece in their plane**, so the wall has no
  T-junctions and the window's sides stay edges for `fracture`. The physics' copy
  (`shared::facade::cut_windows`) is faster but cannot be drawn.

## The engine

`crates/vkengine` is handed a Vulkan device and, each frame, the views of a two-layer image to draw
the eyes into: the runtime's (`Gpu::adopt`), or one it makes on MoltenVK (`Gpu::desktop`). The same
passes, shaders and culling run on both, so a shader's fault is found on the Mac with validation on.

**A frame** is two passes in one command buffer, with the [scope pass](#the-scope-pass) between them
while a scope is up. The shadow map first: one 512² 16-bit cascade 28 m round a point 14 m ahead,
snapped to its texels so it does not crawl, carried on by the [far shadows](#far-shadows). A pixel
reads it four times, nine texels weighted as a tent (`near_shadow`, the browser's `shadowFilter3`), so
a shadow's edge is soft over about 30 cm. Then both
eyes: the opaque lists, the sky as one triangle at the far end of depth, then water, glass, panes,
particles, streaks, panels and the overlay. Depth is reversed with no far plane. The fragment shaders
light, haze and tone map (the browser's neutral curve) and write sRGB. How far the haze has faded a
surface is worked out at its corners (`hazed` in `frame.slang`), and per pixel only for eyes under
the water, where it closes in within a triangle's width.

**Culling is on the CPU, drawing is indirect.** Every mesh's ball is tested against both eyes and the
shadow's box, and what passes goes into lists of `VkDrawIndexedIndirectCommand` by kind, each one
call, opaque ones nearest first. A draw's place is a storage buffer's row read by `instance_index`, and
the frame's origin is the eyes' place as `f64`, so shaders see small numbers. Culling is not in
compute: there are tens of meshes and hundreds of groves, and compute would need
`vkCmdDrawIndexedIndirectCount` over a list of every possible draw, which this GPU finds dear.

**A big mesh is culled by its parts** (`parts.rs`). A tile's ground, roads and water of 2048 triangles
or more have their triangles put in the order of the 32 m cells their middles lie in, and each cell's
stretch of the index buffer is a `Part` with a ball of its own. `cull` tests the parts against the
eyes, the scope and the shadow's box, and parts that are seen and follow on from each other in the
buffer go out as one draw (`parts::runs`), so a tile half in view costs a draw or two and half its
triangles. What is draped on the ground is laid in layers, so its triangles go by layer first
(`cut_by`, a part's `rank`) and a lower layer's draws always come before a higher one's.

**There is no material table.** Colour is in the vertices or the ground's array, and what a material
would say fits the vertex's spare bytes, so a table would hold nothing and every vertex would pay for
an index into it.

**The ground** is `worldmesh`'s terrain at four levels to 1200 m, changing much nearer than the
browser's (`GROUND_ERRORS`: true to 4 cm within 30 m of a tile, 2 m past 480 m); at the browser's
distances the ground was over half the frame's triangles. A coarse tile hangs its skirt twice its error
down. Its colour is a texture array, a layer a tile: the [painted cover](#the-grounds-paint), with the
relief tone in alpha.

**Buildings** are drawn to 700 m in 64 m blocks (`BLOCK`): whole within 100 m (`NEAR`, back to shells
10 m further out so a block on the line does not flicker), shells in the look's two colours further
off and in the shadow map. Without shells, the windows of Umeå's centre were 800,000 triangles nobody
could see. Shells come from the collision mesh, which does not care which way a face looks, so one
enclosing less than no volume is turned out (`inside_out`).

**Roads** are `worldmesh`'s ribbons within 300 m, cross-sections every 4 m (`Draped::step`, 1 m in the
browser), each layer drawn nearer by its place in the order (`Ribbon::offset`, in the normal's fourth
byte) in place of a depth bias. The lines on asphalt are triangles cut out of the road's
(`paint_of`, `painted_lines`), costing no pixel anything.

**Water is flat, and its waves are in its light**: within 500 m, blended after the sky, a mirror of
the baked sky and clouds by Schlick's angle over the water's colour, tilted by the swells the boats
ride (`shared::waves::SWELLS`) and three ripples. Its surface is the engine's own (`surface_of`): a quad
per ground cell at the shore and one for a stretch of deep, level water. The sky is read per fragment;
read at the vertices, a lake-wide quad showed streaks.

**Trees are the browser's own**, instanced within 350 m. `quest-trees.spec.ts` runs the browser's
code (`trees.ts`, `leafspray.ts`, `impostors.ts`) and writes into `trees/` each kind's solid, the
picture of sprays its leaf cards show, and the impostors' atlas: 64 pictures of each kind from round
it, colour and normal. The atlas is twice as fine each way as the browser's own (`QUEST_IMPOSTOR_SHEET`:
128 texels a picture, 3072² in all), and its leaf cards carry their sprays' light and dark, since a
tree here is its impostor from 30 m and not from 80. Four times as fine is sharper still but is 150 MB
a picture uncompressed. `trees.rs` makes each kind's shapes of them, once in the arena.

**A leaf card is drawn in two parts**, since a shader that discards, or writes its coverage, is depth
tested after it is shaded on this GPU, and a crown is thirty layers of cards (cut pixel by pixel as
the browser cuts them, the trees alone took several frames' time):

- **The inside, solid.** What is well inside a spray's leaves, or where its needles are dense, is cut
  out in triangles traced from the picture (`trees::outline`, `leafed`). It is opaque, in the list
  `TREES`, and hides what is behind it before any of that is shaded. A card is drawn once and seen
  from both its sides; the browser's solid has it twice, once to face each way. A spruce's bough is four
  cards that each show a part of a spray, and each gets what of the outline is in its part (`clipped`).
  A spruce's bough is solid over the gaps between its needles too, so within 20 m `tree_fs` draws a
  gap as the dark inside the bough (`GAP_SHADE`), by the same picture's distance to a needle's outline.
- **The edges, over it.** The whole spray, drawn after the sky and the water (`LEAF_EDGES`,
  `tree_edge_fs`): the picture's distance to its outline is the alpha, the pipeline counts it out in
  the pixel's samples (`Blend::Covered`), and nothing is discarded. So the edges too are only shaded
  where nothing solid is in front, and they are the leaves' own outlines, smoothed by the samples.
  They write their depth: without it, which of two trees' leaves were in front went by the order of
  the draws, and flickered.

**An impostor is one part, solid**: its picture, cut to the tree in it (`trees::outlines`, `lines`)
in strips one above another, each from the tree's left side to its right. The strips' ends are the
tree's outline, which the pass's samples smooth, and no edge is laid over it: that drew every far
tree of a forest twice. A hole in the tree, and the gap between two limbs side by side, show the
colour of the nearest of the tree, as the atlas holds it there. What an impostor costs goes by what
it covers and by how many triangles it is, and hardly by its shader, so the strips are few and their
lines are put where they hold the tree most closely.

**The nearest impostors are cut pixel by pixel.** Within 50 m (`TREE_CUT`) the strips' corners would
show against the sky, so there an impostor is drawn after all that is solid (`CUT_IMPOSTORS`,
`impostor_cut_fs`), in strips that reach a little out of its tree, with the picture's distance to
the tree's outline as how much of each pixel it covers, as a leaf card's edges are. That is the
tree's own outline, with the sky between its limbs. The GPU shades every pixel of such an impostor,
whatever stands before it, so what it costs goes by how many pixels are cut so, and only the nearest
are.

| A tree | Is drawn as |
|---|---|
| Within 10 m | Its solid, the inside of each card in up to 16 triangles, and the cards' edges |
| To 30 m | Its solid, the inside of each card in up to 5 triangles, and the cards' edges |
| To 50 m | Its impostor: the picture taken from nearest the way to the eyes, stood through the tree's middle as it was taken, cut to the tree pixel by pixel |
| To 90 m | Its impostor, solid, cut to the tree in 24 strips |
| Past that | Its impostor in 6 strips |
| In the shadow map | A 12 or 18-triangle crown or cone on a trunk, built from `looks::trees` |

The distances are `looks::trees::TREE_LEVELS`, and `TREE_CUT` and `TREE_ROUGH` in `engine.rs`. Rocks
are among the trees, cut as `rocks.ts` cuts them (`looks::trees::hash_at`), at three levels of their
own. A tile's trees of a kind in a 64 m square are a grove, culled as one; a grove past 50 m is
levelled as one, and of a nearer grove each tree takes its own level.

- **An impostor's outlines are in a buffer** (`outlines` in `frame.slang`), the lines between the
  strips of every picture, each its two ends and its height; its mesh's corners only say which they
  are, and `impostor_vs` picks the picture from where the levels are measured, the same for both
  eyes, and puts each corner on it. A felled tree is never its impostor.
- **A leaf card's light is worked out at its corners** (`foliage_light` in `tree_vs`), and a trunk's
  in every pixel. An impostor takes the sun's in every pixel, by its picture's normal, and the lamps'
  at its corners.
- **All the trees of a kind at a level are one draw**, through an `order` buffer written each frame.
  A draw per grove cost ten times as much.
- **A tree takes no shadow**, as in the browser; rocks do, in a list of their own. **Trunks wear the
  baked bark** (`bark.rs`) at every distance; a trunk's vertex carries its girth in `extra`, and
  `tree_vs` hands it on in `wear.w`.

**The day is the browser's, baked.** `quest-sky.spec.ts` runs the browser's day and night
(`daynight.ts`) at every quarter hour and writes into `light/` a table of the light (sun and moon,
fills, the sky's tint, the night's glow, the sunlight on clouds) and the sky as 96 pictures of 16 × 16
texels, columns from the sun's bearing round and rows crowded to the horizon, in a volume texture so
one read blends two steps. `UPDATE_QUEST_SKY=1` writes them again. The sky has the light scattered many
times (with single scattering the sky overhead came out navy); the haze fades to the sky behind it,
read at the horizon in the vertex shader; the browser's eye adaptation is baked on the light on open
ground, so it does not open up in a dark forest.

**Glass** is `worldmesh`'s panes, after the water: a tinted sheet with curtains and lamps after dark,
mirroring the baked sky (`glass_fs`; the browser's does not).

**Dynamic resolution** (`resolution.rs`) is a ladder of three swapchains, 0.9, 1.05 and 1.2 of the
recommended eyes, each with its own foveation, since a foveation map lies over a whole image and
drawing into part of one would put its sharp middle off centre. A running mean of the GPU's frame
steps down over the budget (9 of 11.1 ms) and up when a larger rung fits with a fifth to spare, never
twice within 45 frames. Smaller eyes save less than their pixels, so it is a safety net, not the way
to buy time.

### Lamps

`vkengine::lamps`, the browser's `PointLights`: headlights, searchlights, a burning vehicle's fire and
every muzzle's and blast's flash, lighting every surface `shade_glowing` shades by the browser's sum
(`pointLight` in `lights.wgsl.ts`), but not water, wires or particles, and casting no shadows.

- **Eight a frame** (`LAMPS`, three `vec4`s each in the frame's uniform) where the browser bins 256:
  those whose reach is in either eye's view, nearest the head by the edge of their reach first
  (`lamps::pick`), so the driven car's comes first. A frame with none costs nothing.
- **Held and flashed**: a lamp that stays on is in `Moving::lamps`; a flash is the particles'
  (`Pool::flash`), at the browser's strength, reach and life.
- **The vehicles' lamps** (`crates/quest/src/lamps.rs`, the browser's `headlights.ts`) are on while
  `FLAG_LAMP` is sent, until a wreck or smashed (`LIGHTS_BREAK`), from where the kind says
  (`KindLook::searchlight`, a car's `lamp` surfaces).

### Walls and roofs

Walls and roofs carry the browser's patterns, worked out as flat lines in the shader (`walls_look`) where the
browser reads baked pictures with relief (`walls.wgsl.ts`): boards, brick,
stone, render, tiles, shingles, sheet and felt, each building's tint, board width, age, plinth and
damp. Every line is antialiased by the metres a pixel spans (`fwidth`) and evens out into its mean tone
as it nears a pixel, so nothing shimmers far off. `world::walled` packs what `worldmesh` gives
(`BuildingMesh::custom`, `uvs`) into the normal's spare byte, the colour's alpha and
`Vertex::extra` (the pattern, the plinth, the building's seed as the browser has it, the height over
the walls' foot, and where the corner boards go), which only `wall_vs` reads. Patterns are laid by the
place in the world, not the tile. Far shells take the building's tint (`world::own_tinted`) but no
pattern.

### Roads and paths

A paved road is the browser's asphalt (`asphalt.wgsl.ts`, as `asphalt_look`): mottling, mended
patches, cracks, a tarred centre joint, grit close up, a crumbling edge. A worn path (`worn_look`) is
damp in its low patches with a ragged edge fading to green. What they go by (how far along, across
and to the edge, the half width, whether it has lines) is packed by `world::road_extra` into the
colour's alpha and `Vertex::extra`, read by `ribbon_vs`; the distance along starts again every
6490 m, a whole number of the 11 m stretches patches are laid by.

**The ragged edge is blended, not discarded** (`Blend::Over`, still writing depth): a draw that
discards is depth tested late on this GPU, after its shading.

### The ground's paint

The ground is painted as the browser paints it (`paintCover` and `paintOcclusion` in
`client/src/render/terrainmesh.ts`) by `worldmesh::ground::paint::paint_cover`, with one table of
colours and layers (`looks::paint`): each cover with drifts and patches anchored to the world, a
wood's floor by its stand, gravel round houses, straw under crops, the frayed edge between natural
covers (`fray_moves`), and the ground darkened at walls' feet and under lone trees. Every texel is
worked out alone, so an edge is a texel's step. In winter all but asphalt is snow. The texture is
`looks::paint::TEXELS_PER_METRE` (2), half the browser's, painted on four threads by the tile worker.

Near the eye, where the paint is green, `terrain_fs` draws two layers of grass strokes (`sward_layer`, 9 cm and
22 cm cells), each fading once its cells are a few pixels across. They lie every way and in a hard contrast, as
there are no blades over them. The browser's grain of the ground (`worldmesh::surfaces`) is not drawn here. It is the dearest single look; leaving out the coarse layer is the next cut.

### Fences, walls and power lines

`world::lines_of` draws `worldmesh::lines`' meshes within `LINES_RADIUS` (300 m), two draws a tile.
Solid pieces are a buildings-kind mesh with no pattern and no shadow. Strung ones (`Kind::Strung`,
after the glass, blended, no depth) are wires the vertex shader turns to the eye, widens to 0.7 of a
pixel and fades by how thin they are, swinging in the wind (`strung_vs`, after `lines.ts`), and game
fences' netting drawn by the fragment shader. The frame's uniform has the eye's height in pixels
(`eye.w`) for the wire's width.

### Clouds

The browser's clouds (`engine/src/passes/sky.ts`, `materials/sky.wgsl.ts`), by the server's clock
(`Scene::clock`), at a fixed cover of four tenths (`clouds::COVER`) since there is no weather. The
browser traces every sky pixel through the layer, which two Quest eyes cannot afford, so `clouds.rs`
traces elsewhere:

- **The cloud map** is the browser's noise, made once on the CPU (`clouds::map`), held to it by
  `clouds.checks.generated.json`.
- **The cloud field**, 512² with mips, the distance in from a cloud's edge over a 6 km tile, made by
  compute one step a frame in the first four frames of every sixteen.
- **The panorama**, 1024² half floats, the upper sky folded into a square (the browser's
  `skyPanoramaUv`), traced by compute 64 rows a frame, so all of it every sixteen frames. The clouds
  are far enough that both eyes see one picture.
- **The eyes' sky**, the water's mirror and the glass read the panorama; **the shadows** are one read
  of the field for each pixel the shadow map leaves lit (`cloud_shade`).

### Far shadows

The shadow map ends 28 m out while the ground is drawn to 1200 m. The browser's far shadows
([RENDERING.md](RENDERING.md)) carry the sun's shadow on with the sun's horizon over a height map; the
Quest makes them differently (`horizon.rs`):

- **The heights are made on the CPU, not drawn.** The browser draws what holds still from above once a
  second, a frame dearer than the rest, which in the headset is a dropped frame. Here the tile worker
  works out each tile's tops (`Tops::of`): a texel every 2 m, raised to roofs and crowns, remade with
  the tile so craters and felled trees come in.
- **The march is on a thread** (`Horizon`): the tops round the eyes laid into one map 1024 texels
  (2048 m) a side and marched toward the sun as the browser's `HorizonPass` does, again when the sun
  has turned 0.004 rad, the eyes have gone 256 m, or 2 s after tiles came in. The log says what it
  took.
- **The engine only copies it in** (`Engine::set_horizon`): `R16G16_UINT`, the height a point must
  stand at to see the sun and how far off what hides it is.
- **The shader** (`sunlit`, `far_shadow`) reads the four texels round a point pushed 3 m along its
  normal with a soft edge that widens with distance to the caster. The shadow map gives way to it from
  60 % of the way to its edge; inside that it is not read.

It knows only the tops of things: a roof is as high as its ridge all over, and what moves casts none.

## Getting more out of the tiled GPU

The Adreno 740 draws the frame in tiles (bins), with about 2 MB of tile memory. It first runs a
position-only copy of each vertex shader to sort triangles into bins, rejects hidden pixels by a
coarse depth (LRZ) before shading them, and may draw straight to memory where binning does not pay
("direct" rendering, the driver's choice). From Meta's native guides, Qualcomm's Adreno best
practices, the Vulkan guide's page on tiled GPUs and the profiler:

### The rules

- **One pass for both eyes, nothing stored that is not shown.** Multiview; each attachment cleared on
  load; depth and the multisampled colour lazily allocated, never stored, resolved in the tile by a
  resolve attachment. Storing and loading costs milliseconds, and `vkCmdResolveImage` more.
- **Forward shading and no full-screen pass after the eyes'.** A pass with no depth and no MSAA is
  drawn direct, without foveation.
- **Opaque draws nearest first, blended after**, one depth direction throughout, no depth written by a
  fragment shader.
- **No `discard` in the opaque lists.** A draw that discards is depth tested late, after its shading,
  so everything behind it is shaded and thrown away. Anything cut out (leaves, blades, a road's ragged
  edge) is blended, drawn after the opaque lists, or made of geometry. The overlay, drawn last, is the
  only discard.
- **No texture reads in a vertex shader.** They run twice, in binning and drawing, and many tip the
  driver into direct rendering. So the sky at the horizon, which every surface's haze fades to, is 16
  colours in the frame's uniform (`Light::horizon`) and not a read of the baked sky. `particle_vs`
  reads the shadow map once a corner, and the pass is still binned with it, so it stays.
- **Binning goes by triangles**, not pixels or bytes: about a third of the eyes' pass and the same at
  any eye size. So cut the triangles nobody sees (nearer ground levels, buildings whole only by block,
  roads stepped at 4 m, water in big quads) and keep triangles at least 4 pixels.
- **Hundreds of draws are dear, triangles are cheap.** Merge what shares a pipeline into one indirect
  draw.
- **Triangles off screen are not free**: they are fetched, moved and binned before they are thrown
  away, in the eyes' pass and again in the shadow map's. Hence the [parts](#the-engine) a ground
  tile is culled by: the shadow map, which sees little of each tile, costs less than half of what it
  did with whole tiles.
- **The order of a mesh's vertices is not worth tending**: put in the order the triangles use them,
  the profiler's vertex fetch stalls stayed where they were.
- **The fragments are bound by arithmetic, not textures**: the profiler shows few fetch stalls and the
  ALUs the limit. Hence half floats, and hence no ASTC for the ground's texture, which would save
  memory and no time and need an encoder on the headset.
- **The frame's uniform stays small**, about 600 bytes, under the 7372 Qualcomm says stay on chip (a
  test keeps it so).
- **`SUSTAINED_HIGH` CPU and GPU levels** (`xr::settle`) and the second density map extension.

### What is set

- **Two samples a pixel** (`passes::SAMPLES`; `--samples 4` for four), which Qualcomm calls practically
  free: fewer samples make bigger tiles, and four cost about a fifth of the frame. Wires keep their
  0.7-pixel width in the shader, so they hold up at two.
- **One field of view for both eyes** (Meta's "symmetric projection"). The Quest 3's eyes each see 54°
  outward and 40° inward, so the same thing falls in different tiles for each. Both are drawn with the
  view that holds both, into an image `SHARED_WIDER` (1.2425) times as wide, of which each eye sees a
  part as large as its own image (`world::shared`, from the real fields of view each frame).
  `VK_QCOM_multiview_per_view_render_areas` gives the pass each eye's part and the rest is not drawn;
  the compositor is given each part with the eye's own field of view. The runtime's foveation map
  follows the part submitted. It saves a few per cent; `--own-views` goes back.
- **Half floats where they pay.** Slang has real 16-bit floats (`half`), which the device must have
  (`gpu::core`, `shaderFloat16`). The light every surface takes (`shade` and what it calls in
  `frame.slang`), the sky, the water, the bodies' rim and gloss, the particles and the worn paths are
  worked out in them. A half holds three digits and nothing past 65,504, so metres, places in
  textures, hashes, angles, exponents, lengths and depths stay 32-bit, and with them the patterns of
  walls and asphalt, which are built on metres and measured at a few hundredths of a millisecond.
  Whether a shader gains is measured, not assumed: the path's did (0.1 ms of a forest's frame), and a
  vertex shader loses, so the sky at the horizon that every vertex hands on is 32-bit (`horizon`).
  16-bit numbers cannot be handed from the vertices to the pixels on this GPU
  (`storageInputOutput16` is off). MoltenVK works halves out in 32 bits.
- **Vulkan 1.3 and SPIR-V 1.6.** `gpu::core` is what of it the engine turns on: multiview, 16-bit
  floats, and a thrown-away pixel that still gives its neighbours their slopes (what SPIR-V 1.6 makes
  of `discard`). The passes are render passes still: the density map and each eye's own area are
  proven on them, and dynamic rendering gains a tiled GPU nothing. The log lists once what the GPU
  offers (`device extensions`, `device features`).
- **Detail worked out once, not for every pixel.** The strokes of grass and the trunks' barks are
  the browser's, but as arithmetic for every pixel they cost a quarter of a forest's frame, the bark
  nearly all of it on trunks too far off to show it. So the grass's two layers are worked out on
  the CPU into a texture of distances (`sward.rs`), from which the shader makes each stroke's edge,
  sharp at any range; and the barks are worked out by a compute shader when the engine starts
  (`bark.rs`, `bark_bake.slang`) into a texture with its levels, which is all a trunk shows: the
  leaves' insides share the trunks' shader, and with the bark's arithmetic in it for a trunk close
  by, every pixel of a crown paid for it. For that every
  bark is laid in one tile (`BARK_TILE`) a whole number of times round its trunk, a tree's own
  number shifting where it starts, so its marks are a little wider or narrower by the girth than
  the browser's. `--compare grass` and `--compare bark` leave them plain, to measure.
- **The tiles' size** is read for each rung with `VK_QCOM_tile_properties`, logged, and given to the
  runtime with `XR_META_tile_properties_hint`.

### Tried and dropped

- **Subsampled eye images** (`VK_IMAGE_CREATE_SUBSAMPLED_BIT_EXT` through
  `XR_META_vulkan_swapchain_create_info`, `Config::subsampled`): no faster on the current runtime.
  `--subsampled` tries it again.
- **Coarser ground levels**: what the ground costs in a flat town is not its levels.
- **A position-only vertex stream for binning**: binning stayed the same.
- **Culling in compute** ([The engine](#the-engine)).
- **An impostor cut closer to its tree**, the holes in it cut out too, in six times the triangles:
  slower than the strips.
- **Every impostor to 90 m cut pixel by pixel**: over twice what the impostors cost in strips, and
  no less with the cut drawn first as depth alone and the colour only where it passed. The price is
  the pixels cut, not what shades them.
- **A fringe laid over each solid impostor**: the solid drawn in to inside its tree, and round it a
  few triangles that hold the whole tree, blended by the picture's outline, which leaves the depth
  test early. Every far tree has its own outline so, at what cutting them all pixel by pixel costs;
  writing depth or not made no odds.
- **The close outline's 24 strips out to 150 m**: a third of what the impostors cost again, for trees
  still cut in straight lines.
- **Leaf cards cut to their leaves with no edges over them**, from 10 m to 30 m: no faster than their
  rough insides under their edges, and coarser to look at.
- **A near crown as a solid shell under a fringe of its cards**: the browser's clumps as balls wearing
  the leaves' picture, and only the cards that face out of the crown. A quarter fewer triangles and
  little faster, and the crown is a lump beside the browser's.

## Not done

What the Quest lacks against the browser is in [PARITY.md](PARITY.md#not-on-the-quest-yet). Open on
the Quest's own side:

- **Not yet tried on the headset**: sound's second pass (the muffle, echo, heartbeat, held sounds,
  splashes, steps, guns worked, ambience, vehicles' engines) and voice chat. Voice has no TURN server
  (the browser takes one from `VITE_ICE_SERVERS`) and no Android multicast lock for `.local` candidates
  on a LAN, and voices are in one's head rather than placed.
- **The menu**: no ray from the hand; the panel can stand inside a wall.
- **The wrist**: whether its smallest words read at a forearm's length, where on the arm it sits best,
  and whether a north-up map is right, have not been judged through the lenses.
- **Hands**: others see the body's usual clips, not where the arms are; the left hand does not hold
  the handguard.
- **The Titan**: a vehicle in the pilot's fist is drawn a round trip behind it; the searchlight's beam
  is not drawn and no flame or slam lights its surroundings; a foot in water does not splash; the
  shoulders are guessed with no calibration.
- **Seats**: a rider sits still, neither turning nor climbing in by the door; a tank's sight has no
  magnification.
- **Lamps**: soldiers' headlamps, a police car's bar, beacons, a flare's and a motor's light, a beam's
  cone in the air.
- **Effects**: particles have no soft edge against the ground; the wind is a fixed light air; wires
  and netting cast no shadow, and a broken fence piece only vanishes.
- **Trees**: no wind, no fade between levels (a tree changes between two frames, and an impostor
  from one picture to the next), no disc golf baskets, and a winter world's trees are summer's.
- **Coarser shading for the sky and the water** (`VK_KHR_fragment_shading_rate`): the headset takes a
  pipeline's shading rate beside the density map, and the sky shaded once for four pixels is a little
  cheaper. Whether it shows on the clouds and the sun's disc has not been judged through the lenses.
- **The scope's picture** could be drawn every other frame, or smaller, if the eyes stepping down while
  a scope is up is noticed.
