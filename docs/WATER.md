# Water

Lakes, the sea, rivers and streams: how their shores meet the land, how a river runs, how open water
heaves, and how all of it is drawn and ridden. Where the outlines come from and the bowl a lake's bed is
cut to are in [WORLD.md](WORLD.md#water); swimming is in [SOLDIER.md](SOLDIER.md), boats in
[VEHICLES.md](VEHICLES.md).

The water's surface and current must be the same function of place and server tick on the server, in the
client's prediction and in the shader, so nothing about the water is simulated while the game runs. The
importer bakes everything river-shaped into the tiles, and the waves are a fixed function of place and tick.

| `Tile` field (`crates/shared/src/world.rs`) | What it holds |
|---|---|
| `water` | The surface height at every ground sample (`NO_WATER` where none) |
| `reach` | How wide the open water is at each sample, which sets how big a swell rises on it |
| `flow` | A river's current, two signed bytes a sample in `FLOW_STEP` (0.05 m/s) |
| `foam` | How much of a river's surface is under foam, a byte a sample |
| `stir` | How the current wells up or gathers (boil) and spins, two signed bytes in `STIR_STEP` (0.005 1/s) |
| `lane` | The current's stream function, an `i16` in 1024ths of `LANE_FLUX` (10 m³/s), wrapping |
| `streams` | Streams and canals drawn as lines |

The sim reads `water`, `reach` and `flow`; only the water shader reads `foam`, `stir` and `lane`. Each is
empty in a tile that has none.

## Shores

Water is laid on a grid of ground samples (1 m in the editor's worlds, 4 m by default). Drawn naively the
grid shows as a staircase shoreline, a stream lying in the bottom of its ditch, and laser trees standing in
the water.

### Natural outlines

`crates/osm-import/src/shoreline.rs` makes every lake, river polygon and coastline look like a shore before
the water is laid out: a point every metre (`SPACING`), corners rounded up to 4 m along each side three times
over (`ROUND`), and bent by a smooth noise of four octaves from 64 m across down to 3.5 m (`WANDER`), so a
point moves 5 m at most.

Water bodies share edges (a lake and its river, the pieces of a riverbank, an island and its lake), so the
noise moves a point by where it is, the same for every outline through it. A corner is rounded only where
every outline through it runs on to the same neighbours, and a side is split at the same places from either
end, so a shared edge comes out the same from both polygons with no sliver or seam. A coastline's ends stay
put. The noise is a hash of the place, so every import gives the same shore. Woods, heath and rock are bent
by the same noise ([GROUND-COVER.md](GROUND-COVER.md#natural-edges)).

### A shoreline on the outline

The client draws the water's edge where the depth, interpolated between samples, crosses zero, so the
importer (`crates/osm-import/src/water.rs`) makes that depth follow the outline:

- **Distances are to the outline itself** (`shore_distance`), for wet samples within two cells of it and dry
  ones out to `bank_band`. A wet sample measures only to an edge with dry ground beyond it, so where a lake's
  polygon meets a river's there is open water.
- **The bed shelves in at `SHORE_SLOPE`** (0.8 m a metre) from the waterline until it meets the bowl.
- **The bank carries the slope on out of the water** (`bank_height`): a dry sample too low is raised by up to
  `BANK_RAISE` (0.2 m); one too high is cut at `SHORE_SLOPE` over a spacing, then at `BANK_STEEP` (1.5 m a
  metre) out to `BANK_CUT_CELLS` spacings, easing back over `BANK_FADE` (3 m). A bank too low to rise out of
  the water takes a surface up to 50 cm under its ground instead.

So the ground crosses the water's level on the outline, and both the line where the water fades and the
line where the ground hides it follow it.

### The edge as drawn

- **The water splits its cells as the terrain does** (alternating diagonals, `splitsAlongMainDiagonal` in
  `client/src/render/terrainmesh.ts`); with one diagonal the two edges crossed in a zig-zag half a cell wide.
- **The shader fades the water over its last 6 cm of depth** (`SHORE_FADE` in `client/src/render/water.ts`).
- **The shoreline wanders and laps.** The interpolated zero line is straight for a cell at a time, so the
  shader moves it in by up to `SHORE_WANDER` (6 cm of depth) by a noise a few metres across, and by up to
  `SHORE_LAP` (4 cm) more every `SHORE_LAP_PERIOD` (9 s), out of step along the shore. The shore foam follows.
- **The wet band on the ground** comes from the stones texture's blue channel, the ground's height over the
  water near it from −1 to 3 m (`SHORE_ABOVE`), interpolated between samples; rock darkens in it
  ([GROUND-COVER.md](GROUND-COVER.md#rock-near-the-eye)).

### No trees in the water

Every tree and shrub, whatever its source, is dropped where the water's depth at its trunk is above zero
(`Placed::depth_at`, interpolated as the client draws the shoreline) or within 0.5 m of a stream's water
(`crates/osm-import/src/assemble.rs`); the laser finds crowns leaning out over a pond. Rocks may lie in water.

## Streams

Streams and canals drawn as lines stay ribbons in a channel. The importer cuts a stream's bed half a metre
under its banks (`STREAM_DEPTH` in `crates/osm-import/src/condition.rs`), takes it under roads and railways as
through a culvert, and ends it on a pond's drawn waterline (`Placed::out_of_water`)
([WORLD.md](WORLD.md#water)). The ribbon (`stream_mesh` in `crates/worldmesh/src/water.rs`) is level across at
`STREAM_FILL` (0.35 m) over the bed and 0.6 m wider than it each side, so the banks rise through it and the
ground draws its edge; its depth goes negative past the banks and the shader fades it there. It runs
`STREAM_TIP` (1 m) past each end, tapering, so it reaches into the pond it feeds.

A stream is the world's river colour, taking out light as 1.5 m of a river does (`STREAM_LOOKS_DEEP`), dark
down the middle and clear at the banks. It mirrors its banks more than the sky, its shore foam is a fine line
(`STREAM_FOAM_DEPTH`, 8 cm), and its glints are a third of a lake's.

## Rivers drawn as lines

OpenStreetMap draws a big river as a polygon and a small one as a centre line (`waterway=river`), here and
there with a pool painted over it. A river line is laid out as a real river with banks, a falling surface, a
solved current, rapids and foam. Tvärån (4.4 km, falling 11 m into Umeälven) is the
example.

Such a river is about 10 m across, to 16 m in slack reaches and 4 m where the valley pinches, beside a house
or road, or under a short bridge. Its pools are widenings of it, with one surface and current. It meets the
big river without a step, and the big river backs up into its mouth. Its banks are cut at under 45°, so they
can be climbed, and its rapids can be waded (Tvärån's chute is 0.6 m deep where it falls).

### The channels

`channel::lay` (`crates/osm-import/src/channel.rs`) runs once roads and buildings are read.

- **Courses.** The ways are joined end to start; where rivers meet, the pair making the longest course runs on.
- **Trunks and pools.** The sea and any water at least `TRUNK_WIDTH` (30 m) wide on average is a trunk, left
  as it is. Narrower water a line runs through is a pool of that river.
- **Channels.** Each stretch of a course outside the trunks is a channel, running 12 m into the trunk at each
  end. A line crossing under 100 m of a trunk's island is the trunk's own centre line and gets none.
- **Width.** From the valley's floor, the fall and a slow wander, clamped to 4 to 16 m and to the room between
  houses, roads and tracks, changing by at most 0.3 m a metre, then shifted to average 10 m.
- **Outline.** The zero line of the distance from the centre line less the half width, traced on a 1 m
  raster (offsetting the line would fold in a tight bend), each bank wandering up to 0.8 m. It is made after
  the shores are smoothed, whose wander would pinch it shut.
- **Profile.** The lowest ground across the water through a 24 m median (cutting through an embankment),
  held under the lower bank and never rising downstream.

Each channel becomes a body of water under the mapped ones.

### Their levels

`channel_levels` sets each channel's surface, longest first: its profile held to the water at its ends,
measured along its own line (as connected water, it would share one profile and discharge with the river it
joins). `arm_levels` gives a pool's arm that reaches more than 24 m from the line its own fall, so a mill race
is not cut level into the hillside. The bed, current and foam are then made as any river's; a channel under
60 m drifts at 0.4 m/s unsolved. Its current lifts its surface by at most `CHANNEL_LIFT_MAX` (6 cm), and its
bank is cut at `CHANNEL_BANK` (0.95 m a metre) so a swimmer can climb out.

### Crossings

A deck over a channel (`Placed::channel`) needs only 1.3 m from surface to roadway (`CHANNEL_CLEARANCE` in
`crates/osm-import/src/bridge.rs`), not the clearance that lifts a deck over a big river, lake or sea to sail
under. It is an open span with no pier in the water, and one whose end is in the channel or its cut bank is
carried on to the bank (`out_of_channels`). A road crossing a channel with no bridge in OSM gets a flush deck
(`river_crossings`).

## A river's level and direction

`river_levels` (`crates/osm-import/src/water.rs`) fits each river stretch a surface that only falls one way
along its course; polygons that touch are one stretch. It hands on a `Stretch`: the samples, how far along the
course each is, the slope and the direction downstream.

- **Downstream.** The river's centre lines (drawn downstream) vote on which way the course runs
  (`downstream`); where none crosses it, the better-fitting profile decides. The vote picks the profile, so
  the water never runs uphill.
- **Direction** is the gradient of a fast-marched (eikonal) distance (`march`); the chamfer distance used for
  the levels leans towards the grid's eight directions.
- **Slope** is measured over 60 m up and down the course, never under `FLOW_MIN_SLOPE` (15 cm a km). A stretch
  with no centre line and under 0.3 m of fall stays still.

## The bed

### Cut to carry the discharge

Every river carries one discharge from end to end, set by `Stretch::carries` as what runs at `USUAL_SPEED`
(0.4 m/s) through its usual cross-section: about 390 m³/s for both Vindelälven and Umeälven. `Stretch::shallows`
cuts the bed to carry it. By Manning's law a cross-section `W` wide falling at `S` passes `Q` at the mean depth

    h = (Q · n / (W · √S))^(3/5)

with `n` = 0.05 (`MANNING_N`). Each cross-section keeps the share `h / its bowl's mean depth` of the bowl, never
more: a pool keeps its bowl and a rapid is cut shallow. The width is the whole cross-section's, and every
channel keeps the same share; by each channel's own width, a side channel round an island was cut deep and the
river jetted through it. Vindelälven through Vindelforsarna is about 1.2 m deep and runs at 3 to 4.5 m/s; its
pools are 3 to 6 m deep and drift at about 0.4 m/s.

### Rough in the rapids

`Stretch::relief` roughens the bed more the steeper the river falls (`RAPID_SLOPES`, 0.5 to 4 m a km):

- **Bars and pools.** The depth is multiplied by a noise of the place, 1/2.2 to 2.2 times in a rapid
  (`RAPID_SWING`), at most 1.15 in a pool, with features 40 and 10 m wide (`BAR_WIDTHS`) drawn out along the
  course.
- **Boulders.** Where the river falls over 3 m a km (`BOULDER_SLOPES`), up to one in each 10 m square: 2.4 to
  5.2 m across, its top 0.15 to 0.4 m under the surface, never breaking it (a dry sample would change the
  outline).
- Each 20 m of the course is scaled until it lets as much water through as the smooth bed (`depth^(5/3)`
  summed across).

The relief is made up: hashed from the place, so the same every import, and put where the slope says a rapid
is, not where the real bars are.

### The chute

`Stretch::chute` finds the cheapest way down the water, where a step costs far more the shallower it is, so it
keeps to deep water. The lane 4 m either side (`CHUTE_HALF`) has no boulders and keeps at least a quarter of its
bowl (`RAPID_SHARE`) and 1.2 m where the bowl allows (`RAPID_DEPTH`). So every hull passes a big river down its
chute: Vindelälven's is nowhere shallower than 1.2 m and Umeälven's 1.7 m, against the AMV's 1.2 m draft.
Outside it a boat can ground on a bar or a boulder.

### Deepened to carry it

A rough bed passes less water than the smooth one (Vindelälven's three quarters). Speeding the current up would
put much of a rapid at the limit, so `Stretch::current` deepens the bed instead: `a` times deeper runs
`a^(2/3)` times faster, so `a^(5/3)` makes up the shortfall, never more than `DEEPENED` (1.4) and never deeper
than the bowl. A pool keeps its depth and has its current scaled.

## The current

`riverflow::solve` (`crates/osm-import/src/riverflow.rs`) solves each river's current at import. The surface is
fixed, so the water is one layer under a rigid lid, and what is left of Navier-Stokes is the depth-averaged
velocity `u`:

- the same volume through every cross-section, `∇·(h·u) = 0`;
- the surface's fall pushing the water downstream, `g·S`;
- the bed holding it back, `g·n²·|u|·u / h^(4/3)`;
- the water carrying its own momentum, so it shoots past a point and leaves slack water behind;
- an eddy viscosity (0.3 m²/s) spreading momentum sideways and stilling the water at the banks.

It marches these in pseudo-time until nothing changes by more than 2.5 mm/s a step. Each step carries the
velocity along itself (semi-Lagrangian), applies the push and the bed's hold (implicitly, so shallow water
cannot overshoot), spreads momentum, and takes out whatever piles water up by a pressure solve,
`∇·(h∇p) = ∇·(h·u)`: conjugate gradients preconditioned by a multigrid cycle, which brought Vindelälven's
solve from minutes to about 5 s. The grid is staggered and holds only wet cells at least 2 m wide (a 1 m world
is solved on every second sample). Each stretch is solved on its own thread, nothing within is parallel or
random, so the bytes are the same every run; a solve that never settles is taken after 400 steps.

The current is then scaled to carry exactly the discharge (by deepening rapids, above, and scaling the rest;
a current scaled by a factor solves a fall scaled by its square), and none is written faster than 5 m/s
(`FLOW_MAX`).

What comes out: fast where the river is narrow or shallow, slow where it is wide and deep; fastest
mid-channel and slow along the banks in a band a few metres wide, so a swimmer can make for the shore; parting
round islands, nearly still behind them and behind points, in places creeping back upstream; in a rapid, fast
in the deep runs and slack behind a boulder.

**Never quite still.** A sample of a flowing stretch whose current rounds to nothing is written as one
`FLOW_STEP` down the course. That tells the shader the water is a river's, and what floats there creeps on.

The importer logs each river of 500 m or more: its fall, discharge, top speed, area of fast water and of foam,
how shallow its steepest rapid is, how much its bed was deepened, its chute's shallowest point, and the
largest step in its bed's mean depth.

## Foam

`riverflow::marks` works out how much of the surface is under foam, marched to a steady state on the solver's
cells:

- **Made where the water breaks**, covering it in about 4 s (`FOAM_RISE`): water fast enough to run white
  (`WHITE_WATER_SPEEDS` in `crates/shared/src/consts.rs`, 1.5 to 3.2 m/s) breaking by its Froude number
  `speed / √(g · depth)`, from 0.6 to 1.1 (`FOAM_FROUDES`), so a sheet over a bar is white and a deep run at
  the same speed a dark tongue; fast water braked by 0.2 to 1 m/s each second (`FOAM_SLOWING`), below a
  boulder and where a run meets a pool; and a little where fast water spins faster than `FOAM_SPINS`, up to
  `FOAM_SPUN` of white water's, along eddy lines.
- **Carried** along the current by MacCormack's scheme, which keeps its streaks and edges, and mixed sideways
  at `FOAM_MIXING` (a quarter) of the eddy viscosity.
- **Gathered or thinned** by the surface's divergence, `exp(−FOAM_GATHER · divergence · dt)` a step, with
  `FOAM_GATHER` 0.6 (at 1 every bit of foam piles into the deepest pool): it gathers below a boulder and in
  lines down the seams and thins where the water wells up.
- **Thinned with age**, to a third in 45 s (`FOAM_LIFE`).

The result is a trail leaving each rapid along the main current and fading over a few hundred metres.

## How the current stirs the surface

`riverflow::marks` also works out, on the solver's cells:

- **Divergence and curl**, smoothed twice (`STIR_SMOOTHINGS`). With the same water through every
  cross-section the divergence is `−u·∇h / h`, the bed's own mark on the surface.
- **Boils.** Where the surface converges the water dives; what dives is carried as a tracer that comes back
  up over `RISE_REACH` (15 m), and the boil is what comes back up less what dives (`Tile::stir`'s first value;
  the second is the spin).
- **Lanes.** The stream function `ψ` (`h·u = ∂ψ/∂z`, `h·v = −∂ψ/∂x`), summed outwards from one cell and settled
  over `LANE_SWEEPS`, so it agrees round an island. A line of equal `ψ` is a streamline.

## A river's surface

`Stretch::shape` shapes the surface the sim reads and the client draws:

- **No lake swell.** `Surface::new` gives a river sample a reach of `RIVER_REACH` (a quarter) of its width, at
  most `RIVER_REACH_MAX` (30 m), leaving a chop of a few centimetres.
- **The lift.** A surface standing `p · dx / (g · dt)` higher does what the solve's projection did, so that is
  how far the water stands above the even surface (`Current::lift`): piled against a boulder or an island,
  dipping in the fast tongue beside it, leaning on the outside of a bend, by centimetres to decimetres, enough
  to tilt a hull. Each 20 m cross-section's mean lift is taken out, so the fall along the course stays the
  fitted profile's; the rest is clamped softly to ±0.4 m (`SURFACE_LIFT_MAX`) and fades out over 60 m at a
  stretch's ends. The bed stays: water under 1.2 m is not lowered, so the chute still floats a boat, and the
  current is scaled by the old depth over the new.
- **Standing waves.** Where the water runs faster than `CHURN_SPEEDS` (1.2 to 2.6 m/s) and its Froude number
  passes `TRAIN_FROUDES` (0.5 to 0.9), crests up to `TRAIN_HEIGHT` (25 cm, at most 0.35 of the depth) lie
  across the river and stay put. A wave stands on water running as fast as it travels, so its length is
  `2π · speed² / g`, blended from the two nearest of `TRAIN_LENGTHS` (4.0, 5.2, 6.8 m); its phase is the
  distance along the course, so crests never tear at a bend. Troughs sit at the even surface, taking no water
  off the bed. Heights vary 0.2 to 2.2 times by a squared noise (`TRAIN_UNEVEN`) and crests wander up to 1.6 m
  (`TRAIN_WANDER`). They need a 1 m ground cell.

Each world sets its river colour: `Manifest::river_tint` is `consts::RIVER_TINT` (a brown-green) unless
`area.json` sets `"river_tint"`, and `Manifest::tint_all` (`"tint_all_water"`) stains lakes and the sea too.
The editor's world panel sets both.

## Rivers in play

- **Swimmers drift downstream.** `Physics::swim` adds the current to their strokes. A fast swimmer (3.2 m/s)
  gains up a gentle stretch and loses ground in a 4 m/s rapid. A soldier swims only from 1.3 m deep, so much
  of a small river's rapid can be waded.
- **Hulls drift.** Boats, ships, submarines, amphibious vehicles and seaplanes are carried while crewed and
  nothing holds them, their water physics running on their speed through the water. A hull aground is not
  carried, and wheeled cars wading on the bed are held by their tyres.
- **Mooring.** The handbrake is the anchor, and the server holds it on every empty vehicle, so a boat left in
  a river stays put. A driver holding it in a current brakes to a stop over the ground.
- **White water.** Hulls buck over the standing waves and swimmers bob on them.

In the sim (`crates/sim/src/waters.rs`), `Waters` samples the current bilinearly (`flow_at`), and
`Waters::level_at` blends the wet samples of the four round a point, so a boat on a falling stretch goes down
no steps; `Waters::surface` adds that level's slope and the surge, `waves::churn` (`crates/shared/src/waves.rs`):
up to `CHURN_HEIGHT` (10 cm), four waves a quarter of a half-turn apart rising and falling in place, each taken
by the fourth power of the cosine of the angle to the current, so the crests lie across it wherever it turns.
`Water::drift(anchored)` (`crates/sim/src/vehicle/water.rs`) is what carries a hull: each lift takes it off
the hull's velocity, runs its usual drag, keel, thrust and brake on what is left, and adds it back, so the
water's hold on the hull is its existing drag. The prediction runs the same sim on the same tiles.

## Open water: Gerstner waves

Open water heaves in five crossing swells (`SWELLS` in `crates/shared/src/waves.rs`), looping every
`LOOP_SECONDS` (64 s) so the clock keeps full precision however long a server runs.

| Length | Height | `steep` |
|---|---|---|
| 70 m | 1.1 m | 2.0 |
| 45 m | 0.75 m | 2.0 |
| 20 m | 0.16 m | 1.8 |
| 10 m | 0.07 m | 1.5 |
| 6 m | 0.035 m | 1.2 |

They are Gerstner waves: water at rest at `p0` is carried to `p = p0 − Σ Q·A·d·sin θ`, `y = Σ A·cos θ`, with
`θ = k·d·p0 − ω·t + phase`, forwards on a crest and back in a trough, so it gathers under narrow, sharp crests
and spreads over broad, flat troughs. `steep` is how far a swell's water swings against how high it rises (1
is a real wave's orbit; twice that makes the crests pointed). The long swells are as steep as a wind sea gets
before breaking (`k·A` 0.1), the short ones half that, and together they swing less than would fold the surface
(`Σ Q·k·A` about 0.6). The open sea is about 4 m crest to trough at most.

- **Fetch.** A swell `L` long has none of its height on water narrower than `2L` and all of it wider than `8L`
  (`FETCH`), read from `Tile::reach`: a pond has the chop, a lake the shorter swells, the sea (`OPEN_SEA`) all.
- **Shore.** Height and swing die away from 2.5 m deep to none at 0.3 m (`SHORE_DEPTHS`).
- `particle(x0, z0, …)` is where the water at rest at a point has gone (shift, height, squeeze); the renderer
  moves each vertex so. `wave(x, z, …)` is the surface over a fixed point, which the sim asks for: three Newton
  steps find the water standing there, and its slope and rise follow from the surface's stretch. The height a
  Gerstner surface averages under its level, `Q·k·A²/2`, is added back.
- **Riding it.** The swing (`Wave::orbit`, `Surface::sway`) is added to the current that carries a hull
  (`water_under`) and a swimmer, so they surge to and fro and drift slowly with the swell (Stokes drift, about
  0.2 m/s for a ship left alone). An anchored hull holds.

`client/src/sim/waves.ts` is the client's copy (`wave`, `particle`, `churnWaves`), held to the Rust by
`waves.spec.ts`.

## Drawing the water

### The meshes

A tile's water meshes are made in Rust (`crates/worldmesh/src/water.rs`: `surface_mesh` for lakes and rivers,
`stream_mesh` for streams), reached through `waterBuffers` in `client/src/render/groundmesh.ts`;
`client/src/render/watermesh.ts` keeps the numbers the shader shares with them. The tile worker is sent only
the parts of a tile it reads (`tileParts`), and the water's fields must be among them, or the surface is drawn
flat while the sim floats things on waves nobody sees. A surface vertex carries:

- the current in `custom.zw` as `(x, z − FLOW_BIAS)`, so its `w` stays far below a stream's flag of 1;
- the foam in `uv.y` (`uv.x` tells the refined mesh from the tiles');
- a normal, leaning on a river by the level's slope between wet samples;
- on a river, in its colour (`WaterBuffers.colors`), the boil and spin and `ψ` as a turn round a circle (its
  cosine and sine, one turn to 64 streaks), so the blend where the count wraps shows no seam. A dry corner of
  a wet cell takes the fastest wet corner's current and colour, so a river runs up to its shoreline.

### The shader

`client/src/render/water.ts` draws all the water with one material.

- **Open water.** `displace` moves each vertex by `gerstner()` (`particle` in `WAVES_WGSL`) and lifts it by
  the wakes. The fragment takes the waves' slope at the point the water rested, so the normals match without a
  solve. Whitecaps lie where the surface is squeezed into a crest (`CAP_SQUEEZE`: whole under 0.58 of its area
  at rest, none over 0.7), the sharpest few per cent of the sea.
- **A river** (any water with a current; still water skips it with one branch):
  - `riverChop` carries three octaves of ripples along the current in two copies dragged downstream for
    `FLOW_CYCLE` and crossfaded half a cycle apart, their slope along the current taken out the faster it runs.
  - `rough`, from the Froude number (`ROUGH_FROUDES`) and the carried foam, sets the ripples' strength, at
    least `RIVER_CALM` of a broken run's; a smooth fast tongue keeps `TONGUE_WHITE` of a rapid's white, and a
    slow deep pool is nearly glassy.
  - The colour is the stain's (`params.river`) where deep: each metre passes between `RIVER_PASSES` of the
    light over `RIVER_PATH` times the depth, and the bed shows through warm where shallow. With `tint_all`
    lakes and the sea are stained too.
  - **Foam.** The carried foam is flecks closing up as it thickens, drawn with a froth noise read from the chop
    map (`mappedNoise`). A rapid's white lies on the faces of the standing waves that meet the current
    (`WAVE_FOAM`), broken into lace near the camera (`FOAM_LACE`); their backs run dark.
- **The stir**, each part worked out only where it shows (and each with a switch on the material, `stir`):
  - **Streaks.** `riverLane` turns the colour back into where the water is among its streaks, and `laneStreak`
    reads one noise across them, so ruffled and glassy lanes follow the streamlines, parting round a boulder and
    crowding through a narrows. They set the ripples' strength (`LANE_STREAKS`) and draw foam into threads
    (`LANE_FOAM`).
  - **Boils.** Where the water wells up faster than `BOILS`, glassy domes about `STIR_SIZE` across, rippled
    round their rims, swell and fade as they drift down (`STIR_CYCLE`), sloping up to `BOIL_SLOPE` and pushing
    holes in the foam.
  - **Foam lines.** Where the surface gathers faster than `GATHERS`, it roughens and the foam closes up.
  - **Whirls.** Where the water spins faster than `SPINS`, dimples swept round the way it spins (`WHIRL_SLOPE`).
  - **Riffles.** Thin water fast for its depth (`RIFFLE_FROUDES`, `RIFFLE_DEPTHS`) stands in ripples that keep
    their place, the more the more uneven the bed.

A river's look costs a few tenths of a millisecond with a river filling the view; the shaped surface and
standing waves cost nothing, being where the vertices already are.

### The mirror

The scene is mirrored in one plane (`Waters.planeNear` in `client/src/sim/waters.ts`, the engine's
`Renderer.reflectionPlane`).

- `planeNear` votes on a level among the water about the camera, each counting all the water within
  `PLANE_BAND` of it, and keeps last frame's while it has `PLANE_KEEP` (80%) of the best one's votes, so turning
  the camera does not flip it. It then fits a plane by weighted least squares to that water, `PLANE_FITS` times
  over, reading the blended `levelAt`, so it leans with a falling river and glides as the camera moves.
  `PLANE_STIFFNESS` holds the tilt back on a narrow strip, at most `PLANE_TILT_MAX`. A lake fits level.
- The renderer mirrors the view in it, cuts away what lies under it and culls against it. The shader reads the
  plane's height at each pixel (`params.plane`) and moves the image by the surface's lean off it; the mirror
  shows whole to `MIRROR_NEAR` off its plane and fades to the sky by `MIRROR_FAR`.
- `easeMirror` (from `Surroundings.mirrorWater`) follows the fit at `MIRROR_FOLLOW` and fades at `MIRROR_FADE`,
  so a change of water slides rather than jumps. `Scene.setWaterPlane` reaches 300 m plus 6 m for each metre the
  camera is over the plane, at most 1000 m, so trees stay in it from high up.

### The refined water near the camera

The tiles' water has a vertex about every metre and the wave field a texel every 0.375 m, so the water near
the camera is cut finer on the GPU, a third of a metre apart.

- **`MeshRefiner`** (`engine/src/fx/refine.ts`) cuts every source triangle whose middle is in a square into
  nine, a compute thread a triangle, and copies the result into a fixed slot of the geometry arena; it runs
  again only when the square or the sources change. It remembers the arena's buffers it last wrote and writes
  again when the arena replaces them on growing, or a blast growing the arena that frame lost the write and the
  bed showed through. It packs each vertex's normal and foam into one `vec4` (`facings`) to stay within the
  device's storage buffers.
- **`WaterRefine`** (`client/src/render/waterrefine.ts`) keeps an 80 m square (`REFINE_SIZE`) about the camera,
  snapped to the water's own vertex lattice so no triangle straddles its edge.
- The tiles discard their pixels inside the square and the refined mesh, reaching a cell past it, discards
  those outside, by the same test (`inRefine`), so no pixel along the seam is drawn by neither. Both go by where
  the water rested, not where the swell carried it. Only refined vertices take the wakes' height, fading out
  before the edge.
- More than 30 m over the water (`REFINE_HEIGHT`), or with none about, it stands down and the tiles draw all.

## Wakes: the wave field

What moves through open water moves the water: a wave equation stepped on the GPU about the camera, into which
boats, waders and splashes push. Bow waves, the V of a wake, a boat running into its own wave as it stops dead,
and rings from a splash come out of it. It is only drawn: boats and swimmers float on the sim's waves.

### The field

`WaveField` (`engine/src/fx/waves.ts`) is an engine `Effect` of compute passes run before the main pass.

- **The grid.** 256 × 256 texels of 0.375 m, 96 m square, on whole texels about the camera, each holding its
  height, its height a step before and its foam, in `rgba16float` textures stepped one into the other.
- **The steps.** A fixed 60 a second, catching up at most four after a stall. A frame without a step keeps its
  splashes for the next and drops its hulls, which are stamped again next frame.
- **The water.** A damped wave equation, ripples at 3 m/s (`WAVE_SPEED`). A hull faster than that leaves a V of
  half angle `asin(3 / v)`: 22° for a submarine at 8 m/s, 8° for a Stridsbåt 90 flat out. Real wakes narrow past
  a hull Froude number of about 0.6 as about `0.25 √(g L) / v` (Rabaud and Moisy), which for hulls of 15 to 25 m
  is 3 m/s. Waves reaching the edge are soaked up.
- **Breaking.** `BREAK` eases every height under 0.9 m, and water steeper than a slope of 0.5 loses up to 30% of
  its motion a step and whips up foam, so a hull at the ripples' speed cannot build its wave without end. Foam
  builds where hulls churn and water is steep, white when fresh, thinning into lace and fading in seconds.
- **The map.** A last pass writes height, slope and foam, which the water samples as `wakeMap` over `wakeArea`
  (`WAKES_WGSL`): the height (`wakeLift`) only on the refined mesh, the normal and foam everywhere.
- **Rest.** After 10 s with nothing pushing in, the steps stop.

### Hulls and splashes

A hull is a stamp: its waterline, its depth and its velocity.

- **The waterline** is the hull's beam aft, narrowing over the front 80% to a quarter at the stem, so the bow
  cuts a wedge. It narrows on the width; squeezing the distance across made the edge sharp enough to kick
  grid-sized waves.
- **The push** is deepest along the keel and a third as deep at the sides, heaping a rim out 0.8 of the half
  beam. Waders and splashes are circles.
- **Only the change.** Each step adds the change in what the hull displaces (where it is less where it was), as
  Tessendorf's iWave does, to the height a step before as well, so the water is moved and flows back as waves.
  Holding the hull's shape instead opens a channel that fills into a hump; adding to the height alone kicks the
  water into crests a fast hull stacks up.
- **Depth changes** are spread over a frame's steps from the depth the stamp last sat at, so no heap is left
  where a hull starts or hole where it stops. `WaterWaves` follows each hull by a key (`vehicle <id>`,
  `wader <key>`) and lifts it out where it last sat.
- **Push by speed.** How hard something pushes grows as the square of its speed against 3 m/s (`pushShare`): a
  swimmer raises a couple of centimetres, a boat pushes fully from 3 m/s. A dived submarine pushes only as much
  as it breaks the surface.
- **Splashes** add their hole once, in the frame's first step.

### What pushes in

`WaterWaves` (`client/src/render/waterwaves.ts`) owns the field, and `FxWorld.waves` hands it to the effects as
a `Stir` (`hull`, `splash`). At most 64 stamps a frame, nearest and biggest first, none past 60 m.

| Caller | What it pushes in |
|---|---|
| `VehicleFx.skim` (`client/src/render/tyres.ts`) | Any vehicle in the water by its speed, by how deep its bottom (hull, or wheels or tracks) is, fading as its top goes under; driven through faster than 2.5 m/s, water off its bow too |
| `VehicleFx.wash` | A boat with a drive: a narrow, churned strip behind its transom, whiter the faster and harder it pulls away |
| `VehicleFx.splashIn` | A vehicle driven or dropped in after a quarter of a second out: a crown of spray and a hole as wide as its hull |
| `Vehicles.stepIn`, `Vehicles.wade` (`client/src/entities/presenters/vehicles.ts`) | A walker's, hen's or Titan's foot coming down in water; a Titan's soles pushed through it as they swing |
| `Surroundings.wade` (`client/src/surroundings.ts`) | A wader or swimmer, 0.3 m round |
| `splash()` | Anything landing in the water |
| `JetSpray` | Where its drops come down |

A vehicle's speed for all of these and its spray is taken through the water (`FxWorld.currentAt`): a boat
drifting down a rapid leaves the water as it found it. In a winter world with open water (`open_water`) the
water is water; only frozen water is ice to the effects (`iced` in `client/src/render/season.ts`).

### In a river

- **The current's map.** `WaterWaves.chart` hands the field the current over a 192 m square as `FLOW_GRID`
  (64 × 64) texels (`WaveField.setFlow`), remade when the camera has gone 24 m.
- **Carried water.** In a current a texel takes the water that was upstream a step ago, itself and its four
  neighbours together (`wasBetween`); carrying only the middle one filled the river with noise that never
  settled.
- **Boulders.** `Waters.rocksNear` finds the samples within 40 m that are shallow (under 0.45 m), no deeper than
  their neighbours and running at 1 m/s or more. The nearest 24 are stamped each frame as still bodies, up to
  22 cm deep by the square of the current: a dip, a rim and a wandering wake downstream. Boats and waders have
  the stamps first, and the field never rests near a rapid.

## Spray

`JetSpray` (`client/src/render/jetspray.ts`) throws water from pools of its own (8,192 drops at full
resolution, 1,536 mist puffs at half), so it cannot crowd out smoke and dust, emitted as GPU bursts.

- **A waterjet boat** (the Stridsbåt 90, through `VehicleFx.jets`) throws a rooster tail under way: streaks
  stretched along their motion, drops that arc and fall, mist that drifts downwind, and glints by day.
- **An outboard** (the raft, `JetSpray.outboard`) throws a low fan from behind the transom, bursting up as the
  hull slaps down off a wave.
- **A car or snowmobile skimming** (`JetSpray.skim`) throws fans out from its back corners and a rooster tail
  off its drive, a snowmobile's full and a car's about a third, fullest at 20 m/s. A car skims on its wheels:
  whether it is skimming goes by its lowest wheel against the surface.

Water particles carry `PF_SCATTER`, scattering sunlight forward (Henyey–Greenstein, g = 0.5), so spray against
the sun glows about six times brighter than from the side. Where drops land is worked out on the CPU from their
arcs, since the particle shader already binds all the storage buffers a default device allows.

## On the Quest

The Quest draws lakes and rivers flat as quads over the water's cells, lit by the swells' slope and mirroring
its baked sky (`water_fs` in `crates/vkengine/src/shaders/world.wgsl`), and the streams from `worldmesh`'s
`stream_mesh`; past `WATER_RADIUS` the water is painted into the ground ([QUEST.md](QUEST.md)). It rides the
same waves, currents and levels, which are the sim's. It has no river look (current, foam, stir, stain), wave
field, refined water or spray.

## Not done

- **Lakes and the sea are still.** Only rivers flow and carry foam.
- **The level is not solved along the course.** A real river backs up above a narrows; this one runs faster
  through it, at the 5 m/s limit where the bowl is too shallow.
- **The bed's relief is made up**, and its bars can show a faint seam where the course's direction turns at
  once.
- **A side arm is a dead end** and a tributary brings no water: a stretch has one course, fed at its ends.
- **A river drawn as a line has a made-up width and depth**, carrying what its cross-section would at
  0.4 m/s however small the real one is. Ditches and drains are not imported.
- **The eddies are steady**, and the stir, solved on 2 m cells, smears anything narrower than a few metres.
- **The streaks jump where two stretches meet**, each stretch's stream function starting from its own line.
- **The standing waves lie across the course, not the current**, and two lengths blended out of step can
  cancel. A world with a 2 m or 4 m cell has only the surge.
- **A wake is short**: the field smooths it away within about 10 m.
- **The bed is not refracted.**
