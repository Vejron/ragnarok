# The bomb sight

A plane's pilot (the triplane and the seaplane, [VEHICLES-IV.md](VEHICLES-IV.md), [VEHICLES-XI.md](VEHICLES-XI.md)) can hold right mouse to look down a bomb sight under the plane. It works much as a Norden sight did:
- the plane flies itself straight and level,
- the pilot lines up the target with small rudder corrections,
- the pilot lets a bomb go when the target reaches the marker.

## What you get

- **Hold right mouse** (on a touch screen, `SIGHT`).
  - The view drops to a lens 1.2 m under the plane. It looks down and ahead along the heading, with no bank and a 55° field of view (the loitering drone's belly lens, `DOWN_FOV`). The plane itself is hidden.
  - Letting go returns to the chase view. The look is reset to straight ahead, so the plane flies on as it was going.
- **The tilt.**
  - A bomb let go at 100 m and 35 m/s lands about 110 m ahead, out of sight of a lens looking straight down.
  - So the sight opens tilted onto where a bomb would land: it falls for `√(2h/g)` (with the game's `GRAVITY` of 20 m/s²) and carries the plane's speed forward.
  - Mouse up and down then tilts it, from straight down to 20° under the horizon (`BOMBSIGHT_MIN_TILT`). Sideways mouse does nothing.
- **The marker.**
  - A pulsing orange ring the size of the bomb's blast (`BOMB_RADIUS`, 6 m), with a beam rising from it, shows where a bomb let go now would land.
  - It is `dropTrajectory` (`client/src/sim/grenade.ts`). That function steps the bomb as the server's `step_shells` does: from the bomb rack's pivot, with the plane's velocity, under gravity, to the first thing a ray meets.
  - The ring is the mortar's (`render/mortar-arc.ts`). Out of the sight the usual ribbon arc shows instead.
- **Left mouse drops a bomb** in the sight, and the forward guns stay silent. C drops one at any time, in the sight or not.
  - This is only a key binding in `InputController.sample`: in the sight the trigger is sent as `BUTTON_CROUCH`, the rack's trigger, in place of `BUTTON_FIRE`.
  - The server's gunnery is untouched, so the rack's cooldown, its four bombs and the 4 m least height all hold as before.
- **The flying.** While the sight is held:
  - The nose settles to the horizon and the wings level, whatever W, S and the mouse do. Space and Shift still set the throttle.
  - A and D work the rudder alone. The plane yaws at `PLANE_SIGHT_RUDDER` (0.3) of its full yaw rate without banking, about 9° a second at cruise.
  - Near the edge of the world, the autopilot still turns it back.
- **The HUD.**
  - A darkened lens edge.
  - A fine cross, open in the middle.
  - A drift line up the screen along the heading, ticked every 40 px, for the target to slide down.
  - `BOMBSIGHT · <n> BOMBS · <height> M` below the middle.
  - The nose cross and the aim circle are hidden.

## How it works

- **Shared physics.** `CarControls::driven` (`crates/sim/src/vehicle.rs`) sets `bombsight` for any kind with an `airframe` whose driver holds `BUTTON_ALT`, and drops the `aim` meanwhile.
  - `wing()` (`crates/sim/src/vehicle/flight.rs`) then flies level pitch, level roll and `steer * PLANE_SIGHT_RUDDER` yaw.
  - The flag crosses into the client's prediction as the 11th value of the controls array (`CONTROLS_LEN`, `crates/sim-wasm/src/lib.rs`, `client/src/sim/motor.ts`).
  - The server and the predicting client fly the same plane. Nothing new goes over the wire, since the aim button already does.
- **Client only.**
  - The camera is in the aviator rig (`client/src/cameras.ts`). The tilt is the rig's own, moved by the mouse's pitch, which is put back to 0 every frame.
  - `Cameras.bombsighting` feeds the arcs (`client/src/arcs.ts`) and the HUD (`hud/aim.ts`).

## Tests

- `crates/sim/src/vehicle/tests.rs`:
  - `in_the_bomb_sight_it_levels_its_wings_and_nose_by_itself`
  - `in_the_bomb_sight_a_and_d_work_the_rudder_turning_it_gently_without_a_bank`
  - `holding_aim_in_a_plane_takes_the_bomb_sight_and_the_mouse_no_longer_flies_it`
- `client/src/__tests__/input.spec.ts`: the trigger lets go a bomb in the sight and fires the guns out of it.
