# Wheels on their springs

A car's wheels ride up and down on their springs as it is drawn. On a kerb the wheel goes up into its arch, a car that brakes hard shows its front wheels tucked up under a body that dips, and in the air they hang down. This works on every car with springs, in the browser and on the Quest.

## Where the springs are read

The physics hangs each wheel on a Rapier ray-cast spring (`crates/sim/src/vehicle.rs`, VEHICLES-I.md):
- It casts down the body from a hard point `(±track_half, hard_point_y, axle z)`, `suspension_rest + wheel_radius` long.
- The spring's length is where the ray meets the ground less the wheel's radius, clamped to `springs.travel` shorter than rest.
- With no ground under it, the spring sits at rest.
- The models draw each wheel where its spring settles under the car's weight on flat ground: the wheel's bottom is `RIDE_HEIGHT` below the hull's centre, which the physics tests measure. So a parked car's wheels sit exactly as modelled, a bump lifts one from there, and in the air they drop by the settled sag.

The springs' lengths are not on the wire. The body's pose is, and that pose is what the springs on the server made. So each client reads the springs again itself. `Physics::wheel_heights(kind, position, rotation, hubs)` casts the same ray from each wheel's hard point of the pose as drawn, against the static world, and says where each wheel's centre is held, as a height in the vehicle's frame. On flat ground and at rest this matches the controller's own lengths, and the model's wheels, to under a centimetre (`a_resting_cars_wheel_heights_match_its_springs_…`). A wheel standing on another vehicle is not seen and hangs at rest. Nor is the fixed stand-in a client keeps of every vehicle a snapshot shows, for a soldier to bump into (`set_obstacle`): the car being drawn is one of them, and a ray from inside its hull would meet its own floor and draw every wheel up in its arch.

## How it is drawn

- **Browser.** `CarModel.hubPoints` holds each wheel's `x, z` in the car's frame, read off the model. `Vehicles.draw` asks the sim for the heights under the drawn pose (`Motor.wheelHeights`), and `CarModel.setHeights` moves each wheel's `pivot_*` by the difference from where the model has it (so a steered wheel still turns about its hub), easing it towards its spring over `WHEEL_FOLLOW` (0.04 s). A correction that jumps the pose therefore never snaps a wheel.
- **Quest.** `Spinner::sprung` numbers the same wheels. `Turning::ride` eases them the same way, and `Turning::moved` moves each one by its spring. The Quest's model stands `Parts::centre` below the body, which is taken off the model's heights.
- **Range.** Both clients read springs only within `SPRUNG_REACH` (80 m) of the camera or the player. Further off, a car's wheels settle back to where the model has them.

## Not on springs

- **Tracked vehicles.** Their road wheels run inside a belt baked into the hull, and moving them would pull them out of it.
- **Snowmobile and snowracer.** Their track and runners stay as they are (`RIGID` in `car.ts`).
- **Aeroplane landing gear, the pak and the mortar.** These are drawn by their own models and still stand at rest.
