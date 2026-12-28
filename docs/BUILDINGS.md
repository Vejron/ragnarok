# Buildings, and what else stands in the world

What the buildings are and how each kind is opened, furnished and painted; and the other things that
stand in a world: tombstones, fences and walls, and ski lifts. How a building's footprint and roof are
made from the map and the laser is in [WORLD.md](WORLD.md#buildings); how buildings, fences and trees
are broken and brought down is in [DESTRUCTION.md](DESTRUCTION.md).

A building's doors, windows and floors are worked out from what the world file already has (its
footprint, its look and its kind) by the same Rust on the server and in both clients
(`shared::windows`, `shared::interior`, `shared::facade`; the browser through the WASM, the drawing in
`crates/worldmesh/src/buildings`). So what the server cuts out of the walls it collides with is what is
drawn, and none of it is in the world file or on the wire.

## Kinds

A building has one of a dozen kinds (`Building::kind`, `BUILDING_*` in `crates/shared/src/world.rs`),
and its doors, windows, inside and colours follow from it:

| Kind | Doors | Windows | Inside | Walls and roof |
|---|---|---|---|---|
| `BUILDING_PLAIN` 0, a house | one, 1.0 × 2.1 m, in its front | rows a storey apart on every wall | floors and stairs | the house palette |
| `BUILDING_CHURCH` 1 | see [Churches](#churches) | | one hall | whitewash, copper |
| `BUILDING_BARN` 2 | a sliding gate 3.2 × 3.0 m in its front | 0.7 m square, about 7 m apart, in the two long walls only | one hall | falu red boards, now and then tarred dark or bare grey; sheet metal |
| `BUILDING_OUTBUILDING` 3, a garage or a shed | an overhead garage door 2.4 × 2.1 m | one, 0.7 m square | one room, where it is big enough | red, dark, ochre or white boards; sheet metal |
| `BUILDING_HALL` 4, a factory or a warehouse | an overhead door 4.0 × 4.0 m in its front and in the next longest wall | a ribbon 2.0 × 1.0 m, 3 m up, round every wall | one hall | profiled sheet in grey, blue, green, cream or red; sheet metal or felt |
| `BUILDING_SHOP` 5 | a double door 1.6 × 2.3 m in the front | panes 2.2 × 2.0 m from 0.5 m up along the front; none elsewhere | one hall | light render, boards or brick |
| `BUILDING_FLATS` 6, flats, a dormitory, a hotel | as a house | as a house | floors and stairs | render or brick |
| `BUILDING_PUBLIC` 7, a school, a library, a police station | a double door 1.6 × 2.3 m | 1.8 × 1.6 m, 3 m apart, on every wall and storey | floors and stairs | yellow or red brick, white render |
| `BUILDING_CABIN` 8 | as a house | as a house | as a house | dark timber, sheet metal |
| `BUILDING_FARMHOUSE` 9, an old wooden house | as a house | tall and narrow, 0.9 × 1.5 m, 2.3 m apart | floors and stairs | falu red, ochre or white boards |
| `BUILDING_VILLA` 10, a post-war villa | as a house | wide and low, 1.7 × 1.2 m, 3.6 m apart | floors and stairs | brick, pale boards or render |
| `BUILDING_FIRE_STATION` 11 | up to three overhead doors 3.6 × 3.6 m side by side in its front | as a public building | one hall, driven into | red or yellow brick, render |
| `BUILDING_BRIDGE` 12 | none | none | none | concrete; see [DESTRUCTION.md](DESTRUCTION.md#bridges) |
| `BUILDING_SHELTER` 13, a lean-to (vindskydd) | none: one side is open | none | a plank bed, drawn only | tarred timber, falu red or grey boards; or as its tags say |
| `BUILDING_TERRACE` 14, a terrace (radhus) | one for each home, 1.0 × 2.1 m, along its front | 1.0 × 1.3 m, two to a home of about 6 m, on every wall and storey | floors and stairs | the house palette |

## What a building is

OpenStreetMap says what few buildings are: in the countryside about nine in ten are `building=yes`
and nothing more. `crates/osm-import/src/classify.rs` therefore decides in this order, and the first
rule that names a kind wins:

1. **Its tags** (`by_tags`).
   - A lean-to (`amenity=shelter` with `shelter_type=lean_to`, `weather_shelter` or none) is a shelter
     whatever its `building` says; a bus stop's, a picnic shelter, a gazebo and a `basic_hut` are not.
   - `barn`, `stable`, `cowshed`, `sty` and a `farm_auxiliary` of 80 m² or more are barns; `garage`,
     `garages`, `shed`, `carport`, `service` and a smaller `farm_auxiliary` outbuildings; `industrial`,
     `warehouse`, `hangar`, `manufacture` and `man_made=works` halls.
   - `retail`, `supermarket`, `commercial`, `kiosk`, anything with a `shop`, and an `amenity` where
     people eat, drink, bank or fill up are shops.
   - `apartments`, `dormitory`, `hotel`, a `tourism` hotel, hostel, guest house or motel, and a `yes`
     with three `building:levels` or more are flats; a hotel on a `retail` or `commercial` building wins
     over the shop.
   - `school`, `kindergarten`, `university`, `college`, `hospital`, `civic`, `public`, `government`,
     `train_station`, and an `amenity` of school, library, police, town hall, clinic, community centre
     or courthouse are public; `fire_station` (as `building` or `amenity`) is a fire station; `cabin`,
     `hut` and a `tourism` hut or chalet are cabins; `terrace` is a terrace.
   - `building=church`, `chapel` or `cathedral`, or `amenity=place_of_worship` with
     `religion=christian`, is a church (`is_church`).
   - Any other value than `yes` is a house: what a mapper called a house is not second-guessed.
2. **A word in its name:** lada, ladugård, loge or stall make a barn; bygdegård, byastuga, EFS,
   missionshus, bönhus, folkets hus, hembygdsgård, skola and förskola a public building; brandstation,
   räddningstjänst and brandförsvar a fire station.
3. **A node inside it** (`by_use`). Most shops, cafés and police stations are mapped as a point. A
   `building=yes` with such a node in its outline is what the node says: a fire station before a public
   building before a hotel before a shop. A hotel's node also wins over a building tagged as a shop. A
   building mapped as a house stays one. The nodes are part of the OpenStreetMap read (`osm::is_poi`),
   so a new kind of node needs a `pbf::VERSION` bump.
4. **The land use it stands in** (`Land`, the smallest area round its middle). On `landuse=industrial`
   or `railway` a building of 150 m² or more is a hall and one under 45 m² an outbuilding; on `retail`
   or `commercial` one of 200 m² or more is a shop; on `allotments` all are outbuildings.
5. **Its yard.**
   - Under 45 m² with a bigger building within 50 m: an outbuilding. Alone, it stays a house.
   - A farm's barn: a plain footprint (at most 8 corners, filling 85 % of its box) that is long (16 m or
     more, 130 m² or more, 1.6 times as long as wide, at most 14 m wide) or big (20 m and 180 m²), not
     on residential or other mapped land, with at most 15 buildings within 150 m, and either a smaller
     house (60 to 260 m²) within 50 m or fields (`landuse=farmland`, `meadow`, `farmyard`) within 120 m.
   - A hay barn: 15 to 130 m², nothing within 50 m, fields within 30 m.
   - A cabin: under 70 m², on no mapped land, at most 3 buildings within 150 m.
6. **A house's style** (a plain house of 50 to 260 m², tagged as a dwelling or not at all). On a farm or
   out of any village (no mapped land, at most 15 buildings within 150 m) it is an old wooden house. In
   a village its quarter decides, a square of 200 m, since a street is built at once: a third of the
   quarters are old, a third post-war villas, and in the rest a squat house (9 m or more across,
   110 m² or more) is a villa.

The importer prints how many of each kind it found and by which rule. The yard rules were set against
the tagged buildings of northern Sweden and are cautious on purpose: they find about a fifth of the
tagged barns and take under 1 % of tagged houses for one. A barn they miss is drawn as a house; a
house drawn as a barn loses its windows. The height of the walls from the laser would be the next
thing to try.

## The front

A building's front is the wall its door is in (a shop's panes). `Building::front` says which way the
road it stands by lies from its middle (`front_of` in `assemble.rs`: the nearest point of a driven
road, not a path, within 60 m), and `openings_of` takes for the front the wall that faces that way most
squarely, of the walls at least six tenths as long as the longest and turned no more than 60° from the
road. So a shop's glass and a house's door face the street, and a barn's gate the farm's road. With no
road near, or none of the longer walls towards it, the front is the longest wall. A church keeps its
door in its end.

## Doors and windows

`shared::windows::openings_of` has a `Style` for each kind that is not opened as a house: the doors to
try, how many walls get one (the front first, then the longest), how many stand side by side, and the
one row of windows with the walls that carry it. The pieces of wall are first gathered into walls:
pieces facing the same way within about a degree whose corners lie within 6 cm of one plane are one
wall.

- A door that does not fit its wall is tried smaller (a barn's at 2.4 × 2.4 m), and last as a house's
  door. A window keeps clear of the door in its wall.
- A fire station gets as many doors as its front has room for, at most three, in a row about its middle
  with 0.8 m of wall between them.
- A terrace's ground row on its front is its window row with every other window made a door
  (`Style::door_every`), so each home has its own door on the road's side; the other walls have
  windows on both storeys.
- A wall whose foot stands 2 m or more over the building's lowest (a dormer's front) gets small windows
  (0.8 × 0.7 m) and never the door.
- A round's path is checked against the windows it crosses (`windows::crossed`), and a broken pane is
  told to every client.
- **Lamps and curtains** (`dressing_of` in `crates/worldmesh/src/buildings`, `glass.ts`): about three
  panes in ten of a home have a curtain or blind drawn, one in ten where people work, none in a barn.
  After dark (`lightWindows`, as `Scene.night` passes 0.35, all on by 0.75) a lamp is lit behind about
  45 % of a home's panes, 22 % of a workplace's and 6 % of a barn's, warm, dimmer behind a curtain. The
  curtain and the lamp are on the sheet only, so a broken pane's teeth are clear and dark.

## Floors and stairs

A house big enough for it has an inside: a ground floor on a plinth, a floor for every storey that fits
under its eaves, and stairs between them. Each storey is one open room. Its door stands open, so a
soldier walks in, up the stairs, and fights from an upstairs window.

- **Which buildings.** A building with a look and a door whose footprint fits a box of at least
  6 × 5 m and covers 40 m² (`MIN_LONG`, `MIN_SHORT`, `MIN_AREA`). A church, a barn, an outbuilding, a
  hall, a shop and a fire station get the ground floor only, open to the roof; an outbuilding under
  40 m² has no floor and its door stays shut.
- **The door.** The painted door is an open doorway, its leaf swung in. A house's ground floor is
  30 cm up (`interior::PLINTH`), a step a soldier takes without jumping; a building driven into has a
  10 cm sill (`interior::SILL`), so wheels roll over it.
- **Storeys.** A floor every 2.8 m, the height the rows of windows are apart, while the floor is below
  the eaves and there are 2 m under the ridge. An upper floor is a slab 20 cm thick (`SLAB`). A house
  with a pitched roof and low walls is one storey, open to its rafters.
- **Stairs.** One stairwell 2 × 4.7 m in a corner, with two flights side by side, each storey's
  starting where the last ended. A flight is walked as a slope of about 42° and drawn as steps. A
  footprint with no corner the stairwell fits gets a ground floor only. Which corner is tried first is
  seeded from the footprint.
- **Damage.** Floors and stairs are cells of the building like its walls: a blast bites them, rounds
  wear them through, they hold the house up and fall with what holds them. Blow a hole in a floor and
  you drop through it.
- **The camera.** Under a roof the on-foot camera keeps to the room (`Game.roomArm`): it comes in to
  the wall behind the soldier and beside his shoulder, and stays under the roof when the look goes out
  through a window. Indoors the crosshair is therefore a little off the line the server shoots along.

### How the inside is made

`shared::interior::rooms` (`crates/shared/src/interior.rs`) returns triangles in centimetres, each with
what it is: `PART_FLOOR` (a slab's top), `PART_CEILING` (its underside and its edge round the
stairwell), `PART_RAMP` (the slope a flight is climbed as) and `PART_STEP` (a tread or riser: drawn, not
collided with). The plan is laid out along the house's longest side. Only `+ - * /` and `sqrt` are used
and every corner is rounded to a centimetre, so the server's native build and the WASM get the same
triangles. A floor's top and underside are each kept at least 5 cm off the boundary between two layers
of cells (`OFF_LATTICE`), so the cell a slab is cut into is the one it is judged by.

- **Server.** `WorldFile::assemble` keeps the collided parts in `BuildingLook::inside`.
  `sim::building_shell` adds them to the building's cells (`Shell::furnish`, keeping every cell's
  number as the importer baked it), and `facade::standing` collides with them, sliced by gone cells as
  the walls are, and cuts the doorway (`cut_windows`, up to `DOOR_RISE` over the door's top).
- **Client.** `client/src/sim/interior.ts` asks the WASM (`interior_of`) once per building and keeps
  the answer with the building's look, so it goes to the look worker with it. The drawing is
  `crates/worldmesh/src/buildings` (`Facade.inside`).

## Gates

A door 2.2 m wide or more (`windows::GATE_WIDTH`) on a building with a floor is a gate: a barn's, a
hall's, a garage's. A gate is shut until someone opens it (`mechanics/gates.rs`).

- **On foot**, E within `GATE_REACH` (2.5 m) of its sill opens or shuts it. A press that boarded a
  vehicle or took an item is spent before it gets to the gate. A gate does not shut on a soldier
  standing in it, or with a vehicle within 3.5 m of its opening.
- **From a seat**, E with the vehicle within `GATE_REACH_SEATED` (8 m) of a shut gate opens it and the
  rider stays seated; with no shut gate there E gets out as ever. A gate is not shut from a seat. The
  mechanic runs twice a tick for this: before `Vehicles` for those seated (`Gates::seated`) and after it
  for those on foot.
- **Shut is wall.** `BuildingLook::shut` lists the building's shut gates, and `facade::cut_windows`
  leaves their doorways uncut, so a shut gate stops rounds and vehicles and a blast takes it out with
  the cells it stands in. Opening or shutting one rebuilds that building's collider (`World::set_gate`,
  `Physics::replace_building`), and the client's prediction does the same with the same code
  (`Physics::set_gates`) when the `Gates` message comes ([NETWORKING.md](NETWORKING.md)). The player's
  own press is not predicted, so the gate answers a round trip later.
- **Drawn** by `client/src/render/gates.ts`, a mesh a gate, moving for 1.2 s: a hall's and a garage's
  an overhead door of ribbed sections rolling up under the lintel, a barn's a dark plank door sliding
  aside on a rail. The tile's mesh has the gate's frame only. A gate whose wall is blasted from round it
  is no longer drawn.
- Which gates are open lives in the room: after a server restart all are shut.

## Churches

A church is long, tall and steep, and fitted and furnished as a house it looks wrong: the ridge off to
one side, a roof flattened to a house's pitch, rows of small windows up its walls. So its roof is fitted
by `crates/osm-import/src/church.rs`, its windows and door by `shared::windows`, and it is never held to
a house's height (`cap`).

### The roof

The general fit lays its gable down the middle of the smallest rectangle round the whole footprint,
sacristy and all, and no gable may slope over 50°. `church::fit` instead:

1. Cuts the squared footprint into its rectangles, the biggest first (`catalogue::rectangles`). A
   footprint that is not square is one rectangle if it fills 85 % of the one round it.
2. Takes the biggest as the **nave**: at least 1.5 times as long as wide and 60 % of the footprint.
3. Fits one gable to the returns over the nave alone, its ridge down the nave's own middle, sloping
   31° to 70°, after moving the returns back under a footprint drawn up to a metre off.
4. Drops the returns more than a metre over that gable and fits again. If they are more than 15 % of
   the nave's returns, a tower stands on it and no gable will do.
5. Cuts off what lies beyond each side and end of the nave with a `Roof::Cut` along that wall and fits
   its returns by themselves (`roof::fit_over`), leaving out those within a metre of the nave's wall.
   One whose returns stand over the nave's ridge is a tower.
6. An annexe that fits flat while its returns span more than 2 m gets a hip from its eaves, as steep as
   the nave or as its returns reach; one with fewer than ten returns is flat.

A church with a tower, a nave that is no long rectangle, or a gable that misses by more than
`MOST_MISS` is left to the general fit. The importer says how each church came out.

### Windows and the door

- The **long walls** run the way its longest wall does. Each one at least 8 m long has one row of tall
  windows 1.6 m wide, about every 6 m, from 2.2 m up to 1.2 m under the wall's top, 6 m tall at most,
  with round heads (`HEAD_ARCH`).
- The two widest walls across are its **ends**. Each has a round window 2.2 m across (`HEAD_ROUND`)
  over its middle. The **door**, 2.0 × 3.2 m, is in the middle of the front end: the end further from
  the lesser walls, so away from a sacristy, which stands by the chancel.
- The lesser walls (an annexe's) keep a house's windows, in one row, and no door. The nave's wall over
  an annexe's roof is blank. A chapel too small for the door gets windows as a house.

The hole cut in the wall, the collider and the glass is the opening's rectangle whatever its head. The
client draws the round head (`opening_quads` in `crates/worldmesh/src/buildings/openings.rs`): the wall
filled in from the curve to the rectangle, a hair in front of the glass, so a round that passes through
a filled-in corner is not stopped. A church the map gives no colours is whitewashed render under a
copper roof gone dark green.

## Courtyards

A building round a yard open to the sky: a block of flats round its court, a school round its
playground, a cloister. The yard is ground like any other: grass grows in it, trees stand in it, a round
falls into it, and a player may spawn there. Walls stand round the yard as round the outside, with
windows, but no door: a yard has no way out but back through the building.

- **The map.** A building with a yard is a multipolygon relation tagged `building=*`: its `outer`
  members make the outline and its `inner` ones the yards (`osm::is_building_area`). `Data::main` joins
  the members into rings (`assemble::join_rings`) and hands `assemble` each outline as a way with the
  relation's tags (its id has `osm::FROM_RELATION` set) and its yards in `Osm::yards`. An outline way
  tagged `building` itself is the same building, read once; an inner way tagged as a building is a
  building of its own, in the yard. Only relations that carry the `building` tag themselves are read.
- **In the file**, `Building::holes`: each yard a ring like `footprint`, in centimetres, clockwise seen
  from above. A yard under 4 m² is built over. Everything else follows from the mesh: the footprint is
  cut into triangles round its yards (`roof::triangulate`), and the sides along a yard get walls facing
  into it.
- **The roof** is fitted in parts (`roof::fit`), never from the catalogue or as a church, and the
  outline is not squared. The laser's returns in a yard are its trees and ground, and are left out.
- **In a building** means inside its outline and in none of its yards, for trees, spawns and
  tombstones (`assemble::Plan`); a building's hit points count its built area only. The map's fill is
  even-odd, so the yard shows as the ground it is.
- **Doors** (`windows::openings_round`): a wall whose middle lies on a yard's side is that yard's wall;
  such walls come after the outer walls, are never the front and never get a door.
- **Floors** (`interior::rooms`): each yard is let into the footprint by a cut (`with_yards`), the
  shortest line from a corner of the yard to a corner of the ring that crosses no wall, found in whole
  centimetres so the server and the WASM agree. The stairwell is only put where no yard is. The yards
  cross into the WASM as flat numbers (`yardsOf` in `world.ts`).

## Shelters

A lean-to (`crates/osm-import/src/shelter.rs`) has three walls and no fourth. In Umeå they are mapped
as `amenity=shelter`, `shelter_type=lean_to` on a `building=yes` about 2.5 m across, with a `direction`
the open side faces. The laser has too few returns over one to fit a roof, so it is built:

- **The open side** is the side of at least 1 m that faces `direction` (a compass point or degrees from
  north) most squarely; without one it faces the road, and with no road its longest side is open.
  `Building::front` is the open side's outward normal.
- **The roof** is one plane, 2.2 m over the floor along the open side (`FRONT`), falling to the back at
  0.4 a metre (`PITCH`), pitched less where the back would come lower than 1 m (`BACK`).
- **The walls** are built by `roof::build_with` with a `Walls` that leaves the open side out, and cells
  are cut from them as from any house, so a shelter is hit, chipped and blasted as a house is and hides
  a soldier only from behind and the sides. It has no openings and no inside.
- **Colours** come from `building:colour` and `roof:colour` (named, or `#rrggbb`; red is falu red).
- **Drawn open** (`facade.rs`, `eaves.rs`): the boards show their thickness along the open side, the
  inside is lit nearly as the outside is (`SHELTER_SHADE`), the roof's high edge overhangs with a
  fascia, and the floor is closed along the open side.
- **Details** (`details.rs`): a plank bed 0.4 m high from the back wall over two thirds of the floor,
  and a ring of stones with two charred logs 1.7 m out in front. Both are only drawn, and go when the
  back wall's lowest cell does.

## Chimneys and porches

`crates/worldmesh/src/buildings/details.rs` adds what the look leaves out, drawn with the building: a
brick chimney on the ridge of every house, old house, villa and cabin with a pitched roof, a third of
the way along it; a small roof on two posts over the front door of an old house and a cabin; a flat
canopy over a villa's. Nothing collides with them. A hurt house keeps each while the cell it stands on
(its `anchor`: the roof under the chimney, the wall over the door) stands and has something to hang
from.

## What is fitted to a building

In the browser a building is finished in full (`Finish::Full`): besides its chimney and porch it has the parts
that keep it from being a box. The Quest draws it plainly (`Finish::Plain`). They are drawn only, as the
chimney is: rounds, soldiers and vehicles pass through a balcony.

- **Windows** (`openings.rs`, `Glazing`): bars dividing the pane, a sill, and on old houses a board over it. Each
  kind has a few ways to divide a window, and a building keeps to one of them.
- **The roof's edge** (`eaves.rs`, `Outline`): a gutter under each level eave with a downpipe at the corner, two
  where the eave is long; round a flat roof a low parapet capped with sheet metal.
- **The roof** (`fittings.rs`): caps along ridges and hips, a slab and flue on the chimney and often a ladder up to it,
  vents along the ridge of flats, public buildings and halls, lanterns on a barn, and on a big flat roof boxes and
  fans (on flats the head of the stairs).
- **The front**: a step at the door; a canopy over the doors of terraces, flats, villas, public buildings and halls;
  a plain house has a porch, a canopy or neither. A shop has an awning the length of its panes and a sign over it,
  where the wall is tall enough.
- **Balconies**, on flats: up every second or third column of windows from the second storey, on one long side
  or both, each round a window with a door beside it.

Which of these a building has, and the colours of its sheet metal, panels and sign, come from a number worked out
from its footprint (`seed_of`), so it is the same drawn whole and drawn hurt. A part says how far off it is still
drawn (`DetailQuad::level`): balconies, roof boxes and chimneys as far as the building is, ladders and
steps only from close by. On a hurt building the long ones (pipes, caps, gutters, awnings) come in short
pieces, each with an anchor of its own, so a hole takes only its own stretch.

## Colours and a style for each building

Every building has a **seed** (`building_seed` in `crates/worldmesh/src/buildings/mod.rs`): a whole
number from 1 to `SEED_MOST` hashed from its tile and its index in it, the same on every client and
every time the tile is drawn. Everything below is drawn from it, so no two houses of a street need be
alike, and none of it costs a vertex, a draw or a texture. The browser reads it through
`building_styles` (`buildingColors`, `buildingSurfaces` in `render/buildingmesh.ts`).

**What the map says comes first.** The importer reads `building:colour` and `roof:colour` (`#rrggbb`,
or a name: red is falu red, yellow ochre, white the off-white of linseed paint) into `Building::paint`,
wall and roof each on its own, and `building:material` (or `building:cladding`) and `roof:material`
into `Building::clad` as a `CLAD_*` and a `ROOFING_*` (`crates/osm-import/src/finish.rs`). Few
buildings carry them. In France the roof's colour comes from the aerial photo where the map says
nothing. A material decides the pattern whatever the colour: a dark red house of `wood` is boarded.

**What the map leaves out, the client picks:**

- **Wall and roof colour**, each by its own draw from the seed, from the palette of what the map says
  the building is made of (`clad_colors`, `roofing_colors`), else of its kind (`kind_colors`).
- **How it is built.** A house the client painted may be built more than one way in a colour
  (`house_surfaces`): a red one now and then lap-boarded, a white one in upright boards or rendered. A
  map's colour that no palette has is boards on a wooden kind, and brick or render by its colour on the
  rest. A hall's profiled sheet is drawn with the upright-board pattern.
- **Trim**: the window frames, the boards along the roof and the porch are white on most houses and
  now and then cream, grey, dark green, oxblood or blue-grey; a frame colour too near the wall's falls
  back to white (`frame_on`). The door is tarred brown on most, or another colour. Only houses and
  their outbuildings vary.
- **A plinth**: cast concrete from the foot of the walls up 30 to 50 cm, about where the floor inside
  lies; 10 to 22 cm on what is driven into. A shelter and a bridge have none.
- **Corner boards**: a board 13 cm wide over each corner of a house with upright or lap boards, from
  the plinth to the eaves, in its frames' colour.
- **An outbuilding** is painted as the wooden house nearest it within 40 m in its tile, and roofed as it
  where both roofs are pitched, so a yard's garage and sheds match its house.

**The shader does the rest** (`wallsLook` in `engine/src/materials/walls.wgsl.ts`). Each patterned
vertex carries the seed, the foot of the walls, the plinth's height and how high the roof's edge is over it. From the seed the shader draws
the building's own tint, the width of its boards and where they start, how far the shades of its
boards, bricks or tiles spread, its mortar, and its **age**: an old house has paint gone thin
and grey in patches, a darker damp foot, moss on a tiled, shingled or felt roof (thicker on north
slopes) and rust in streaks down a sheet roof. The noise of each is worked out only near enough to
show. The boards, bricks and tiles themselves come from a baked picture for each pattern, with their relief
([RENDERING.md](RENDERING.md)): boards have a batten over each joint, brick its courses, tiles are pantiles
with their waves down the roof, sheet has standing seams.

**The corner boards are the shader's too.** A wall is cut into many faces by its windows, so
`WallRuns` (`corners.rs`) gathers a building's upright faces by the plane they lie in and joins those
that touch into runs. Each vertex of a wall carries how far along its run its two ends are, in
its uv, and the shader draws the board where the nearer end is within 13 cm. An end where the wall only
bends a little (under about 30°) is no corner. The board's colour is one of the engine's six
`WALL_TRIMS`, named by its place there in the vertex's custom x, so the shader needs no colour passed
to it.

**Soft shade** lies on a wall where the building itself shuts out the sky, worked out by the shader from
what its vertices carry: under the edge of the roof, following a gable's slope (`Outline::over` in
`eaves.rs` finds the edge over a piece of wall, and `parted` cuts the piece where that edge turns), and in
an inner corner, where another wall stands out in front of this one (`Run::inner`). A flat roof with a
parapet shades nothing. The foot of a wall is shaded too ([RENDERING.md](RENDERING.md)).

A hurt house is drawn with the same style, keeping its seed, plinth, trim, pattern and shade, and its corner
boards: its walls' runs are those of the house as it stood whole, so the edge of a hole is no corner.

## Graveyards

A cemetery or a churchyard has tombstones standing in it: in rows along its paths, or in rows of their
own where it has none. They stop a soldier and a round, so a graveyard is a place of low cover, but not
for long: one round, a blast near enough or the first vehicle that drives into it breaks a stone.
They are the tiles' `graves` layer (`Grave`, `GRAVE_*` in `crates/shared/src/world.rs`).

`osm::is_graveyard` reads `landuse=cemetery` and `amenity=grave_yard`, both also mown grass
(`COVER_PARK`). Once the tiles are built the importer stands the stones (`graves::lay`), drawing nothing
by chance but from a hash of where a stone stands. `graves::layout` works on one yard:

- **Along the paths.** Every road or path inside the yard is followed, a point every 2.8 m. At each
  point three stones stand on each side, the first 1.2 m outside the path's edge and the next two 3.2 m
  further back each, all facing the path; the front rows are stood first. This is used when at least
  15 m of path lies inside the yard.
- **In rows.** A yard without paths is filled with rows along its longest side, in pairs back to back
  2.2 m apart, an aisle of 3.6 m between pairs, stones 2.8 m apart along a row.
- **A stone stands only** inside the yard and 4 m from its edge, 0.8 m off every road and path, outside
  every building, 1 m from every trunk, not under water, inside the world, and 2 m from every plot
  already taken in this yard or another (a cemetery is often mapped twice). About one plot in six is
  left empty, and a yard gets at most 2000 stones. The rocks scattered over parks are taken away inside
  a yard.

`GRAVE_KINDS` is the one table of each kind's size; the client reads it through
`sim/tables.generated.json`.

| Kind | Share | Width | Thickness | Height |
|---|---|---|---|---|
| `GRAVE_HEADSTONE`, an upright slab with a rounded top | 55 % | 0.6 m | 0.16 m | 0.95 m |
| `GRAVE_CROSS`, a stone cross on a plinth | 20 % | 0.56 m | 0.18 m | 1.2 m |
| `GRAVE_LOW`, a low slab leaning back on its base | 25 % | 0.84 m | 0.32 m | 0.58 m |

A `Grave` is its position and the ground under it (centimetres), its heading (`yaw`, milliradians) and
its kind; the heading is the way to its path or along its row, turned up to 0.06 rad either way.
`sim::grave_collider` makes the kind's box, turned and sunk 0.3 m so it stands on a slope. It is an
`Obj::Grave`, in a group of its own (`GRAVE_GROUP`) that soldiers and bullets meet and vehicles do not. Bots on foot go
round the stones because their navigation grid is made from the static colliders.

- **It breaks** (`GRAVE_HP`, 10) by any round that hits it, by a blast that reaches it, under a Titan's foot, and by
  every vehicle whose hull overlaps it (`vehicles::plow_trees`): a light one loses as much speed as in a fence
  (`FENCE_KEEP`), a tank none.
- **Broken** it stops nothing. It is told as a felled tree is (`OBJ_GRAVE` in `destroyed`) and stands again after
  a while where nobody sees it ([DESTRUCTION.md](DESTRUCTION.md#regrowth)).

The client (`render/graves.ts`) draws a tile's stones as one instanced mesh a kind, each tinted as a granite or
limestone by a hash of its position. A broken one lies on its face or its back, away from the blow, with the
chips and dust of a wall (`FallingTrees.shatter`). `synthetic_city` makes its first two parks graveyards, one with a path and one without, so
`fixtures/world` has both layouts.

## Fences and walls

Fences and walls stand in the way and can be broken, piece by piece. They are the tiles' `lines` layer
(`Line`, `LINE_*` in `crates/shared/src/world.rs`), which also holds the power lines
([WORLD.md](WORLD.md#fences-walls-and-power-lines) has the import).

| Kind | From OpenStreetMap | From an orienteering map |
|---|---|---|
| `LINE_FENCE`, a wire fence | `barrier=fence` | 516 Fence |
| `LINE_FENCE_HIGH`, a game fence | `barrier=fence` with `fence_type=game` or a `height` of 1.8 m or more | 518 Impassable fence |
| `LINE_WALL`, a low stone wall | `barrier=wall` | none yet |
| `LINE_WALL_HIGH`, a high stone wall | `barrier=city_wall`, or `barrier=wall` with a `height` of 1.8 m or more | none yet |
| `LINE_GUARDRAIL`, a steel guard rail | inferred down the middle of a fast divided road | none |

A `barrier=retaining_wall` is left out: a wall standing free there would look wrong. OSM maps a gate as
a node, which the importer does not read, so a wall is opened where a road crosses it, to the road's
width and half a metre more each side (`open_at_roads`). A fence is not: vehicles go through it.

### Pieces

The importer puts a point at every post, with the ground height under it. Where a line crosses a flush
deck over a cutting, the height is the deck's roadway (`bridge::flush_top`), and the client stands such
a post on its `base` (`ON_DECK` in `crates/worldmesh/src/lines.rs`); elsewhere it stands on the drawn
ground, dented by craters as it is. A guard rail whose foot would drop more steeply than 1 in 4 from one
post to the next is cut there, and a piece under 10 m left in a cutting is left out (`over_level`).

The stretch between two points is a **piece**, and a piece is what breaks.
`shared::world::line_pieces` numbers them: piece `segment` of the tile's line `line` is `ObjId { col,
row, index: line << 16 | segment }`. The server, the physics and the client all work from the tile's
lines in order, so they agree with nothing more sent, and a re-import renumbers them as it does trees.

`LINE_KINDS` is the one table of each kind (the client reads it through `sim/tables.generated.json`):

| Kind | Height | Thickness | Post spacing | Hit points |
|---|---|---|---|---|
| Wire fence | 1.25 m | 0.12 m | 3 m | 5 |
| Game fence | 2.05 m | 0.12 m | 4 m | 10 |
| Low wall | 1.0 m | 0.5 m | 3 m | 60 |
| High wall | 2.4 m | 0.6 m | 3 m | 200 |
| Guard rail | 0.75 m | 0.2 m | 2 m | 90 |

### What they stop

Each piece is a static box collider (`sim/src/fences.rs`), from 0.4 m under the ground to its top,
turned along the piece and tilted to its slope. It is an `Obj::Line`, destroyed as a tree is.

| | Wire or game fence | Low wall | High wall |
|---|---|---|---|
| A soldier | stopped | stopped | stopped |
| Bullets, sight, the camera | pass | stopped | stopped |
| A car | goes through, breaking it, and loses 5 % of its speed | stops; breaks it from about 10 m/s, keeping 60 % of its speed | stops |
| A tank | goes through, breaking it | ploughs through, breaking it | ploughs through, breaking it |
| A Titan's limbs | go through it, breaking it | go through it, breaking it | go through it, breaking it at speed |
| A blast | breaks what is near | by distance, as a house's wall | by distance |
| Rifle rounds | pass | chip it at a third of their damage | the same |
| Bots | go round | go round | go round |

- **A fence is very weak.** Its collider is in a collision group that touches nothing (`fence_groups`),
  so no rigid body meets it and neither does a query that names groups (`past_fences`): wheel rays,
  rounds, sight. A soldier's step and the bots' grid ask without naming groups, and meet it. The server
  breaks the pieces a moving vehicle's hull overlaps (`plow_trees` in `mechanics/vehicles.rs`). Had a car
  truly collided with the fence, the client's predicted car would have stopped dead on it until the
  server's correction came; this way the prediction is right but for the 5 %.
- **A wall is in the trees' group** (`TREE_GROUP`), so it behaves as a trunk does: light vehicles
  collide with it and break it with a hard enough blow (`run_down_trees`), heavy ones plough it. The
  blow is the speed the piece takes out of the car in one tick, not the car's own speed, so a car
  scraping along a wall does not knock it down.
- **A guard rail** pushes only square across its line and level (`sim::fences::RailHooks`), so a car
  slides along it past the joints between its pieces.
- **The bots' grid** shuts every cell a piece runs within 0.75 m of, and opens it again when the piece
  goes (`Physics::take_changed`).

### Breaking

`damage_object` takes health off a piece; at zero its collider goes and everyone is told in
`destroyed` with kind `OBJ_LINE`, by the same road as a felled tree, catch-up for a late joiner
included. The client keeps the broken pieces by tile (`WorldView.brokenLines`), takes them out of its
physics (`SimMotor.breakLine`), and draws the tile's lines again without them (`rebuildLines`). A post
stands while a piece on either side of it does. A live break throws splinters or lumps of stone and
dust the way the blow went and is heard (`FallingTrees.shatter`). A broken piece is mended out of sight
after a while ([DESTRUCTION.md](DESTRUCTION.md#regrowth)).

## Ski lifts

Every ski lift OpenStreetMap maps in a world (`aerialway=chair_lift`, `drag_lift`, `t-bar`, `platter`,
`rope_tow`, `gondola`, `cable_car`, `mixed_lift`, `magic_carpet`) is built as a chair lift: steel
pylons, an open station with its bull wheel at each end, a cable loop and chairs going round it. A
soldier at a station presses E beside a chair to sit on it, and rides round and round the loop until
they jump off.

### Import

`crates/osm-import/src/osm_lifts.rs` takes the lifts from the world's OpenStreetMap read, with what OSM
calls the lift (`LIFT_*`) and how many a chair carries (`aerialway:occupancy`, at most
`LIFT_MAX_SEATS`, else `LIFT_SEATS`). `assemble::lay_lifts` keeps the lifts wholly inside the world's
tiles, turns each to run uphill, and adds pylons on spans longer than `LIFT_SPAN`. The cable is
`LIFT_STATION_CABLE` over the ground at a station and `LIFT_PYLON_CABLE` at a pylon; pylons are raised,
never past `LIFT_PYLON_MAX`, until a chair's seat clears the ground by `LIFT_CLEARANCE` between them.
The forest is cleared `LIFT_LANE` either side of the line, and any building within
`LIFT_STATION_CLEAR` of either end is dropped, since it is the real station building. A lift goes in the
manifest (`Manifest::lifts`), not the tiles, since both sides need the whole of it wherever the player
is.

### Chairs on a clock

A chair is not an entity. `crates/shared/src/lifts.rs` lays out the loop (`Path`): up the right of the
line, `LIFT_GAUGE / 2` out, round the top bull wheel, down the left and round the bottom wheel, the
cable straight from pylon to pylon. Chair `i` is `tick / TICK_RATE × LIFT_SPEED + i × spacing` metres
round the loop, modulo its length, about `LIFT_CHAIR_SPACING` apart, the seat `LIFT_CHAIR_DROP` under
the cable. `client/src/sim/lifts.ts` mirrors it, and `lifts.spec.ts` holds it to the Rust through the
WASM's `liftChair`. The loop's length is worked out in f64 on both sides and rounded to the millimetre
(`clock_length`), so after months of ticks a chair is still where the other side has it.

### Riding

`mechanics/lifts.rs` (`Lifts`) runs before `Pickups` and `Vehicles`, so its use of E comes first.

- **Boarding.** E sits a soldier on the nearest free place of a chair whose seat is within
  `LIFT_BOARD_RADIUS` and no higher than `LIFT_BOARD_HEIGHT` over the ground (at a station). The rider is
  `Player::lift`.
- **Each tick** the rider's capsule centre is put `LIFT_RIDER_CENTRE` over their place on the chair,
  with no velocity. They count as crouched, look where they like and can shoot. Nobody is put off: the
  chair carries its riders round the bull wheels and back for ever.
- **Getting off.** A rider's E does nothing and is swallowed, so nothing beside the line is taken from
  the chair. A jump lets go with the cable's velocity, as do a knockdown and death. At a station they
  step onto its deck; between the pylons they fall.

A rider is replicated as a crouched soldier with `lifted` naming the chair. The client draws every chair
at the server's present tick (`Game.liftTick`), not the render tick behind it, and riders, local and
others (`LiftRiders`), sit in the `sit` clip on the chair drawn at that tick. The local rider's
prediction only acknowledges while they ride, as in a seat.

### Solid and drawn

`shared::lifts::structure` lists a lift's pylons and stations as boxes and upright posts (`Part`): each
pylon a steel tube, a crossarm, two hangers and two sheave trains; each station a concrete deck, the
bull wheel, its column and a roof on four posts. The server (`sim::Physics::new`) and the client's
streamed physics (from the manifest at the start) stand a collider for each, so they stop soldiers,
vehicles and rounds, and nothing fells them. The chairs and the cable are not solid.
`client/src/render/lifts.ts` (`LiftView`) draws the same parts through the WASM's `liftParts`; the cable
is `lines.ts`'s wire ribbons with no sag, and the chairs one instanced mesh for all lifts, placed every
frame within `CHAIR_REACH` of the eye. Nothing of a lift is drawn past the distance fog, and the wire
shader fades a wire with the fog, or a cable up a mountain stands in a cloudy sky as a blue line.

## Not done

- **Kinds.** A node names only the building it lies in. The front is found from the building's middle,
  so a long building may face the wrong road, and a garage faces the road, not its drive. Picnic
  shelters and gazebos are drawn as small houses, carports are closed garages, and `building=roof` is
  left out. A fire station is one hall with no upper floor. A station house is a public building.
- **Shelters** without a `building` tag are not imported; taking them in needs them in `osm::wants_*`
  and a `pbf::VERSION` bump. A shelter's bed and fire ring are only drawn, and the ring stands on the
  floor's height, so on a slope it may sink or float.
- **Looks.** A house's quarter and age are a hash, not the street's real age. No frieze under the eaves
  or shutters, and nobody can stand on a balcony. A house drawn from its collision triangles (one with no look) has
  no corner boards. Every lamp comes on together as it gets dark and throws no light outside.
- **Inside.** A storey is one empty room. Bots never go upstairs. On a steep site the ground shows
  through the uphill end of the ground floor.
- **Courtyards.** A yard cannot be walked into from the street: OSM's `tunnel=building_passage` way is
  drawn, but no wall is opened for it. The floor is at the lowest ground under the outline, so in a yard
  on higher ground the grass stands against the lowest windows. The synthetic world has no yard.
- **Churches.** Towers and spires (such a church is fitted as any big building, with a church's
  windows), brick in the gable ends, pointed windows, a porch. Other faiths' buildings are plain.
- **Gates.** Bots do not open them, and a gate is not shut from a seat.
- **Fences and walls.** The orienteering maps' walls; fences on the map and in the editor; rubble or
  trampled wire where a piece broke.
- **Lifts.** No queue or operator; chairs do not swing; a drag lift or gondola is drawn as a chair lift;
  bots never ride.
