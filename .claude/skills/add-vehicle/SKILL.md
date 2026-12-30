---
name: add-vehicle
description: Add a new vehicle kind to Ragnarok end to end: the shared Rust definition, physics tuning, weapon mounts, the client model and presentation, the Blender model, tests, docs and world placement. Use when the user asks for a new car, truck, tank, aircraft, gun or other drivable or crewed vehicle, or for a variant of an existing one.
---

# Adding a vehicle kind

A vehicle kind touches about 15 files across Rust, TypeScript and Blender. Work through the steps in order. Two existing kinds make good templates:

- **The golf cart** (`crates/shared/src/vehicles/golf_cart.rs`, commit `1e89641`): a plain car with no weapons. It is the smallest complete example; `git show 1e89641 --stat` lists every file a car touches.
- **The RG-32** (`vehicles/rg32.rs`): an armoured car with a mounted machine gun, a gunner standing in its hatch, custom springs, a gun that overheats and a baked surface. Copy from it for anything armed.

Other kinds to borrow from: a turret on a hull is `tank.rs`; a gun on its own carriage is `pak.rs` or `mortar.rs`; flying is `heli.rs`, `plane.rs` or `seaplane.rs` (an `Airframe` with `floats`); legs are `walker.rs` or `hen.rs`.

## 0. Decide before you write

Settle these first, and ask the user about anything the request leaves open:

- **Name.** Use a generic name, not a brand ("Saloon", not a maker's), unless the user names the vehicle they want.
- **Kind id.** The next free `KIND_*` in `crates/shared/src/consts.rs`. Animals share the id space, so check them too.
- **Seats.** At most `MAX_SEATS` (13, the bus's). Seat 0 drives. For each other seat, decide whether it is a passenger who fires their own gun (`crew_guns`) or works a mount.
- **Exposure.** `Exposure::Open` (the crew can be shot), `Glazed` (behind glass, still hittable) or `Sealed` (inside armour).
- **Weapons.** One `MountDef` per weapon. See the table in step 2 for what the client can see of each.
- **A reference drawing.** Ask for, or find, a dimensioned three-view (side, front, top) and trace the model from it, rather than guessing proportions. Real vehicles are built at their real size, like the tanks and the Huey. The helicopter's builder (`tools/vehicles/build_heli.py`) reads points off the side view in pixels with a `side(px, py)` helper (pixels per metre, the pixel column of a datum and the pixel row of the ground), and lofts the body through those stations.
- **Style.** Plain flat paint in one colour, no camouflage. Leave out thin rods (probes, aerials, skid struts), which read as noise at a distance. Glass frames are thin (about 2 cm).
- **Placement.** Every kind appears only where the map editor places it (`placed_vehicles`, read by `Vehicles::on_start` in `crates/server/src/mechanics/vehicles.rs`); the server places none on its own. A test that needs one places it in its test world's `placed_vehicles` (`for_tests::parked` in `mechanics/mod.rs`) or calls `for_tests::add_vehicle`.

## 1. Shared definition (Rust)

Create `crates/shared/src/vehicles/<kind>.rs` with `use super::*;`. In it:

- **Constants**, named `<KIND>_*`: `SEATS`, `HALF_EXTENTS` (half the chassis box, metres), `WHEEL_RADIUS`, `TRACK_HALF`, `AXLE_Z`, `HARD_POINT_Y`, `SUSPENSION_REST`, `RIDE_HEIGHT`, `MAX_STEER`, `MAX_SPEED` and `SEAT_HEADS`. Each gets a doc comment with its units. Write arrays as literals, because `gen-consts` cannot evaluate expressions.
- **Frame.** Hull frame: +Y is up, the nose is −Z, and the box centre is the origin. `SEAT_HEADS` holds one head point per seat. A seat on a turning mount also gets its yaw-0 head here, so that both `seat_heads.len() == seats` and the model's seat markers hold.
- **`ARMOR`.** Plates are usually `SHEET.plates` for a soft-skinned vehicle. Modules are `Part::Engine`, `Part::Fuel`, and `Part::Breech` for a gun that can be shot out.
- **A cabin.** A `Glazed` car's hull box stops at the beltline, so give it a `Solid::cabin` (a `Role::Shot` solid only rounds meet) from the hull's top to the roof, measured off the model's glass, and `plates: GLAZED.plates`, or rounds fly through its windows. A gun above the hull that should be shot out needs a `Role::Shot` solid round it too (`Part::Breech`, as the Huey's door gun has), unless it would stand in front of its own gunner, as the RG-32's would. See [VEHICLES.md](../../../docs/VEHICLES.md#what-a-round-can-strike).
- **What rounds meet.** The hull box is the physics: its size sets the mass, the inertia (a rotor's turning and its tail rotor's drift too) and the ride, so keep it simple and close to the body. A vehicle whose outline is not a box (an aircraft, a walker) gets `Role::Hit` solids that follow the model, nose to tail and the wings with what hangs under them; once a kind has any, rounds meet only those, and the box and its other solids are left for the physics (see `heli.rs` and `titan.rs`). Do this from the start rather than by resizing the box later. Every armour module must lie inside a hit shape, or no round can reach it. Check with a test that casts rays at it (`rounds_meet_the_helicopters_own_outline_not_its_physics_box` in `armor/tests.rs`): a miss over the top, a hit on each part that sticks out.
- **Armour on hit shapes.** A strike on a `Role::Hit` solid names it by its index in `spec.solids`, so a plate goes on one with `Plate::hull(..).on(i).all_round()` (the gunship's glass and skin), or on all of them with `.anywhere()` (the Titan). `On::Hull` plates never match such a kind. A part meant to stay easy to shoot (a tail rotor) gets no plate: a round meets it bare. Glass crew who must be safe from rifles are `Exposure::Armoured` (seen, but reached only through the armour via `Module::crew`), not `Glazed`. Prove what a rifle round does with a test (`an_ak_does_the_gunship_no_harm`).
- **`pub(super) const <KIND>: VehicleDef`.** Copy the template's and fill in every field; there are no defaults.

Then wire it in:

- `consts.rs`: add `pub const KIND_<KIND>: u8 = <id>;` with a doc comment, and `pub use crate::vehicles::<kind>::*;`.
- `protocol.rs`: add the kind to the `pub use crate::consts::{KIND_...}` list.
- `vehicles.rs`: add it to the `crate::protocol::{...}` import, add `pub mod <kind>;`, and append it to `VEHICLES`, which is kept in id order.
- `vehicles.rs` tests: add it to `only_armed_kinds_have_a_gun...` when it is armed.

**Spec tuning notes:**
- `density` × box volume is the mass; aim for something believable.
- `engine_force / mass` is the launch acceleration (the jeep's is about 7.7 m/s²).
- `max_suspension_force` must carry a quarter of the weight per wheel with margin.
- `springs`: `Springs::FIRM` unless it should ride differently; `Springs::TANK` on tracks, `Springs::SHORT_TANK` under a hull shorter than a tank's. Rapier scales the spring and damper by the chassis mass, so the sag is g/(wheels·stiffness). At landing the compression damping does most of the work, so a softer ride needs lower `compression` as well as lower `stiffness`.
- `com_drop`: a tall or softly sprung vehicle rolls over at full lock flat out unless its centre of mass is low. The RG-32 needed 0.45 m. Find the value with the full-lock test.
- `skim`: `Some(...)` only for light, fast cars that can skip over water.

## 2. Weapons (if any)

A `MountDef` lists the seat that works it, `aim`, `muzzle`, `fire`, `cooldown` (ticks between rounds), `spread`, `recoil` and `rock` (how the shot shoves and tips the hull; `MountDef::STEADY` for not at all), `heat` (per round, of 255; `GUN_COOL` takes 1 off a tick), `ammo`, `needs` and `show`. The server's `Gunnery` mechanic works any mount, so arming a vehicle needs no new server code.

`show` decides what reaches the client:

| `Show` | Replicated as | Notes |
|---|---|---|
| `Turret` | `turret`: yaw, pitch, shots, range, heat, flags (`TURRET_JAMMED`) | At most one per kind. The usual choice for a vehicle's main gun |
| `Pintle` | `pintle`: yaw from the turret, heat, jam | Only on top of a `Turret` listed before it (the tank's roof gun) |
| `Guns` / `Rack` | `arms` | A pilot's forward guns and bombs |
| `Hidden` | nothing | Rocket pods and the like |

- **Full-circle traverse:** `Aim::Mount { yaw_limit: None, .. }`.
- **A machine gun** fires `Fire::Hitscan { weapon: WEAPON_MG, pen: Pen::ball(near, far, range, calibre), .. }`. Size `heat` so that holding the trigger jams it after a few seconds: net heat per second = rounds/s × heat − 60, and it jams at 255.
- **A gunner in a glass nose** (the helicopter's) looks out from their own head in first person, not from over the gun: give the mount's `Eye` an `inside: Some(<head in the hull frame>)` and the client's `gun` rig the same point as `inside`. The server lays the gun from it, so rounds land at the middle of the screen. Every other `Eye` has `inside: None`.
- **A crewed mount the gunner turns with:** `mount_seat: Some(MountSeat { seat, pivot, head })`. `crew_gun` already leaves out a `mount_seat`, so that gunner does not also fire their own rifle.

## 3. Client

1. Run `cd client && npm run gen:consts`, then `UPDATE_PARITY=1 cargo test -p shared`. These regenerate the constants and tables.
2. `client/src/net/codec.ts`: add `KIND_<KIND>` to the kinds it re-exports from `@/sim/consts` (flags in `protocol.rs` are generated).
3. `client/src/sim/slip.ts`: add `<KIND>_WHEELS` using `corners(...)`, where `width` is the tyre width.
4. **Model.** A car built by `build_car.py` gets a `CarKind` entry in `client/src/render/car.ts` (`KINDS`). If it has a turning gun, add a class extending `CarModel` that finds the `turret` and `gun` nodes, turns them in `update(..., seats, turret)`, and provides `barrel()` and `recoil()` (see `render/rg32.ts`). Any other kind needs its own model and loader.
5. **`client/src/kinds/<kind>.ts`** is the `VehicleKind`. Fill in:
   - `model` and `load`;
   - `ride.seats`, one `SeatView` per seat. Each has a rig (`DRIVE`, `RIDE_ALONG`, `{ name: 'gun', hull: [yawLimit, pitchMin, pitchMax] }`, ...), a `role`, a `board` prompt, and optionally `gauges` (`'heat'` for a turret gun's heat bar), `sight` and `stand` (the occupant is drawn standing, not sitting);
   - `fx`: wheels, exhaust and `bay`, the engine's position, where a hurt one smokes from.
6. Register it in `KINDS` in `client/src/kinds/index.ts`.
7. Add it to `VEHICLE_KINDS` in `client/src/editor/placements.ts`, with an icon letter no other entry uses.
8. **Gun fire effects.** The `Turrets` presenter in `client/src/entities/presenters/guns.ts` only draws fire for model classes it lists. Add a branch for the new model: a gun whose rounds the server does not send (a `Fire::Bullet` mount) fires each round counted with `this.world.rounds.fire(id, muzzle, direction, range, weapon)`, the vehicle's id and the mount's weapon (`WEAPON_MG`, `WEAPON_BLASTER` for an Ion's bolt, `WEAPON_AUTOCANNON`), and its arc is cast in `client_core::mounted`; on the Quest `guns::bullets` reads the same from the mounts. Cannons go through `fired`.

## 3b. The Quest

The Quest draws, hears and drives every kind too ([PARITY.md](../../../docs/PARITY.md)). Its per-kind knowledge is in `crates/quest/src`. Find each place a similar kind is named (`grep -n KIND_STRF crates/quest/src/*.rs`) and add the new kind beside it:

- **`models.rs` `MODELS`:** the kind's `.glb` file, `painted` (glossy) or `armoured` (matt); its colours come from `looks`. `every_vehicle_kind_has_a_model_on_the_headset` fails until it is there.
- **Its model is the browser's `.glb`.** Build every model in Blender (`tools/vehicles/build_*.py`), never in TS: both clients read the file. A small model of boxes and cylinders can be given in the game's frame through `gameframe.py`, as `build_drones.py` does. To match a detailed model you have (a download), follow the low-poly-model skill: keep it in the gitignored `tools/vehicles/sources/<kind>/`, measure it with that skill's scripts and build simple solids to the numbers, as `build_strv122.py` does; never import its meshes or textures, and credit it in `client/public/models/CREDITS.md` as its licence asks. For fine detail without the polygons, the bake-vehicle-surface skill (not for a camouflaged kind).
- **Its engine sound (both clients):** a `KindSound` row in `crates/looks/src/engines.rs` `KINDS`: its chop's filter and its `Motor` (one of the engines there, or a new `SynthSpec`, its revs and gearing, `top` its `MAX_SPEED`). A kind with no row is heard as a jeep.
- **Its look (both clients):** a row in `crates/looks/src/kinds.rs` `KINDS`: its paint, its gun's slide, how its turret gun's shot looks (`.firing(&muzzles::…)`, which both clients' muzzle flashes read) and whether it has lamps; `.closed(<seat bits>)` for the seats inside a closed hull, cabin or cockpit, from which the world is heard muffled (`EVERY` for a saloon or van, `CREW` for a tank whose third man rides on the roof; nothing catches one left out, so check it against the seats); `.flying(Rotor { speed, tail }, Searchlight::…)` for a helicopter; and `.propelled(<Prop>)` for a kind whose model has a `prop` node (`looks::spin`: `PLANE_PROP`, or a new `Prop` for its own rule). `cargo test -p looks` fails until it has one; then `UPDATE_PARITY=1 cargo test -p looks` writes the browser's copy, which `render/looks.ts` reads (`coatsOf`, `slideOf`, `lookOf`).
- **Armed:** `guns.rs` (`turret_gun`: what its turret gun sounds like and its barrel length; `bullets` if its rounds are drawn in flight).
- **Wheels or tracks:** `tyres.rs` (the tyre-mark width, as `WheelLayout.width` in `slip.ts`).
- **Tracked:** build each side's track with `track("track_L", …)` and `track("track_R", …)` in `common.py`, not `hull.ring`, with a `TRACK_PITCH` for its links, and give its look `.tracked(&tracks::…)` (`looks::tracks`). The browser then scrolls linked shoes round it (`render/tracks.ts`, for a `TankModel`), and `tracks.spec.ts` lists it with its pitch. Fit the sprocket to the links first with `fit_sprocket`, which also gives the track's link count, and build every wheel with `tracked_wheels`, as `build_tank.py` does: it writes the `gearing` both clients turn the sprocket and the idler by, so the teeth stay between the links, and the plain `wheel_far` both draw from far off. Pass the loops through `track_points` and give its `TankLayout` a `settled`, and its road wheels ride the ground with the track bending under them. Give both its track modules `.over(&<KIND>_WHEELS_Z)`, the Z of the model's road wheels front first (`tracks.spec.ts` checks them), so that shells take them off. Round wheels cost triangles: a tracked kind is about 7,000 to 11,000, most of it running gear, and its spec holds its budget.
- **Flown:** `flying.rs` `Way::of`, and a cockpit in `shared/src/cockpit.rs` if the pilot holds a stick.
- **Generic, by node name:** the turret, gun, wheels, rotors and steering wheel are trained and spun from the model's `turret`, `gun`, `wheel_*`, `rotor`, `prop` and `steering` nodes (`turret.rs`, `spin.rs`). Keep the browser's names; how fast the rotors and a `prop` turn comes from the kind's `.flying(..)` or `.propelled(..)` in `looks` (above), and `models.rs`'s tests fail for a `prop` with no rule.

Then run `cargo test -p quest`. If something can't be done for the Quest yet, add a line for it to PARITY.md's "Not on the Quest yet".

## 4. The model

For a car, add a `SPECS` entry and a `build_<kind>()` to `tools/vehicles/build_car.py`, and register it in `BUILDERS`.

- **Frame.** Blender is x right, y forward, z up, so a game point `(x, y, z)` is Blender `(x, -z, y)`. The ground is `ride` below the origin.
- **Nodes.** Wheels come from `add_wheels(spec, lugs, rim_ratio)`, which names them `wheel_*` on `pivot_*`. `add_seats([...])` places `seat_N` markers at the `SEAT_HEADS`, converted to Blender's frame. A car with a steering wheel gets it, its column and its dials from `cockpit(body, wheel, dash=...)` (or through `cabin` and `seats_for`), which returns the `steering` part the game turns; the inside of the body needs no modelling (docs/VEHICLES.md#inside-a-car).
- **Doors.** A closed car built with `build_saloon` has its front doors split off as `door_FL` and `door_FR`, hinged on their front seams (VEHICLES.md#doors). The build prints a `doors <kind>: hinge_L (game) ...` line: copy its hinge, length and height into a `<KIND>_DOOR: DoorDef = DoorDef::front(...)` and set `doors: &[<KIND>_DOOR, <KIND>_DOOR.mirrored()]`. Every other kind sets `doors: NO_DOORS`. Raise the count in `every_door_hangs_on_its_cars_side…` in `crates/shared/src/vehicles.rs`; `car.spec.ts` checks the door nodes against the hinges.
- **A turning gun** is a separate `Part("turret", location=pivot, parent=body_obj)` with a `Part("gun", parent=turret_obj)` child, both with their origins on the gun pivot.
- **Size.** Keep it under about 2,500 triangles; `car.spec.ts` checks this.
- **No two faces in one plane.** Two faces that lie in the same plane, facing the same way, flicker (z-fighting). Within one part `build()` cuts the earlier face away where the later one lies on it (`bury_covered` in `common.py`; after a `join`, call `common.bury_object`), and a door is cut where it lies on the body it closes into. Between parts that move against each other (a turret, a gun, a wheel) nothing can cut, so keep their faces a centimetre apart: a gun's cradle a little narrower than its slot, a wheel's face inside its guard.

Build it and look at the previews:

```sh
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_car.py -- --only <kind> --preview <scratch dir>
```

Read the `_three`, `_side` and `_rear` PNGs and fix anything that looks off.

## 5. Tests

- **`crates/sim/src/vehicle/tests.rs`:**
  - add the kind to `ride_heights_differ_between_cars`, then write the measured height into `<KIND>_RIDE_HEIGHT`, the `SPECS` `ride` and the slip layout;
  - add a test that it reaches top speed and stays upright at full lock, keeping the run short because the test world ends about 200 m out;
  - add any handling claim the user asked for, e.g. softer springs than the jeep.
- **`crates/server/src/mechanics/gunnery/tests.rs`,** if armed: spawn it with `crate::mechanics::vehicles::add_vehicle`, seat the gunner, and check that it aims, fires, jams and clears. Check what the snapshot shows with `game.seen(vid)`.
- **Client:**
  - add the kind to the `describe.each` in `client/src/__tests__/car.spec.ts`, which checks wheels, seat markers, headlights and the triangle budget;
  - add a `<kind>.spec.ts` for its gun (node parenting, `barrel()` against the server's aim), its seats (`seatHead`, `crewGun`, `stand`) and its gauges.

## 6. Docs and placement

- Add a section for it to `docs/VEHICLE-KINDS.md`, as short as the others there: what it is in play, what makes it different to drive or fight, its seats and weapons in words, and its definition and model builder. Numbers stay in the code and on the overview sheet; a protocol change goes in NETWORKING.md.
- Put it on the vehicle overview (docs/VEHICLES.md#the-vehicle-overview): a row in `KINDS` in `crates/server/src/mechanics/vehicles/sheet.rs` with its archetype and its model's file name (`None` for a kind drawn in code). `every_vehicle_kind_is_on_the_overview_once_under_a_listed_archetype` fails until it has one. Then rebuild the page:
  ```sh
  VEHICLE_SHEET=1 cargo test -p server -- writes_the_vehicle_sheet
  /Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/render_overview.py -- --only <slug>
  node tools/vehicles/build_overview.mjs
  ```
- This is the only way to put it in a world: add `{"kind": <id>, "lat": ..., "lon": ..., "yaw": ...}` to `worlds/<world>/area.json` `vehicles`. Place it beside existing vehicles, about 5 m apart, matching their yaw. The server skips a vehicle that does not fit its spot and logs "placed vehicle does not fit; skipped".

## Reworking an existing kind

Resizing or remodelling a kind that is already in play touches more than its model. Go through:

- **Its numbers in `vehicles/<kind>.rs`:** `HALF_EXTENTS`, the gun's pivot and length, `SEAT_HEADS`, each seat's eye, the armour modules, and the solids. Keep the physics box and change the hit shapes where you can (see "What rounds meet"), since a new box changes the handling.
- **A flier's flight numbers,** if the box does change: re-measure the hover lever with its test, re-record the scripted flight's checkpoints in both `crates/sim/src/vehicle/tests.rs` and `client/src/__tests__/vehicle.spec.ts`, and check its drift, ceiling and autorotation tests. `tail_arm` sets the tail rotor's sideways drift against the box's inertia, so a longer box needs a longer arm to drift as before.
- **Tests that name points on the hull:** the armour tests shoot at a module by its position (`gun_at(.., [x, y, z], ..)`); move those with the module.
- **Size-dependent client numbers:** the chase camera's distance (`<KIND>_DISTANCE` in `render/scene.ts`), `downwash`, and `fx.bay`.
- **Where it stands:** a helicopter's spot by a dealer (`DEALER_HELI_OUT`), and its neighbours in every `worlds/*/area.json`. Measure the gap to each and report any that now overlap; leave the user's placements to them.
- **The model's own spec** (`client/src/__tests__/<kind>.spec.ts`): node positions against the constants, and its triangle budget.

Then regenerate (`npm run gen:consts`, `UPDATE_PARITY=1`), bump `PROTOCOL_VERSION` if a wire field changed, and rebuild the overview as in step 6.

## 7. Verify

First run the crates you changed with a filter (`cargo test -p sim -- <kind>`, `cargo test -p server -- <kind>`); they show most failures in a minute. Then run the full CI set from `AGENTS.md` in the background, and stop any test that runs past 60 seconds to find out why: `cargo test --workspace`, `cargo clippy ... -D warnings`, and in the client `npm run build:wasm`, `npm run type-check`, `npm run lint` and `npx vitest run`. Then list what still needs trying in the running game: how it drives, boarding each seat, the gun, and the pose.
