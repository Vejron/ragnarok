# Effects: blasts, gunfire and smoke

What the game draws when something goes off: a blast's fireball and smoke, a gun's shot from the muzzle
flash to the smoke that hangs after it, recoil, and a tank's smoke screen, which bots cannot see
through. The machinery they are drawn with (particle pools, flashes, ribbons, smoke at half resolution,
halos) is in [RENDERING.md](RENDERING.md#effects); what they cost is measured with `gpu-bench.mjs`
([PERFORMANCE.md](PERFORMANCE.md#the-gpu-gpu-benchmjs)). Craters and scorch marks are in
[DESTRUCTION.md](DESTRUCTION.md).

Nothing of a shot's look is on the wire: it is all drawn from the shot counter and the events the
client already has. Only the smoke screen's canisters are simulated by the server.

## Blasts

Each weapon's blast has a look of its own, and no two of one weapon's are alike. What sets them apart is
data both clients read (`looks::blasts::Blast`), and each client lays it out in its own particles:

| Blast | Of | Look |
|---|---|---|
| `GRENADE` | grenade, drone | A sharp crack: a spiky flash, pale smoke, fragments, gone fast |
| `ROCKET` | the Carl Gustaf's and other rockets | A white-hot jet the way it flew, pale smoke, few clods |
| `SHELL` | a tank's shell, a Titan's, a torpedo | A brief flash inside a tall ragged fan of earth, dark smoke |
| `MORTAR` | a mortar bomb | A shell's, wider and rounder |
| `CANNON`, `AUTOCANNON` | armour-piercing, 20 to 40 mm | Sparks and a spit of dust, hardly any fire |
| `MISSILE` | a loitering munition, a missile | A ball of fire with a jet through it, then a leaning column |
| `BOMB` | a plane's bomb, a hen's egg | A dome of fire, a wide skirt of dust, a tall column |
| `HEAVY` | HIMARS | A bomb's, bigger and slower, under a taller column |
| `WRECK` | a vehicle going up | Orange, rolling fuel fire under black smoke, then 1 to 4 `COOK_OFF`s |

- **A roll for each blast** (`VARY`): how much fire, how high and how wide it is thrown, how lopsided, and
  how dark its smoke is, once for all its layers.
- **Its size sets its pace.** Everything lasts, and is thrown, by the root of its radius against 5 m
  (`Blast::slowed`): a 20 mm round snaps and a HIMARS rocket rolls.
- **It has a direction** (`facing`). On the ground it goes up square to the slope and on ahead of the
  shell; more than `STRUCK_HIGH` over the ground it struck a wall or a hull, and goes back the way the
  shell came. The jet, the fan, the fire and what is thrown all follow it.
- **The ground answers** (`looks::effects::Soil`, by `SURFACE_*`): how many clods, how much dust and how
  many sparks. Asphalt sparks, mud throws heavy clods and little dust, sand a broad pale cloud, and in a
  winter world snow goes up over the earth off all but the ploughed roads.
- **A wreck cooks off** (`COOK_OFFS`): small blasts for a couple of seconds after it, seen and heard and no
  more (`Events.cookOff`). The server knows nothing of them.

The browser draws the fire and the smoke as a few big billboards that each play a **flipbook** of a ball of
burning gas or a cloud of smoke. Its GPU makes the books at start-up, so nothing is downloaded for them:
the fire from a formula, the smoke from a small fluid simulation.

### The books

`Flipbook` (`engine/src/fx/flipbook.ts`, shaders in `flipbook.wgsl.ts`) holds two array textures, one
layer a frame, 128 texels square, with their smaller sizes, one book after another (`BOOKS`). Layers and
not one big sheet, so neither the smoothing between texels nor the smaller sizes mix one frame into its
neighbour.

| Book | Frames | What |
|---|---|---|
| `ball` | 48 | A ball of gas that swells, rolls over and darkens to soot with fire left in its creases |
| `burst` | 32 | High explosive: flung out in spikes at once, its fire gone in the first fifth |
| `fuel` | 48 | Fuel: slow to swell, rolling right over into a cap, burning for two thirds of the book |
| `fireAbove` | 32 | The ball from straight above |
| `smoke` | 32 | A cloud that rolls over as it rises, trails a tail under it and breaks up |
| `smokeAbove` | 32 | The same cloud from straight above, a ring rolling outward |

That is 224 layers, and a device allows 256 unless asked for more.

| Texture | Channel | Holds |
|---|---|---|
| colour, `rgba8unorm` | r | the fire's light that reaches the eye |
| | g | how open the surface is: 0 in a crease, 1 on a swelling |
| | b | the surface's height toward the eye |
| | a | how much it hides |
| motion, `rgba8snorm` | rg | where this texel's stuff is a frame later, in `FLIPBOOK_MOTION` (0.05) of the frame's width |
| | ba | the way the surface faces, across the frame |

The fire's books are baked eight frames at a time, one batch with each frame the game draws, and then the
smoke's two together, a frame of each with each frame drawn. The books are whole within a second or so of
the renderer being made; the first frame does not wait for them, and a frame not yet baked is empty. A new
renderer (a lost device, or a change of multisampling) bakes its own books. They hold 39 MB of the GPU.

**The fire's bake** is two compute passes, and a book is a row of numbers they read (`FireRecipe`): how the
ball swells and rolls, how far it is stirred, how hot it is and for how long, how far spikes are thrown out
of its skin, when it is eaten to wisps, and whether it is seen from above. The numbers below are `ball`'s.

1. `march`: each texel marches 56 steps through a volume from the front, or from the top. The gas is a ball
   whose radius grows as `0.2 + 0.54 (1 - e^(-11 s))` over the book (`s` from 0 to 1), pulled out of round by large
   eddies, its skin pushed in and out by four sizes of billows of gradient noise in the stuff's own
   coordinates, so the billows swell with the ball. Heat is highest at the heart and in the creases and
   dies quickly; hot gas is thin and bright, cold gas is soot that hides. From 0.4 on, the noise eats
   the ball from its thin places. The stuff is **carried by a flow**, followed back from each point in
   six steps:
   - **The roll.** The ball turns over as a rising ball of hot gas does (Hill's vortex): up through its
     middle, out over its top and down its sides, 0.6 of a turn by the end, most of it in the first
     third. What was the heart is carried up through the top, so that is where the fire burns.
   - **The eddies.** Four waves of air sliding across their own direction. Such a flow squeezes nothing,
     so what it carries curls and draws out and never bunches.
   - **The billows are carried too.** Carried all the way from the flash they would be drawn out finer
     than a texel, so there are two sets, each laid down afresh 2.5 times through the book and faded in
     and out, one at its fullest while the other is renewed.
   - **The ball's outline is not carried.** Rolled, its skin would be drawn down under it into hair.
2. `finish`: the surface's height becomes its facing and how deep in a crease it lies, and everything is
   written at 8 bits.

The motion costs nothing extra to know: the stuff at a point moves outward at `place × growth / radius`,
with the roll and the eddies at their speeds there, and the march averages that over what it sees.

**The frames lie closer together at the start** (`FLIPBOOK_WARP`: frame `k` of `n` is at `(k / (n - 1))^1.6`
of the way through), where the ball swells fastest, so 48 are enough.

### The smoke's books

A formula pushes nothing, so its billows never fold into each other or pinch off. The smoke's books are
**a fluid simulation** (`SmokeBake`, `engine/src/fx/smokebake.ts`, shaders in `smokebake.wgsl.ts`): a
box of air with a ball of hot smoke let go in it.

- **The start** is a ball of smoke 0.5 of the volume's units in radius with billows on it and a thinner,
  cooler tail under it, in air already stirring. Each billow has its own heat, so they climb at their own
  speeds and tear the ball into lumps.
- **A step** (six between two frames, 204 in all):
  1. `spin`: the curl of the flow at each cell.
  2. `carry`: each cell of the flow takes the flow of the air carried to it (semi-Lagrangian). Heat lifts
     it by 0.035 cells a step per unit, the smoke's weight sinks it a little, and the eddies carrying has
     smoothed away are spun up again (vorticity confinement, 0.3).
  3. `drift`: the smoke and heat are carried the same way. Heat keeps 0.993 of itself a step, smoke
     0.9985, and from 0.55 of the way through the book smoke also loses a fixed amount, which takes the
     thin places first and leaves wisps.
  4. `spread`, `solve` × 19, `push`: the pressure that undoes what the flow would squeeze (Jacobi, begun
     from the last step's), and the flow pushed by it. Outside the box the pressure is nothing, so air
     passes its walls.
- **Two grids.** The flow is 64 cells across; the smoke and heat are 128, as many as a frame has texels,
  so finely carried smoke keeps its edges and threads.
- **The box climbs with the cloud.** A pass sums the smoke's weight and where it lies (atomics, read on
  the GPU only), and the box moves to bring the cloud 0.6 of the way back to its place each frame, so the
  head stays in the frame and the tail is drawn out downward.
- **A frame** is the box marched from the front in 96 steps and finished by the same `finish`, and again
  from its top for the other book. Its motion is the simulation's own flow, less the box's climb.

What comes of it is a ball that turns over into a cap with a stem, the stem splitting into legs, curls
peeling off its sides, and wisps at the end. **The lift is held down by the frames' motion**: a frame's
motion is stored only to 5% of its width (`FLIPBOOK_MOTION`), and at a faster lift the tail moved further
than that between frames, so 0.035 is the most that still flows. While it runs the simulation holds
44 MB of the GPU, freed when the books are whole.

### Playing a book

A particle with `shape: 'book'` plays its `book` once over its life (`engine/src/fx/particles.wgsl.ts`); a
smoke's comes out of the fire over the first sixth of it. Its `glow` is how bright the fire burns, and
`color` to `colorEnd` the colour of its smoke. Its `axis` is the way the top of the book points in the
world: the vertex shader turns the billboard so that it does so on the screen, which costs nothing a pixel.
Odd slots play it mirrored, each particle leans by up to a third of a radian, or is turned any way at all if
its book has no top (`burst` and those from above), and each differs by its slot so five side by side are
not five copies:

| What | How much |
|---|---|
| Pace | The book is played at `t^0.75` to `t^1.35` of the particle's life |
| Swirl | The frame's picture is pushed along the air's swirls (below), each particle by its own piece of them |
| Thickness | Up to a fifth of the book's cover is taken off, so some tear into wisps sooner |
| Heat | The fire burns at 0.8 to 1.1 of the book's |

- **The air's swirls.** `swirlTexels` makes a seamless picture 64 texels square holding two flows, each
  the curl of a field of smooth hills. A particle reads it once a pixel at its own place and pushes the
  frame's picture along a flow that turns from one to the other at about 1.1 radians a second, 1.75% of
  the frame's width at birth and 3.5% at its end, nothing at the frame's edge. So no two outlines match
  and the smoke goes on curling when the book's own frames have slowed.
- **A small blast is coarser.** A billow is so many metres across whatever the blast, so a particle under
  `BOOK_DETAIL` (10 m) across reads a smaller size of the book, up to three sizes down. A 20 mm round's
  fireball is then a plain puff of fire and smoke; a mortar bomb's has its detail from the start.
- **Frames flow into each other.** Between frame `i` and `i + 1`, a share `f` of the way, the earlier
  frame is read at `uv - motion_i × f` and the later at `uv + motion_(i+1) × (1 - f)`, mixed by `f`, so a
  blast played slowly swells smoothly rather than showing two ghosts. Four reads of the book a pixel and
  one of the swirls; the mip is chosen per particle in the vertex shader, so the reads are
  `textureSampleLevel` inside a branch only book particles take.
- **Light.** The smoke is lit by the sun and by the lamps and flashes that reach it, on the book's own
  facing, and darker in its creases. Its side toward the sun is 1.35 of its colour in the sun's hue, its
  side away 0.42 in the sky's (`SMOKE_SHADE`), and with the sun behind it its half-thick edges are up to
  half as bright again. The fire is added on top and is not dimmed by night.
- **The fire has a body.** Hot gas alone was a film of orange with the trees showing through, so from a
  heat of 0.06 to 0.55 (`FIRE_BODY`) the fire covers what is behind it, with the smoke's dark colour
  under its light.
- **Blending.** The alpha class of particles is blended premultiplied (`one, one-minus-src-alpha`), which
  lets the fire be added over what the smoke hides in one draw.
- **Depth fading.** A book particle fades over 0.15 of its size from where its own surface stands (the
  height channel), not from the flat billboard, so a fireball meets a wall or the ground along its shape.

### A blast in the game

`explosion()` (`client/src/render/explosion.ts`) takes a blast's `ExplosionProfile` and works out once what
all its layers share: which way it goes, what it went off on, and its roll. Each layer is then a function of
its own. The fire and the smoke are spawned into a pool of their own, `Game.blast`: 512 slots, alpha, at half
resolution as smoke is, drawn in a fixed order (`stableOrder`), since two detailed pictures overlapping in a
changing order would flicker.

| Layer | Count × the profile's weight | Life, s, at 5 m | Size at its end |
|---|---|---|---|
| Fireball | 4 × `fire`, the biggest at the heart, over the rest | `burn` ± a fifth: 0.9 to 2.6 | 0.8 to 2.4 radii |
| Jet | 8 billows of light and 16 grains, `jet` radii long | 0.2 to 0.7 | 0.4 radii and less |
| Fan of earth | `fingers`, each 3 puffs along one line, `fan` high and wide | until they fall | 0.2 to 0.5 radii |
| Skirt of dust | 12 × `dirt`, across what it went off on | 1.2 to 2.2 | 0.45 to 0.75 radii |
| Smoke | 3 × `smoke`, one over another up to `column` radii | 2.6 to 5 | 1.1 to 2.2 radii |

- **From above, the books from above.** As it goes off, a blast looked at within 42° of the way it goes, as
  from a drone over it or facing a wall that is hit, plays `fireAbove` and `smokeAbove` (`FROM_ABOVE`). What
  is chosen then holds for its life.
- **The fan is what makes a shell look different from every side**: its puffs are places in the world,
  thrown up and falling, not a picture. It takes the place of fireballs, so a shell covers no more of the
  screen for it.
- **Far off**, from 150 m, only the fire and the smoke are drawn, and only for a blast of 5 m or more.

Spawning a blast takes the main thread 0.1 to 0.3 ms.

### The rest of a blast

In `client/src/render/explosion.ts`, `events.ts` and `effects.ts`:

- **The fire lights its smoke.** Besides the blast's 0.6 s flash, a second light, redder and a third as
  strong, burns as long as its fire does from 0.4 radii up inside it and reaches 4 radii.
- **Rings lie on the ground.** A blast sends two rings out over the ground, a pale one racing to 6 radii
  and a slower one of dust (`Effects.shockwave`). `FlashEffects` (`engine/src/fx/analytic.ts`) lays a
  ring on whatever the view shows: each pixel of the ring's screen box finds the surface behind it from
  the scene's depth, and is painted within 1 m and a tenth of the radius of the centre's height
  (`RING_REACH`), fading over the outer half of that: up a slope, into a ditch, over a soldier's boots,
  not over the treetops. A ring the eye stands inside is worked out for every pixel of the screen.
- **Rings are dimmed by night** by the light on the ground when they are born (`Effects.light`), to no
  less than 0.08 of their colour by day.
- **Fragments trail smoke.** A blast throws a few small dark fragments besides its chunks (four for a tank
  shell, one for a cannon's round) at 8 to 15 m/s, clear of the fire, each leaving a puff every frame for
  the first second of its arc (`Debris.throw`'s `trail`), which run together into a thread. The chunks
  leave none, since they never leave the cloud. With over 800 smoke particles alive there are no
  fragments.
- **A haze of dust stays.** One or two wide, faint puffs of the ground's dust hang low over the place for
  5 to 8 s and drift off on the wind; not after a rapid-fire gun's rounds, nor on water.
- **Chunks share one material a colour.**

### Looking at a blast

`cd engine && npm run dev`, then `flipbook/` (`engine/examples/flipbook/main.ts`):

- `?sheet=colour` lays out a book's frames as they are drawn, `?sheet=motion` their motion,
  `?sheet=facing` the way they face, `?sheet=parts` the four channels of the colour. `&book=<name>` says
  which book.
- Without `sheet` it plays blasts over a field beside a wall, of `?book=<name>` pointing along
  `?axis=x,y,z`. `?life=8` plays them slowly, `?night` puts
  the sun out, `?at=0.3` stops one blast that far through its life, and `?radius=2.3` plays a 20 mm
  round's.

## Gunfire

A gun's shot is drawn to its size: fire along the bore, a bank of smoke that rolls out and hangs, jets
from a muzzle brake, burning grains that arc and bounce, dust off the ground, and a barrel that goes on
smoking.

### The shot

`Effects.gunfire(muzzle, direction, profile, fired, scene, scoped)` (`client/src/render/effects.ts`)
draws, in order:

1. **The flash** (`muzzleFlare`), drawn by `MuzzleFlashes` (below): a side card and a star, the jets of
   a muzzle brake when the gun has one, and a glow round them. Each shot picks one of four pictures of
   each, at a roll of its own, 0.85 to 1.15 times its size, and one shot in five is a weak flash at half
   strength, as a real gun's are, so automatic fire flickers rather than strobes. It lasts 0.035 s and
   0.015 s more for each metre of the flash's width, and is always drawn for one frame at full strength.
   This is all a gun further than 200 m gets.
2. **Fire**: puffs of flame along the bore that cool to a dark ember red.
3. **The blast's smoke**: puffs blown out ahead, the first furthest and fastest (up to 14 m/s), with heavy
   drag, so they stall a few metres out and swell into a bank. They leave a third of their full width and
   `hold` their opacity.
4. **Brake jets** (a cannon, sniper or AT rifle): a flame and smoke thrown out level from both sides; the
   fire of the jets is the flash's brake card.
5. **Sparks**: burning grains of powder (`sparks`), thin lines of light (`shape: 'spark'`) thrown at 40
   to 90 m/s in a cone of about 7°, white-hot and gone in 0.06 to 0.2 s; and slower `embers` that go on
   burning for up to 1.2 s, arc down and bounce.
6. **Dust** when the muzzle is within 4 m of the ground.

The light on the world (`scene.lights.flash`) comes from the profile's `light`. `fired` is how far the
shot counter moved since the last frame, so a rotary cannon firing faster than the frame rate shows the
smoke and sparks of up to three shots. **Budget**, as a blast's: past 80 m a shot has half its smoke and
sparks, past 200 m none, and all of it is scaled by 0.65 when more than 800 smoke particles are alive and
by 0.4 past 1500.

**Down the scope** (`scoped`): no flame, which would fill the eye, only a faint glow; a third of the
smoke from just ahead of and below the eye; and no light.

### The flash

`MuzzleFlashes` (`engine/src/fx/muzzle.ts`) draws a flash as shooters do, from cards of a book of flames
that the GPU bakes once when the device is made (`MUZZLE_BAKE_WGSL`): three layers of 256² texels, each
holding four pictures, one to a channel, of heat from 0 to 1.

- **The side**: a white-hot neck out of the muzzle, the bright knot of the first shock, and a plume
  warped and torn by the air into licks and gaps, with the star's petals seen edge on as thin spikes
  swept forward. The card stands along the bore and turns about it to face the eye. It is the flame's
  reach (`max(1.6 × flame, 0.8 × flash)`) long and half the flash wide.
- **The front**: a white-hot heart and a star of four, five, six or eight petals tapering to points,
  with shorter ones between them. The card faces down the bore, `star` metres from the middle to a tip.
- **The brake**: two fans of fire out of the ports, either side of the bore. The card lies level through
  the bore, as a brake blows, and fades as it turns edge on to the eye.

The two are crossed by the way the eye looks: down the bore the star shows and the side card all but
goes; across it the side card shows alone. A card is coloured by its heat through a ramp, white-hot at
its heart, through yellow and orange, to red at the rim, as HDR light that the output burns white
where it is far past white. It is tested 0.15 m nearer the eye than it stands, and fades as the
scene's surface nears it, so the gun that fires it and a wall at the muzzle do not cut it.

**The glow** stands in for bloom, which the renderer does not have: a disc of light laid on the screen
round the flash, its radius 0.7 × the flash's width in the world, but never under 10 pixels nor over an eighth
of the screen's height, so a flash at the far end of a field still shows and one in first person does
not fill the view. It has no depth test; it is hidden as much as the scene's depth at five points round
the flash's centre stands in front of it.

`engine/examples/muzzle` shows four rifles firing across the view, at 45°, at the eye and away from it:
`?freeze` holds a flash for stills, `?at=k&d=1.6` looks closely at one, `?day` lights it by day.

The Carl Gustaf's `Effects.backblast` is drawn apart: a 4.5 m cone of fire with a white-hot core,
fourteen fireballs rolling back in it, burning grains, and a bank of smoke 1 to 3.5 m behind the venturi.

### The muzzle profiles

A muzzle profile (`Muzzle` in `crates/looks/src/muzzles.rs`, `MuzzleProfile` in the browser) is plain
data: the flash's width, the star's, the flame's reach, how many puffs, how wide and dark, how long
they hang, the brake's puffs, the sparks and embers, the dust, how the barrel smokes afterwards (`linger`, `wisps`, `heat`) and
the flash's light. The browser reads them from `looks.generated.json` (`render/gunfire.ts` names each).
A vehicle kind's turret gun goes off as its `gun` (`looks::KindLook`, read by `turretGunOf`), and a
hand-held gun as `smallArmsOf(item)` (`SMALL_ARMS`; any gun not named is a rifle). The Quest draws the
flash at its size against a rifle's, its sparks and a wisp of smoke, and throws the same light
([PARITY.md](PARITY.md)).

| Profile | Guns | Smoke puffs | Hangs | Barrel smokes |
|---|---|---|---|---|
| `CANNON` | tank, Strv S, Strv 122, Pak | 18, and 4 from each side of the brake | 5.5 s | 5 s |
| `AUTOCANNON` | Strf, helicopter, Pbv, CB90 | 4 | 2 s | 3 s, building over a burst |
| `ROTARY` | Titan | 5 | 2.5 s | 4 s, building over a burst |
| `MORTAR` | mortar, AMV | 10, up out of the tube | 3.5 s | 3.5 s |
| `LAUNCHER` | Carl Gustaf (its backblast apart) | 4 | 1.8 s | no |
| `BEAM` | walker | none: the flash alone | | no |
| `BLASTER` | Ion, Anvil | none: a green flash alone | | no |
| `PISTOL` | revolver, flare gun | 2, 0.8 m | 1.2 s | no |
| `RIFLE` | AK5, and any hand gun not named | 2, 0.9 m | 1.5 s | 2.5 s, only after a long burst |
| `SNIPER` | sniper, AT rifle | 5, 1.4 m, and some from each side of the brake; dust when fired low | 2.2 s | 2 s |
| `SHOTGUN` | shotgun | 4, 1.2 m, a long tongue of fire | 1.6 s | 1.5 s |
| `MACHINE_GUN` | a vehicle's MGs: RG-32, planes, Huey | 1 a round | 1.4 s | no |

Small arms' smoke is pale haze (smokeless powder), not a cannon's grey.

### The barrel afterwards

`Turrets` (`entities/presenters/guns.ts`) keeps a heat per gun, 0 to 1. A shot adds the profile's `heat`
(1 for a cannon, 0.2 to 0.3 for guns that fire in bursts, so their barrels smoke more the longer they
fire), and it runs down over the profile's `linger` seconds. While there is any, `Effects.barrelSmoke`
lays wisps at the muzzle each frame, where the muzzle is that frame, so the smoke follows a gun that
traverses: thick and quick with a lick of flame while hot, thinning to a curl. Not drawn past 120 m.

### One shot, drawn once

`Events.soldierFired` (`client/src/events.ts`) is the one path for a soldier's shot: the flash and smoke,
the light, and heat in the barrel. The local player's shot goes off when they fire it
(`Game.fireFeedback`), so the server's bullet or hitscan event draws nothing more for it at the muzzle;
everyone else's goes off when their bullet is first drawn (`bulletLeft`) or their hitscan shot arrives.
`Events.smokeBarrels` lays the wisps at each soldier's muzzle while the barrel is hot.

### Recoil

`Recoil` on an `ItemDef` (`crates/shared/src/items.rs`; `client/src/render/recoil.ts`): each shot lifts
the shooter's aim `rise` radians and turns it `left` radians to the left, give or take `jitter`.

| Gun | Up a shot | Left a shot | Give or take |
|---|---|---|---|
| AK5 | 0.004 rad | 0.0012 | 0.0008 |
| Revolver | 0.014 | 0.003 | 0.002 |
| Sniper | 0.035 | 0 | 0.008 |
| K98 | 0.022 | 0.002 | 0.004 |

The climb goes into the aim itself (`GunClimb`, handed to `InputController.climb` over about 0.075 s, so
the aim rises rather than jumps), and the server is sent the raised aim: a burst walks up and left unless
held down, a 30-round AK5 burst about 7°. Down a scope four fifths of the kick only throws the view
(`ScopeRecoil`: up in 0.05 s, a critically damped settle over about half a second) and a fifth
(`CLIMB_SHARE`) goes into the aim. The arms' and gun's kick on a spring is drawn only
([PEOPLE.md](PEOPLE.md)).

### Rounds and shells in flight

From `crates/looks/src/tracers.rs`, laid by `client/src/render/trails.ts`:

- A round's tracer (`BULLET`: the revolver's, the AK5's, the sniper's, the K98's, the AT rifle's and every vehicle's
  machine gun) is a soft streak of light that hangs a moment where the round flew and fades out behind
  it: brightest along its middle with no edge to its sides (`Ribbon::soft`) and swelling from a rounded point at its head (`Ribbon::round`), 4 cm wide up close and
  widened far off to stay four pixels across (to 14 cm at most). Each piece lasts 0.22 s, so at 280 m/s
  some 60 m of it hangs behind the round, orange at its head as the other tracers are, cooling to a dim red-brown, so its tail is faint long before it is gone. It has no
  sheath and no body at its head (`Rockets.place` draws none for a bullet): the streak is the round. It
  fades out within `near_fade` (1.5 m) of the eye.
- A round is drawn leaving its shooter's gun as drawn, which is not where the server fired it (from the
  eye), and closes on its true line by where it ends (`client_core::rounds`): where it struck, once the
  server has said, before that where the server saw its line meet something (`BulletSpawn::reach`), or
  else where its range runs out. A player's shot goes true, along the crosshair's ray, so it flies one
  straight line from the muzzle to what the crosshair was on, and the recoil's climb of the aim moves
  the next.
- A rocket, shell or bomb the server flies is drawn at the picture's moment, a few ticks back, but the
  vehicle one drives is drawn where one's own prediction has it now. So a shot first seen within 20 m
  of that vehicle is drawn as though carried in its frame, from the hull as sampled to the hull as
  drawn, leaving the barrel one sees, and that offset closes over its first 80 m (`client_core::shells`).

- A tank's, a Pak's or a mortar's shell leaves a smoke wake that lasts 3 s, laid in 1.5 m steps.
- An autocannon's and a rotary cannon's rounds leave a thin wisp for 0.9 s, laid in 2.5 m steps.
- Smoke wakes `wander` (they kink and spread as they age, in the vertex shader) and `drift` (the wind
  carries them off, on the CPU, `Ribbons.setWind`).

### The same smoke as a blast's

A gun's bank of smoke and a blast's are drawn as the same stuff.

- **A puff is lit as the book's smoke is** (`PUFF_SHADE` in `engine/src/fx/particles.wgsl.ts`): its side
  toward the sun 1.25 of its colour in the sun's hue, its side away 0.45 in the sky's, its rim with the
  sun behind it in the sun's hue. The noise that makes its edge billowy also turns its facing, and where
  that noise runs low the puff is a crease, down to 0.78 as bright. This is every puff of smoke in the
  game: gun smoke, a blast's dust and haze, exhaust, dust off the ground, a wreck's plume, a smoke screen.
- **A puff takes half the hue the book's smoke does** (`PUFF_HUE`): at the full share a tank's white smoke
  screen stood cream yellow at noon, since white shows a tint that grey hides.
- **A big gun's bank has billows from the book of a ball of fire.** For a gun whose puffs swell 3 m wide or more
  (`BILLOW_PUFF`: the cannon, the mortar, black powder), every third puff of the bank and of the brake's
  jets is a particle playing that book (`shape: 'book'`) with its fire out (`glow: 0`), in the
  blasts' pool, drawn half as wide again (`BILLOW_WIDER`), since the book's ball does not fill its square.
  The puffs stay between them, or the billows stand apart as separate balls. Smaller guns keep puffs
  alone: a billow under 10 m reads a smaller size of the book and shows little more than a puff, and
  rapid fire would fill the blasts' pool.

### Smoke in the air

What the engine's particles do for smoke, per particle in the compute pass or per vertex:

- **`turbulence`** (m/s): two sizes of eddy, each with no divergence, so smoke rolls and folds without
  bunching, drifting with time. Particles without it skip the work.
- **`wind`** (0 to 1) and `ParticleSystem.setWind`: drag is against air moving with the game's wind
  (`sim/wind.ts`), so smoke blown out of a barrel stalls and then leans off downwind. `WIND_SPEED` is
  1.2 m/s.
- **`hold`**: opacity is there within a tenth of a second, stays for the first half of the life and thins
  over the second. This is what makes smoke hang.
- **Lit smoke.** The compute pass reads the frame's point and spot lights through the same grid the scene
  shaders use and stores the light on each alpha puff: a muzzle flash lights its own smoke, a headlamp
  the smoke in its beam, a burning wreck the underside of its plume. That brings the compute stage to
  the eight storage buffers a default device allows.

## Smoke screens

A tank can hide itself. Its gunner presses X (or SMOKE on a touch screen) and the dischargers on the
turret throw a salvo of four canisters in a fan ahead of where the turret points. They land 20 to 30 m
out and each grows into a white cloud 14 m across, standing on the ground, for 30 s. Players cannot see
through it because it is drawn thick; bots cannot because the server checks every line of sight against
the clouds. Rounds still pass through: smoke hides, it does not protect.

### Who has dischargers

| Vehicle | Worked from | Throws along |
|---|---|---|
| Tank (`tank.rs`) | the gunner (seat 1), or the driver alone in it | the turret |
| Strv 122 (`strv122.rs`) | the gunner (seat 1), or the driver alone in it | the turret |
| Strv 103 (`strv.rs`) | the driver, who also fires the gun | the hull |

Each carries `SMOKE_SALVOS` (2) salvos, `SMOKE_COOLDOWN_TICKS` (3 s) apart, all reloaded
`SMOKE_RELOAD_TICKS` (60 s) after the last was thrown. The key is X while seated; on foot X holsters the
gun. `VehicleDef.smoke` (from `Fire::Salvo` in the shared table) says which kinds have dischargers.

### The numbers

In `crates/shared/src/consts.rs`:

| Constant | Value | What |
|---|---|---|
| `SMOKE_CANISTERS` | 4 | canisters a salvo |
| `SMOKE_FAN` | 1.2 rad | the arc they are fanned across |
| `SMOKE_SPEED`, `SMOKE_LIFT` | 16 m/s, 0.45 rad | how they are thrown, on top of the tank's own velocity |
| `SMOKE_TICKS` | 30 s | how long a canister smokes |
| `SMOKE_BLOOM_TICKS` | 3 s | how long its cloud takes to grow to full size |
| `SMOKE_THIN_TICKS` | 5 s | how long it takes to thin away at the end |
| `SMOKE_RADIUS` | 7 m | the cloud's radius at full size |
| `SMOKE_RISE` | 4 m | how high the cloud's middle stands over the canister |

### On the server

- **Firing** is a mount like any other (`smoke_dischargers` in `crates/shared/src/vehicles.rs`):
  `Fire::Salvo` throws `count` projectiles fanned evenly about the mount's heading
  (`mechanics/gunnery.rs`). The turrets' dischargers ride the turret (`Muzzle::Pintle`, `Aim::Fixed`).
  They are `Show::Hidden`: the snapshot does not show them.
- **A canister** is a projectile, `PROJECTILE_SMOKE`, that flies under gravity and stops where it meets
  something (`Sticks`, as a flare does), passing through the vehicle that threw it. It does not burst;
  when its `ttl` runs out it is gone. Canisters do not count against the hand grenades' cap.
- **The cloud** is a ball worked out from the canister's `ttl` alone (`smoke_cloud` in
  `mechanics/bots/senses.rs`): its radius grows as the square root of its age over `SMOKE_BLOOM_TICKS`
  and shrinks to nothing over the last `SMOKE_THIN_TICKS`.
- **Sight**: `smoke_hides(world, eye, at)` is true when the line from a bot's eye to someone passes within
  0.85 of a cloud's radius of its middle (its thin edge is seen through), or either end is inside one. A
  bot on foot (`spot`) and a tank crew (`spot_from_turret`) skip anyone it hides, as they skip someone
  lying in a crop, unless within `CLOSE_IN`. A bot that was watching someone loses them when the smoke
  comes between, and goes to look where they were ([BOTS.md](BOTS.md)).

Nothing new crosses the wire but the projectile kind and the button: a canister at rest sends no update,
so a screen costs no bandwidth while it stands.

### On the client

`SmokeScreens` (`client/src/render/smokescreen.ts`) keeps each canister's cloud stocked with puffs, in a
pool of its own (1536 puffs) so a screen never starves the blasts' smoke:

- In the air a canister trails a thin wisp, and a white ribbon marks its arc (`trails.ts`).
- At rest it adds 4 puffs a second, each living 7 to 10 s, born across 0.6 of the cloud's radius, 0.8 of
  the radius wide and growing to 1.4 of it, at 0.65 opacity, holding it through the first half of their
  life. About 35 stand in a cloud at once. Fewer, more opaque puffs give the same wall for fewer layers.
- The cloud's size and height follow `smokeCloud(age)`, the server's `smoke_cloud`, with the age counted
  from when the canister was first seen. One first seen already at rest counts as grown and is stocked at
  once.
- When the canister goes out its puffs live on and thin away.
- The puffs carry no wind, so the screen the bots respect is the one drawn.
- The pool draws slot by slot (`stableOrder`), so its big, opaque puffs blend in the same order every
  frame and do not shimmer.
- Every puff is thinned to nothing just inside its quad (`square` in `particles.wgsl.ts`), so a 10 m puff's
  noisy edge never shows the billboard's straight side.
- A puff that swallows the screen, as round the eye inside a cloud, is faded out as it nears doing so, and
  one faded out altogether is put on one point outside the view (`particles.wgsl.ts`), so it costs no
  pixels.

## What effects cost

Timed with `gpu-bench.mjs` at 2268 × 1258 on an M-series Mac, in frames of about 3 ms:

| `--parts` | What | Cost |
|---|---|---|
| `blast`, `blastSmoke` | a tank shell's blast 18 m ahead, as fire and as smoke | about 0.25 ms |
| `blastHeavy`, `blastWreck` | a HIMARS rocket's and a vehicle's, 18 m ahead, their fire at its widest | about 0.4 and 0.2 ms |
| `blastRings` | its two rings, the eye inside them | about 0.13 ms |
| `barrage` | twelve tank shells, 12 to 40 m ahead | about 0.7 ms |
| `gunsmoke` | five cannons' volley, one at the camera's own muzzle | about 0.4 ms |
| `firefight` | four tank guns and three rifles firing across the view | about 0.24 ms |
| `smokescreen` | a salvo's screen standing full 25 m ahead | about 0.46 ms |
| `insmoke` | the camera inside a cloud | about 0.2 ms |

Smoke costs by the pixels it starts, not by what each works out, so the books' reads and the puffs'
light are not where the time is; a billow costs for being half as wide again as its puff
([PERFORMANCE.md](PERFORMANCE.md#smoke-costs-by-the-pixels-it-starts)).

## Not done

- **The Quest draws its blasts without the books** (`crates/vkengine/src/effects.rs`). Its particles are
  sorted and worked out in closed form, so a book would fit, but it needs its own bake and measuring on
  the Adreno.
- **A book of standing smoke** for burning wrecks and smoulders: the smoke's book is one cloud that rises
  and thins, not a column fed from below.
- **An eye that moves round a blast** keeps the view it went off to: a drone diving past one sees its top
  turn with the screen.
- **One book of each.** A second ball with another seed would differ in its billows, for another 8 MB.
- **The fireball is a formula.** Simulated, it would need fuel that burns and the far faster swelling of
  its first tenth of a second. The smoke's simulation is a plain one; MacCormack carrying and a multigrid
  pressure would give finer curls from the same grid.
- **Close up the frames are soft**: a tank shell's fireball from 20 m is 128 texels over some 450 pixels,
  and 256 texels would be four times the memory. Where several books overlap as they break up, their
  wisps add up to a wormy texture.
- **A ring the eye is inside costs every pixel of the screen**; testing its quad against the far side of
  its box would spare the sky.
- **Heat haze** at a muzzle or a blast needs a copy of the scene's colour every frame.
- **Smoke at night** is darkened by the ground light when it is born, so a lamp lights it grey whatever
  its colour.
- **Smoke screens:** a crew does not back away behind its own but with its platoon, the HUD does not
  count the salvos left (the mount is hidden from the snapshot), the dischargers are not modelled on the
  turrets, and the screen does not drift with the wind.
