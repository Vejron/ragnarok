# Vehicles

How vehicles are defined, driven, flown, predicted, boarded, shot, wrecked and washed. The kinds, one
section each, are in [VEHICLE-KINDS.md](VEHICLE-KINDS.md), the Titan in [TITAN.md](TITAN.md), and every
kind's numbers, weapons and armour on the generated [vehicle overview](#the-vehicle-overview).

A vehicle is a dynamic Rapier body that the server steps and every client draws from snapshots; the driver's
client also predicts it with the same physics. Its definition is `const` data in `crates/shared`, its physics
`crates/sim`, and its rules mechanics in `crates/server/src/mechanics/`.

## Where things are

| Path | What |
|---|---|
| `crates/shared/src/vehicles.rs`, `vehicles/<kind>.rs`, `vehicles/spec.rs` | `VehicleDef` per kind, with its `Body`, `Spec`, `Armor`, doors and mounts; `Spec`, `Lift`, `Boost`, `Drive`, `Rotorcraft` |
| `crates/shared/src/mounts.rs`, `armor.rs`, `cockpit.rs`, `station.rs` | Weapon mounts, plates and parts, the cockpit layout, the fuel station |
| `crates/sim/src/vehicle.rs` | Wheels, tracks, the slip, `CarCondition`, rams, armour strikes, springs as drawn |
| `crates/sim/src/vehicle/rear.rs` | The rear car of a vehicle [built of two](#built-of-two) |
| `crates/sim/src/vehicle/flight.rs` | The rotor, wings, drones, the Ion, legs, the boost. Water is `boat.rs`, `dive.rs`, `floats.rs`, `water.rs` |
| `crates/server/src/mechanics/vehicles.rs`, `vehicles/doors.rs` | Placing, boarding, leaving, controls, riders, knockback, crashes, rams, wrecks; doors |
| `crates/server/src/mechanics/gunnery.rs`, `armor.rs`, `combat.rs`, `projectiles.rs` | Guns on vehicles, armour, damage, shells in flight |
| `crates/server/src/mechanics/drones.rs`, `carwash.rs` | Drones, the car wash |
| `crates/server/src/mechanics/airdrop.rs`, `crates/sim/src/vehicle/canopy.rs` | Vehicles [dropped by parachute](#dropped-by-parachute) |
| `crates/client-core/src/drive.rs` | `Driver`, the prediction of the driven vehicle for both clients (`client/src/sim/driver.ts` wraps it) |
| `client/src/kinds/`, `client/src/entities/presenters/vehicles.ts` | Each kind's presentation in the browser; the `Vehicles` presenter |
| `client/src/render/car.ts`, `carwear.ts`, `tyres.ts`, `chase.ts`, `hullmarks.ts`, `cockpit.ts` | The car model, wear, tyre effects, chase camera, scars, cockpit |
| `crates/looks/src/` | What both clients draw: `kinds.rs`, `wear.rs`, `hull.rs`, `tyres.rs`, `spin.rs` |
| `crates/quest/src/` | The Quest's `wear.rs`, `spin.rs`, `tyres.rs`, `hull.rs`, `rams.rs`, `lamps.rs`, `cockpit.rs`, `wheel.rs`, `turret.rs` |

## Definitions

Each kind's `VehicleDef` lives in its own file and is listed in `shared::vehicles::VEHICLES`. Every field of
it and of its `Spec` is written out, with no `Default`; a new `Spec` field gets a named constant for the old
behaviour (`Spec::FLAT`, `Spec::BOX`, `Spec::NO_BOOST`, `Springs::FIRM`). The add-vehicle
skill is the checklist for a new kind.

- **`Spec`** is the physics: the chassis (`half_extents`, `density`, `com_drop`), wheels and springs (`tail_up` for a tail wheel), the
  engine (`engine_force`, `drive`, `max_speed`, `boost`), steering (`steer_lock`, `steer_axles`,
  `steer_fade`, `steer_time`, `turn_rate`), the hull's shape (`profile`, `sweep`, `nose`, `bow`, `solids`),
  handling (`slide`, `roll`), and the table for any other way of moving (`airframe`, `rotor`, `runners`,
  `gait`, `arms`, `skim`, `swim`).
- **`Lift`** is how it moves: `Wheels` (tracks too), `Rotor`, `Wing`, `Walker`, `Drone`, `Loiter`,
  `Missile`, `Fighter`, `Boat` or `Dive`.
- **`Body`** is how it meets the world: `ram` (how hard it rams a building, a car's being 1), `crash` (its
  share of crash damage), `belly` (a blow from below it shrugs off, m/s), `heavy` (goes through trunks),
  `tough` (its share of all harm), `fall` (how its [wreck](#wrecks) goes), `drop_y`, `legs`, `flies`, `towed`.

Vehicles fall at 9.81 m/s², soldiers at 20: the suspension is tuned round the real value.

## Folding

A kind with two forms names the other in `VehicleDef::folds` (`Fold`: the kind it becomes, how long the
fold is drawn for, the fastest it may be going near the ground, the height over the ground from which
it folds at any speed, and which of the model's two poses it is). The two are
ordinary kinds, each with its own physics, weapons, seats' views and sound, and their hull frames
coincide, so a fold leaves the body where it is.

- **The server** (`mechanics/folding.rs`, `Folding`) folds on the driver's fresh press of `BUTTON_FOLD`:
  it swaps the physics body for the other kind's with the same pose and velocity (`Physics::shift_car`),
  changes the entity's `kind`, and swaps its mounts with the other form's, kept aside. It refuses while
  the machine is wrecked, still folding, not upright, where the other form does not fit, or faster than
  `Fold::max_speed` with its middle lower over the terrain than `Fold::clear`: the Skua's robot folds
  at any speed anywhere, and its jet at any speed from `SKUA_FOLD_CLEAR` up. A wreck comes back as the
  kind it was placed as.
- **Speed is kept across a fold.** A space fighter's throttle starts at the share of its top speed it is
  making along its nose, so a robot that folds at speed flies on as the jet. A robot in the air going
  faster over the ground than its thrusters carry it (`Jets::speed`) is slowed by them at `Jets::brake`,
  unasked and at no cost of fuel, while they hold it up (`jet` in `crates/sim`, which says so with
  `THRUST_BRAKE`): a jet folded flat out sheds its speed in a few seconds before it comes down. It
  follows from the body's state alone, so the driver's prediction replays it.
- **The driver's prediction** (`client_core::drive`) is not told ahead: it learns of the fold from the
  snapshot, swaps its own body and eases the correction.
- **Drawing it** is `client_core::fold`. A `Rig` reads the model's folding nodes and each one's way from
  the one pose to the other, poses evenly spaced over its part of the fold (`fold_keys`, which the
  model's script chooses so that the parts go round one another), and a `Folder` for each machine drawn
  goes along them when its kind changes and turns the body to the guns. The legs have no way of their
  own: they swing down under the body to where they are bent, a foot that would go into the ground
  standing on it. It walks
  the robot too: each foot stands where it was put down in the world and steps in its turn to where it
  will next be wanted (`foot_half` out from the middle, wider than the hips), the legs are bent to the feet with the Titan's `bend`, the hull is drawn as much
  lower as the legs need to reach (`Told::lift`), the arms swing against the legs and are held out from the sides as it goes, above its walking
  speed (`Gait::run`, held on run) the stride lengthens until a foot leaves the ground before the other
  is down, and a shot (the
  turret's count going up) brings the gun arm up to the aim. Every leg is bent within what its joints
  allow: the hip swings forward and back and a little out, never under the other leg; the knee bends
  only forwards, about one hinge; the foot tips only so far from its shin; and no foot goes into the
  ground, while a knee that comes down to it straightens the leg along it over a quarter of a second.
  Off the ground the legs ease from where they stood into a bent pose that trails the way it
  flies and reaches for the ground as it falls, and back onto the feet as it lands. While its thrusters
  slow it (`THRUST_BRAKE`, in `Seen::flags`) its legs are thrown out ahead the way it flies, soles
  first, and its arms held out. Going over, its
  arms reach out for the ground, as far as keeps its hands off it, and the gun arm drops; past its
  gait's `fallen_up` it stops walking and its legs go limp along its body, straight when it lies face
  down. Its arms, and its legs off the ground, trail the hull as it starts to turn and swing on when it
  stops, as on a spring, so that it lands with a swing that dies away rather than dead still; only the
  robot's limbs give, and the jet's lie locked along it however it flies, low over the ground or not. Its
  ground is the static world straight under its hull (`Physics::cast_ray_static`, roofs included), in
  both clients. One first seen stands in
  its kind's pose outright. The browser reaches it through `FoldFrames` (`crates/sim-wasm/src/fold.rs`)
  and `render/skua.ts`; the Quest calls it from `world.rs`.

## Seats, boarding and riding

- **Boarding.** E (`BUTTON_USE`) boards the nearest vehicle with a free seat within `ENTER_RADIUS` (4 m) of
  its boarding point (its middle, or `VehicleDef::board`). Within `DOOR_REACH` (1.6 m) of a free seat's door
  it takes that seat. Seat 0 drives. Nobody boards while knocked down, nor boards a drone or a towed gun; a
  car of the traffic is taken only while slow, by dragging its driver out ([TRAFFIC.md](TRAFFIC.md)).
- **R** (`BUTTON_RELOAD`) moves a seated player to a free seat of the same vehicle.
- **Leaving.** E again: by the seat's [door](#doors) when slow, [bailing out](#bailing-out) when fast, else
  at once, at `VehicleDef::exit` if the kind names a spot or beside it wherever a capsule fits. A player
  who disconnects frees their seat.
- **Wire.** A seated player has a `seated` component (vehicle, seat, `step` through a door) and no `place`.
  Seats travel in snapshots, not reliable events, so they never disagree with what is drawn.
- **Client.** The seated soldier is not simulated, but its inputs are kept; the first snapshot with the
  player on foot again reconciles and replays those not yet acknowledged.

### Riding on top

Vehicles are solid to soldiers on both ends, and one standing on a vehicle rides it. After `Movement`, a
capsule 6 cm below the feet is tested against vehicles (`Physics::car_under`) and sets `Character::ride`.
Each tick `Vehicles` moves every rider by its vehicle's rigid motion over the step (`CarPose::carry`), before
`Movement`. Jumping or walking off adds the vehicle's horizontal velocity to the knock, at most
`KNOCK_MAX_SPEED` (20 m/s). The client predicts the soldier in a frame where the vehicle stands still at its
newest snapshot pose, which keeps replay exact, and `Game.ridden` draws it on the vehicle as interpolated now.

### Knockback and roadkill

`knock_players` runs after the vehicles step. A standing soldier a moving vehicle overlaps is knocked at
`KNOCK_SPEED_FACTOR` (1.1) times its speed, at least `KNOCK_MIN_PUSH`, mostly along its heading, with a hop;
under 1 m/s only outward, so a creeping car nudges people aside. From `ROADKILL_MIN_SPEED` (3 m/s) it hurts,
lethally at `ROADKILL_LETHAL_SPEED` (25 m/s), and from `CAR_KNOCKDOWN_SPEED` it knocks them down
([SOLDIER.md](SOLDIER.md)). `HIT_COOLDOWN` makes one pass one hit; riders are never hit.

### Recovery

A vehicle on its side or roof and almost still for `UNFLIP_TICKS` (3 s) is set back on its wheels. One below
`KILL_Y` goes home, its health and damage reset.

## The driving model

Everything that moves a vehicle is in `crates/sim`, run natively by the server and as WASM by the client's
[prediction](#driver-prediction): one copy.

### Ray-cast wheels

A wheeled kind is a box (or [outline](#hull-outlines)) on Rapier's `DynamicRayCastVehicleController`, a ray,
spring and tyre per wheel; the axle points right, so the rolling direction is -Z. `Physics::drive_car` turns
the controls into wheel settings each tick.

- **Engine.** `engine_force` is shared among the driven wheels. It pulls in full up to `FULL_POWER` (65 %) of
  the top speed and fades to nothing at it (`pull`). Reverse is half.
- **Brakes.** The throttle against the travel brakes (`BRAKE_PER_KG`), then reverses. The handbrake (jump)
  brakes the rear wheels, or all of a tracked kind's. With no pedal `COAST_BRAKE_PER_KG` stands in for
  rolling resistance. An empty vehicle holds its handbrake.
- **Springs.** `Spec::springs` (a `Springs`) says how stiff they are, how they are damped and how far they give.
  `Springs::FIRM` keeps a hull level; the tracked kinds ride `Springs::TANK`, or the firmer `Springs::SHORT_TANK`
  under a shorter hull, and sway on after a bump, squat as they pull away and dip as they brake. How far a hull
  sinks and sways goes by its wheels: the Bv 206 has the same ride on four a car. The softer they are, the
  further `suspension_rest` has to stand out for the same ride height.
- **At rest** a vehicle sleeps. Its springs still push on it then, so the speed they give it is cleared each
  tick, and any throttle wakes it.
- **Steering.** The front wheels turn at `STEER_RATE` (7 rad/s), straighten `STEER_RETURN` (1.5×) faster, or
  ease over `Spec::steer_time`. The lock is `steer_lock / (1 + speed / steer_fade)`. With several
  `steer_axles` the rear ones steer less so every wheel rolls round one point.
- **Planted.** The centre of mass sits `com_drop` below the box, and `DOWNFORCE_PER_KG` × v² presses a car
  with a wheel down. Full lock at 25 m/s or more tips a car over. `Spec::roll` gives back part of the roll
  leverage Rapier's wheels lose (`RAPIER_ROLL_INFLUENCE`); `Spec::slide` lets the tail go in hard turns at
  speed (`SLIDE_*`).
- **Handbrake drifts.** Held, the rear wheels keep `DRIFT_GRIP` (5 %) of their side grip. Rapier's grip is the
  share of sideways slip cancelled each tick, so even 0.3 holds firm.
- **Air control.** With no wheel down, throttle pitches and steering rolls the car (`AIR_PITCH`, `AIR_ROLL`).

### Drive layouts and wheelspin

`Spec::drive` (`Drive::All`, `Front`, `Rear`) says which wheels the engine turns; the total pull is the same.
A `Drive::Rear` car (the Volvos, Omega, Sierra, Manta, police car, vans, bus, EPA, golf cart) compares each
rear wheel's push with the load on it times `TRACTION` (1.3):

- **Spin** runs from 0 at that grip to 1 at `SPIN_SPAN` (30 %) past it, wholly below 8 m/s and not at all
  from 16 m/s (`SPIN_SPEEDS`), so a fast corner floored keeps its tail.
- **The tail comes loose.** Rear side grip falls towards `SPIN_GRIP` (0.01), the more the further the wheels
  are turned; straight, `SPIN_STRAIGHT` (a fifth) as much, so a burnout smokes but keeps its line.
- **Spinning tyres push less** (`SPIN_LOSS`, 30 % at full lock), so a donut stays put; grip returns over half
  a second (`SPIN_FADE`).

On the boost the rear-driven saloons spin round where they stand; on the throttle alone they grip. The vans
and the bus cannot spin theirs.

### The slip: spinning and locked wheels

Rapier's wheels have no spin speed, so the physics keeps one number per car on steered wheels, `Car::slip`
(`Physics::car_slip`): 0 rolling, up to 1 the driven tyres spinning, down to -1 the wheels locked. Tracks,
sleds and everything that flies or floats keep 0.

- **Spinning** is the larger of the spin past grip above and **blocked** spin: the throttle past
  `BLOCKED_THROTTLE`, the car under `BLOCKED_SPEED` (1 m/s) and gathering under `BLOCKED_ACCEL` of the pace
  its engine would give. It is pushing on a wall, a car or too steep a slope, and its driven tyres spin up
  over `BLOCKED_TIME` (0.4 s), backwards in reverse.
- **Locking.** The brake or handbrake locks the wheels over `LOCK_TIME` (0.15 s) above `LOCK_SPEED` (4 m/s),
  so a dab slows without locking. They stay locked to `LOCK_STOPPED` or until let off; there is no ABS. The
  brake locks every wheel and the front ones' side grip falls to `LOCKED_GRIP` (0.03), so the car ploughs on
  without swapping ends; the handbrake locks only the rear. A locked tyre keeps `LOCKED_FRICTION` (0.8) of
  its grip along its line.

`Steer.slip` replicates it. Both clients spin or stop the drawn wheels by it (`CarModel.setSlip`), lay marks
and smoke from it (`VehicleFx.wheelSlip`), and run the revs up with spinning tyres (`client_core::audible`).

### Boost

Every powered car, truck, tracked vehicle and powered boat boosts on run (Shift, BOOST on touch;
`Buttons::Boost`); jump is the handbrake or a boat's anchor. A full tank (`BOOST_FULL`) lasts about four
seconds with the throttle open (`BOOST_DRAIN`) and refills in about six (`BOOST_REFILL`), neither while held
without throttle. It lives in the vehicle's `tank`, replicated in `Thrust` (`THRUST_BOOST`), so the
prediction runs it; the driver's HUD shows a BOOST gauge. `Spec::boost` is a `Boost { power, cruise, speed }`:
the pull's multiplier on the boost and the shares of `max_speed` it tops out at off and on it
(`Spec::cruise_speed()`, which the traffic cruises by).

| `Boost` | Power | Top off / on | Kinds |
|---|---|---|---|
| `Boost::CAR` | ×1.8 | 90 % / 105 % | cars, golf cart |
| `Boost::HEAVY` | ×1.5 | 90 % / 105 % | bus, RG-32, AMV, tracked vehicles |
| `Boost::GOVERNED` | ×1.5 | 100 % / 100 % | EPA traktor, 30 km/h by law |
| `Boost::BOAT` | ×1.6 | 90 % / 105 % | CB90, raft |
| `SNOWMOBILE_BOOST` | ×1.8 | 100 % / 135 % | snowmobile |

Four seconds rarely reaches the higher top from a standstill: it is a ceiling reached from speed or downhill.
**Run is also a pedal:** `CarControls::driven` floors the throttle while run is held and the stick is not
pulled back, so Shift alone drives ahead on the boost, and at the cruise once it is spent. Kinds without a
boost keep what run does for them (the Roadster's thrusters, `Buttons::Stunt`). Bots and the traffic never
hold run.

### Tracks

A tracked kind has no steered wheels. It sets its yaw rate directly, ramping towards `turn_rate × stick` at
`TURN_ACCEL` while a wheel touches, and writes it back each tick because the wheels' side grip fights any
spin. It holds the rate asked for, none included, so a side slope does not swing it round.

- **End wheels.** Each track has a ray-cast wheel at the nose and the tail riding `TRACK_END_CLEAR` (0.25 m)
  over flat ground: they touch nothing on the flat and lift that end where the ground rises, so the engine
  (shared over the road wheels) pulls it up a step or a hump. They are `Springs::FIRM` whatever the road wheels are.
- **Belly.** Friction `HEAVY_HULL_FRICTION` (0.1, against 0.4), so it slides over what it touches. Its
  wheel rays skip the trees its hull goes through. The AMV, `heavy` on wheels, has both. A broken track drags (`BROKEN_TRACK_DRAG`), as hard on the
  wheels it has left as on all of them.
- **Ride heights** such as `TANK_RIDE_HEIGHT` are whole centimetres, as snapshots carry positions: a hull
  settled half a centimetre off drifted from the server over seconds of hard driving.

### Built of two

`Spec::rear` (a `Rear`) hangs a second car on a vehicle: a dynamic body of its own with its own box and
driven tracks, held to the front one by a ball joint that gives `bend`, `pitch` and `twist` radians each way
(`crates/sim/src/vehicle/rear.rs`). The [Bv 206](VEHICLE-KINDS.md#bv-206) is the one kind that has one.

- **Steering.** The stick bends it at the joint, at `turn_rate` rad/s and as far as `Rear::bend_at` its speed.
  Both cars' yaw rates are set so that neither slides sideways, so it turns only while it drives, and bending
  while it stands swings the two cars against each other.
- **One vehicle.** It has one entity, health, crew and armour. Points on it (plates, parts, the exit) are given
  in the front car's frame with the vehicle straight: `CarPose::world_point` bends those behind the joint and
  `CarPose::local_point` undoes it. A blow moves the car it lands on, and the joint the other.
- **Seats.** From `Rear::first_seat` on they are in the rear car. It is boarded from either car, by the rear one
  into a seat there while one is free, and left from the car the seat is in.
- **Wire.** `bend` is the rear car's turn against the front one, for everyone, and `swing` how fast it turns, for
  the driver's prediction. Its place and speed follow from the front car's.
- **Drawn.** The model's `rear` node has its origin on the joint and takes the bend; the names of its running gear
  start with `rear_`. Each car rolls its own wheels and leaves its own marks.

### Hull outlines

- **`Spec::profile`** is a hull's side outline, the corners of a convex shape as `[z, y]` across its whole
  width (`hull` in `crates/sim/src/vehicle.rs`). The tracked kinds have one: the plates under the nose and
  tail are what they climb on, and rounds meet its faces as they lie ([plates](#plates)). `Spec::BOX` is a box.
- **`Spec::sweep`** cuts a wheeled hull's underside up to half its height at each bumper, from `sweep` metres
  in, so a low car rides onto a kerb either way instead of ramming it. `Spec::FLAT` is none.
- **`Spec::nose`** sweeps only the front (a sled), and **`Spec::bow`** tapers the sides to a stem.

The mass, balance, placing room and exit spots are the bounding box's (`half_extents`). A round meeting a
swept end is judged as meeting that end of the box.

### Damage to the physics

`CarCondition` is what damage does to movement. The server sets it each tick (`CarCondition::of`, from
health, `damage` and parts), and the driver's client from the snapshot before each replay.

- **Power.** Below half health the engine loses power, to half at none. A hurt or dead engine,
  transmission or track cuts it further ([parts](#parts-and-crew)), and so does a dry tank
  (`CarCondition::dry()`).
- **Wheels.** With `wear = damage / 255`, a wheel toes out `TOE_MAX × wear` (0.12 rad), so the car pulls,
  and loses grip (`WHEEL_GRIP_LOSS`, `WHEEL_SLIP_LOSS`). At 255 it has come off: a `LOST_WHEEL_RADIUS` stub
  with no drive, brake or spring, and that corner drags.
- **Springs.** `springs` is what each of a tracked kind's springs has left: a road wheel shot off is part of the
  nearest axle's, so the hull sinks at that corner. The track's end wheels stay, and catch it.
- **Shed parts.** `lift` (each wing's share), `tail` and `shed` feed flight and walking
  ([parts that come off](#parts-that-come-off)).

### Breaking walls, trees and fences

- **Walls.** `sim::breach(kind, dv)` is the rule for the server and the prediction, `dv` being the speed the
  wall took out of the vehicle in one step, weighed by `Body::ram`. Under about 8.7 m/s weighed (31 km/h for
  a jeep, 10 km/h for a tank) only the cell hit chips. Over it a hole of `(dv × ram − 6) × 0.3` m (at most
  3 m) is cut, and for what drives on wheels or tracks at least wide enough for its nose plus
  `BREACH_CLEAR`. It goes on with `1 − BREACH_LOSS / ram` of its speed (half for a car, five sixths for a
  tank; `breach_velocity`). Aircraft, boats and walkers keep nothing. Every wall and piece of furniture takes
  its share, so a jeep at 54 km/h stops at about the third. Crash damage is by the raw `dv`. Bridges never
  break to what drives.
- **Trees.** From `TREE_RAM_MIN_SPEED` (4 m/s) a car hurts a tree and keeps `CAR_PLOW_KEEP` of its speed
  through one it fells; a `heavy` kind (the tracked ones and the AMV) goes through trunks as if they were not there and
  fells them at a walking pace. A tree crash hurts half as much.
- **Fences** cost a light vehicle `1 − FENCE_KEEP` (5 %) of its speed.

How buildings break is in [DESTRUCTION.md](DESTRUCTION.md).

### Driver prediction

`client_core::drive::Driver` predicts the driver's own vehicle, run by the Quest directly and by the browser
in the WASM (`crates/sim-wasm/src/predict.rs`, wrapped by `VehicleDriver`). It steps `sim` in the same world
as the predicted soldier, where the driven vehicle stands in for its snapshot solid.

- **Wire.** `drive` goes to the driver only: velocity, angular velocity, front wheel angle and a tank's yaw
  rate, which the pose lacks. So does the `swing` of one [built of two](#built-of-two). Air, boost and rotor speed come in `thrust`, wear in `damage`.
- **Reconciling.** Each snapshot with `drive` sets the body, drops acknowledged inputs and replays the rest.
  What is left becomes a drawn offset decaying at `ERROR_DECAY` (10/s); over `SNAP_DISTANCE` (3 m) it snaps.
- **Neighbours.** Up to `NEIGHBOUR_MAX` (6) vehicles on wheels or tracks within `NEIGHBOUR_REACH` (30 m),
  kept to `NEIGHBOUR_KEEP` (40 m), are simulated beside it (`Physics::set_neighbour`, `Driver::near`): set
  from the same snapshot with their speed between the two newest, their wear, and their `steer`, or the
  handbrake with nobody driving. A rammed car gives way as on the server; against a fixed solid it froze and
  was corrected by up to 0.58 m a snapshot (`a_predicted_car_shoves_a_parked_one_as_the_server_does`).
  Everything else is a fixed solid at its newest pose (`Physics::set_obstacle`).
- **Rams.** A wall the vehicle breaks is broken in the prediction that tick (`Physics::ram_buildings`), and
  the holes go to the view at once (`Physics::take_rams`, `Driver::breaches`; `WorldView.rammed` in the
  browser, `crates/quest/src/rams.rs`). The server's `Carved` then finds those cells gone. Unconfirmed after
  `RAM_PATIENCE` (60) inputs, or when the player leaves, the hole closes (`forget_rams`) and the view puts
  back what the server never named. A replay over a snapshot from before the ram is given the velocity the
  ram left, at the input it happened on. Buildings carved since the last frame are reshaped before replay.

Limits: a rider on a driven car is drawn interpolated and trails the predicted roof; spring state is not sent;
a neighbour is still drawn from snapshots, so a rammed car moves a round trip late; boarding shows the
interpolated pose until the first `drive`.

### Native and WASM agreement

Vehicle code is far more sensitive to floating-point drift than the soldier's. Scripted runs hold the native
and WASM builds together: `scripted_drive_matches_fixture`, `scripted_flight_matches_fixture` and the
`SCRIPTED_CHECKPOINTS`, `DAMAGED_CHECKPOINTS`, `DRONE_CHECKPOINTS`, `LOITER_CHECKPOINTS` in
`crates/sim/src/vehicle/tests.rs`, against "WASM vehicles drive where the native server does" and "WASM flies
where the native server does" in `client/src/__tests__/vehicle.spec.ts`, mostly to a centimetre. A swept hull
sliding on the ground drifts by centimetres over seconds, so those checkpoints have slack; in play each
snapshot restarts the prediction. A physics change that moves a run means measuring its checkpoints on both
sides.

## Guns on vehicles

`Gunnery` (`crates/server/src/mechanics/gunnery.rs`) works every `VehicleDef::mounts` row alike, never
branching on the kind. A `MountDef` names the seat that works it, its `Aim`, muzzle, what it fires (`Fire`,
with its `Pen`), cooldown, spread, recoil, rock, heat, ammunition, `needs` (`Need::Breech`) and the camera behind
it (`Eye`). Arming a vehicle is a row of data; [VEHICLE-KINDS.md](VEHICLE-KINDS.md) says what each carries.

- The gunner's look is a world direction, so a turret holds its aim as the hull turns (stabilised), slewing
  within its travel.
- **A driver alone works the turret.** A mount with a `stand_in` seat is worked by that seat while its own is
  empty: a tank's lone driver aims with the mouse while driving with W/S/A/D (`standIn`, `crewedSeatView` on
  the client). A bot alone in it does so only while it stands still, since it steers with its look
  ([BOTS.md](BOTS.md#tank-crews)).
- **The camera behind a gun** is `GUNNER_BACK` and `GUNNER_UP` from it unless its mount's `Eye` and its seat's
  `eye` (`client/src/kinds/`) both say otherwise: behind the turret of a tank or a tracked carrier it stands
  further back (`TANK_AIM_BACK`), so that a look from the side shows the wheels and tracks.
- **Shells** are projectiles (`projectiles.rs`), falling under gravity and bursting at the first thing they
  meet; a ray from the turret ring to the muzzle catches a barrel poked into a wall. They are not
  lag-compensated or predicted. `MountDef::recoil` kicks the hull back (`Physics::kick_car`), and
  `MountDef::rock` tips it away from where the barrel points (`Physics::spin_car`), so that it sways on its
  springs: the Strv 104's cannon does.
- A gun with `Fire::Shell::alt` swaps AP and HE with Q (`BUTTON_AMMO`), taking a reload; `TURRET_ALT` says
  which is loaded. A roof gun is replicated in `pintle` beside the main gun's `turret`.

## Helicopter flight

The gunship, the Huey and the air ambulance fly one semi-realistic model with their own tunings:
a collective, a cyclic, pedals and a rotor with its own speed, with ground effect, translational lift,
transverse flow, flapback, tail rotor drift, vortex ring state, retreating blade stall and autorotation, in
the wind. Its help is a real stability augmentation's: it damps rates and holds no attitude, except that the
pedals coordinate turns at speed so a mouse can fly it. It is `fly` in `crates/sim/src/vehicle/flight.rs`,
tuned by a `Rotorcraft` (`Spec::rotor`; the gunship's is `FLIGHT` in `crates/shared/src/vehicles/heli.rs`).

### Flying it

| Control | What it does |
|---|---|
| Mouse | The pedals: hovering, the nose turns to the look; above about 10 m/s it banks into the turn and keeps the nose on the path |
| W / S, A / D | Cyclic pitch and roll, rate-commanded: it **stays at the lean** it is let go at |
| Space / Shift | The collective lever, 60 % of its travel a second; it **stays where it is left** |

The rotor spins up in about 3 s and lifts off once fast enough. It hovers out of ground effect at
`HELI_HOVER_LEVER` (53 %), on less near the ground, and nothing holds the height. The tail rotor drifts it
right and the wind (about 6 m/s, gusting) carries it. Full lever climbs at about 11 m/s; nose down 25° on
about 70 % it tops out near 50 m/s. With the engine dead, lower the lever to autorotate down at about
10 m/s, flare and cushion. The HUD shows COLLECTIVE and ROTOR, which flashes LOW ROTOR (`THRUST_LOW_ROTOR`).

### The model

- **The air.** Everything is measured through the air, whose velocity is the wind (`shared::wind`, a function
  of the tick, so the prediction flies in the same wind).
- **Lift** along the hull's up axis is
  `thrust · (lever − through / (pitch_flow · rpm)) · rpm² · translational · ground · vortex · stalling`.
  `through`, the air through the disc, flattens the blades' angle in a climb or dash and steepens it in a
  descent, damping rises and falls and holding it up in autorotation. Clean air above `etl_speed` gives 10 %
  more, the ground up to 15 % more within two rotor radii, sinking near `hover_inflow` at low speed loses up
  to 40 % (vortex ring), and past `stall_speed` lift falls away. Drag goes with the square of the airspeed
  along each hull axis.
- **Rotor speed** (`rpm`, a share of governed) is an energy balance: induced power (less across clean air),
  the hull's drag and the blades' own drag (`profile`) against the engine's `power` (less when hurt), spun up
  at `spool`. Over the 40 m below `HELI_CEILING` (120 m over the ground) the engine fades, so the rotor droops
  and it sinks back. Short of power the rotor slows (`inertia`); air up through the disc gives power back.
  Unpiloted, it brakes to a stop. The rotor speed, its only state beyond the body's, is kept in the `tank`
  and sent as `Thrust.air`, which the prediction resumes from and every client spins the drawn rotor and
  beats the blades by.
- **Controls** are torques on the box's inertia, with authority growing with rotor speed and lift, so a blast
  knocks it about and the controls fight back. The cyclic turns at `pitch_rate`/`roll_rate` and, let go,
  `hold_gain` only damps the rate. The pedals turn the nose to the look; between `coordinate_speed` and twice
  it the look sets the path, it banks up to `bank_max` and `weathercock` swings out slip. The main rotor's
  torque (`torque_yaw`) is cancelled out of the tail rotor's `yaw_accel`.
- **The rotor's own moments**: the tail rotor at `tail_arm` drifts it right, the nose rises with airspeed
  (`flapback`), through translational lift it rolls right (`transverse`; the camera shudders through the same
  band, `etlBand` in `client/src/cameras.ts`), and past `stall_speed` it pitches up and rolls left
  (`blade_stall`).
- **A struck helicopter** turns `HELI_HIT_ROCK` (3) times harder than a car (`Physics::strike_car`).

`InputFrame.collective` carries the lever, which the client keeps in `CollectiveLever`
(`client/src/sim/collective.ts`) for a seat with `lever: true`, by the kind's `hover_lever` and `lever_rate`;
taking the seat in the air starts it at the hover. The pilot's camera rig, `pilot`, follows the mouse.

### Flying itself

With someone aboard and nobody at the controls (`CarControls::hover`, set only by the server), `hover_hold`
flies it through a pilot's controls from a `Hold`: the lever holds the height it was let go at, the stick
slowly leans against unwanted speed and, below 2 m/s, holds the spot against drift and wind, and the pedals
hold the heading. From flat out it flares and glides 250–300 m before settling. Without a tail rotor it spins
and lowers the lever. On the ground it idles; with everyone out its engine stops. So a pilot who moves to
another seat (R) leaves it hovering.

### The gunship's armour

The gunship is armoured: each `Role::Hit` solid (the nose, the glass, the cabin, the boom, the tailplane, the
pods) carries its own plate (`Strike::solid`), 16 mm on the glass and 10 mm elsewhere. Rifle rounds stop on
it; a heavy machine gun close in, 14.5 mm and 20 mm get through. The crew are `Exposure::Armoured`: seen
behind the glass, reached only through it. The tail rotor has no plate. Its only weapons are the pilot's
rocket pods.

## Dropped by parachute

A vehicle of any kind can come down from the air under a cluster of three canopies. The one thing that drops them is
[the air drop](GAME-MODES.md#the-air-drop) of a front (`mechanics/airdrop.rs`).

- **In the hold** a vehicle rides on the aeroplane with its colliders off, and is left out of the snapshots and the maps
  (`Stowed`) until the ramp opens. Then it is pulled out along the floor, one after the other, and falls clear of the tail.
- **Under the canopies** (`crates/sim/src/vehicle/canopy.rs`). They begin to open after `CARGO_CHUTE_OPENS` and are full
  after `CARGO_CHUTE_FILLS` more. Full, they let it sink at no more than `CARGO_CHUTE_SINK`, keep its hull level, and
  steer it towards its place at up to `CARGO_CHUTE_GLIDE`. They let go as it touches down, which does it no harm, on a
  slope either. When to let go is worked out by stepping the same fall beforehand (`comes_down`).
- **Until it stands** nobody gets in or out, and its crew neither drives nor fires. It can be shot at all the way down.
- **On the wire** the component `canopy` says how far they have filled, and is gone once it is down.
- **As drawn.** `client_core::cluster` fills them, leans them apart, lets them trail behind the fall and lays them down
  beside the vehicle for some seconds after it. Both clients put `cargo_chute.glb` (`tools/vehicles/build_cargo_chute.py`)
  where it says, three times over with one sling: the browser in `render/cargochutes.ts`, the Quest in `chutes.rs`.

## Drones

A drone is a hotbar item that launches a short-lived vehicle held through a **remote** seat: its pilot flies it
by its camera while their body kneels where they launched it, and their client predicts it like any vehicle.
Each kind has a `DroneDef` (`drone_def` in `crates/shared/src/items.rs`; `is_drone(kind)` wherever the code
asks).

| | FPV drone (`KIND_DRONE`) | Loitering drone (`KIND_LOITER`) |
|---|---|---|
| Launch | just ahead of the eye | 100 m up and back (`LOITER_LAUNCH_UP`), at speed |
| Flight | `fly_drone`: W flies along the look at up to 30 m/s, A/D strafe, Space/Shift climb and sink, hovers when let go | `glide` with `LOITER_GLIDE`: always 35 m/s along its nose, the autopilot steering to the look, W/S/A/D by hand |
| Battery, range | 25 s, `DRONE_RANGE` (400 m) | 60 s, 600 m |
| Blast; proximity fuse | 4 m, 120 damage; 0.7 m | 12 m, 300 damage; 2 m |
| Health; shot down | 1; a 1.5 m pop | 40; a 4 m pop |
| Cameras | nose (100°), banked | nose, or belly (55°, heading up) swapped with aim |

- **Ends.** A fresh fire detonates it; a hard contact (over 4 m/s) or a soldier within the fuse sets it off;
  E recalls it. The link is lost (the drone falls and goes off where it lands, the pilot back in their body)
  when the battery runs out, the body loses any health, the pilot leaves, or it passes its range. Shot down it
  pops (`drones::pop`). The item is spent at launch, but in
  [a battle](GAME-MODES.md#the-battle) the next FPV drone is there `DRONE_BACK_TICKS` (30 s) after the last is gone:
  until then its slot holds none (`count` 0) and says the seconds left in `ammo`.
- **Server.** `Drones` runs after `Pickups` and before `Vehicles`: `drones::launch` from `Combat::use_item`,
  then each tick the drone's fate from the pilot and the last step's `Physics::car_impacts`; `cut` empties the
  seat (motors off) and `burst` removes it before its blast. `Player::embodied()` (on foot or in a remote
  seat) is what hits, blasts, roadkill and lag compensation ask, so the kneeling body can be shot while
  movement and items, which check `seat`, leave it frozen. `Vehicles` leaves drones out of boarding, riding,
  crashes, rams and knockback.
- **Wire and client.** The battery is `Thrust.air` with `THRUST_LINKED`. The pilot's interest circle follows
  the drone; far out the body drops out of their snapshots, harmlessly, as the client draws it from its own
  prediction. The seat role is `drone`: `Scene.fpvFrom`, a scanline overlay with static as the signal fades,
  BATTERY and SIGNAL, and SIGNAL LOST at the end. Tile streaming follows the drone.
- **Tuning.** Flight is the `DRONE_*` and `LOITER_*` constants in `consts.rs`, gameplay those in `items.rs`.

The guided missile and the HIMARS's rocket fly the same `glide`, each with its own `Glide` ([VEHICLE-KINDS.md](VEHICLE-KINDS.md)).
**Not done:** no held model; drones count against `MAX_VEHICLES`; the fuse looks only for soldiers; buildings
do not block the link.

## Bomb sight

A plane's pilot (the Camel, the Spitfire, the Pe-2, the seaplane) holds aim (`SIGHT` on touch) to look down a bomb sight, as with
a Norden sight: the plane flies straight and level, the pilot lines up with the rudder and drops on the marker.

- **View.** A lens 1.2 m under the plane, looking down and ahead along the heading with no bank, at `DOWN_FOV`.
  It opens tilted onto where a bomb would land (falling `√(2h/g)` at `GRAVITY` and carrying the plane's speed);
  the mouse's pitch tilts it from straight down to `BOMBSIGHT_MIN_TILT`. Letting go resets the look ahead.
- **Marker.** A ring of `BOMB_RADIUS` where a bomb let go now would land, from `dropTrajectory`
  (`client/src/sim/grenade.ts`, stepped as the server's shells are), drawn as the mortar's (`render/mortar-arc.ts`).
- **Trigger.** In the sight left mouse is sent as `BUTTON_CROUCH`, the bomb rack's trigger (a binding in
  `InputController.sample`); C drops one any time. The rack's rules are untouched.
- **Flying.** `CarControls::driven` sets `bombsight` for a kind with an `airframe` whose driver holds
  `BUTTON_ALT`, and drops the `aim`; `wing()` levels it and yaws at `steer × PLANE_SIGHT_RUDDER`. The flag is
  the last of the WASM's controls (`CONTROLS_LEN`); nothing new crosses the wire. `Cameras.bombsighting`
  feeds the arcs and `hud/aim.ts`.

## Doors

A saloon's front doors (the cars `build_saloon` in `tools/vehicles/build_car.py` builds) open and shut, and its
driver and front passenger use them, as do the traffic's drivers and the services' crews
([TRAFFIC.md](TRAFFIC.md)), as the same people under the same ids. The Bv 206 has two such doors and one at the
back, which everyone in its ward shares.

- **Out.** The door opens over `DOOR_OPEN_S` (0.25 s), the soldier climbs out over `STEP_OUT_S` (0.8 s) into
  the gap by the door (`STEP_OUT_SIDE`, `STEP_OUT_BACK`), and it is pulled shut after `DOOR_SHUT_S`. Nothing
  else works meanwhile. **In** takes the seat at once and runs the climb backwards; a driver cannot drive
  until seated. A car's rear seats and kinds with `NO_DOORS` are got in and out of at once.
- **Coming off** after `DOOR_HP` (120): half a round's damage when it meets the door (`shoot_doors`), blasts
  by nearness (`blast_doors`), crashes on its side (`crash_doors`), four times as much while open. An open
  door meeting anything faster than `DOOR_SNAG_TEAR` is torn off where it snagged, slower it is shoved shut
  and dented (`DOOR_SNAG_HURT`); fast reversing (`DOOR_STOP_STRAIN`) or slamming onto its stop
  (`DOOR_STOP_TEAR`) bends it off.
- **Swinging.** An open door is a plate on its hinge in the hull frame (`doors::swing`): pushed by gravity
  less the car's acceleration and by the wind across it (`DOOR_AIR`), damped (`DOOR_DAMPING`), bouncing off
  its stop and latching shut. Pulling away shuts it, braking or reversing opens it, still it stays
  (`DOOR_HINGE_HOLD`). Rays along it find what it meets; it never moves the car.

`VehicleDef::doors` holds up to `MAX_DOORS` of `DoorDef`: the seats it serves, hinge, length, height, swing, hp
and `hang` (`Hang::Front`, `Hang::Roof` for a gull wing, or `Hang::Back` for one across the back wall). A door
behind the joint of a vehicle [built of two](#built-of-two) hangs on the rear car (`doors::hung_on`). Hinges are
measured off the models (their builders print them), which split the doors off as `door_FL`, `door_FR` and
`door_B`, hinged at the origin, and line the opening. The
climb is the `car_out` clip played by progress. On the server a climber is `Stepping` and keeps their seat
until out, then is set down by `alight_at`; a traffic driver goes on to `Traffic::walk_out` or
`Emergency::alight_crews`. `Vehicle::doors` (`DoorState`) holds damage, angle and swing. On the wire
`seated.step` runs 0 to 1 and `doors` (while any is open or off) gives each one's opening and a `gone` mask;
`HungDoors` (`client/src/render/hungdoors.ts`) and the Quest's `wear.rs` draw them, and `Character.seat` the climb.

**Not done:** a car's rear doors; mirrors left on the body; a swinging door striking people; turning swinging it.

### A ramp

The [transport plane](VEHICLE-KINDS.md#transport-plane) opens its tail to drop its load. How far the ramp is open is sent as
the opening of a back door (`doors.back`), though `VehicleDef::doors` has none: nobody gets in or out by it. The model's
`ramp` and `ramp_upper` turn by `looks::gear`'s `Fold`s, as an aeroplane's wheels do, in both clients.

### Bailing out

E in a car over `BAIL_SPEED` (6 m/s), or one that passes it mid-climb, throws the rider out with no door at the
car's speed plus a push. They are knocked down ([SOLDIER.md](SOLDIER.md)) and hurt from `BAIL_HURT_FROM`
(10 m/s), lethally at `BAIL_LETHAL`. It holds for every car with four wheels.

## Inside a car

One interior serves every car `tools/vehicles/build_car.py` builds, seen from a seat in first person
([SOLDIER.md](SOLDIER.md)) or leaning in.

- **The lining** is the body's own geometry drawn again showing only the backs of faces (`LINING` in
  `render/car.ts`), so it fits every car, follows `CarWear`'s dents and holes, and is made only once the camera
  comes within the half-length plus `INSIDE_RANGE` (1.5 m) (`CarModel.showInside`). Glass is not lined, and
  rounds and blood do not mark it (`notSurface`).
- **The kit** (`cockpit()` in `build_car.py`) gives every car with a steering wheel a `steering` node (origin
  at the rim's middle), a column, two dials with `needle_speed`, and on the period cars a mirror.
  `CarModel.update` turns the wheel by the front wheels' angle times `STEERING_RATIO` (4).
- Hands stay on what they hold. The bus's and the Bronco's glass is opaque. Sealed vehicles have no interior.

## Cockpits

The pilots of the Ion, the Anvil, the Camel, the Spitfire, the Pe-2, the seaplane and the three helicopters sit in a cockpit: a
stick, levers for the left hand and two dials (speed to 300 km/h, height to 500 m). On the Quest the player
grips and moves them; in the browser they move with the flying and show only to the pilot in first person
(`PlaneModel.showCockpit`, `RotorModel.showCockpit`, while `VehicleWorld.piloting()`).

| Craft | Throttle lever | Lift lever |
|---|---|---|
| Ion, Anvil | Speed | Climb or sink; springs back to the middle |
| Camel, Spitfire, Pe-2, seaplane | Three notches: cut, cruise, full | None |
| Helicopters | None: the rotor is governed | The collective, staying where it is left |

**Layout.** `crates/shared/src/cockpit.rs` lays it out from the pilot's eye (`seat_heads[0]`), so one layout
fits all; `cockpit(kind)` names the craft and levers. `common.cockpit` in `tools/vehicles/common.py` builds the
models from the same numbers: nodes `cockpit` (the dash, the dials' plain faces and the screen's bezel),
`stick`, `throttle`, `lift_lever`, `needle_speed`, `needle_height`, each with its origin on its pivot, which
`crates/quest/src/models.rs` checks.
Where the hull's top was above the controls a well is cut (`common.cut_well`, `WELL` in `build_anvil.py`).

**On the Quest** (`crates/quest/src/cockpit.rs`, wired in `world.rs`): a grip closing within `GRAB_REACH`
(12 cm) of a control takes it, with a tick, either hand either control.

- **Stick.** The hand's move in the hull frame leans it, `STICK_TRAVEL` (10 cm) being full, read by
  `flying::fly` as the right thumbstick. It springs back when let go; its trigger fires; in the Ion and the
  Anvil its thumbstick is a hat.
- **Throttle lever.** The throttle is not on the wire, so each frame the client sends as the forward axis the
  rate that brings the predicted throttle (`Physics::car_throttle`) to the lever (`cockpit::forward`). An
  aeroplane's clicks into three notches (`cockpit::notch`), sent as `BUTTON_RUN` or `BUTTON_JUMP`.
- **Lift lever.** Sent as the left-grip lever is (`flying::Sticks::lever`): the Ion and the Anvil climb or sink
  while it is held 5 cm off (`flying::PUSHED`); a helicopter's is the collective (`flying::Lever`) over
  `LEVER_TRAVEL`, staying where let go.
- **Dials** read the predicted speed and the height over ground or water.

**In the browser** `client/src/render/cockpit.ts` (`Cockpit.of`) leans the stick by the turn rates, stands the
levers at `Steer.throttle`, the notch or the predicted collective, and turns the needles.

### Instruments

What is printed on the dials and shown between them is a panel (`looks::panel`): flat lines, rings, plates and
letters worked out in the pixel from their distance to the edge, so they stay sharp however near they are seen.
`crates/client-core/src/instruments.rs` lays them out once for both clients from `Readings` (speed, height,
climb, heading, pitch, bank and the lever the kind flies with, `Readings::of`), and `dash_placed` hangs the panel
5 mm proud of the dials' middles, in front of their faces and behind the needles.

- **The dials** carry their scales (speed every 10 km/h, its last 50 in red; height every 20 m), their units and
  the reading in figures in a dark window under the hub. The scale is `shared::cockpit::needle`'s, which the
  needles turn by.
- **The screen** between them (`SCREEN_SIZE`, 15 × 13 cm, on a bezel the Blender script builds to the same size)
  shows the attitude (the horizon and a pitch ladder every 10° turned by the bank, a bank scale with its pointer
  and the craft's symbol), a heading tape (a mark every 5°, a name every 30°), the climb as a bar from the middle
  of the right edge (±10 m/s) and the lever as a bar up the left edge.
- **A car's speedometer** (`instruments::speedo`, at `speedo_placed` on its needle's pivot) has its scale to
  160 km/h every 10 and the speed in figures under it.

The Quest hangs the sheet in `world.rs` among its other panels. The browser asks the WASM for the marks
(`dashMarks`, `speedoMarks` in `crates/sim-wasm/src/instruments.rs`, through `client/src/render/panels.ts` as
`VehicleWorld.instruments`) and the engine's panel pass draws them ([RENDERING.md](RENDERING.md#panels)).

### Steering wheel and speedometer

A car's driver has the `steering` wheel and `needle_speed` of [the kit](#inside-a-car). On the Quest
(`crates/quest/src/wheel.rs`):

- A grip within `WHEEL_REACH` (12 cm) of the rim takes it, with either hand or both (`models::steering_of`
  measures the rim). It turns as far round its column as the hands go, at most `STEERING_RATIO` times the
  front wheels' lock, and that is the steer axis, so the drawn wheel is where the hands are. Let go, it
  springs back and the thumbstick steers.
- In a driver's seat with no gun of its own the triggers are pedals: right accelerates, left brakes then
  reverses, the brake winning. Otherwise the right trigger fires.
- The speedometer reads to `CAR_DIAL_TOP` (160 km/h), with [its face and the figure](#instruments) printed on
  its panel, for everyone in the car. In the browser the needle follows the drawn speed (`Dash.read`).

### Adding a cockpit

1. Call `common.cockpit(Part, hull_obj, eye, materials, throttle=..., lift=...)` in its Blender script, with
   its pilot's `seat_heads[0]` and a `dial` and `needle` material; cut a well if needed.
2. Name the kind and its levers in `shared::cockpit::cockpit`.
3. If it flies as none of `Lift::Fighter`, `Lift::Wing` and `Lift::Rotor`, map the controls where `world.rs`
   builds the cockpit's intent.
4. Its browser model calls `Cockpit.of` and shows it from the presenter, as `RotorModel` does; the presenter
   hangs its dash through `VehicleWorld.instruments`.

## Wheels on their springs

A car's wheels ride their springs as drawn, in both clients. Spring lengths are not on the wire, but the pose
the server's springs made is, so each client reads them again: `Physics::wheel_heights` casts each wheel's
ray from the drawn pose against the static world. At rest on the flat that matches the model, which draws each
wheel where its spring settles (`RIDE_HEIGHT` below the hull's centre). A wheel on another vehicle, and the
drawn car's own stand-in solid, are not seen.

- **Browser.** The `Vehicles` presenter asks `Motor.wheelHeights` within `SPRUNG_REACH` (80 m) and
  `CarModel.setHeights` moves each `pivot_*`, easing over `WHEEL_FOLLOW` (0.04 s).
- **Tracks.** In the browser a tracked kind's road wheels ride too (`TankLayout.settled`), those of the Bv 206's
  rear car on that car's own pose (`rearOf`), and each track bends with them: `RunningGear.setHeights` lifts
  the wheels, and `BendingTrack` (`render/tracks.ts`) moves the corners round a wheel with it and those between
  two wheels with both. The sprocket, the idler and the top run stay on the hull. The models have corners for it
  either side of every wheel (`track_points` in `tools/vehicles/common.py`). The riding fades out over the last
  10 m before `FAR_WHEELS`, where the plain wheels take over.
- **A track shot off** (browser). `RunningGear.setOff` draws that side without its track and the road wheels lost with
  it: the others stand on the ground and roll, and the sprocket and the idler are still. The `Wear` presenter throws
  the wheels and lays a `LaidTrack` (`render/laidtrack.ts`): the run under the wheels stays, the rest runs off over the
  far end and lies out behind (ahead of one backing, and of a Bv 206's front car), following the ground, until the track is
  mended or the vehicle goes. A vehicle first seen without its track leaves nothing.
- **Quest.** `Turning::ride` and `Turning::moved` in `crates/quest/src/spin.rs`.
- **Not sprung:** tracked road wheels on the Quest, the snowmobile and snowracer (`RIGID`),
  landing gear and towed guns.

## Headlights

Every drivable vehicle has lamps its driver switches with L (`BUTTON_LAMP`; B on the Quest, X in a Titan),
not the soldier's own headlamp. `Vehicle::lamp` toggles on a fresh press (`Vehicle::lamp_held`) and clears
with seat 0 empty or the vehicle wrecked; a vehicle sends `FLAG_LAMP` in `flags` while lit. The `Headlights`
presenter (`entities/presenters/headlights.ts`) and `crates/quest/src/lamps.rs` light a spot each: full after
dark (`nightAt`), 15 % by day, out while a car's front lamps are smashed (`LIGHTS_BREAK`). A car shines from its
`lamp` meshes (40 m), the helicopters from a searchlight under the nose (80 m), a Titan from its visor ([TITAN.md](TITAN.md)), anything else from its hull's front
(`Headlights.hullLamp`). Towed guns, missiles and the hen have none.

## Baked surfaces

A model's bolts, seams, ribs and rounded edges, how open to the sky each point of it is and how rough can be
baked into two pictures beside its `.glb`, `<kind>.normal.ktx2` and `<kind>.surface.ktx2`, by
`tools/vehicles/surface.py`. The browser draws by them ([RENDERING.md](RENDERING.md#look-toy-shading)); the Bv 206,
the Strf 90, the Pbv 302, the Strv 104, the Strv S, the Strv 122, the RG-32, the AMV, the HIMARS, the Huey, the Pe-2, the Camel, the army jeep and the Titan have them. Their builders are the examples (`build_bv206.py`,
`build_strf.py`, `build_pbv.py`, `build_tank.py`, `build_strvs.py`, `build_strv122.py`, `build_rg32.py`, `build_amv.py`, `build_himars.py`, `build_huey.py`, `build_pe2.py`, `build_plane.py`, `build_army_jeep.py` and `build_titan.py`, "Its surface"; the hollow bodies are made with `Body` in `body.py`):

- What is seen from its edge or casts a shadow is a solid; the rest is in the pictures. They have no colour, so
  what is of another colour on a flat wall (the rubber round a door, a grille, a red cross) is a flat face just off
  it (`Body.sheet`, `band`), and what is on it (louvres, a rubber's round) is baked.
- `surface.drop_unseen` takes away the faces nothing can be seen of, judged with the doors away. `shade_round`
  shades the body as one moulded piece over its soft corners, for no more faces.
- `surface.unwrap` lays the parts out in one picture, each face as large as it is seen from outside: a cab's inside
  and a roof get less. Parts that are copies share their place (`twins`, `copy_uvs`), and so do a part's right side
  and its left where they mirror each other (`mirror_faces`), but where the builder says that something is on one
  side alone (`apart`). Glass and the tracks, whose uvs count links, are left out.
- A `Relief` says what is on it, in metres on the vehicle: `bolts`, `seam`, `rib`, `ringed`, `plate` (a pocket when
  its height is under nought), `louvres`, `tread`. `surface.Wall` makes hinges, latches and brackets of them, `surface.wheel_relief` a wheel's rim and bolts.
  Nothing is drawn on the picture by hand. A texel is about 8 mm, so a detail under 25 mm is a blur; drawing the
  small ones taller than they are makes them read. What lies lower than what is round it is darkened too.
- `Bake` takes the parts in groups that shade each other. What moves against the rest, as a rear car does, is a
  group of its own. A turret is one too, and its gun another; the hull is shaded by a plain disc in the turret's
  place, left out of the file, so that the shade under it is right whichever way it points.
- **Its colours too.** A kind painted one way for good can have a third picture, of its colours (`Bake.coat`), over the
  same uvs and inside the `.glb`: both clients draw it. A `skin.Coat` paints it from what the bake found (where each
  texel is, what faces the sky, where an edge is): other colours, markings and lettering (`mark`), then wear. The
  Titan, the Huey, the Pe-2 and the Camel have one. What is put in its `alpha` is written as the picture's, for a
  shader to read: the soldiers' uniform, baked the same way, says there what is dyed ([PEOPLE.md](PEOPLE.md#the-soldiers-uniform)).
  The Quest cuts a picture of 2048 into four, so `unwrap(quarters=True)` keeps every piece within
  one quarter of it.
- **Larger than a car.** The sizes above are a car's. `Bake`'s `size` is how many times larger the detail is on a
  bigger model, and scales the rounding of its edges, its shade and its nooks with it. The longest piece sets how
  large everything is on the picture, so `unwrap(cut=…)` lays a long body out in two.
- It needs `basisu` on the PATH (`brew install basis_universal`). `--plain` leaves the bake out for a quick look
  at the shape, and `--keep <dir>` keeps the pictures as PNGs.
- The model's class makes a `plainSurface`, gives it to `parseTankAsset` (a car's is `surface` in its row of `KINDS` in
  `render/car.ts`) and to its own paint, and calls
  `loadSurface` once the model is there.

Two pictures of 1024 and 512 texels come to about 250 KB. Camouflage lies beside them:
the paint's uvs are the baked surface's, so its place on the camo is in the geometry's custom attribute (`boxCustom`
in `render/camo.ts`, `Material.mapCustom`). The Strv 104, the Strv S, the Strv 122 and the Strf 90 have both; the Pbv 302 and the AMV have a plain coat
(`KindLook::plainly`). All of them are drawn clean, with no weathering (`KindLook::clean`), which would hide the detail.

## Damage

A vehicle has `Health` (0 is a burning wreck) and a replicated `damage` (absent while unhurt): slots 0–3 front,
rear, left, right; 4–7 the wheels FL, FR, RL, RR (`WHEEL_GONE` is off; a tank's slot 4 at `TURRET_GONE` has
lost its turret); 8–9 the parts, two bits each; 10 the fire. Harm goes through `combat::damage_vehicle_at`,
which credits the attacker and dooms a vehicle at 0.

### Crashes

After each step `Physics::car_impacts` lists every contact: the speed taken out of the vehicle (`dv`), where,
and what. Wheel forces are not contacts, so braking never counts. `crash` in `mechanics/vehicles.rs` takes each
vehicle's hardest:

- Over `CRASH_MIN_DV` (5 m/s) it costs `CRASH_HP_PER_DV` (5) health per m/s over, times `Body::crash`, halved
  for a tree. Both vehicles are hurt and the other driver is blamed for deaths.
- `dent` adds damage to the sides hit and to wheels within `WHEEL_REACH` (1.8 m); gunfire and blasts near a
  wheel bend it too (`SHOT_WHEEL_PER_DAMAGE`).
- **A blow from below** (at least `FROM_BELOW`, three quarters, of `dv` along the vehicle's own up axis) has
  `Body::belly` taken off first: 4 m/s on the ground, 0 for aircraft. A nose dive is a crash in full.
- A Titan's arms and legs are solid to vehicles, and a knock from one is a crash ([TITAN.md](TITAN.md#what-it-goes-through)).
- Lighter contacts over `SCRAPE_SPEED` raise `WEAPON_SCRAPE`; a crash is `WEAPON_CRASH`. Neither is ever a
  kill's weapon.

### Visible wear

`CarWear` (`client/src/render/carwear.ts`) and the Quest's `wear.rs` draw `damage` and `doors` alike by
`looks::wear`: dents where it was hit (waiting up to 150 ms for the crash event's point, else mid-side),
broken lamps (`LIGHTS_BREAK`), a cracked windscreen, a fallen bumper, dull paint, leaning and lost wheels,
and a charred wreck. Panels are cut from a per-car copy of the body and thrown as debris (`render/debris.ts`).
A car first seen battered is drawn so.

### Armour

What a round does depends on the plate it meets, at what angle, and how much steel it can go through; once
through, it goes on into the parts and the people inside. The server decides it
(`crates/server/src/mechanics/armor.rs`) from `crates/shared/src/armor.rs` and each kind's `Armor`, with no
dice.

#### Plates

`Armor::plates` is an ordered list. A round reaching a vehicle is cast again against its own solids
(`Physics::armor_strike`), giving the solid, normal and point in its frame (+X right, +Y up, -Z forward). The
first plate covering that solid, face (`Zone`) and region is met, so small plates (slits, a mantlet, a grille)
come before plain faces. A [profile](#hull-outlines) is struck on its real faces, and `Zone::of` tells the face
by the normal, so a glacis flatter than 45° is a `Zone::Top` plate with a region, listed before the roof. A
turret's plates turn with it. `Plate::looks` says which way a slit lying on top is drawn.

- **Ricochet** past the plate's `ricochet` angle: a shell flies on at 60 % (`MARK_GLANCE`). A round three
  times the plate's thickness **overmatches** and bites at any angle.
- **Blocked** if it cannot get through `mm / cos(incidence)` (`MARK_SCUFF`); an HE blast still does 15 %.
- **Pierced:** solid shot does half to all its damage by the penetration to spare, HE all of it.
- **A slit** (`Plate::slit`) is a gap: the round harms nothing and hits whoever is behind it.
- **A weak spot** (`Plate::weak`) is a plate a round that gets through does that many times its harm,
  HE and shaped charges too: the Skua's canopy.
- **Splash** does `SPLASH_ARMOURED` (a fifth) to a vehicle whose every plate is at least `ARMOURED_MM` (8 mm),
  slits and weak spots aside.

The soft kinds share `SHEET` (1.5 mm), `GLAZED` (the same with a glass cabin), `ALLOY` (3 mm) and `SOFT`
(canvas, the planes); the armoured kinds list their own in their files, and the overview shows every kind's in
the order matched. The Strv S's glacis lies 13° above level, so a level shell from ahead skids off it; a tank's
32 mm glacis leans back 57°, 59 mm to a level shot.
`every_face_of_a_tracked_hulls_outline_meets_its_own_plate` checks the outlines.

#### What a round can strike

A car's physics shape stops at the beltline. Rounds also meet solids only they see (`Role::Shot`), which the
vehicle never drives or collides with:

- **Every glazed car has its cabin**, a `Shape::Glasshouse` (`Solid::cabin`) from the hull's top to the roof,
  leaning as the model's glass does. It is glass all round (`Plate::glass`): a round goes through, breaks it
  and hits whoever sits behind; the car takes no harm and nobody is told unless a part inside was hurt. A
  shell bursts on it as on any plate.
- **The glass breaks where a round went in**, even on its way to someone beyond (`combat::land`), drawn as
  broken glass (`SCAR_CRACK`).
- The open cars (jeep, Roadster) have no cabin, so their crews are hit directly.
- Only `Physics::cast_round` and `Physics::armor_strike` meet these, and only near vehicles a round passes;
  bots' sight and the client's aim lines use the plain ray.
- A kind struck on hit shapes (`Role::Hit`: the gunship, the Titan) is met on those, and `Plate::anywhere`
  covers all of them.

#### Rounds

A round's `Pen` is millimetres at the muzzle falling to a figure at a range, a kind (`Ball`, `Ap`, `He`) and a
calibre, on the `ItemDef`, the mount's `Fire`, or by projectile (`projectiles::pen_of`). A revolver goes
through 4 mm, the AK5 8, the K98 9, the sniper's AP 12, the AT rifle's 40 (a tank's sides and rear). A tank's AP shell
goes through 90 mm and kills whoever it strikes; its HE only 15 but bursts big. Bombs, mortars and cannon
shells are HE.

A **shaped charge** (`projectiles::Shaped`: the Carl Gustaf, the Anvil's torpedo) never glances: a plate it
would skid off stops it. Its harm goes with what it had to spare (`armor::shaped_share`), never under
`SPLASH_ARMOURED`, and its jet goes on inside with `SHAPED_INSIDE` of the spare, doing `SHAPED_CREW` to a
person. A torpedo's jet throws no fragments (`Entry::spall`).

#### Parts and crew

`Armor::modules` places a kind's parts as boxes (`in_turret` ones turning and leaving with the turret). Their
health is on `Vehicle::parts` and their states ride in `damage`, so the driver's `CarCondition::of` sees the
server's mobility.

- A pierced round goes on up to 8 m inside: the first part or crew member takes `30 + 1.5 × spare mm`, each
  next 70 % of that. A ball round stops in the first.
- A round of 20 mm or more through a plate throws 2 to 8 fragments in a 26° cone; they never set off the
  ammunition. Crew are hurt through the normal path, credited to the shooter.
- A shell of 20 mm or more bursting within 1.5 m of a track hurts it, armour or not.
- **Road wheels.** The shell that breaks a track where it strikes it, or strikes it there later, takes off the
  nearest road wheel still on within `WHEEL_REACH` (0.7 m), and a tank gun's (`BIG_CALIBRE`) the nearest two: both,
  when it lands between them. `Module::wheels` (`<KIND>_WHEELS_Z`, checked against the model) is where they are, and
  `DAMAGE_WHEELS_OFF` which are off, a bit each. A near miss breaks the track alone, and a mended track has them
  all back.
- A turret has its own health (`TANK_TURRET_HP`): a strike on it is the turret's, the hull feels the splash.

| Part | Hurt | Gone |
|---|---|---|
| Engine | 60 % power and top speed | no power |
| Transmission | 70 % top speed | no power |
| Track | 80 % top speed | that side drags; 30 % speed, 35 % turn. Both: immobile |
| Breech | | the gun cannot fire |
| Ammunition | | cooks off (`combat::cook_off`): turret thrown, wrecked at once |
| Fuel | | burns (`Burning`), 6 health a second |

Soft vehicles have an engine and a fuel tank too: about four AK5 rounds into a jeep's bonnet stop it, three
into its tank set it alight. Open and glazed crews are not parts; they are hit as anyone is.
`Vehicle::renew` makes every part whole.

#### Telling the players

- **`S_MARKS`**, with each snapshot to players near: each `HullMark` since, with its style (`MARK_*`, plus
  `MARK_HEAVY` for a shell or cannon and `MARK_VITAL` when it hurt a part), point and direction in the
  vehicle's frame, shown when the picture reaches that tick on the vehicle as drawn then. A round under 20 mm
  that glances or is stopped marks only if that vehicle has none waiting, so a squad's rifles make one scuff a
  snapshot.
- **`S_ARMOR`**, to the shooter and the crew: the result (`ARMOR_RICOCHET`, `_BLOCKED`, `_PIERCED`, `_SLIT`),
  parts hurt and finished, seats killed, turned into callouts (`client/src/callouts.ts`, `sim/armor.ts`) such
  as "No penetration ×4", "Engine destroyed", "Tail rotor shot off!".
- **Slits** are dark gaps on the model (`entities/presenters/slits.ts`), glinting while the seat is taken.
- **Smoke and fire** (`entities/presenters/smoke.ts`, `render/vehiclesmoke.ts`): a hit engine smokes, a dead
  one smokes black, burning fuel burns and lights the ground, out of the three newest holes, vital first
  (`HullMarks.vents`), or the engine bay.

#### Mending

In a [battle](GAME-MODES.md#people-in-it) a vehicle with a person in it mends (`mechanics/mend.rs`) once it has
gone 12 s (`VEHICLE_DELAY`) without being hurt: its hull, its turret and its parts, from nothing to whole in
`VEHICLE_SECONDS` (90 s). A track or an engine shot to pieces works again as soon as it has begun to mend, the track with all its road
wheels. A turret
that has come off stays off, and a wreck stays a wreck. An aircraft standing on an airfield's apron mends too,
whoever flies it, in 25 s (`mechanics/apron.rs`, [GAME-MODES.md](GAME-MODES.md#the-airfield)). Elsewhere only a
[car wash](#the-car-wash) mends one.

### Parts that come off

A track and its road wheels come off as [above](#parts-and-crew). Other parts:

| Part | Health | Gone |
|---|---|---|
| A plane's wing (Camel, Spitfire, Pe-2, seaplane) | `PLANE_WING_HP`, `SPITFIRE_WING_HP`, `PE2_WING_HP`, `SEAPLANE_WING_HP` | Hurt, that side lifts 70 %: the plane leans, but can be flown home and landed. Gone, it lifts nothing and rolls the plane over (`PLANE_LOPSIDED_ROLL`) past the stick's help; both gone, it falls |
| The Ion's wing | `ION_WING_HP` | Hurt, 70 % push and turn. Gone, it tumbles down (`ION_TUMBLE_ROLL`, `ION_TUMBLE_PITCH`) |
| A tail rotor, or the air ambulance's fan | `HELI_TAIL_ROTOR_HP` (four 20 mm rounds) | Hurt, 60 % push. Gone, torque spins the hull (`HELI_TAILLESS_TORQUE`) |
| A walker's leg | `WALKER_LEG_HP` | It falls over that side |
| A plane's propeller | | Torn off when the engine dies, to show it |

They are `armor::Part`s in the tracks' slots, so nothing new crosses the wire; `CarCondition::of` reads each
slot by its module. They are `Part::frail`: outside the armour, hurt by any round striking their box instead of
the hull (`armor::struck_outside`), and a turret strike goes to `damage_turret` alone; both raise `Damaged`
(`combat::part_struck`) for the hit marker. A shell's direct hit says what it struck (`combat::Struck`); the
part takes the direct share and the hull only the splash. `Armor::sheds` names the role whose solids go
(`Role::Wings`, a walker's `Role::Part`), switched by `Physics::set_car_condition`; a `Role::Hit` shape inside a
gone part's box is no longer met (`HitSolid::side`). The browser's `Wear` hides the node (`wing_L`/`wing_R`,
`prop`, `hip_L`/`hip_R`, `tail_rotor`) and throws a copy; the Quest draws those nodes apart from the body
(`models::Loose`, the spinners) and `quest/src/shed.rs` hides and throws them the same way.

**Gaps:** a neighbour in the prediction keeps its wings and legs; a seaplane's strut outlives its wing; a lost
Ion wing's blasters still fire.

### Scars and the blow

- **Scars.** Each `HullMark` is a scar on the mesh it struck, worked out by the mesh's own shader rather than a
  decal (`engine/src/scene/scars.ts`, `materials/scars.wgsl.ts`; `crates/vkengine/src/shaders/bodies.slang` on the
  Quest; the looks in `crates/looks/src/hull.rs`): a hole pressed in, black, ringed with tempered steel that
  glows and cools over 7 s; a stopped shell's scorched dent; a glance's gouge to bare metal; a bullet's chip;
  broken glass; soot from a nearby HE burst. Size goes with the mark, the round and the vehicle (`vehicleSize`
  in `events.ts`). A mesh keeps 18 scars and 6 chips, cleared when it comes back as new. Where the GPU allows
  (`Renderer.vertexScars`) vertices are pressed in too, on the Titan over a finer grid (`DENT_GRID`). Scarred
  parts grime as health falls. [RENDERING.md](RENDERING.md) has the shader.
- **Placing.** The server's point is on outlines and boxes, so the client follows the round's path 0.8 m
  either side into the model's triangles (`render/surface.ts`) and scars the first mesh met, in its frame, so
  it turns with a turret or an arm (`client/src/render/hullmarks.ts`, `crates/quest/src/hull.rs`).
- **The push.** `Physics::strike_car` pushes a vehicle where a shell, rocket or cannonball struck, at its
  `Burst::hit_knock` (`AP_HIT_KNOCK`, `SHELL_HIT_KNOCK`, `CANNON_HIT_KNOCK`; a glance `RICOCHET_KNOCK_SHARE`
  of it); a Titan takes `blast_share` of it and `hit_share` of the turn. Bullets push nothing.
- **The flinch.** The push is seen a snapshot later, so the model flinches as the mark lands:
  `client_core::flinch` for both clients (the browser's through `render/rocking.ts`), a damped spring about
  the ground in the vehicle's own frame, about 3 Hz for a tank and 1.7 Hz for a Titan. The crew feel a shell as
  camera shake. The Titan's pilot, and on the headset any vehicle the player is in, are not flinched.

### Wrecks

A vehicle whose health is gone burns for `DOOM_TICKS` (3 s) before it goes up. `damage_vehicle_at` calls
`doom`, which adds `Doomed`, and `Vehicles` counts it down (`doomed`). Its health is 0, so it is already a
wreck: controls cut, nobody boards, no more harm, but anyone can get out (by a door in about 1 s, leaving 2 s
to clear the 8 m blast). Bots get out too, and whoever leaves an aircraft in the air flies on with its speed and
can open a parachute ([SOLDIER.md](SOLDIER.md#falling-and-the-parachute)). A seated player sees GET OUT with a countdown (`doomedIn` in
`client/src/game.ts`). Then `WEAPON_WRECK` goes off and whoever is aboard dies. Ammunition cooking off and a
drone skip the grace.

| `Body::fall` | Kinds | Health gone | Goes up |
|---|---|---|---|
| `Fall::Thrown` | cars, helicopters, planes, guns | burns | kicked up 9 m/s, tumbling (`WRECK_SPIN`), thrown by its own blast |
| `Fall::Settles` | tanks and other heavy kinds, the bus | burns | jolted `WRECK_JOLT`, stays, spared its own blast |
| `Fall::Topples` | Titan, walker, hen, tupp | legs let go, pushed over along the blow (`WRECK_TOPPLE_SPIN`) | where it lies (`WRECK_LIES_UP`, or `WRECK_TOPPLE_TICKS` at the latest) |

When it goes up every piece still on it is blown clear, once: a turret with its gun, the wings (an Anvil's
halves of its crossbar with their nacelles), a propeller, the rotors, a walker's or a hen's legs, a car's doors
and wheels (`looks::wear::WRECK_PIECES`), and every part of a [folding](#folding) machine, out from its middle
and up (`WRECK_OUT`, `WRECK_UP`) on top of its own velocity. They are drawn and thrown by each client alone (the
browser's `Wear` and `CarWear`, the Quest's `shed.rs` and `wear.rs`), with nothing on the wire but
`FLAG_WRECKED`; a wreck first seen already gone up has them off and throws nothing. They come back with it when
it is renewed. The Quest throws a folding part as a copy of it about its own middle (`Folding::loose`), each
counted after `WRECK_PIECES` (`shed::FOLDED`).

Floating kinds fill and sink after the same grace. A toppling kind falls on its back struck from the front, on
its face from behind. `Physics::blast_cars` takes a vehicle to spare, which a heavy wreck's blast and a Titan's
landing (`blast_sparing`) use. A living walker or Titan whose engine is gone also falls, as `standing` reads
the engine's power. A wreck comes back as new at home once burnt out.

## Fuel stations

A station is the same lot everywhere (`shared::station`), in its own frame: X along the road, Z back from it.
`Manifest::fuel_stations` gives each `FuelStation { at, yaw, base }`. Sizes are the `STATION_*` and `WASH_*`
constants in `consts.rs`. There is no shop.

```
                     road
 ───────────────────────────────────────────────  -Z
  (sign)    ┌──────── canopy ────────┐
            │  ▣ pump   ═══   ▣ pump  │           lot: 36 × 24 m
            └────────────────────────┘
      ◀─  ─  ─ │═══ wash bay ════│ ─  ─  ─▶      wash lane along X, either way    +Z
```

**The importer** (`crates/osm-import/src/fuel.rs`) takes each `amenity=fuel`, merges points within
`FUEL_STATION_APART` (60 m), faces the lot along the nearest drivable road within `STATION_ROAD_REACH`
(80 m) on its mapped side, `STATION_ROAD_CLEAR` off its edge (a service road only if nothing else is near),
clears the buildings, trees and rocks on it, levels the ground as a building's pad and paves it
(`COVER_ASPHALT`). There is no placing one by hand; `fixtures/world` has one. The solid parts
(`shared::station::structure`) stand in both ends' physics from the manifest (`station_colliders` in
`crates/sim/src/lib.rs`). The browser draws the game's own 1960s chain, NORD
(`client/src/render/fuelstations.ts`), lit at night; the maps mark each with a red pump (`MapMarks.stations`).

### The car wash

- **The wash takes the wheel** of a car being driven, on wheels, narrow enough for `WASH_ROOM`, in the lane
  (`Bay::lane`) and heading within `WASH_TAKE_ANGLE` of it: `Physics::drive_car` steers it by pure pursuit at
  `WASH_SPEED` (2.5 m/s) (`shared::station::pull`), whatever the driver holds. The prediction does the same.
- **Healed.** `Carwash` (`crates/server/src/mechanics/carwash.rs`) renews a vehicle that leaves a bay by the
  other door alive: `Vehicle::renew` (dents, wheels, doors, parts, turret), `vehicles::restore` (health,
  fire, ammunition), `Physics::mend_car`, and `emergency::clear_wanted` for its riders. `S_WASHED` tells every
  client to clear its marks (`HullMarks::clear`).
- **Doors and brushes** are only drawn, each client working them out from where vehicles are.

## How it feels

- **The chase camera** (`ChaseCam`, `client/src/render/chase.ts`) works from the drawn pose: it widens by up to
  `MAX_FOV_BOOST` (14°) towards `FULL_SPEED` (45 m/s), drops back pulling away and closes in braking, leans
  into turns, and shakes only when kicked by a real collision.
- **Tyres and tracks** (`VehicleFx` in `client/src/render/tyres.ts`, the Quest's `tyres.rs`, both by
  `looks::tyres`): marks and smoke sliding on tarmac, ruts off-road, dust and gravel off slipping tyres, mud
  and spray, exhaust and backfires, a tracked hull marking soft ground, a low helicopter's downwash. Marks are
  strips fading in the shader (`render/skidmarks.ts`); the ground comes from a surface grid per tile
  (`sim/surface.ts`); contact points from `sim/slip.ts`. How hard a tyre slips (`tyreSlip`,
  `looks::tyres::SLIP`) uses the **smoothed** motion, since the drawn pose jitters by a centimetre, and dust
  comes only from real slip: a hard turn, locked brakes, or a hard launch once moving. For a driven wheel the
  replicated [slip](#the-slip-spinning-and-locked-wheels) wins when larger, so a burnout at a crawl smokes.
- **Sound** is [AUDIO.md](AUDIO.md)'s: `client_core::audible` picks the `MAX_VOICES` (6) nearest within
  `HEARING` (160 m), the one you sit in first, and their revs, mix and Doppler, which the browser plays in
  `client/src/vehicleaudio.ts` and the Quest in `crates/quest/src/engines.rs`.

## The vehicle overview

One page with every kind at `/vehicles/index.html` (`client/public/vehicles/index.html`), linked from the
settings page: cards by archetype with a picture, key numbers (health, top speed, mass, seats, thickest
plate), weapons, armour, mobility and size, and crew, with a filter (`?q=tank`). The service worker leaves
`/vehicles/` alone (`navigateFallbackDenylist` in `client/vite.config.ts`).

Nothing on it is typed by hand. After changing a vehicle's numbers, weapons or armour, regenerate it (the
middle step only after a model change):

```sh
VEHICLE_SHEET=1 cargo test -p server -- writes_the_vehicle_sheet           # docs/vehicles/vehicles.json
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/render_overview.py -- --only <slug>
                                                                           # client/public/vehicles/img/<slug>.webp
node tools/vehicles/build_overview.mjs                                    # client/public/vehicles/index.html
```

- **Numbers** come from `crates/server/src/mechanics/vehicles/sheet.rs`, in the server crate because a shell's
  blast and penetration (`burst_of`, `pen_of`) are the server's and the hull's mass the sim's
  (`sim::hull_mass`; other solids weigh nothing). Archetype and model come from its `KINDS` table:
  `every_vehicle_kind_is_on_the_overview_once_under_a_listed_archetype` fails for a missing kind and
  `every_overview_model_is_a_file_the_client_has` for a missing model. Top speed is `Spec::max_speed`, a
  plane's level top √(thrust / drag), a walker's `Gait::max_speed`, a drone's or missile's `*_SPEED`, a
  helicopter's the flat-out speed its file gives. A weapon's rate is `60 / cooldown`, "jams after" the rounds
  to 255 heat from cold, a shell's range its speed times its life. Plates are listed in the order matched.
- **Pictures** (`tools/vehicles/render_overview.py`) render each model from ahead, right and above in
  Workbench at 720×405, transparent, in the paint the clients give it (`crates/looks` through
  `client/src/render/looks.generated.json`). Kinds drawn in code (drones, missile, mortar, Pak, raft,
  submarine) get their side outline to scale.

## Not done

- Riders take no crash damage, and debris hurts nobody.
- No horn, and no repair short of the car wash or coming back as new.
- Rotors have no collider; the wind is the same everywhere; there is no dynamic rollover.
- A vehicle whose crew are all dead has no "knocked out" state.
- The helicopter's rockets and the drones are not judged by armour.
- Rapier's `enhanced-determinism` might bring the builds closer on a sliding hull; it is untried against the
  WASM and would move several scripted runs.
