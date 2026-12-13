# Vehicles X: the submarine

The submarine is a small diesel-electric boat that can go under. Its captain steers it and takes it up and down. Its weapons officer looks through the periscope and fires guided missiles straight up out of four launch tubes in the deck. Once a missile is up, the officer flies it from its nose with the mouse, as a loitering drone is flown, until it hits something.

## In play

- **The submarine** (`KIND_SUBMARINE` = 25) has 250 hp and two seats, both sealed in its hull. It appears only where it is placed in the map editor (**Submarine**, B in the palette), on open water. Like the ship, it starts floating, and is skipped over dry land.
- **Seat 0 is the captain.** W and S drive it ahead and astern, up to 8 m/s. A and D work the rudder, which bites only while it makes way. Run (Shift) dives it and jump (Space) brings it up, both at `SUB_DIVE_RATE` (2 m/s). With neither held, it holds whatever depth it is at.
  - On the surface it floats with its middle `SUB_SURFACE_DEPTH` (0.6 m) under and heaves with the waves.
  - It cannot rise higher than that, and the bed stops it going lower.
  - The captain's hint line shows the depth.
  - With nobody at the helm it holds its depth and drifts to a stop.
- **Seat 1 is the weapons officer, at the periscope** (the `periscope` rig).
  - The view is first person from the periscope's head, `SUB_MAST_HEIGHT` (5.5 m) above the hull's middle. It turns all the way round with the mouse and tilts ±0.35 rad.
  - Holding right mouse zooms it in as a gun sight does. The round scope mask and crosshair stay on screen.
  - The periscope is raised while they sit there, and everyone sees it rise out of the sail and turn.
  - A raised periscope gives the boat away from afar. Its lens glints: brightest when it looks straight at you, faint from behind, and never smaller on screen than a few pixels. The glint ignores fog, so it shows as far as the submarine is sent (`INTEREST_RADIUS`, 300 m). At periscope depth, where only the mast cuts the water, it also wears a collar of foam and trails a white streak while the boat moves.
  - Once the head is under the water, the view is the murk.
- **Firing.** A fresh press of fire launches a missile from the first loaded tube, but only from no deeper than `SUB_LAUNCH_DEPTH` (4.5 m), which is periscope depth.
  - The missile leaves the tube slowly, almost straight up (about 89°), at `SUB_LAUNCH_SPEED` (12 m/s). Fired from under the water, it comes up out of the surface with a splash.
  - Everyone near sees it go. From a tube in the open air there is a glare, a column of fire and sparks out of the mouth, and the motor's smoke rolling out over the deck and climbing after the missile. From a tube under water the sea over it erupts in steam and spray instead. The fired tube smokes for a few seconds afterwards (`TUBE_SMOKES`).
  - The officer is now flying it, and their camera is its nose camera.
  - The tube's lid stands open until it is loaded again, `SUB_TUBE_RELOAD` (20 s) later. The officer's hint line counts the tubes ready, or says when they are too deep to fire.
  - A lone captain can switch seats with R to fire, as in any vehicle.
- **The missile** (`KIND_MISSILE` = 26) is a drone in all but how it flies.
  - It always drives at `MISSILE_SPEED` (70 m/s) along its nose, and steers as a finned missile does, skid-to-turn: it points its nose at where its flier looks with pitch and yaw and keeps its wings level, rather than banking into turns as the loitering drone does (`Lift::Missile`). Near vertical, where there is no level to find, it holds its roll. Its motor speeds it up by no more than `MISSILE_SPEED_UP` (18 m/s²), and its fins bite with the square of its share of `MISSILE_FIN_SPEED` (65 m/s). So it climbs almost straight up for about 2 s, then pitches over towards the look as it gathers speed, levelling out about 125 m up some 4 s after launch.
  - Fire sets it off. E lets it go.
  - It also goes off on any hard contact, near a soldier, or when its 20 s motor burns out and it has fallen for 3 s more.
  - It reaches out to `MISSILE_RANGE` (1,500 m) from the submarine.
  - Its warhead is between a rocket's and a loitering drone's: 8 m and 250 damage (`WEAPON_MISSILE`).
  - A rifle round or two brings it down.
- **Back at the periscope.** However the missile ends, the officer is back in their seat with the view where the periscope points. Their body never left the submarine: it stays sealed in the hull and goes where the submarine goes. It is not drawn kneeling anywhere.
- **Damage and wrecks.** Rifles and machine guns ring off its 25 mm pressure hull; shells go through.
  - The water stops what is fired into it a little way under its still level (`combat::water_stop`):
    - A gun's round, hitscan or in flight, goes on until it is `ROUND_WATER_DEPTH` (1 m) under, or `ROUND_WATER_PATH` (4 m) through the water, whichever comes first. It reaches a hull just awash.
    - A shell or a rocket splashes in and goes on to `SHELL_WATER_DEPTH` (3.5 m) under, or `SHELL_WATER_PATH` (12 m) through the water. A vehicle or a body it meets there it strikes as it would in the air, armour and all. Meeting nothing, it bursts on the surface where it went in, as before. So a submarine just under can be shelled. At periscope depth its sail and the top of its hull are in reach; much deeper, nothing reaches it.
    - A shallow shot goes no further than its path allows, so a round skipping in at a low angle stops close to where it went in.
  - The motors (`Part::Engine`) and the missiles' fuel (`Part::Fuel`) are its modules.
  - Wrecked, it is not thrown: it floods and goes down where it is, as the ship does.

## Diving

`crates/sim/src/vehicle/dive.rs` (`Lift::Dive`) sets the hull's velocities from its state, the controls and the water alone, so the captain's client predicts it with the same code.

- **Holding depth.** The water bears its whole weight. This is a force, not a velocity change: a force is integrated together with gravity, so a depth it holds is held exactly. A velocity change left it creeping up by about 6 cm a second.
- **Trim.** The rise or fall it is asked for is reached at `TRIM` (3) per second:
  - ±`SUB_DIVE_RATE` while jump or run is held;
  - otherwise 0, and it holds its depth;
  - within half a metre of floating, the pull back up to `SUB_SURFACE_DEPTH`.
  
  It never asks for more than that pull, so it surfaces and stops there.
- **Waves.** Their heave fades out over the 3 m below floating, so a submerged hull rides still.
- **Attitude.** It is held level: with the water on the surface, and with the world below it. Its bow dips by up to 0.08 rad as it dives and lifts as it rises.
- **Driving.** The motor, rudder and keel work like the ship's, without the wind.

Test worlds keep their water 10 m deep. Under a terrain the physics has a floor slab 12 m down (`BED_FLOOR`), and a deeper bed is never reached.

The missile flies on the loitering drone's code. `glide` in `flight.rs` is the old `fly_loiter`, generalised over a `Glide` (speed, grip, turn rates, bank, the steepest climb or dive asked for, ceiling). `LOITER_GLIDE` and `MISSILE_GLIDE` are its two uses.

## The server

- **`Submarines`** (`mechanics/submarines.rs`) runs before `Drones`. Each submarine keeps a `Sub` component: each tube's reload countdown, the periscope's yaw from the hull, and whether it is raised.
  - On a fresh fire from the officer, it calls `drones::launch_at`. That is the old `drones::launch` split in two, so that a drone can be started from anywhere, nose up and moving.
  - It then marks the trigger held, so the same press does not set the missile off in `Drones`.
- **A remote seat can now be flown from another vehicle's seat:** `Seat::from`.
  - The officer's `Seats` place in the submarine stays theirs, so their body rides along in it.
  - `Player::embodied` is false for them, so they are not drawn kneeling.
  - When the missile goes, `drones::cut` puts them back in that seat, if it is still theirs.
- The tests are in `mechanics/submarines/tests.rs` (including `a_shell_goes_on_into_the_water_and_strikes_a_submarine_just_under_it_but_not_one_deep` and `a_round_into_the_water_stops_a_metre_under_and_ends_there`) and `crates/sim/src/vehicle/dive.rs`. There is also `a_missile_fired_straight_up_pitches_over_to_the_look_and_runs_up_to_its_speed` in the vehicle tests.

## The client

- **Models.** `submarine.glb` and `missile.glb` are built by `tools/vehicles/build_submarine.py` and `build_drones.py`, and drawn by `SubmarineModel` (`render/submarine.ts`) and `MissileModel` (`render/missile.ts`).
  - Everything on the submarine that never moves is one node of the model: a round hull lofted through sections (an elliptical bow `SUB_BOW` long, a tapering stern), grey above and red under; a flat casing on its back with limber holes; an aerofoil sail with bridge windows and swept diving planes; four tail fins in an X; the tubes' coamings and two hatches in white rescue rings. The casing's deck is the collision box's top, so soldiers stand on it.
  - The screw (five bronze blades), the snorkel, an aerial and the running lights are separate parts.
  - The submarine has a periscope group that slides out of the sail and turns with `sub.scope`, and four lid hinges that swing open while their tube is empty.
  - `SubmarineModel.setSub` takes the camera and the water surface (`SubView`). With them it turns the lens glint to the camera and sizes it by distance, and lays the foam at the waterline.
  - The missile shows a flickering tongue of fire while it is flown, and lights the ground it flies over.
  - Its exhaust is the `'rocket'` exhaust in `KindFx`, drawn by `missileExhaust` (`render/launch.ts`): a jet of fire and a thick white trail. While it is still slow off the tube the fire is longer and sheds sparks, and the smoke is thicker.
  - **A launch has no message of its own.** `SubmarineModel.setSub` tells one by a tube that was loaded in the last `sub` it drew and is not in this one (`takeLaunches`), so a boat that comes into view with empty tubes fires nothing. The `Vehicles` presenter then draws `missileLaunch` at the tube's mouth with a flash of light and a bang, and `tubeSmoke` while the tube still smokes.
- **Seats and HUD.** The seats are `captain`, `periscope` and `missile`.
  - The periscope's view is `Cameras.periscope`. Its mask is the rifle scope's, through `HudStats.periscope`.
  - `HudStats.depth` and `HudStats.tubes` feed the seat hints.

## Protocol

- **The `sub` component** (bit 26) carries a submarine's loaded tubes as a mask, the periscope's yaw from the hull (mrad), and `SUB_MAST_UP`.
- **New ids:** `KIND_SUBMARINE` (25), `KIND_MISSILE` (26) and `WEAPON_MISSILE` (35).
- `PROTOCOL_VERSION` is 75.
