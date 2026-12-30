# Vehicle kinds

One section per vehicle kind: what it is, what sets it apart to drive or to fight, and its seats and
weapons in words. What all vehicles share (the driving model, seats and cabins, lamps, damage,
flight in general, drones and the overview sheet) is in [VEHICLES.md](VEHICLES.md). The Titan has a
document of its own, [TITAN.md](TITAN.md).

The numbers are not repeated here. Each kind is one file, `crates/shared/src/vehicles/<kind>.rs`,
holding its `VehicleDef`: health, seats, crew exposure, mounts (its weapons, `crate::mounts`), the
physics `Spec`, its armour and its constants (`<KIND>_*`). The kinds are listed in id order in
`VEHICLES` in `crates/shared/src/vehicles.rs`. The overview sheet (`docs/vehicles/`, built by
`VEHICLE_SHEET=1 cargo test -p server -- writes_the_vehicle_sheet`) tabulates them all. On the
client, each kind's presentation is `client/src/kinds/<kind>.ts` and its model
`client/public/models/<kind>.glb`, built by the Blender script named in its section; a kind's paint is
its `KindLook` in `crates/looks/src/kinds.rs`. `.claude/skills/add-vehicle` is the checklist for a
new kind.

Unless a section says otherwise, a kind appears only where the map editor places it, and is skipped
with a warning where it does not fit.

## Renamed and replaced

- **The jeep** (`KIND_JEEP`, `jeep.rs`) is drawn and named as a Ford Bronco, and **the sports car**
  (`KIND_SPORTS`, `sports.rs`) as an Opel Manta. The ids, files and constants keep the old names.
- **The Roadster** (`KIND_ROADSTER`, `roadster.rs`, `roadster.glb`, `ROADSTER_*`) is the
  [Gullwing](#gullwing): a steel wedge coupé with an ordinary car's boost. The cold-gas hop and hover
  that the Roadster first had belong to the [Sentinel](#sentinel) (`KIND_SCANNER`, `SCANNER_*`).
- `KIND_AMBULANCE` is the [ambulance van](#ambulance); the helicopter is `KIND_AIR_AMBULANCE`.

## Cars and vans

All of these are `Lift::Wheels` cars driven by the model in [VEHICLES.md](VEHICLES.md): Shift boosts
the engine from its boost tank and Space is the handbrake (`Buttons::Boost`), except where noted.
Seat 0 drives; passengers fire the guns in their own hotbar (`crew_guns`). Closed cars carry their
crew behind glass (`Exposure::Glazed`), drawn see-through, so riders are seen and can be shot through
it. Every car model is built by `tools/vehicles/build_car.py -- --only <kind>`.

### Jeep

A Ford Bronco of the early eighties with its top off: a tall, short four-by-four on big tyres with a
roll bar, four seats in the open. Slow on the road, but it rides over kerbs and rough ground, and it
rolls if thrown into a hard corner at speed. It is the reference car that the physics tests are
measured against, so its numbers are kept as they are. Built by `build_jeep`.

### Army jeep

`army_jeep.rs`, `KIND_ARMY_JEEP`. A soldiers' open Wrangler: roll bars, a winch on its front bumper, a spare wheel
and a jerrycan behind, and four seats in the open. It has no gun of its own and nothing stops a round, so it lives
by its speed: it is quicker and nimbler than the Bronco, and low enough in its weight to stay on its wheels at full
lock. In a [battle](GAME-MODES.md#the-battle) one stands in each base for people to take, with its side's emblem on
the bonnet. Built by `tools/vehicles/build_army_jeep.py` in under 3,000 triangles: its louvres, bolts, seams, tread,
stitching and dials are in a [baked surface](VEHICLES.md#baked-surfaces), and its paint, lettering and wear in a
picture from the same bake.

### Sports car

An Opel Manta GT/E: a low rear-drive coupé, the quickest car on the road away from a standstill, with
four seats behind glass (the back two cramped) and its chassis about 12 cm off the ground. It skims
over water at speed (`Spec::skim`). Built by `build_sports`.

### Period cars

Ten civilian cars of 1980 to 1995, the kinds that filled a Swedish street then, at close to their real
sizes. They make up most of the traffic ([TRAFFIC.md](TRAFFIC.md)): `KINDS` in
`crates/server/src/mechanics/traffic.rs` lists each of them twice and the Bronco, the Manta, the van
and the EPA once. They differ more off the line and flat out than in anything else.

- **Shared build.** Each car's box is its real length and width and about 0.6 m tall; the glasshouse
  above it is model, with a `Solid::cabin` for rounds. Mass is the box's volume at a density chosen
  for the real car's weight. Centre-of-mass drops (`com_drop`) are set so that every one stays on its
  wheels at full lock flat out; the softer cars (the 240, the van) lean and pitch on their springs.
  Rear-drive cars spin their back wheels on a hard launch.
- **Sound.** Each has its own engine and gearing in `crates/looks/src/engines.rs`: the Saabs a turbo
  four, the van a flat four, the Omega a straight six, the rest a petrol four.
- **Paint.** Each kind comes in colours it was sold in, one picked per car.
- **Models.** One function, `build_saloon(name, c, heads, details)` in `build_car.py`, builds every
  period car from measurements read off the real car: the lower body lofted through cross-sections,
  the glasshouse with its posts painted in flush, lamps, grilles and trim as single quads a few
  millimetres off the surface (`Part.decal`), period wheels whose spokes are painted sectors, and a
  `details` hook for what is a car's own. Each comes to about 1,250 to 1,550 triangles, under the
  2,500 `car.spec.ts` allows.

### Saab 900 Turbo

`saab_900.rs`. A three-door with a wraparound windscreen and a clamshell bonnet. Its turbo wakes late,
and then it is the fastest of the period cars flat out.

### Saab 9000

`saab_9000.rs`. A big, quick turbo hatchback with dark cladding along its sills and fog lamps in its
bumper.

### Volvo 240

`volvo_240.rs`. The brick: a heavy, softly sprung estate, slow away, with roof rails and tall lamps up
the tailgate. The police car is built on it.

### Volvo 740

`volvo_740.rs`. A square saloon, mid-pack in everything.

### Golf GTI

`gti.rs`. A light hot hatch, the quickest of the everyday cars away, and one of the two cars light and
quick enough to skim over water.

### VW Transporter

`transporter.rs`. A flat-fronted two-tone van with its engine under the back floor and seven seats:
driver and passenger over the front wheels, two by the sliding door and three on the back bench. The
slowest of the period cars away. The ambulance and the police van are built on it.

### Opel Kadett

`kadett.rs`. A wedge-shaped small hatchback.

### Opel Omega

`omega.rs`. A smooth saloon with a six that cruises fast.

### Ford Sierra

`sierra.rs`. The rounded "jelly mould" family hatchback with a grille-less black nose panel.

### Ford Escort

`escort.rs`. A small, cheap, slow hatchback with a bustle back: the lightest of them.

### Gullwing

`roadster.rs`, `KIND_ROADSTER`. A flat, sharp-edged eighties coupé in bare brushed steel, two seats
behind glass under gull-wing doors, with an electric motor. Shift is a car's boost, and its rear
cold-gas nozzles puff while it is on (`THRUST_BOOST`); Space is the handbrake. It is among the fastest
cars flat out.

The doors are hung from the roof (`Hang::Roof`, made by `DoorDef::gull`) and lift up and out over the
riders' heads. Struts hold a door's weight, so on a parked car it stays where it was left; otherwise
only gravity and the car's bobbing swing it, and it is torn off as a saloon's door is
([VEHICLES.md](VEHICLES.md)). The model (`build_roadster`) carries `door_FL` and `door_FR` with their
origin on the roof hinge; `--open 1.4` previews them open, and `ROADSTER_DOOR` copies the
measurements the script prints.

### Sentinel

`scanner.rs`, `KIND_SCANNER`. A long, low, gloss-black coupé with a red scanner that sweeps across its
nose, and cold-gas lift nozzles underneath (`Buttons::Stunt`):

- **Hop.** Shift on the ground is one hop: a velocity change upward, costing a share of the air tank.
  It fires only while the car rises slower than half the hop speed, so one press is one hop.
- **Hover.** Shift held in the air levels the car and holds a slow climb that fades out near the
  ground's ceiling, the stick leaning and turning it as a helicopter's does, until the tank is empty.
- **The tank** refills on its wheels with Shift and Space released. Space is the handbrake.
- **The scanner** runs while its lamps are on (L, `FLAG_LAMP`) and it is not a wreck: one of eight
  lenses lit, two dimmer ones trailing, and a red light following, sweeping side to side in step on
  every Sentinel (`scannerAt` in `client/src/entities/presenters/scanner.ts`).

`thrust` in `crates/sim/src/vehicle/flight.rs` is the hop and hover, a function of the body, the tank
and the controls, so the driver's prediction runs it too. The tank replicates as `thrust`. Model:
`build_scanner` (a `build_saloon`), with `scanner_0..7` lenses and `nozzle_lift_N` nozzles, which
`CarModel.jets` reads.

### EPA traktor

`epa.rs`. A Swedish teenager's first car: an old boxy saloon rebuilt as a tractor, its back doors
welded shut and its roof cut off behind the front seats, a cab wall with a window, and an orange
slow-vehicle triangle. Two seats behind glass. Its gearbox holds it to 30 km/h (`EPA_MAX_SPEED`), but
it keeps the saloon's big engine, so it is there in under two seconds and revs high, which everyone in
town hears. It is rear-driven, lowered onto big rims, too slow to skim, and painted old white whoever
drives it. Built by `build_epa`.

### Golf cart

`golf_cart.rs`. Two seats side by side in the open under a canopy, small wheels and an electric
motor, with a bag rack on the back: light, slow and fragile. It belongs to the golf course
([GAME-MODES.md](GAME-MODES.md)). Built by `build_golf_cart`.

### Bus

`bus.rs`. A twelve-metre city bus: a driver and twelve passengers in six rows of window seats, all
behind glass. On a world with bus lines the server drives them ([TRAFFIC.md](TRAFFIC.md)); otherwise,
or once its driver is gone, it is a big, slow car anyone can drive. It gets going slowly, needs most of
a road to turn, rams twice as hard as a car and takes half the harm from a crash. It is boarded at the
front door on the right (`board`), since its middle is out of reach from its ends, and whoever gets
off stands outside that door (`exit`). The physics box is the frame under the floor; the body above is
a weightless solid (`BUS_BODY_HALF`). `MAX_SEATS` bounds a vehicle's seat list for it. Built by
`build_bus`.

### RG-32

`rg32.rs`. A mine-protected patrol car, the Swedish army's Galten, at the size of the real one: an armoured cab
high over four big wheels. Four seats: the driver, a passenger beside them and one behind, who fire their own guns
out of the ports in its windows, and a gunner who stands in the roof hatch (`stand` on the seat's view).

- **Its armour** (`Exposure::Armoured`) stops rifles, buckshot and other vehicles' 7.62 mm guns, glass and all, so
  the three in the cab are reached only by something heavier: a 12.7 mm gun close by, an AT rifle, a cannon, a
  rocket. The gunner's head and shoulders are above the roof, in the open. The floor is its thickest plate.
- **The gun** is a 12.7 mm on a ring round the hatch, as strong as the one on the tank's roof. It turns with
  the gunner all the way round and steep enough for aircraft. It heats with each round and jams when held on,
  clearing as it cools; short bursts never jam it.
- **On the road** it is slower off the mark than a car, and wide. Its springs are softer than a car's, with a long
  travel for rough ground, and its centre of mass is low enough to keep it on its wheels at full lock.

Its doors do not open: one gets in and out as of an open car. Built by `tools/vehicles/build_rg32.py`, with its
hinges, bolts, port rims, tread and grilles in a [baked surface](VEHICLES.md#baked-surfaces). `Rg32Model`
(`client/src/render/rg32.ts`) turns its `turret` and tips its `gun`.

## Emergency services

The police car, the ambulance and the police van carry beacons and a siren. Who drives them and why is
the dispatch's ([TRAFFIC.md](TRAFFIC.md)). None is in the traffic's `KINDS`.

### Light bar and siren

- **Switching.** `Vehicle::siren` on the server, replicated as `FLAG_SIREN` in the vehicle's `flags`.
  The dispatch switches it for its own units while they are on their way. Whoever is at the wheel of a
  kind with a siren (`shared::vehicles::has_siren`) switches it with N (`BUTTON_SIREN`); it stays on
  while any player is aboard, and goes off once every player has got out, unless the vehicle is one of
  the emergency services' own.
- **Beacons.** The `Beacons` presenter (`client/src/entities/presenters/beacons.ts`) flashes the two
  lenses in turn, a quarter of a second each by the frame's clock, starting on a side picked by the
  vehicle's id so that neighbours do not flash as one, and holds a blue light over the lit one. Any
  model that is a `Flasher` (`client/src/render/lightbar.ts`) can be lit; a model's lenses are the
  nodes `beacon_L` and `beacon_R`, kept beside `body` rather than under it, because `CarWear` owns
  every material under `body`. A wreck is dark.
- **The siren** is a European two-tone hi-lo, heard from the vehicle with distance and Doppler; the
  nearest three sound at once (`SirenVoice`, told by `client_core::audible`).
- **Minimap.** A police vehicle in view is a blue square and an ambulance a red one
  (`emergencyBlips` in `client/src/blips.ts`).
- **Models.** `light_bar` and `lettering` in `build_car.py`: a black foot with a lens either side of
  the horn, and block capitals in 5 × 7 dots as flat panels. Livery colours are the model's own
  materials (`livery`).

### Police car

`police_car.rs`. A Swedish police Volvo 240 estate in white with a blue stripe and POLIS on its doors
and bonnet. It is the 240 in everything but top speed, about 15 % higher, so it pulls away as the
Volvo does and keeps pulling: faster than most traffic, slower flat out than the Saabs, the Manta, the
Golf and the Omega. Built by `build_police_car` on `volvo_240_shape()`.

### Ambulance

`ambulance.rs`. The Transporter in yellow under a white top with a red stripe and AMBULANS on its
sides, a little faster flat out than the van, with its seven seats. It does not heal. Built by
`build_ambulance` on `transporter_shape()`.

### Police van

`police_van.rs`. The ambulance's body in the police car's livery, bringing the armed squad: its first
four seats are the officers (`traffic::crew_size`). The two in front leave by their doors; the two
behind are set down beside it, since the sliding door is not one the game opens (`doors` lists the
front pair). It is slower than the police car and arrives after it. Built by `build_police_van`.

## Tracked and armoured

The tracked kinds turn on the spot (`steer_lock` 0, `turn_rate`; the Bv 206 bends instead), have the real vehicles' side
outlines for their armour, and use the heavy boost. Their crews are sealed in (`Exposure::Sealed`),
out of reach of small arms, but for the Bv 206's. Armour, modules and turrets that can be knocked off are in
[VEHICLES.md](VEHICLES.md). With nobody in the gunner's seat, the driver aims and fires the main gun.

### Tank

`tank.rs`, `KIND_TANK`. A Strv 104 (a Centurion) at its real size: a driver, a gunner who aims the
turret and fires the main gun (armour-piercing or high explosive), and a machine gunner out of the roof
hatch whose 12.7 mm gun turns either side of the cannon and lifts steep enough for aircraft and jams
when held on. The turret is a weightless solid cylinder on the ring, and can be knocked off. Model:
`tools/vehicles/build_tank.py`, measured off pictures of the real one, with a
[baked surface](VEHICLES.md#baked-surfaces) under a faint M90 camouflage and no wear. Its roof gun is the RG-32's
(`tools/vehicles/mg.py`).

### Strv S

`strv.rs`, `KIND_STRV`. A Stridsvagn 103: a turretless wedge with its gun fixed in the hull and one
seat. The driver aims by pivoting the hull and elevating the barrel (`Aim::Bore`), and fires the
tank's shells. Quicker and lower than the tank; its long glacis lies so flat that level shots skid
off, and from ahead only a plunging shot or one through the sight gets in. Model:
`tools/vehicles/build_strvs.py` (`strvs.glb`), measured off pictures of the real one, with a
[baked surface](VEHICLES.md#baked-surfaces) under a faint M90 camouflage and no wear.

### Strv 122

`strv122.rs`. The Swedish Leopard 2 with a wedge of add-on armour on its turret, at its real size:
the heaviest and best-armoured tank, with the most health a vehicle can have. Three seats as the tank:
driver, gunner on a 120 mm gun firing the tank's rounds, and a commander on the Strv 104's machine gun. It is
quicker flat out than the tank but pivots slower; its turret can be knocked off. A turbocharged V12
diesel. Not at the dealers. Model: `tools/vehicles/build_strv122.py`, its side measured off a picture of the real one
and the rest off a detailed model, with a [baked surface](VEHICLES.md#baked-surfaces) under the Strv 104's faint M90
camouflage and no wear. Its roof gun is the Strv 104's (`tools/vehicles/mg.py`). `Strv122Model` is a `TankModel`.

### Strf 90

`strf.rs`. A CV90 infantry fighting vehicle: a driver, a gunner on a 40 mm autocannon in a turret a
little left of the middle, and two troops sealed in the back. Quicker than the tank and stays upright at
full stick flat out; thinner armour all round.

- **The cannon** turns all the way round and lifts steep enough for aircraft, fires five rounds a
  second, and heats and jams when held. Q (`BUTTON_AMMO`) swaps between armour-piercing
  (`PROJECTILE_CANNON_AP`, loaded first) and high explosive (`PROJECTILE_CANNON`). The AP round bursts
  behind the plate it pierces, and on a wall punches a hole round where it strikes
  (`CANNON_AP_WALL_HOLE`), since its charge is too small to carve.
- **The ramp.** Everyone who leaves stands behind it (`exit: Some(STRF_RAMP_EXIT)`), or beside it if
  the ramp is blocked.

Model: `tools/vehicles/build_strf.py`, its outlines measured from a detailed model of the CV9040C (the
low-poly-model skill), with a [baked surface](VEHICLES.md#baked-surfaces) under a faint M90
camouflage and no wear. `StrfModel` is a `TankModel`.

### Pbv 302

`pbv.rs`. The Swedish amphibious tracked troop carrier of the 1960s: the Strf 90's four seats, a 20 mm
cannon in a small turret at the front left, rear doors (`PBV_DOOR_EXIT`), and armour so thin that the
cannon's solid slugs go through another Pbv. Its cannon fires ten rounds a second as bullets in
flight (`Fire::Bullet`), not shells, and jams when held. It is nearly as quick as the Strf 90.

#### Swimming

It floats. `Spec::swim` (a `Swim`: draft, speed, thrust and turn rate afloat) hands it to `swim` in
`crates/sim/src/vehicle/water.rs` instead of sinking it, as `wade` would:

- **Buoyancy** lifts it by the share of its draft that is under, so it rests at its draft and rides
  the waves.
- **Afloat** (its tracks off the bed) the tracks paddle it slowly, ahead and astern, the water takes
  out its sideways drift and the stick sets its yaw rate, on the spot too. A broken track paddles
  nothing.
- **In the shallows** the tracks reach the bed and the usual wheel physics drives it out, with less
  grip the deeper it is. A bank too steep to climb on land is too steep to leave the water by.
- **Drag** takes speed over its swimming speed off within a second or two, so it enters the water no
  faster than it swims.

It is a function of the body, the controls and the tick, so the driver's prediction swims with the
server. A wreck fills and sinks.

Model: `tools/vehicles/build_pbv.py`, with a [baked surface](VEHICLES.md#baked-surfaces); `PbvModel` is a
`TankModel` in one plain dark grey-green coat, with no camouflage and no wear. Its rear plate is drawn 0.23 m
ahead of the outline it is struck on, as that reaches back to the guards behind the tracks.

### Bv 206

`bv206.rs`. The Swedish army's tracked carrier, here a military ambulance: green, with red crosses, and no
beacons or siren. It is two cars with a joint between them, both on driven tracks, and it steers by bending
there ([built of two](VEHICLES.md#built-of-two)): it cannot turn on the spot, but follows its own front car
through a curve, one car nodding after the other over rough ground, and bends less the faster it goes.

A driver and a medic sit in front, each by a [door](VEHICLES.md#doors) of their own, and four more in the ward
behind, by the one at its back, which goes with the rear car as it bends. The front car's rear doors and the one on the ward's right are
only drawn: they do not open. The crew are seen through the windows,
and its plastic bodies stop no bullet, so they are hit through those too. It carries no weapon. It [swims](#swimming) as the Pbv 302 does, steering by its bend. In a
[battle](GAME-MODES.md#the-ambulance) it heals the soldiers of its side; elsewhere riding in it heals nobody.
Model: `tools/vehicles/build_bv206.py`, with a [baked surface](VEHICLES.md#baked-surfaces).

### AMV XA-361

`amv.rs`. An eight-wheeled amphibious armoured mortar carrier after the Patria AMV with the AMOS
turret, true to size. A driver, a mortar operator and a rider, sealed in, leaving by the rear door.

- **Driving.** Its first two axles steer (`Spec::steer_axles`), the second by its share of the lock
  (`Spec::steer_share`) so that every wheel rolls round one point, which turns it tighter than its
  length suggests. Heavy, quick to 50 km/h and flat at full lock. It pushes over the trees
  and garden walls in its way, as the tanks do. Its run-flat wheels cannot be shot
  off and it does not tow (`car_wheels: false`); its turret is a `Role::Part`, so it stays on.
- **Swimming** as the Pbv does, on water jets, swinging round more slowly for its length.
- **Twin mortar.** The operator lays two 120 mm tubes exactly as the [field mortar's](#field-mortar)
  gunner does (`Aim::Lob` with its own `Dial`), turning the turret faster. Holding the trigger fires
  one tube, then the other a third of a second later (`Muzzle::Twin`); both reload three seconds after
  the last round (`Refill::Reload`), showing `TURRET_EMPTY` meanwhile. The bomb
  (`PROJECTILE_AMV_BOMB`) reaches as far as the field mortar's, 300 m, and bursts a little smaller.

The turret turns about the middle of its ring (`AMV_GUN_PIVOT`), and the tubes elevate on trunnions in its face,
`AMV_TRUNNION_AHEAD` of that (`Muzzle::Twin`'s `ahead`).

Model: `tools/vehicles/build_amv.py`, with eight wheels (`pivot_FL2`/`FR2` steer) and a
[baked surface](VEHICLES.md#baked-surfaces), in the Pbv 302's coat. `AmvModel`
(`client/src/render/amv.ts`) is a `CarModel` that is a `LobGun`, sharing the mortar's camera rig and
landing mark.

### HIMARS

`himars.rs`. A six-wheeled armoured truck with a pack of six guided rockets on its back, after the M142,
true to size. A driver and a gunner sit side by side in the cab, sealed in; the driver has no weapon and the
gunner cannot drive, so someone alone stops and swaps seat.

- **Driving.** A lorry with every wheel driven and the front pair steering, slower than a car and slow to
  gather speed. Its run-flat wheels cannot be shot off (`car_wheels: false`).
- **Raising the pack** (`Aim::Launcher`). It lies flat over the back until the truck stands still and the gunner
  holds aim. Then it rises, and once it is clear of the cab it swings round to where they look, all the way
  round. Let go, or drive off, and it comes back round and folds. It fires only while it is up.
- **Rockets.** Each leaves along its tube (`Muzzle::Pack`, `Fire::Guided` with no pitch of its own) and the gunner
  [flies it from its nose](#guided-missile), so the truck has one in the air at a time. The pack stays up
  meanwhile unless the truck drives off, and the gunner is back at it when the rocket is gone. Some while after
  the last one fired the whole pack is new (`Refill::Reload`). The rockets left are sent as
  `Arms::bombs`. The pack can be shot out (`Part::Breech`); rounds meet it as a cylinder on its ring, so the far
  ends of a raised one cannot be hit.

Model: `tools/vehicles/build_himars.py`, with a [baked surface](VEHICLES.md#baked-surfaces). `HimarsModel`
(`client/src/render/himars.ts`) is a `CarModel` that lays the pack and the two rams that lift it, and takes away
the lid (`cell_1` to `cell_6`) of each tube that has fired, by which the presenter knows to draw the fire at its
mouth and the blast behind. The gunner's camera keeps its height behind the pack however far up they look.

## Towed guns

The field mortar and the Pak 38 are unpowered carriages (`body.towed`) with one gunner on the mount.

#### Hitching and towing

A driver in seat 0 of a car with wheels, stopped or nearly, presses H (`BUTTON_HITCH`) to hitch the
nearest free, empty gun within reach of the car's rear tow point, and H again to let it go (`hitch` in
`crates/server/src/mechanics/vehicles.rs`). The gun follows through a Rapier spherical joint with
contacts off (`hitch` in `crates/sim/src/vehicle.rs`), swinging on corners and pulling on the car. The
towing eye is wherever the kind's `Spec::tongue` puts it. A towed gun cannot be boarded or fired
(`Need::Untowed`) and is drawn folded for travel (`TURRET_STOWED`). A wrecked car or a respawn lets it
go. The snowmobile pulls one up slopes no car can.

### Field mortar

`mortar.rs`. A towed heavy mortar on a two-axle carriage, after the Haubits 77 in looks, with a bomb
that lobs high and bursts where it lands, wider and harder than a tank shell.

- **Aiming.** The mouse sets the bearing, which the mount follows slowly, cranked by hand. W and S walk
  a range dial (`Aim::Lob` with a `Dial`, `crate::mounts`), and the barrel rises or falls to the high
  lob that lands the bomb at that range on level ground (`Dial::pitch`). A ring and a beam on the
  ground mark where a bomb fired now would land (`MortarArc`, `client/src/arcs.ts`), and the HUD shows
  the range. The range dial exists because mapping the mouse's pitch onto the elevation made every
  shot a matter of trial.
- **Firing.** A long reload; the carriage is shoved back and the barrel kicks.

#### Laying from above

Holding aim lifts the view high over a mark on the ground, looking almost straight down, with the
gun's bearing up the screen. The mouse moves the mark rather than the look, kept within the dial's
range (the `mortar` rig in `client/src/cameras.ts`). `layTube` in `client/src/sim/lob.ts` works out
the elevation that lands on the mark, allowing for the mark's height and the muzzle moving as the tube
rises, and sends it as the input frame's pitch; with aim held (`BUTTON_ALT`) the server lays the tube
to it, clamped to the dial, and sets the dial to match. Let go and the view swings back behind the
gun, the dial keeping the range just laid.

Model: `tools/vehicles/build_guns.py` (`turret`, `gun`, `recoil`), drawn by `MortarModel`
(`client/src/render/mortar.ts`), which folds it for travel. Not done: a towing driver's prediction
holds the gun as a static solid, so the joint's pull is not predicted and the car is pulled back on
reconciliation.

### Pak 38

`pak.rs`. A towed 5 cm anti-tank gun: towed as the mortar is, but by the end of its trails, so it
travels muzzle-last, and fired like a tank. The look lays it within the carriage's traverse and
elevation (`Aim::Mount`), and it fires the tank's shells with the tank gunner's sight. A shield across
the front stops rounds aimed at the gunner from ahead; it does not turn with the traverse. Model:
`build_guns.py`; `PakModel` (`client/src/render/pak.ts`).

## Aircraft

Fixed-wing kinds fly on `Lift::Wing`, rotary ones on `Lift::Rotor` (the rotor model is in
[VEHICLES.md](VEHICLES.md)). Their pilot's client predicts them with the same Rust through the WASM.

### Camel

`plane.rs`, `KIND_PLANE`. A Sopwith Camel F.1 at its real size, 8.5 m across: a one-seat fighter whose pilot
sits in the open, flies, fires the forward guns and drops bombs. Wood and canvas: its health
takes a few 20 mm rounds, and it takes 3.4 times a car's crash damage, so flying into anything at
speed is the end of it, though a normal landing is not. Give it a straight, flat run of about 80 m to
take off along.

- **Controls.** Space and Shift are the throttle (Shift is the blip switch, which cuts the engine and
  brakes on the ground). The mouse steers: the plane points its nose, and so its guns, at a look close
  by with a gentle bank, and banks hard into a turn towards one further off. W and S push the nose
  down and pull it up, A and D roll; each takes its axis over from the mouse while held. A "STALL"
  warning blinks near the stall speed.
- **Forward guns.** Two 20 mm cannon on the cowling, the Pbv's round (`pbv::CANNON`), fire in turn
  along the nose (`Aim::Fixed`, `Muzzle::Turns`), heat and jam.
- **Bombs.** C drops one from the belly rack (`Fire::Drop`), only above a minimum height (`Need::Height`). A
  bomb leaves with the plane's speed and bursts on what it meets. The pilot sees its fall as a ribbon
  ([VEHICLES.md](VEHICLES.md), the bomb sight). The rack holds four and gets one back every 30 s, in the air
  or on the ground (`Refill::Regrow`), but in a world with [airfields](GAME-MODES.md#the-airfield) only
  standing on an apron.
- **On the ground** it sits back on its tail skid with its nose up, as `Spec::tail_up` hangs the rear wheels
  higher in the hull than the main pair.
- **Sound.** A buzzy rotary whose note follows airspeed and throttle, a propeller beat, the wind in the
  wires, and the blip switch's cut.

Model: `tools/vehicles/build_plane.py`, built to numbers measured off a drawing, with a
[baked surface](VEHICLES.md#baked-surfaces) and its paint in its picture of colours: olive over linen, bare
metal round the engine and stripes on its rudder. It has no rings: in a battle its side's emblems lie on the
top wing, under the lower one and on the fuselage (`looks::emblems`). Its nodes are `prop` (with the engine,
which turns with it), `gun_L`/`gun_R` on their muzzles, `aileron_L`/`aileron_R` and `aileron_L2`/`aileron_R2` on
the two wings, `elevator`, `rudder` and `bomb_1..4`. `PlaneModel` (`client/src/render/plane.ts`) moves them all,
and a two-seater's ring gun, `turret` and `gun`.

#### How a plane flies

`wing` in `crates/sim/src/vehicle/flight.rs` adds the air on top of the wheels each tick, reading the
kind's `Airframe` (`Spec::airframe`: thrust, drag, stall, level and cruise speeds, turn rates, the
most the wings pull, and `floats` for a seaplane). What all aeroplanes share stays in the `PLANE_*`
constants: the autopilot, the throttle settings, the ceiling and the turn back from the world's edge.

- **Thrust** along the nose by throttle and engine condition, fading out under the ceiling.
- **Lift** along the body's up axis. Below the speed at which the wings carry it fully, a slow plane
  must raise its nose to stay up, and below the stall the lift fades and the nose drops towards where
  the plane is going. Diving out of it recovers.
- **The fin** kills sideslip; **drag** goes with the square of the speed.
- **Controls** set a wanted angular velocity that the body follows, scaled by the square of the
  airspeed. The mouse's look is turned into a direction for `point`, and the keys override an axis
  while held.
- **Pointing and turning.** Close to the nose `point` turns it straight at the look with pitch and
  rudder, as quickly either way, and banks only in proportion (`PLANE_POINT_*`), so a small correction
  does not roll the sights off a target. Further off it goes over to `autopilot`, which banks into a
  turn and pulls once banked.
- **Nobody aboard**: no thrust, and the autopilot holds it in a gentle glide down.
- **The edge**: near where the world's land ends (`sim::edge`), which need not fill its square, the autopilot
  takes the controls and turns it back (`PLANE_EDGE_MARGIN`).
- **On its wheels**: rolling with its tail up it goes where the front wheels are steered, as if the pilot held it
  straight with the rudder, and the brakes ease off as the nose drops, so it lands and stops without going over.

#### Loops

The Camel, the Spitfire, the Pe-2, the seaplane and the [Ion](#ion) loop, by mouse or (the planes) by holding S.

- **The look is a frame of its own** (`aviator` in `client/src/cameras.ts`): the mouse turns it about
  the screen's own axes, so pulled back far enough it goes over the top, and its top leans after the
  aircraft's roll. What is sent is still the look's world yaw and pitch (the input's pitch is freed
  from a view's usual tilt, `InputController.setFreePitch`).
- **The autopilot loops for the mouse** (`may_loop`, asked for by `point`): a target behind and above
  is pulled through rather than turned flat, without waiting for a bank or easing off near the stall.
  The edge turn-back, an empty plane's glide and the loitering drone still turn flat.
- **Levelling governs turns, not loops** (`level_weight`): wings are held level and within the bank
  limit in a turn, and that fades as the plane rolls past its side or the look climbs far up the sky;
  upside down near the top of a half loop it rolls upright.
- **S on its own** levels the wings only while the plane is more than half upright, so holding it
  flies a clean loop. A slow plane that pulls up stalls out of the top: the throttle carries it round.

### Spitfire

`spitfire.rs`, `KIND_SPITFIRE`. A one-seat fighter at its real size, flown exactly as the Camel, faster
and tougher. It pitches and rolls a little more slowly, so the Camel still turns inside it. Its pilot sits
behind glass, and it takes the same run of about 80 m to take off along. In a battle one stands in each base
for people ([GAME-MODES.md](GAME-MODES.md)).

- **Cannon.** One 20 mm in each wing, firing in turn, toed in to cross 100 m ahead of the nose
  (`Aim::Converge`, `SPITFIRE_GUN_CONVERGE`): closer or further than that its rounds pass either side of the
  sights. They heat and jam as the Camel's do.
- **Bombs.** The Camel's rack and sight, under the belly.
- **On the ground** it sits back on its tail wheel, as the Camel does on its skid.
- **Its wheels fold away** outwards into the wings well clear of the ground and come down again for a landing
  (`looks::gear`). That is only drawn: the physics has them out all the time.
- **Sound.** The Merlin's V12, with its supercharger's whine and a crackle as the throttle shuts.

Model: `tools/vehicles/build_spitfire.py`, from a downloaded one (`CREDITS.md`), whose air force's rings and fin
flash it paints over: outside a battle it is plain camouflage, and in one it wears its side's emblems
(`looks::emblems`). Its nodes have the Camel's names, with `gear_L` and `gear_R` under the wings, hinged
where they fold; `SpitfireModel` extends `PlaneModel`.

### Pe-2

`pe2.rs`, `KIND_PE2`. A Petlyakov Pe-2 at its real size, 17 m across: a light bomber with two engines, a pilot
and a rear gunner. It flies as the other planes do, about as fast as the Camel flat out, but turns and rolls
far more slowly than the Spitfire and takes much more to bring down. It wants about 20 m clear to stand in and a
straight, flat run of 120 m to take off along.

- **Bombs.** Twelve of the Camel's: four under the wing roots and eight in an open bay in the belly. Held, C
  drops four a second, so a full load falls in a line some 130 m long at cruise. One comes back every 10 s, as
  the Camel's do. The bomb sight and the ribbon are the Camel's.
- **Nose guns.** Two 20 mm firing in turn straight ahead, more slowly than the fighters'.
- **Rear gun.** The seaplane's machine gun behind the canopy, which rests over the tail and swings 120 degrees to
  either side of it (`PE2_REAR_YAW_LIMIT`), so never through the canopy. Its
  gunner sits facing the tail, their own rifle put away (`SeatView.astern`).
- **Its engines** are one part in two places: what hurts either is felt in both, and either shot out stops the
  plane. Its wings come off outside them.
- **On the ground** it sits back on its tail wheel, as the Spitfire does, on softer springs: its wheels are wide
  apart under a thin body, which stiff dampers would rock.
- **Its wheels fold away**, the main legs back into the engines' nacelles and the tail wheel into the tail, and
  doors shut over them (`PE2_GEAR` in `looks::gear`). As the Spitfire's, that is only drawn.
- **Sound.** Two V12s a little out of step, lower than the Spitfire's.

Model: `tools/vehicles/build_pe2.py`, built to numbers measured off pictures, with a
[baked surface](VEHICLES.md#baked-surfaces) and its camouflage in its picture of colours. Its nodes have the
Camel's names, but `prop_L`/`prop_R` and `rudder_L`/`rudder_R` for its pairs, `bomb_1..12`, and `gear_L`,
`gear_R`, `gear_tail` and their doors under the hull. `Pe2Model` extends `PlaneModel`.

### Transport plane

`cargo_plane.rs`, `KIND_CARGO_PLANE` (`KIND_TRANSPORTER` is the VW van). A high-winged transport with two turboprops at its
real size, 24 m across and 27 m long, in plain olive with a dark nose. It has no weapons. It exists to
[drop a squad by parachute](GAME-MODES.md#the-air-drop): its hold takes a Strf 90 and a PBV 302 one behind the other, and its
tail opens as a ramp ([VEHICLES.md](VEHICLES.md#a-ramp)).

- **Flying.** As the other planes do, but slow to turn and to roll. It stands level on a nose wheel, which steers it, and
  takes off with its load well within an airfield's strip.
- **Seats.** Seven: the pilot, two for whoever rides along, and the four riflemen's behind them. In an army's only a bot
  flies it; one placed in the map editor anyone can fly.
- **Being shot down.** Its engines, tanks and wings are hurt as the Pe-2's are, and it takes more. What is in the hold goes
  down with it.
- **Its wheels fold away**, the main legs into the fairings on its sides (`CARGO_PLANE_GEAR` in `looks::gear`).
- **Sound.** Two turboprops, a steady whine under eight broad blades each.

Model: `tools/vehicles/build_cargo_plane.py`, built to a three-view, with a [baked surface](VEHICLES.md#baked-surfaces). The hold
is modelled inside, with its floor and walls. Its nodes have the Pe-2's names, and `ramp` and `ramp_upper`. `CargoPlaneModel`
extends `PlaneModel`.

### Seaplane

`seaplane.rs`. A two-seat biplane of the 1920s on twin pontoons, flown exactly as the Camel and with its
guns and bombs, heavier, slower, tougher and a little less agile. It is an amphibian: small wheels beside
the pontoons let it use a road. Placed over open water it starts afloat, otherwise (or on ice) on its
wheels.

- **Rear gun.** The gunner behind the pilot has a 7.92 mm machine gun on a ring that turns all the way round but
  holds fire near the nose, where the pilot's head is (`Need::Clear`).
- **On the water** (`float` in `crates/sim/src/vehicle/floats.rs`, run before `wing` over open water):
  the pontoons carry it at their draft and ride the swell; their drag grows with depth and speed until
  the wings lift them out, which makes the take-off run from water longer than from a road. A water
  rudder turns it, slowly at a standstill; Shift brakes. Afloat counts as on the ground for the engine
  and the bomb rack, whose height is measured over the water's surface (`Physics::water_surface`).
- **Landing** level and slow runs it out on the water; a hard arrival costs speed and tips the nose
  in. One that buries its fuselage or ends on its side fills and sinks.
- **Shallows.** The wheels meet the bed, so it taxis up a beach.

Model: `tools/vehicles/build_seaplane.py`, with the Camel's node names and the ring gun's; `SeaplaneModel` extends
`PlaneModel`. `KindFx::keel` tells the client how deep its pontoons reach for wakes and spray.

### Helicopter

`heli.rs`, `KIND_HELI`. The gunship, an MD 500 Defender at its real size: skids, a five-blade rotor and
a rocket pod on each side, its only weapons. Two sit side by side behind armoured glass: the pilot on the
right, who flies it on the rotor model with the collective lever (`Buttons::Collective`) and fires the
pods in turn, and one beside them with nothing to fire, who looks round as a passenger does. Flight, the
searchlight under its nose and leaving the controls are in [VEHICLES.md](VEHICLES.md). Model:
`tools/vehicles/build_heli.py` imports a ready-made low-poly MD 500 (`tools/vehicles/md500/`, CC-BY,
credited in `client/public/models/CREDITS.md`). Its meshes, its glass, its cabin's inside and both its
pictures (the camouflaged airframe and the cabin) are kept as they are; only the pilot's stick is taken
out, for the game's own. Every gunship wears those pictures as they are, with no coat of its own and no
weathering over them; both clients draw them.

### Air ambulance

`air_ambulance.rs`. An EC135 in Swedish ambulance yellow and green chequers: skids, four blades, a fan
in its fin, a pilot (front right) and three passengers behind glass. It has no guns, and its
passengers' own are put away (`crew_guns: false`). It does not heal: it fetches people quickly.

On the gunship's rotor model with its own tuning: faster in level flight, climbing less
hard, with its blades losing their bite sooner as the air comes down through them (`pitch_flow`).
Autorotation needs the lever all the way down. It is drawn at its real size, so its engine housing,
tail boom and fin are solids beside the hull box and its tail meets houses and rounds; the rotor is
drawn only, so leave it clear when placing it. The client asks the data, not the kind, whether
something is a rotorcraft (the `rotor` row of the generated table, `isRotorcraft`). Model:
`tools/vehicles/build_air_ambulance.py`; `RotorModel` (`client/src/render/rotor.ts`) is the base of
every helicopter's model.

### Huey

`huey.rs`. An army utility helicopter after the UH-1D at its real size, in the Swedish army's olive green:
three crowns and ARMÉN on its boom, a black nose against glare and a yellow band before its tail rotor. It
carries six: a pilot (front right), a door gunner in the open right-hand cargo door, one beside the pilot
and three on the bench across the back of the cabin. The left-hand door is shut. The two in front sit
behind glass, and the passengers' own guns are put away (`crew_guns: false`).

It flies on the rotor model with its own slow-bladed tuning (`FLIGHT`), answering the controls more slowly
than the gunship; its long tail rotor can be shot away, and then it spins. It has a searchlight under the
nose. Its hull box is the cabin alone; the roof, the engine housing, the boom and the fin are solids beside
it, which rounds and houses meet. The rotor is drawn only, so leave it clear when placing it. The map
editor places it.

- **The door gun** fires the tank roof gun's rounds, and heats and jams as it does. It cannot swing
  through the cabin, so its arc is laid about the right side (`Aim::Mount { centre }`, −π/2): from
  near the nose round to near the tail, and well down, for shooting from a hover or a banked orbit.
  The gunner sits inboard of it on a stool that hangs on the gun's post and swings with it. The post stands
  in the middle of the doorway, so that their legs clear it at both ends of the arc.
- **A lone pilot** can switch to the gun (R); the helicopter holds itself in a hover meanwhile.
- **In a battle** each army has one, flown by bots, which brings a squad and then supports the fight ([GAME-MODES.md](GAME-MODES.md#the-huey)).

Model: `tools/vehicles/build_huey.py`, traced from a three-view drawing. Its rivets, seams, louvres,
hatches and rubbers are in its [baked surface](VEHICLES.md#baked-surfaces), with a third picture of its
colours, markings and wear. `HueyModel` (`client/src/render/huey.ts`) is a `RotorModel`. The panes in the
roof are green and drawn matt, so that they do not mirror the sky.

## Space craft

Both fly on `Lift::Fighter` with a `Fighter` tuning, crewed behind 3 mm of alloy (`ALLOY`). Their
rounds meet only their outlines (`Role::Hit`), so a round passes through the gaps between hull and
wings; each wing (or nacelle) is a `Part::WingLeft`/`WingRight` module that can be shot off, and with
one gone the craft tumbles to the ground ([VEHICLES.md](VEHICLES.md)).

### Ion

`ion.rs`. A one-seat space fighter of our own design in the spirit of the arcade space games: a ball
cockpit with a round, spoked window, and two dagger-shaped wings on short pylons. It hovers, strafes,
climbs straight up and flies its nose to wherever the pilot looks. Quick and fragile: a few heavy
rounds bring it down, and rifles go through its thin skin to the pilot.

#### How the Ion flies

`fly_fighter` in `crates/sim/src/vehicle/flight.rs`:

- **Controls.** The mouse points the nose; the look turns with it, so it [loops](#loops). W and S open
  and close a throttle that stays where it is left (kept in the car's `tank`, so it replicates and the
  prediction restores it). A and D strafe; Space and Shift climb and sink. Fire is the blasters.
- **The engines** push the velocity towards the one asked for (the throttle's share of top speed along
  the nose, the strafe across, the climb up), firmly across and up and down and more gently along the
  nose, never harder than a set acceleration beyond holding it up. A hover with the throttle shut is
  exact, and nothing stalls.
- **Landing.** Near the ground its sink is held to what it can still brake from, so it settles
  gently onto its wings.
- **The ceiling** fades the climb out under it, as for the drones and planes. Empty or with its engine
  shot out, it falls; with nobody at the controls the throttle shuts.

#### Blasters

Four guns at the wing points fire green bolts in turn (`Muzzle::Turns`, `WEAPON_BLASTER`), toed in to
cross ahead of the nose (`Aim::Converge`, `toed_in` in `crates/server/src/mechanics/gunnery.rs`), with
the HUD's nose mark on the crossing. Round n leaves gun n mod 4 on both server and client. They heat
and jam after a few seconds held. A bolt is a mounted gun's round in flight; where it strikes, the
server sends a `shot` and the client throws green sparks. The client draws bolts, flashes and the zap
(`Effects.blasterFlash`, `VehicleSounds.blaster`) from the guns' shot counter (`PlaneGuns` in
`client/src/entities/presenters/guns.ts`).

Its engines are a turbine with a howl (`Howl` in `client/src/sound/enginesynth.ts`: two detuned
sawtooths through resonant formants). Model: `tools/vehicles/build_ion.py`, one-sided so the ball
vanishes from the pilot's seat and the window's frame stays; `IonModel` is a `PlaneModel`.

### Anvil

`anvil.rs`. A two-seat space bomber of our own design, the Ion's heavy partner: an armoured head with
the pilot under a canopy, a ribbed spine to a reactor block, and two long engine nacelles on a swept
crossbar, on which it lands. It flies as the Ion does, slower and heavier, with twice its health.

- **The pilot's blasters**, two side by side in the nose, fire bolts in turn, toed in, and jam when
  held. They stay on when a nacelle is shot off.
- **The gunner's dome** behind the canopy turns all the way round with twin blasters, lifting from
  level (never below, to clear the nacelles), and holds fire over the canopy (`Need::Clear`).

#### Torpedoes

Right mouse (`BUTTON_ALT`) fires a torpedo from the two tubes under the nose in turn, one a second at
most. It carries eight and one regrows every 15 s (`Refill::Regrow`), shown as pips over the heat bar
(the kind's `ride.rack`) and a TORP button on touch screens.

The torpedo (`PROJECTILE_TORPEDO`, burst `WEAPON_TORPEDO`) is a rocket kind named by its mount
(`Fire::Rocket { kind }`). It leaves slowly, speeds up to a third of a rocket's top speed, flies
straight without falling and bursts after 12 s. It is slow enough to dodge: it is meant for Titans,
tanks and buildings. It goes off as a shaped charge through any armour (`Shaped`, `TORPEDO_PEN_MM`),
so it never glances, and what reaches the hull is what it had to spare over the plate. Its narrow jet
throws no spall (`projectiles::spalls`). About ten leave a Titan badly hurt; one or two wreck a tank.

Model: `tools/vehicles/build_anvil.py` (`wing_L`/`wing_R` are the crossbar halves with their
nacelles, `turret` and `gun` the dome), drawn by `client/src/render/anvil.ts`; `PlaneModel` draws its
guns as blasters when its `PlaneLook` asks for `blasters`.

## Walkers

Legged kinds stand on `Lift::Walker`: a hull held up by spring legs and kept upright by a torque that a
big enough blow overpowers, after which it falls and gets up again (`walk` in
`crates/sim/src/vehicle/flight.rs`). The legs are a `Gait` on the kind's `Spec`; the walker, the hen and
the tupp share `Gait::WALKER`. They are boarded from between their feet (`boarding_point` in
`crates/server/src/mechanics/vehicles.rs`), not from the hull high above, and fall over (`Fall::Topples`)
when wrecked. Drawn legs plant their feet by two-bone IK (`Legs`, `client/src/render/legs.ts`).

### Walker

`walker.rs`, `KIND_WALKER`. A two-legged assault walker with one driver in the head and twin chin
autocannon. It walks with planted feet, takes a catching step when shoved, and a big enough blast
knocks it over. Its upper body turns within a limit of the legs to aim (`Aim::Mount`, `Muzzle::Twin`)
and it fires only while upright. Its legs are solid and can be shot away, and then it topples. Model:
`tools/vehicles/build_walker.py`.

### Hen

`hen.rs`. A giant robot hen on the walker's legs, one seat (`Buttons::Leap`):

- **Leap.** Space on the ground: one leap, a velocity change up and a little along the stick, costing
  a share of stamina.
- **Flap.** Space held in the air holds a slow climb while the stamina lasts, carrying it forward with
  W; with none left the wings spread into a glide that holds the fall to a slow sink. Let go and it
  drops. The wings keep it level in the air, so every leap lands on its feet.
- **Stamina** (the WINGS gauge) is the kind's `Spec::tank`, refilled while a foot is down and Space is
  let go; there is no ceiling, since stamina bounds the climb.
- **Eggs.** Fire lays an egg bomb from a hatch under the tail (`Fire::Drop`, `PROJECTILE_EGG`). It
  bounces and rolls like a grenade and bursts after its fuse with a plane bomb's blast, or at once if
  it meets anything fast, so one dropped from a flap is a bomb. Eggs regrow one at a time
  (`Refill::Regrow`).

`flap` in `crates/sim/src/vehicle/flight.rs` runs after `walk`; the stamina replicates as `thrust` and
the prediction resumes it. Model: `tools/vehicles/build_hen.py`, in two breeds by id; `HenModel`
(`client/src/render/hen.ts`) bobs the head, beats the wings and flicks the tail.

### Tupp

`tupp.rs`. The hen's rooster, a Hedemora (the old landrace from Dalarna): the same legs, wings,
stamina and flight, no eggs, and laser eyes. Its head follows the driver's look within a limit of the
legs.

- **The laser** (`Fire::Beam`, `WEAPON_LASER`) is held: it charges, then burns for a while out to a
  long range whatever the trigger does while the head sweeps it, then cools. It strikes ten times a
  second through a good deal of plate; a whole burn finishes anything short of a tank. A ray from
  between the eyes is tried first, then parallel rays round it, so it burns the nearest target near
  the reticle but never round a corner (`combat::beam`). It dies at once if the driver leaves or the
  tupp falls.
- **On the client.** `TURRET_CHARGING` and `TURRET_BEAM` drive `LaserEyes`
  (`client/src/render/lasereyes.ts`), which draws the charge and beam each frame; its shots always
  carry the ray's real end, where the burn is drawn and a glowing scar is left on the ground
  (`Scorchmarks`).

Model: `tools/vehicles/build_tupp.py`, with the hen's node names plus `skull` under `head`; the shared
bird shapes are in `tools/vehicles/common.py`.

### Titan

`titan.rs`. A robot about fifty metres tall with its pilot in its head. See [TITAN.md](TITAN.md).

### Skua

`skua.rs`. A one-seat machine of our own design with two forms, each a kind of its own
(`KIND_SKUA`, `KIND_SKUA_ROBOT`), which its pilot swaps with Y where it stands or flies
([folding](VEHICLES.md#folding)). The robot folds into the jet at any speed and flies on at it. The jet
folds into the robot at any speed from 20 m over the ground, and lower only when it is slow; folded
fast, the robot throws its legs out ahead and the thrusters in its feet slow it to their own speed in
a few seconds, holding it up, before it comes down onto its feet. Only the jet is placed in a world.

- **The jet** is 12.5 m long: a chined nose with the cockpit, two wings swept back, twin canted fins
  and two engine nacelles under the body with its arms stowed between them. It flies as the
  [Ion](#ion) does, heavier and a good deal faster, and lands on its nacelles. Two cannon fire in turn
  along the nose and cross ahead of it; G sends a guided missile from its back.
- **The robot** stands about 13 m tall. The nose stands on its tip as the chest with the head on top,
  the nacelles hang down as legs, the arms come out to the shoulders with a cannon along each forearm,
  and the wings fold up its back, their tips raised behind its shoulders. It stands with its feet wider
  than its hips and walks upright at a giant's pace on the [walker](#walker)'s physics, on stiffer legs
that give little under it and take a blast beside it without falling, its arms
  swinging and held out from its sides, and runs while Shift is held: nearly twice as fast, leaning into it,
  on a longer stride with both feet off the ground between footfalls and its forearms up and pumping.
  It leaps and flies a while on the thrusters in its feet, which are faster still, its knees bent and its
  feet trailing. Its body turns to where its pilot looks, and its cannon is the one on its
  right forearm: a shot brings that arm up to the aim, and it hangs again a while after the last. G
  sends a missile from its shoulders. Going over, it reaches out for the ground and its limbs swing on
  as it lands. Fallen over it fires nothing, and its legs lie limp along it. It walks on roofs as on
  the ground.

Each form keeps its own guns' heat and its own missiles, so folding is no reload; health and
damage are the machine's. A wing shot off the jet is that leg of the robot.

Both forms are plated all round with `SKUA_ARMOUR_MM` (50 mm): rifles, machine guns, autocannon (its own
included), the AT rifle and 40 mm rounds do nothing, splash does a fifth, and a tank's shell, a Carl
Gustaf or a bomb gets through. Its canopy is the weak spot: 4 mm that a rifle round goes through, on
into the pilot behind it, and a round through it does `SKUA_CANOPY_WEAK` (three) times its harm. On the
jet it is the bubble on top of the nose and its sides down to the sill; on the robot, the front of the
chest from its crotch up to its breast, placed for the body facing ahead of its legs. When it goes up,
every part of it is blown clear, leaving the burnt middle of the hull.

Model: `tools/vehicles/build_skua.py` builds one `skua.glb` for both kinds, as the jet, each moving
part a node that carries its way to where it is as the robot. Both clients draw it folding through
`client_core::fold`. The parts take turns and go round one another: the arms drop out from between the
nacelles as the hull rises, go out and forward under the wings, fold their forearms back beside them,
climb in front of the wings and come over to the shoulders turning down, and unfold at the elbow; the
legs swing down under the body, their feet sliding along the ground into place; the back slides aft
off the head and lifts, the chest stands on its tip with the head riding it, the pack slides up the
back, and the wings stand early. `build_skua.py --check` measures what
passes through what, frame by frame, from the poses the game draws. As the jet it reads as one airframe: the nacelles lie against the fuselage, their
intakes red-lipped beside the nose and raked back from the top lip, each nozzle slid
`FOOT_RETRACT` up into its shin so the two skins meet as one (it slides out as the legs unfold,
an ankle collar showing between them), the arms are stowed out of sight between them with only the
cannon showing, and the head lies on its back sunk into the back, under the spine. The canopy is seen
through (as the gunship's glass is), with a seat inside and two frame bows over it; the pilot does
not see their own. It is painted by one 2048 picture (`Paint::Modelled`: every Skua the same), baked
by `tools/vehicles/skin.py` from the colours it is built in: grey armour with red trim, panel seams,
rubbed edges, ambient occlusion and grime in its corners, slatted vents, hazard stripes on its knees,
and CAUTION and INTAKE markings. Its parts are packed into the picture's four quarters, none
crossing into another, so the Quest draws it from four layers of its own.

## Boats

Hulls that only float (`Lift::afloat`: dive and boat) start on open water and are skipped on land
or ice; a wreck fills and sinks rather than being thrown.

### CB90

`cb90.rs`, the Stridsbåt 90. The Swedish navy's fast assault craft at its real size, on two waterjets
(`Lift::Boat` with `CB90_HULL`): a driver forward, a gunner standing in an open ring behind, and two
riders on the after deck who fire their own guns.

- **Driving.** It gets onto the plane quickly and runs fast; S (or Space) drops the reversing buckets
  for a crash stop in under two lengths, the bow digging in and the hull squatting, then goes astern.
  A and D swing it round even standing still; under way it banks into its turns.
- **The driver's machine guns** are twin 7.62 mm fixed on the cockpit's front that only tilt
  (`Aim::Bore`, shown as the pintle): the boat aims them, from a camera behind them as the Strv S's
  gun is aimed.
- **The gunner's cannon** is a 25 mm gun that turns all the way round and lifts steep enough for
  aircraft, kept from depressing onto the cockpit; it heats and jams.
- **Exposure.** The crew are drawn as soldiers and can be shot; its welded aluminium stops splinters
  but not a rifle close in.

`boat` in `crates/sim/src/vehicle/boat.rs` moves every `Lift::Boat` from the body, the controls and
the tick. Its jets throw a rooster tail (`JetSpray`, `client/src/render/jetspray.ts`) and its hull a
wake ([WATER.md](WATER.md)). Model: `tools/vehicles/build_cb90.py`.

### Raft

`raft.rs`. A small inflatable river-rafting boat for two with a big outboard: a driver at the tiller
and a rider in the bow who fires their own gun, both in the open behind rubber that rounds go straight
through. It floats a hand's breadth deep, so it runs where the river is too thin for the CB90, and is
made for running rapids. It snaps round under power, and with the throttle off answers lazily.

#### In the rapids

Its handling is the `Boat` fields in `RAFT_HULL`, against which the CB90's `CB90_HULL` is the steady
boat:

- **The water turns it** (`lever`): `water_under` (`crates/sim/src/vehicle/water.rs`) feels the
  current at the bow, the stern and both sides, and the water's turning (`Water::turn`) spins the
  hull, so an eddy line comes round it.
- **It carves** (`keel`) with only a short slide into a turn, **sits down** when let off (`coast`),
  **is taken up by the current** (`grip`), **answers quickly** (`helm`), and **follows every wave**
  (`level`, `rock`).
- **It is thrown off crests** (`heave`): a wave's face lifts it at once and it flies off the back,
  slamming down and losing way.
- **It scrapes over the shallows** (`scrape`): in water too thin to float it, it keeps part of its
  drive. Its collider is an outline (`RAFT_PROFILE`) whose floor sweeps up at both ends, so it rides
  up over a ledge or the seam between terrain blocks.

Its outboard is the `OUTBOARD` two-stroke, and its drive throws a low fan of prop wash
(`JetSpray.outboard`) that bursts up as it slaps down off a wave. The model swings the outboard with
how fast the raft turns, since the helm is not on the wire (`RAFT_MOTOR_SWING`). Model:
`tools/vehicles/build_raft.py` (`motor`, `prop`); `RaftModel` (`client/src/render/raft.ts`).

### Submarine

`submarine.rs`. A small diesel-electric boat that can go under, two seats sealed in its hull.

- **The captain** drives it ahead and astern, steers by a rudder that bites only under way, and dives
  (Shift) or surfaces (Space); with neither held it holds its depth. `dive` in
  `crates/sim/src/vehicle/dive.rs` holds the depth with a force (so it is exact), fades the waves'
  heave out below the surface, keeps it level and dips the bow as it dives.
- **The weapons officer** looks through the periscope (the `periscope` rig, zoom on aim), which rises
  out of the sail while they sit there. A raised periscope gives the boat away: its lens glints
  towards whoever it looks at, beyond the fog, and at periscope depth it trails foam.
- **Missiles.** A fresh fire from no deeper than periscope depth launches a guided missile almost
  straight up out of the next loaded deck tube (`Submarines`, `crates/server/src/mechanics/submarines.rs`,
  through `drones::launch_at`). The officer then flies it from its nose; their body stays sealed in
  the boat (`Player::embodied` false), and they are back at the periscope when it ends. A tube's lid
  stands open until it reloads.
- **Protection.** Its pressure hull rings off rifles and machine guns; shells go through. The water
  stops what is fired into it a little way under (`combat::water_stop`): rounds a metre or so,
  shells and rockets a few metres, so a boat just under can be shelled and a deep one cannot.

A launch has no message: `SubmarineModel.setSub` (`client/src/render/submarine.ts`) tells one from a
tube that was loaded and is not (`takeLaunches`), and the presenter draws the fire or the sea erupting
and the smoking tube. Model: `tools/vehicles/build_submarine.py`.

### Guided missile

`missile.rs`, `KIND_MISSILE`, the missile the submarine and the Titan launch, and `gmlrs.rs`, `KIND_GMLRS`, the
HIMARS's rocket, which is faster, flies further and bursts wider: drones in all but how they fly
(`Lift::Missile`, with each one's own `Glide`). One always drives forward fast, speeding up only so quickly, and steers
skid-to-turn, pointing its nose at its flier's look with its wings level; its fins bite with its
speed, so one sent up from a deck climbs nearly straight off the tube, then pitches over towards the look. Fire sets it
off and E lets it go; it also goes off on hard contact, near a soldier, or after its motor burns out,
and is lost beyond its range. A rifle round or two brings it down. `glide` in `flight.rs` flies it
on the loitering drone's code. Models: `tools/vehicles/build_drones.py`.

## Drones

Launched from the hotbar and flown by their owner in place of their own body, which kneels where it
stood and can still be shot (`Drones`, `crates/server/src/mechanics/drones.rs`). Their numbers are each
kind's `drone_def`; how drones work is in [VEHICLES.md](VEHICLES.md). Models:
`tools/vehicles/build_drones.py`.

### FPV drone

`drone.rs`, `KIND_DRONE`. A quadcopter the size of a dinner plate with one hit point, flown by
velocity along the look (`Lift::Drone`), hovering when nothing is held, and set off by fire or on
contact.

### Loitering drone

`loiter.rs`, `KIND_LOITER`. A delta wing with a pusher prop, launched high above and behind its
pilot, always cruising along its nose and steered as a plane is (`Lift::Loiter`), with a heavier
warhead and a few rounds' worth of health.

## Winter

### Snowmobile

`snowmobile.rs`. A modern mountain sled for two riders in the open, driven as a car: the front wheels
are its skis, whose lock fades fast with speed, and two pairs behind stand in for the track. Its power
to weight takes it up slopes no car can manage, and a towed gun up steep ones; its boost really makes
it faster. It skims over open water at speed. Built by `build_snowmobile`.

### Snowracer

`snowracer.rs`. A steerable sled for two on long runners with a short steering ski and handlebars,
for the ski slopes, with a small motor under the seat so it can get about on the flat and creep back up
a piste (`Buttons::Drive`: W the motor, S the brake, Space the brake claws). Down a slope gravity
takes it about as fast as a snowmobile drives, and it flies far off every bump. It is all but
indestructible: crashes do it no harm (`SLED`), it has the most health a vehicle can have, nothing on
it can be shot out and it has no car wheels; its riders, in the open, can be shot off it. It sinks in
open water and cannot tow. Built by `build_snowracer`; the steering ski hangs from `pivot_FL` and
nothing rolls.

#### Sliding on runners

`Spec::runners` (a `Runners`, `None` for every other kind) is the skis' model (`SKI_MU_SNOW`,
`SKI_DRAG`): down a slope a sled reaches the speed at which gravity's pull, `g·(sin θ − μ·cos θ)`,
equals `drag·v²`. `on_runners` in `crates/sim/src/vehicle/flight.rs` applies the friction against the
slide while down (never reversing it, and not on the hull's up axis, or it would creep down any
slope) and the air's drag always. A sled has no coast brake and no downforce, so it leaves the ground
over a crest. In the air `fly_runners` swings its nose onto its line, levels its roll, lets the rider
turn and lean it, and holds up a share of its weight (`float`), so it sails further than it falls.
Its hull's front is swept up (`nose`) so it does not dig into a kicker. The runners slide the same on
any ground, a road included.
