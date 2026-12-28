# Destruction, and the world healing

What players can break and dig, and how the world mends itself out of sight. Buildings and bridges are
bitten into by blasts and come down where nothing holds them; players build with bricks on the same
lattice; every explosive that bursts on the ground digs a crater and marks it; trees are felled and
fences and tombstones broken. Craters fill in, trees grow back and what is broken is mended once nobody is near enough to
see it. Buildings, bridges and placed cubes stay as they are until the server restarts
(`scripts/reset-world.sh` puts a shot-up world back without one).

What the Quest does not draw of this yet is listed in [PARITY.md](PARITY.md). The messages are in
[NETWORKING.md](NETWORKING.md).

## Buildings

Every building is a shell of 72 cm cubes (`shared::carve::CELL`) on one world lattice, baked by the
importer ([WORLD.md](WORLD.md#looks-and-cells)). The cells are what a blast takes bites out of and what
holds the rest up; what is drawn and collided with is the building's own walls and roof with the pieces
in gone cells left out (`shared::facade::standing`), the same on the server and every client.

- **A blast** that reaches a standing building cuts a ragged hole of cells within `CARVE_REACH` (0.45)
  of its radius out of the walls, roof and floors (`World::carve`, from `combat::blast_at`). Every cell
  left with no chain of cells to the ground falls with it, so cutting the foot of a wall brings the top
  down.
- **A round** takes its damage off the cell it strikes (`World::chip`); a cell has `CELL_HP` (40) and
  breaks out when it has none. The shooter's client draws the wall dented before it breaks.
- **The structure** of a carved building is checked now and then (`Shell::strain`, `World::settle`):
  `STRAIN_DELAY` (half a second) after the first bite, and again after every check that took
  something, at most `STRAIN_PER_TICK` (2) buildings a tick. Each cell's distance to an anchor (up is
  free, down 1, sideways 2) and the weight it carries are compared with the same numbers for the whole
  building, so an untouched building never fails. A cell more than `SPAN_SLACK` (6) cells further out
  than it was, or carrying over `LOAD_FACTOR_PERCENT` (2.5 times) what it did plus `LOAD_SLACK`,
  crumbles. A check takes only the worst of them (`SHED_SHARE`, 5 % of the cells standing, at least
  `SHED_LEAST`, 40), so a big collapse comes in rounds and the client shows each one.
- **What falls hurts.** Each column of fallen cells is a `Rubble` that lands after the time the fall
  takes (`World::drop_rubble`) and hurts the bodies and vehicles under it by cells × metres fallen
  (counted up to 8 m) × `DAMAGE_PER_CELL_METRE` (4), vehicles at 40 % (`mechanics/structure.rs`, weapon
  `WEAPON_RUBBLE`, credited to nobody).
- **The collider** is replaced by what is left, on the server at the next step and on each client when
  the `carved` message arrives (`carveBuilding` in the WASM), so a hole is a doorway for people,
  bullets and vehicles. Vehicles ramming a wall bite it too (`ram_building`).
- **A Titan** walks through a building, its limbs taking the cells in their way with them (`World::gouge`,
  [TITAN.md](TITAN.md#what-it-goes-through)).
- **Health** is kept per building for its damage stages (`damage_stage`), which only change how it is
  drawn; a building never goes as a whole object, only its cells do.

On the client, `BuildingDamage` (`render/damage.ts`) keeps the carve state, and the look worker
(`render/lookworker.ts`) redraws a hurt building and cuts out the sections that fall, each tipping
towards the cells gone from round it (`leanOf`, worked out from the removed cells alone, so nothing more
is sent), and the heap they leave (`crates/worldmesh/src/buildings/rubble.rs`).
[TILE-STREAMING.md](TILE-STREAMING.md#damage) has how it fits the tile's mesh.

## Bridges

A bridge's concrete is carved by blasts as a house's walls are: a shell bites a ragged hole, and
whatever is left with nothing to hold it falls into the river. How the bridges are built is in
[WORLD.md](WORLD.md#bridges). They are much tougher than houses:

- **Small arms do nothing.** Rifles, pistols, the vehicles' machine guns and the rotary gun leave no
  mark.
- **The 40 mm barely marks them:** about a dozen rounds on the same spot break one cell out.
- **Shells, rockets and bombs bite**, much less than they bite a house. Cutting a deck across takes
  several tank shells, and felling a pier more.
- **Driving into a bridge does nothing**, nor does a Titan walking into it. A Titan's punch bites it.

### Sections

The importer (`bridge::sections`) cuts each bridge's concrete into **sections**, halfway between one
pier and the next, so each stands on one pier with half a span either side. A stretch with no piers (a
ramp, or a deck solid down to the ground) is cut every `MAX_SECTION` (48 m) or less, so no section's
grid of cells gets too big. Each section is a building of kind `BUILDING_BRIDGE` in the tile of its
middle:

- Its walls are the deck's sides and underside, the pier, and the edge beams and railings; its roof is
  the roadway. Its footprint is the convex hull of its corners, and its `base` the lowest ground or bed
  under it, where its rubble lands.
- Its `paint` is `BRIDGE_CONCRETE` for its walls and for its roof the road it carries
  (`bridge::deck_paint`), drawn with the matching pattern: asphalt, planks 20 cm wide, or ballast. A
  railway's sleepers and rails are the tile's track (`Rail::deck`): each sleeper's length is drawn while
  the deck's top cell stands under its middle and both rails (`render/decktrack.ts`, `deckStands`), so a
  hole takes its track along.
- **It is a closed solid.** Each 3 m stretch of deck is a box capped at both ends (`bridge::build`), so
  a section cut from the middle has no open end to be drawn as a broken rim hanging in the air.
- **What stands on its roadway** (edge beams, posts, rails: the cells above a roof cell, `Shell::rests`)
  rests on the cell under it and goes with it (`unsupported_after`), or a railing held at both ends
  would hang across a hole blown out of the deck.
- **What a cut leaves too narrow falls** (`NARROW`, 4 cells, about 2.9 m, measured along x and z,
  counting a column as standing if anything stands in its layer or the one above or below). Only a cell
  left narrower than it stood when whole goes, so a pier or a footbridge built narrower stands.
  Otherwise the strips along a deck's edges hang on across the river as beams.
- **It is never weighed as a house is** (`Shell::strain`): every cell of a pier carries the whole deck,
  so a hole in its side would bring the section down. A bridge falls only where a cut leaves it with
  nothing under it, too narrow, or cut off from the ground: a pier must be cut right through, and a wide
  deck's two columns both.
- **Drawn plain where thin.** A hurt section's thin parts (any face with its opposite less than `THIN`,
  35 cm, behind it) get none of a hole's soot, ragged corners or dim inside, which would stand out of an
  8 cm rail as black slabs; a hole in concrete shows no broken rafters; and a hole's edge is drawn only
  where it borders a face still standing (`bordering`), or it would hang over the river as long dark
  lines.

A bridge has no windows, inside, gates, floor, eaves or chimney, and is not drawn on the map as a house.
The steel pylons and stay cables are not in the sections: they stay in the tile's collision mesh and
nothing breaks them.

### What holds a bridge up

A house stands on its lowest layer of cells. A bridge stands on the ground under it: `World::cut_building`
calls `Shell::anchor_to_ground` for a bridge section, and a cell is an anchor when its bottom is within a
cell of the ground under it (pier feet on the bed, deck ends on the banks). The ground used is the
importer's, so a crater dug at a pier's foot does not leave the pier standing on nothing. Blowing a pier
through drops the whole section, the deck on it and half a span either side; cutting across the deck
drops the stretch no longer joined to a pier or a bank; neighbouring sections stand on their own piers.
Only the server decides what falls, so the anchoring needs nothing on the wire.

### Toughness

The rules are in `combat.rs` (`blast_bridge`, `punch_bridge`, `hit_object`, `ram_building`) and
`projectiles.rs` (`punch`):

| Constant | Value | What it does |
|---|---|---|
| `BRIDGE_CELL_HP` (`shared::carve`) | 250 | A cell's health against what wears it; a house's cells have `CELL_HP`, 40. |
| `BRIDGE_SHRUG` | 20 | The part of a blast's damage, where it reaches the bridge, that does nothing. |
| `BRIDGE_BITE_DAMAGE` | 60 | The least damage that bites. Below it, or when the bite would be under `CARVE_MIN_RADIUS` (0.8 m), the blast wears the nearest cell by its damage less `BRIDGE_SHRUG`. |
| `BRIDGE_CARVE_REACH` | 0.2 | The share of the blast radius that bites. A house's is `CARVE_REACH`, 0.45. |
| `BRIDGE_PUNCH_SPEED` | 10 m/s | The least speed a Titan's fist bites at: 0.8 m, and 0.05 m more for each m/s past it, up to the fist's 2.5 m. |

A bridge has no health of its own and no damage stages. The 40 mm armour-piercing round's hole is not
made in a bridge; its small charge wears it as any small blast does. At the middle of their blasts a
40 mm HE round wears a cell by 22 (about 12 rounds a cell), a rocket bites 1.0 m, a bomb 1.2 m, a tank's
HE shell 1.4 m (3.2 m of a house) and a mortar bomb 2.2 m.

On the client a piece of a fallen section that goes into water splashes where it crosses the surface
(`BuildingDamage.waterAt` and `splashed`, wired to `render/splash.ts`) and sinks to the bed.

## Bricks

Bricks are a hotbar item (`ITEM_BRICKS`, in everyone's starting loadout). With them a player puts 72 cm
cubes onto the world: against a building's wall, on its roof, on the ground, or on cubes already placed.
The cubes are on the buildings' own lattice, so a cube against a wall lines up with it, and they are
drawn, collided with, blasted and brought down like a building's cells.

- **Place** (click or F): a cube goes on the near side of the face the crosshair ray meets. Held, a cube
  every `BUILD_COOLDOWN_TICKS` (1/6 s): looking at the last cube placed, the next one goes against it.
- **Dig** (aim held, then click or F): the placed cube under the crosshair is taken out. Building cells
  cannot be dug.
- **The ghost**, with bricks in hand: a see-through white cube where the next would go, a faint grey one
  where it would be refused, a red glow on the cube that would be dug with aim held.
- **Where a cube can go:** its middle within `BUILD_REACH` (6 m) of the eye; nothing there already (no
  cube, wall, roof, trunk or vehicle) and no soldier or creature in it; not wholly under the ground;
  resting on another cube, a standing building cell beside, above or below it, or the ground; and fewer
  than `MAX_BUILT` (200 000) cubes in the world. A cube may go where a blast took a building's cell, so a
  rocket hole can be bricked up. On foot only.
- **Colour:** the builder's outfit colour (`PLAYER_COLORS`).

### What happens to cubes

- **Rounds** wear a cube as they wear a wall: a brick has 40 hp, about four AK5 rounds. A cube that
  breaks goes as if dug, and whatever only it held up falls. The shooter sees the cubes they hurt drawn
  darker, a step for each third of their health.
- **Vehicles** break cubes as they bite walls (`combat::ram_cubes`): 8 damage for each m/s the hit took
  out of the vehicle, so a 5 m/s knock breaks a brick, heavier vehicles counting for more.
- **Blasts** take out the cubes within the same reach they bite walls with (`World::blast_cubes`).
- **Falling.** When a cube goes, or the building cell under it, the cubes joined to it are walked
  breadth-first (`World::drop_cubes`, `Construct::unsupported`) until one is held from outside: its
  bottom at or below the terrain, or beside a standing building cell (`World::held_from_outside`). A
  piece with no hold comes down whole as rubble, with the same damage as falling cells. The walk looks
  through at most `BUILD_SUPPORT_SEARCH` (4096) cubes; a bigger piece is taken as held, so one blast never
  costs a long tick.
- **No strength.** A cube holds anything joined to it: only the connection counts, not the weight.

### One layer for the whole world

Placed cubes are not part of any building (`crates/shared/src/construct.rs`). A building's cells are
numbered within the box the importer fixed, and growing it would renumber cells already sent in
`carved`. So placed cubes live in their own sparse layer, `Construct`, named by their place on the world
lattice (`Pos`), in chunks of `CHUNK` (16) cubes a side in a `BTreeMap`, so everything that walks it
does so in the same order on every machine. A chunk is the unit of drawing and collision: it is meshed
by the same greedy pass as a building (`carve::faces_of`) and merged into boxes by the same pass
(`carve::boxes_of`), so the server and the client collide with identical boxes.

Every cube is of a `Material` (`MATERIALS`), stored and sent with it (`BuiltCube.material`): its `hp`,
and the share of a blast's reach that takes it out (`blast_reach`). Bricks place `MATERIAL_BRICK`, the
only one so far; a tougher block is one row of `MATERIALS`, a look in `LOOKS` (`render/construct.ts`)
and an item that places it, with no change to the wire. Damage is kept only for cubes that have been
hit.

- **Server.** `mechanics/building.rs` aims (the crosshair ray from the on-foot camera pivot, as for a
  gun; the cube to place is half a cube out from the hit along the normal, the one to dig half a cube
  in) and applies the placing rules; `game/construct.rs` places, digs, blasts, drops and rebuilds each
  changed chunk's collider once at the end of the tick (`World::flush_construct`,
  `Physics::set_construct`). What changed in a tick goes out as one `Built` message; a joiner gets every
  cube in batches.
- **Client.** `client/src/sim/construct.ts` keeps the same layer from the `built` messages;
  `render/construct.ts` (`ConstructView`) redraws each changed chunk once a frame and hands it to the
  prediction's physics (`setConstructChunk`). Fallen cubes come down as one piece, raise dust and lie
  for 4 s.
- **Prediction** (`Bricklayer` in `client/src/bricklayer.ts`, the rules in `sim/bricks.ts`). On each
  input tick the client counts the cooldown as the server does (`BrickTrigger`), and on a tick the
  server would use bricks it aims from the predicted position and checks the placing rules (`mayPlace`)
  against its own physics, terrain and the local player alone. It places or digs at once, and each
  prediction waits for the server's `built` to name its cube for 1.5 round trips plus
  `BRICK_PREDICTION_SLACK_MS`; anything not confirmed is taken back. Another player standing where the
  cube goes is not seen, so such a cube shows and is then taken back.

## Craters

Everything explosive that bursts on the ground digs a crater: the tank's shell, the mortar round, the
bomb, rockets, grenades, autocannon rounds, the hen's eggs and the rest, each with its own radius and
depth (`CRATER_*` in `crates/shared/src/consts.rs`; the lighter blasts dig about 0.8 of their blast
radius). The server's physics, the client's prediction, the drawn mesh and every height lookup agree on
the new ground.

### How a crater is dug

A crater is `{ x, z, radius, depth }` in centimetres (`CraterEntry`). `shared::terrain::Ground::dig`
lowers every sample within `radius` by

    depth · (1 − (d / r)²)²          d = distance from the centre, d < r

rounded to whole centimetres, so it is smooth at the rim and deepest in the middle, and identical on
every machine. The client digs its tiles with the same function (`digInto` in `worldview.ts`, held to
the Rust by a fixture).

- A shell digs only when it burst within `CRATER_REACH` (1.5 m) of the ground, not on a roof or in the
  air, and not over water (`World::dig_crater`). One that burst on a vehicle standing there digs, marked
  as from above (`CRATER_DIRECT_CONTACT`).
- Where the ground is dug already, a crater goes as deep as it alone would and a third of what was dug
  there before, if that is deeper than it is (`dented`). So however many of a size land on one place, it is
  at most half as deep again as one of them, and shelled ground can still be driven over. No sample goes
  more than `CRATER_MAX_DEPTH` (1.5 m) under what the importer left, and never below y = 0. A burst that
  moves no ground still leaves its marks, so everyone is told of it.
- The server's terrain is one heightfield per tile (`sim::terrain_colliders`), so a crater rebuilds only
  the few it reaches (`Physics::dig_ground`).

### Lasting ground

The server keeps the ground as the importer left it (`World::pristine`) and which tiles craters changed
(`World::dug_tiles`). A joiner is sent `Dug` first: for each of those tiles, its difference from the
pristine ground as runs of `[skip, count, values…]` over the tile's samples, in batches. The client keeps
them by tile and lays them on a tile's file heights when it streams in (`WorldView.groundFor`), before
the craters dug since it joined. The size is that of the ground dug, not of the number of craters, and
nothing is forgotten until the ground heals or the server restarts.

- **Live craters** are `Cratered { live: true }` the tick they are dug, dug by every client into the
  tiles it holds and into tiles that stream in later.
- **A joiner's marks** are `Cratered { live: false }`: the craters of the last `CRATER_FADE_SECONDS`
  (30 minutes, at most `CRATER_MAX_KEPT`), each with its `age`. They are marks only: their heights came
  in `Dug`.

### Healing

Dug ground goes back to what the importer left, so a long session does not end on a moonscape
(`World::heal_craters`, looked at every `HEAL_CHECK_TICKS`).

- **When.** A tile may heal `CRATER_HEAL_SECONDS` (7 minutes) after the last crater that changed it.
- **Patches.** Dug tiles that share a dug sample on an edge or a corner heal together
  (`World::patch_of`), and only when every tile of the patch is ready, so a crater over a seam never heals
  on one side and leaves a cliff.
- **Nobody sees it.** A patch waits while any player with a connection (their soldier, and what they
  drive or fly) is within `HEAL_CLEAR` (400 m) of any of its tiles. Bots do not hold it back.
- **Nothing is buried.** It also waits while anything stands within `CRATER_HEAL_MARGIN` (4 m) of dug
  ground in it: a soldier (bots too), a vehicle, any entity with a place, a placed cube.
- **Healing** copies the pristine ground over the patch's tiles, gives the physics the new
  heightfields, takes them out of `dug_tiles`, forgets the craters centred on them, and tells everyone
  `Healed`. The client (`WorldView.healed`) lays the file's heights again, grows the grass, crops,
  stones, forest floor and gardens back, redraws the tile, and takes the healed craters' marks out of
  the shader's grid (`Craters.forget`). It notes how many live craters it had been told of
  (`healedAt`), so a tile that streams in later is dug only by the craters since.

### On the client

A live crater digs every loaded tile it reaches, gives the prediction the new heights
(`setTileGround`), and has the tile worker mesh the terrain, relief and roads again (`reground`),
with dents in between coalesced. Every layer that grows on the ground (`Grass`, the crops, stones,
forest floor and gardens) is told the crater (`dent`): it grows its blades again on the dented ground
and keeps the bowl bare. A burst raises a puff of dust.

## Scorch

The terrain's relief map has a texel a ground cell, so on coarse ground a crater's dent barely shows.
The ground's own shader therefore draws each crater, per pixel, from the list of craters: the bowl's
slope, the rim's shadow, and the burnt patch. It is the `scorch` look ("Scorched craters" in the menu,
on by default, `render/look.ts`); off, no shader looks at a crater and craters stop smoking, but the
dent is there either way.

- **The list on the GPU** (`engine/src/scene/craters.ts`, `Craters` on `Scene.craters`): up to
  `CRATER_CAPACITY` craters in a ring, each two `vec4f` (position, radius and depth in metres; birth
  time in the renderer's clock and how the shell struck). Beside it a hash grid over the ground: cells
  of `CRATER_CELL` metres hashed into `CRATER_BUCKETS` buckets of `CRATER_SLOTS` `u32`s (a count, then
  crater indices). A crater is listed in every cell its marks reach (`CRATER_REACH`, 1.6 radii). When a
  bucket is full the oldest crater is taken out of every bucket it is in, so it goes whole rather than
  cut off square along a cell's edge. The renderer uploads only what changed (`gpu/craters.ts`), and the
  list survives a lost device in the scene.
- **Bound to every scene shader** as bindings 5 and 6 of the scene group. A material with `craters: true`
  (the terrain's, the roads' and rails' ribbons, the flat ground plane) looks up its fragment's cell and
  works out each crater listed there (`craterMarks` in `materials/craters.wgsl.ts`); the colours and
  strengths are the `CRATER_*` constants at the top of `standard.wgsl.ts`.
- **The marks.** The shading normal is bent by the bowl's exact slope (drawn `CRATER_SLOPE` times as
  deep as it is, with a low lip past the rim). Inside the bowl the ray towards the sun is marched to the
  far side against the bowl's own heights, so toward evening a crescent of shadow fills it. Bare earth
  in the bowl, char in the middle and in short rays out past the rim, and a lighter ring of thrown-out
  soil. All the noise is seeded by the crater's position, so every player sees the same crater. Overlapping
  craters add their slopes and take the strongest of each mark.
- **Cost.** Every ground fragment reads one `u32`, the bucket's count; ground with no crater near stops
  there. The cost rises with craters per bucket, not with the number kept, and is about a millisecond of
  GPU a frame at Retina size with every bucket full.

### Strike

The server says how the shell struck (`CraterEntry`'s `yaw`, `dip`, `contact`, `solid` and `print`, from `Strike`
in `crates/server/src/game/craters.rs`), and the marks are painted from it; the hole is the same however
it struck. The client keeps it in a crater's slot (`CraterStrike`): the **lean**, a vector on the ground
the way the shell flew, as long as the share of its flight that lay along the ground; and the
**contact**, with 2 added for a solid shot and 4 for a footprint.

- **Direction.** The rays crowd into a fan the way the shell was going and reach further there, the ring
  of soil lies ahead, and the black heart sits a little on from the middle. A shell that skimmed in
  (more than about three quarters of its flight along the ground) also ploughed a furrow from outside
  the rim. A grenade, an egg or a drone has no heading and leaves a round mark.
- **Contact.** A shell that went into the ground bares the earth, throws a ring of soil and has an inked
  rim and a small black heart. One that burst above the ground, or on a vehicle, leaves a wide thin
  patch of soot with no soil ring and no rim line.
- **Solid shot** (`Burst::solid`: AP shells and autocannon AP rounds) burns nothing: bare earth, streaks of soil
  for char, the furrow, and no embers or smoke.
- **A Titan's footprint** (`print`, its toes along `yaw`) is no burst: `footprint` in `craters.wgsl.ts`
  marks the pads of its sole pressed into a shallow dip, their walls shaded by the sun, bars across
  them, bare earth under them and a little soil squeezed up round them. The pads are `PADS` in
  `crates/looks/src/footfall.rs`, and the Quest bares the earth under the same ones. Only the grass
  under the pads goes, and nothing smokes.
- **Variety.** Four numbers from the crater's position set the size of its heart, how many rays it
  throws, how wide its soil lies and how ragged its edge is.

A burst's shot event carries the same heading (`ShotEvent`'s `yaw` and `dip`), and `explosion`
(`client/src/render/explosion.ts`) throws its sparks, dirt and chunks ahead of the shell, lower and
further the flatter it came in ([EFFECTS.md](EFFECTS.md)).

### The crater's life

Everything below comes from the birth time already in the buffer, with nothing done per frame.

- **Hot.** Embers glow within `CRATER_EMBER_REACH` (0.3 radii) of the heart for `CRATER_EMBER_LIFE`
  (20 s), in HDR, and light the walls of their bowl (`CRATER_GLOW`), faint enough to show only at night.
  Smoke rises for `SMOULDER_SECONDS` (30 s) from the game's smoke particles (`render/smoulder.ts`), at
  most `SMOULDER_MAX` (16) craters at once; craters under `SMOULDER_MIN_RADIUS` (3 m) glow but do not
  smoke.
- **Damp, then dry.** The earth turned up is dark (`CRATER_EARTH_DAMP`) and dries to `CRATER_EARTH`
  over `CRATER_DRY` (150 s).
- **Weathered.** From a quarter to 70 % of `CRATER_FADE` (the server's `CRATER_FADE_SECONDS`) the soot
  thins, the soil ring and furrow wash away, and green comes in from the rim. Then the marks fade
  out over the last 30 %, and `Craters.expire` takes the crater out of the grid. The hole stays until it
  heals, which takes the marks with it.
- **Grass.** Blades round a crater's rim lie flat, away from its middle, and blades over char are burnt
  dark (`craterGrass`, sharing `craterChar` with the ground). The bowl's bare earth is the CPU's
  `Grass.dent`.

`engine/examples/craters/` shows them (`npx vite` in `engine/`, then `/craters/`; `?still`, `?low` for
an evening sun, `?n=` for more craters, `?off` and `?plain` to compare).

## Regrowth

Felled trees grow back and broken pieces of fences and walls and tombstones are mended, so a long session does not
end in a cleared wood. Buildings never come back.

A felled tree goes through `GROWN_*` (`crates/shared/src/consts.rs`), each stage no sooner than its time
after it was felled. Its log lies only for half a minute, so that a place fought over does not fill up with
logs nobody can see past:

| Stage | From | Drawn | Solid |
|---|---|---|---|
| `GROWN_LOG` | felling | the log lies where it fell | no |
| `GROWN_CLEARED` | `LOG_CLEAR_SECONDS` (30 s) | the log sinks into the ground over `TREE_SINK_SECONDS` (2 s); then nothing | no |
| `GROWN_SAPLING` | `REGROW_SAPLING_SECONDS` (4 min) | the tree at `TREE_SAPLING_SCALE` (0.25) | no |
| `GROWN_YOUNG` | `REGROW_YOUNG_SECONDS` (9 min) | at `TREE_YOUNG_SCALE` (0.6) | a trunk 0.6 the size, with 0.6 of the health; felled again, it starts over as a log |
| `GROWN_WHOLE` | `REGROW_WHOLE_SECONDS` (15 min) | as it was | as it was; no longer felled |

A broken piece of fence or wall, or a broken tombstone, goes from broken straight to whole after `LINE_MEND_SECONDS` (15 min).

The server looks every `HEAL_CHECK_TICKS`, with the craters, and takes each felled thing that is due at
most one stage further (`World::regrow`, `crates/server/src/game/regrowth.rs`):

- **Nobody sees it:** no player with a connection within `HEAL_CLEAR` (400 m). Bots do not hold it back.
  A log sinks whoever sees it, and on dug ground too.
- **Nothing is in the way:** a step that makes it solid (young, whole, a mended piece) waits while a
  soldier, a vehicle, any entity with a place or a placed cube is within `REGROW_CLEARANCE` (1 m) of its
  trunk or piece.
- **The ground is whole:** a tree waits while the ground at its foot is dug by a crater, since it stands
  at the height its file gives.

`World::destroyed` is a list of `Felled { object, yaw, since, stage, for_good }`; whole again, a thing leaves
it and its health is forgotten. `World::clear_trees` puts trees there as cleared `for_good`, which never grow
back: those of the bases in a battle ([GAME-MODES.md](GAME-MODES.md#the-battle)). The physics gets the collider back (`Physics::restore`, built by
`sim::tree_collider`, scaled for a young tree, `fences::piece_collider` or `sim::grave_collider`), and a restored collider
marks the bots' walking grid out of date. `Regrown` tells everyone each step, and a joiner's `destroyed`
has each entry at its stage. The client (`WorldView.regrown`) sinks the log (`FallingTrees.sink`; on the
Quest `falling::Fall::sinking`), draws the tree again at its stage's size (`showTreeInstance`) and gives the prediction its collider
(`growTree`, `mendLine`, `mendGrave`). A sapling does not count as wood for the forest's sound; a young tree does.

## Not done

- **Bridges.** Vehicles' road routes (bots' and the buses') still run over a broken deck; a soldier's
  paths do not. The pylons and stay cables cannot be destroyed.
- **Bricks.** Only one material. Bots walk round cubes but do not build or shoot through them. Cubes add
  nothing to the building they are built onto.
- **Craters.** Water drawn on a tile is not redone for a crater, and items lying on the ground and
  placed cubes beside one are neither moved nor checked again. A tile with a baked slope map (`--detail`) keeps its shading inside the crater. On
  1 m ground the bowl is already in the relief map, so the scorch draws its slope twice there. A flat
  world digs no craters and so gets no scorch.
- **Persistence.** Carved buildings, placed cubes and dug ground are lost when the server restarts.
