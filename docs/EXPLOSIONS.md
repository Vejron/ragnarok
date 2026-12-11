# Explosions from a book of frames

A blast's fireball and its smoke are a few big billboards that each play a **flipbook**. The
fireball's is 64 pictures of a ball of burning gas that swells, darkens to soot with fire left in its
creases, and breaks up into wisps. The smoke's is 32 pictures of a cloud that rolls over as it
rises, trails a tail under it and breaks up. Other engines ship such a book as a texture made in a fluid simulator. Here the
browser's GPU makes it at start-up, so nothing is downloaded for it: the fireball from a formula, and
the smoke from a small fluid simulation of its own.

Before this, the fireball was 14 to 18 untextured puffs and the smoke column 10 to 15 more, each a
disc with a noisy edge. They read as a cluster of soft balls. The sparks, embers, dust ring, thrown
dirt, chunks and halo of a blast are as they were ([GLOW.md](GLOW.md), [SCORCH.md](SCORCH.md)).
[The rest of a blast](#the-rest-of-a-blast) says what was changed round the books afterwards: the
fire's light, the rings over the ground, fragments that trail smoke and the dust that hangs.

## The book

`Flipbook` (`engine/src/fx/flipbook.ts`, shaders in `flipbook.wgsl.ts`) holds two array textures,
one layer a frame, 128 texels square, with their smaller sizes: the blast's 64 frames and then the
smoke's 32, 96 layers. Layers and not one big sheet, so
neither the smoothing between texels nor the smaller sizes mix one frame into its neighbour.

| Texture | Channel | Holds |
|---|---|---|
| colour, `rgba8unorm` | r | the fire's light that reaches the eye |
| | g | how open the surface is: 0 in a crease, 1 on a swelling |
| | b | the surface's height toward the eye |
| | a | how much it hides |
| motion, `rgba8snorm` | rg | where this texel's stuff is a frame later, in `FLIPBOOK_MOTION` (0.05) of the frame's width |
| | ba | the way the surface faces, across the frame |

**The blast's bake** is two compute passes over eight frames at a time, one batch with each frame the
game draws. The smoke's follows it, a frame with each frame drawn ([below](#the-smokes-book)). The
books are whole 43 frames after the renderer is made, and the first frame does not wait for them. A
frame not yet baked is empty.

1. `march`: each texel marches 56 steps through a volume from the front. The gas is a ball whose
   radius grows as `0.2 + 0.54 (1 - e^(-11 s))` over the book (`s` from 0 to 1), pulled out of round
   by large eddies, its skin pushed in and out by four sizes of billows of gradient noise. The
   noise lives in the stuff's own coordinates, so the billows swell with the ball. Heat is highest
   at the heart and in the creases and dies quickly; hot gas is thin and bright, cold gas is soot
   that hides. From 0.4 on, the noise eats the ball from its thin places.

   The stuff is also **carried by a flow**, followed back from each point in six steps to where it
   began:
   - **The roll.** The ball turns over as a rising ball of hot gas does (Hill's vortex): up through
     its middle, out over its top and down its sides, with the air outside sliding down past it.
     It goes 0.6 of a turn's worth by the end, most of it in the first third. What was the heart
     is carried up through the top, so that is where the fire burns.
   - **The eddies.** Four waves of air sliding across their own direction, two large and two small.
     Such a flow squeezes nothing, so what it carries curls and draws out and never bunches.
   - **The billows are carried too**, and curl round each other. Carried all the way from the
     flash they are drawn out to threads finer than a texel, so there are two sets of them, each
     laid down afresh 2.5 times through the book and faded in and out round that, one at its
     fullest while the other is renewed.
   - **The ball's outline is not carried.** Rolled, its skin is drawn down under it into streaks
     that the book's 128 texels show as hair.
2. `finish`: the height of the surface becomes the way it faces (its slope) and how deep in a crease
   it lies (its height against the heights round it), and everything is written at 8 bits.

**The motion costs nothing extra to know.** The stuff at a point moves outward at
`place × growth / radius`, and with the roll and the eddies at their speeds there, so the march
averages that over what it sees.

A new renderer (a lost device, or a change of multisampling) bakes its own books.

## The smoke's book

The smoke was first the same formula with other numbers: a head with a tail under it, rolled and
stirred. Nothing in a formula pushes anything, so its billows did not fold into each other or pinch
off, and the roll drew its skin out into streaks like feathers. It is now **a fluid simulation**
(`SmokeBake`, `engine/src/fx/smokebake.ts`, shaders in `smokebake.wgsl.ts`): a box of air, the
frame's own volume, with a ball of hot smoke let go in it.

- **The start** is a ball of smoke 0.5 of the volume's units in radius with billows on it and a
  thinner, cooler tail under it, in air that is already stirring. Each billow has its own heat, so
  they climb at their own speeds and the ball is torn into lumps.
- **A step** (six between two frames, 204 in all):
  1. `spin`: the curl of the flow at each cell.
  2. `carry`: each cell of the flow takes the flow of the air that is carried to it
     (semi-Lagrangian). Heat lifts it by 0.035 cells a step for each unit, the smoke's weight sinks
     it a little, and the eddies that carrying has smoothed away are spun up again (vorticity
     confinement, 0.3).
  3. `drift`: the smoke and heat are carried the same way. The heat keeps 0.993 of itself a step.
     The smoke keeps 0.9985, and from 0.55 of the way through the book loses a fixed amount
     besides, which takes the thin places first and leaves wisps.
  4. `spread`, `solve` × 19, `push`: what the flow would squeeze the air by, the pressure that
     undoes it (Jacobi, begun from the last step's), and the flow pushed by that pressure. Outside
     the box the pressure is nothing, so air passes its walls.
- **Two grids.** The flow is 64 cells across. The smoke and heat are 128, as many as a frame has
  texels: carrying smooths what is carried by a cell or so over the book, and at 64 the smoke was
  a soft blob. Carried finely by a coarse flow it keeps its edges and threads.
- **The box climbs with the cloud.** A pass sums the smoke's weight and where it lies into a small
  buffer (atomics, read on the GPU and never by the page), and the box moves at the speed that
  brings the cloud 0.6 of the way back to its place each frame. So the head stays in the frame and
  the tail is drawn out downward through it.
- **A frame** is the box marched through from the front in 96 steps, written as the blast's march
  writes, and finished by the same `finish`. Its motion is the simulation's own flow, less the
  box's climb, averaged over what is seen: nothing has to be found from the pictures.

What comes of it is a ball that turns over into a cap with a stem, the stem splitting into legs,
curls peeling off its sides, and wisps at the end.

**How fast it rises is held down by the frames' motion.** At a lift of 0.05 the cloud looked
richest, but its tail moved 9 % of the frame's width between two frames, and a frame's motion is
stored only to 5 % (`FLIPBOOK_MOTION`), so the frames could not flow into each other there. At
0.022 it stayed a ball. 0.035 is between.

## Playing it

A particle with `shape: 'flipbook'` plays the blast's book once over its life
(`engine/src/fx/particles.wgsl.ts`), and one with `shape: 'smokebook'` the smoke's, which comes out
of the fire over the first sixth of its life.
Its `glow` is how bright the fire burns, and `color` to `colorEnd` the colour of its smoke. Odd
slots of the pool play it mirrored, and each particle leans by up to a third of a radian (the book
has a top, where its fire rolls over, so it is not turned further). Each also
differs by its slot in four ways, so five of them side by side are not five copies:

| What | How much |
|---|---|
| Pace | The book is played at `t^0.75` to `t^1.35` of the particle's life, so one burns out early and hangs as smoke and another is slow to swell |
| Swirl | The frame's picture is pushed along the air's swirls (below), each particle by its own piece of them |
| Thickness | Up to a fifth of the book's cover is taken off, so some are torn into wisps sooner |
| Heat | The fire burns at 0.8 to 1.1 of the book's |

- **The air's swirls.** `swirlTexels` makes a picture 64 texels square that repeats without a seam
  and holds two flows, each the curl of a field of smooth hills, so it turns round them and squeezes
  nothing. A particle reads it once a pixel, at its own place in it and 0.36 to 0.56 of it across the
  frame, and pushes the frame's picture along a flow that turns from the one to the other at about
  1.1 radians a second. The push is 1.75 % of the frame's width at the particle's birth and 3.5 % at
  its end, and nothing at the frame's edge. So no two particles have the same outline, and the
  smoke goes on curling when the book's own frames have slowed. Turning between two flows changes
  the swirls where they stand; one flow scrolled would slide across the picture.
- **A small blast is coarser.** A billow is so many metres across whatever the blast, so a small
  blast has few of them. A particle under `BOOK_DETAIL` (10 m) across is read from a smaller size of
  the book, half the texels for half the metres, up to three sizes down. A 20 mm round's fireball,
  2 to 5 m across, is then a plain puff of fire and smoke; a tank shell's begins a little smooth
  and has all its detail once it has swelled; a mortar bomb's has it from the start.
- **Frames flow into each other.** Between frame `i` and `i + 1`, a share `f` of the way, the
  earlier frame is read at `uv - motion_i × f` and the later at `uv + motion_(i+1) × (1 - f)`, and
  the two are mixed by `f`. Both then show the stuff where it is at that moment, so a blast played
  slowly swells smoothly where a plain cross-fade shows two ghosts. Four reads of the book a pixel, and one of the swirls.
- **The size of the book that is read** is worked out per particle in the vertex shader, from how
  many pixels it covers. The reads are then `textureSampleLevel`, which may stand inside the branch
  that only flipbook particles take, so no other particle pays for them.
- **Light.** The smoke is lit by the sun and by the lamps and flashes that reach it, on the book's
  own facing and not a ball's, and darker in its creases. Its side toward the sun is 1.35 of its
  colour and takes the sun's hue, its side away 0.42 and the sky's (`SMOKE_SHADE`, `hue`: three
  fifths of the way from white to the light's colour, since how bright the day is, is in the
  particle's colour already). Where it is half thick, with the sun behind it, it is up to half as
  bright again: the light comes through its edges. A puff is lit the same way, by its own
  numbers ([GUNSMOKE.md](GUNSMOKE.md#the-same-smoke-as-a-blasts)). The fire
  is added on top and is not dimmed by night.
- **The fire has a body.** The bake makes hot gas hide 0.45 as much as soot, and the fire's light
  is added over what the smoke hides. Alone that made the fireball a film of orange with the trees
  showing through it, which washed out by day. So heat hides too: from a heat of 0.06 to 0.55
  (`FIRE_BODY`) the fire covers what is behind it, with the smoke's own dark colour under its
  light. No more texture reads.
- **Blending.** The alpha class of particles is now blended with its colour already multiplied by
  its opacity (`one, one-minus-src-alpha`). For every other particle that is the same picture as
  before. For the book it lets the fire be added over what the smoke hides, in one draw.
- **Depth fading** was there already (`sceneDepth` read in the effects pass, a fade over half the
  particle's size). A flipbook particle fades over 0.15 of its size instead, from where its own
  surface stands (the height channel) and not from the flat billboard, so a fireball meets a wall
  or the ground along its own shape.

## In the game

`explosion()` (`client/src/render/explosion.ts`) spawns into a pool of its own, `Game.blast`: 512
slots, alpha, half the screen's size as smoke is, and drawn in a fixed order
(`ParticleSystem.stableOrder`). Particles are not sorted, and the order the GPU lists them in
changes each frame: flat puffs hide that, two detailed pictures overlapping would flicker.

| Layer | Count × the profile's weight | Life, s | Size at its end |
|---|---|---|---|
| Fireball | 4 × `fire`, the first at the heart and half as big again | 1.7 to 2.4 | 1.2 to 2.25 radii |
| Smoke | 3 × `smoke`, from the smoke's book | 3.2 to 4.8 | 1.5 to 2.1 radii |

A tank shell is 5 fireballs and 5 smokes where it was 18 and 15 puffs.

## The rest of a blast

What stands round the books, as it was changed after them (`client/src/render/explosion.ts`,
`events.ts`, `effects.ts`).

- **The fire lights its smoke.** The flash of a blast lasts 0.6 s and its fire about 1.5 s, so the
  smoke and the ground went dark while fire still showed. A second light, redder and a third as
  strong, burns for 1.6 s from 0.4 radii up inside the fire and reaches 4 radii.
- **The rings lie on the ground.** A blast sends two rings out over the ground, a pale one racing
  to 6 radii and a slower one of dust (`Effects.shockwave`). A ring was a flat sheet at the
  blast's height: it hung in the air over lower ground and was cut off where the ground rose.
  `FlashEffects` (`engine/src/fx/analytic.ts`) now lays a ring on whatever the view shows there.
  The ring's quad is the part of the screen its box covers, and each pixel finds the surface
  behind it from the scene's depth, then how far out from the ring's centre that surface is and
  how far above or below it. Within 1 m and a tenth of its radius of the centre's height
  (`RING_REACH`) it is painted, fading over the outer half of that: up a slope, into a ditch,
  round the foot of a tree and over a soldier's boots, and not over the treetops. A ring that the
  eye stands inside is worked out for every pixel of the screen.
- **The rings are dimmed by night**, as particles are, by the light on the ground when they are
  born (`Effects.light`), to no less than 0.08 of their colour by day. They were as pale at
  midnight as at noon.
- **Fragments trail smoke.** A blast throws a few small dark fragments besides its chunks (four
  for a tank shell, one for a cannon's round), at 8 to 15 m/s outward where a chunk has 2 to 7,
  so they fly clear of the fire and the smoke. Each leaves a puff of smoke every frame for the first second of its arc
  (`Debris.throw`'s `trail`), which run together into a thread. The chunks leave none: they never
  leave the cloud, and their threads could not be seen. With over 800 particles of smoke alive
  already there are no fragments.
- **A haze of dust stays.** One or two wide, faint puffs of the ground's dust, paled toward
  `DUST`, hang low over the place for 5 to 8 s and drift off on the wind. Not after a rapid-fire
  gun's rounds, nor on water.
- **A chunk makes no material.** There is one a colour, shared.
- **A big gun's smoke is from the book too.** A third of a cannon's bank of smoke is the blast's
  book played with no fire in it, and every puff is lit in the sun's and the sky's hues as the
  book's smoke is, so a gun's smoke and its shell's blast are the same stuff
  ([GUNSMOKE.md](GUNSMOKE.md#the-same-smoke-as-a-blasts)).

## What it costs

Measured with `node client/scripts/gpu-bench.mjs --views forest --parts blast,blastSmoke`: a tank
shell's blast 18 m ahead, 7 m in radius, in a 2268 × 1258 frame of 2.85 ms, the old and the new
code timed in turn, twice each.

| | Old | New |
|---|---|---|
| The blast as fire, 0.15 s on | 0.19, 0.20 ms | 0.18, 0.18 ms |
| The blast as smoke, 1.5 s on | 0.17, 0.17 ms | 0.19, 0.18 ms |
| A frame with no blast | 2.85, 2.89 ms | 2.84, 2.86 ms |
| First frame of a cold start (`load-bench.mjs`, median of 5) | 909 ms | 894 ms |

So it costs what it did: fewer, bigger billboards with four texture reads against many small ones
with noise worked out in the shader. The book is 11 MB of GPU memory (two textures of
128 × 128 × 64 texels of 4 bytes, and a third again for the smaller sizes); that figure is worked
out, not measured. Nothing is kept on the page, and the download grew by 10 kB of script.

**The smoke's book, the swirls and the coarser small blasts** were measured the same way, with a
barrage beside them (twelve tank shells in pairs every quarter of a second, 12 to 40 m ahead), in a
frame of 3.0 ms, twice each in turn:

| | Before | After |
|---|---|---|
| The blast as fire, 0.15 s on | 0.08, 0.10 ms | 0.12, 0.09 ms |
| The blast as smoke, 1.5 s on | 0.09, 0.09 ms | 0.07, 0.09 ms |
| The barrage | 0.58, 0.57 ms | 0.56, 0.56 ms |

The one more read a pixel does not show. The books are now 17 MB (96 layers where there were 64),
and the swirls 16 kB. The first frame of a cold start came at 902 ms before (893 to 951 over five
runs) and 928 ms after (899 to 943): within each other's spread, with the renderer's own stage at
40 and 41 ms.

**The simulated smoke** changes nothing in how a frame is drawn, so only its bake was measured.
In the game's page with the loop stopped and a new book put in, each frame run to the GPU's finish
(1600 × 757, three times):

| Frame | Each takes |
|---|---|
| With no bake | 2.8 to 3.4 ms |
| A batch of eight of the blast's frames (8 of them) | 9.3 to 12.0 ms |
| The smoke's first, which makes its cloud and first uses its pipelines | 13.8 to 17.9 ms |
| A frame of the smoke's book (33 of them) | 5.5 to 6.7 ms |

So a frame of the smoke's costs 3 ms where a batch of the formula's cost 7 to 8, but there are 34
of them where there were 4: the books are whole 43 frames after the renderer is made and not 13,
and until then a blast's smoke shows nothing. While it runs the simulation holds 44 MB on the GPU
(five textures of 64³ and two of 128³, 8 bytes a cell), freed when the books are whole; worked out,
not measured. The first frame of a cold start came at 905 and 897 ms with the formula and 897 and
897 ms with the simulation (medians of 5, in turn), the renderer's own stage at 41 and 41 ms
against 43 and 45: ten more compute pipelines.

**The rest of a blast** (above), old and new in turn, the old three times and the new four, in a
frame of 2.9 ms (3.3 to 3.4 ms for the first run of each, whose numbers are all higher). The blast's two parts now step its fragments as the game does, so the smoke they trail is in
them, and `blastRings` is the two rings alone 0.4 s on, when the eye is inside both:

| `--parts` | Before | After |
|---|---|---|
| `blast`, the fire 0.15 s on | 0.26, 0.18, 0.18 ms | 0.29, 0.22, 0.20, 0.21 ms |
| `blastSmoke`, the smoke 1.5 s on | 0.27, 0.20, 0.21 ms | 0.32, 0.34, 0.24, 0.25 ms |
| `blastRings` | 0.16, 0.09, 0.12 ms | 0.26, 0.18, 0.18, 0.19 ms |

So the fire's body, the smoke's coloured light and the fragments' threads cost about 0.03 ms, the
haze about as much again, and rings that lie on the ground about 0.07 ms more than flat ones, for
the half second that the eye is inside them. The first two "after" runs had three puffs of haze
for a tank shell, which was then cut to two; the last two runs are as the code is.

## Looking at it

`cd engine && npm run dev`, then `flipbook/` (`engine/examples/flipbook/main.ts`):

- `?sheet=colour` lays out the blast's 64 frames as they are drawn, `?sheet=motion` their motion,
  `?sheet=facing` the way they face, `?sheet=parts` the four channels of the colour. With
  `&book=smoke` the sheet is of the smoke's 32.
- Without `sheet` it plays blasts over a field beside a wall. `?life=8` plays them slowly, `?night`
  puts the sun out, `?at=0.3` stops one blast that far through its life, and `?radius=2.3` plays a
  20 mm round's.

**A sweep for what could be saved** found that a pixel of smoke costs what it costs to start, and
next to nothing for what it then works out, so the books' five reads and the puffs' light are not
where the time is. The smoke's pass now has a depth to be tested against and is laid over the
image only where the smoke is ([GPU-PERFORMANCE.md](GPU-PERFORMANCE.md#smoke) has the tables): a
barrage went from 0.78 to 0.69 ms and a blast wholly behind something from 0.19 to 0.15 ms, while
one blast in the open is as it was, 0.20 ms as fire and 0.24 ms as smoke. Those are measured with
the bench cleaning up after each part, which the tables above were not; the two rings are 0.13 ms
so measured. Spawning a blast takes the main thread 0.1 to 0.3 ms, once (2.2 ms for a page's first).

## Not done

- **The Quest** draws its blast as before (`crates/vkengine/src/effects.rs`). Its particles are
  sorted and worked out in closed form, so the book would fit, but it needs its own bake and its
  own measuring on the Adreno.
- **A book of standing smoke**, for burning wrecks and smoulders: the smoke's book is one cloud
  that rises and thins, which suits a blast's smoke and not a column that is fed from below.
- **One book of each.** Every blast plays the same frames, leaning, mirrored, swirled and paced
  differently (above). A second fireball with another seed would differ in its billows too, for
  another 11 MB.
- **The fireball is still a formula.** Simulated, it would need its fire as well: fuel that burns,
  and the swelling of the first tenth of a second, which is far faster than the rest.
- **The smoke's simulation is a plain one.** Carrying that does not smooth (MacCormack) and a
  pressure solved further (multigrid) would give finer curls from the same grid.
- **Close up the frames are soft.** A tank shell's fireball seen from 20 m is 128 texels drawn
  over some 450 pixels. Frames of 256 texels would be four times the memory.
- **The late smoke is busy.** Where several books overlap as they break up, their wisps add up to
  a wormy texture; fewer smokes or a smoother erosion would calm it.
- **The books' quads are not trimmed** to where their pictures are. The fireball fills its square
  from a sixth of the way through its book, and before that the billboard is small; the smoke's
  cloud reaches three quarters of its square's width and all of its height. What trimming would
  save is under what the bench can tell apart.
- **A ring the eye is inside costs every pixel of the screen**, twice for a blast's two. Testing
  its quad against the far side of its box would spare the sky and whatever stands beyond it.
- Heat haze and the ripple of a blast in the air still need a copy of the scene's colour.
