# Vehicles XXX: the Sentinel, and the Gullwing's brake

A new car, the Sentinel (`KIND_SCANNER`, id 57), is a long, low, gloss-black coupé with a red scanner that sweeps from side to side across its nose. It takes over the cold-gas hop and hover from the Gullwing. On both cars Space is the handbrake. Shift boosts the Gullwing, and hops the Sentinel.

## In play

| Id | Kind | In the game | Seats | Top speed | What it is |
|---|---|---|---|---|---|
| 57 | `KIND_SCANNER` | Sentinel | 2 | 62 m/s | A black eighties coupé with a sweeping red scanner and cold-gas lift nozzles |
| 10 | `KIND_ROADSTER` | Gullwing | 2 | 62 m/s | The steel wedge on gull wings, now with a car's boost |

- **Sentinel.** Its controls are `Buttons::Stunt`:
  - Shift (run) hops it, and holding Shift hovers it, with the stick leaning and turning it;
  - Space (jump) is the handbrake;
  - the air tank refills on its wheels.

  The hop, the hover and the tank are unchanged from [VEHICLES-VI.md](VEHICLES-VI.md). Their constants are renamed `SCANNER_*`: `SCANNER_AIR`, `SCANNER_HOP_SPEED`, `SCANNER_HOVER_*` and the rest. It has no rear-nozzle boost: that, and `ROADSTER_BOOST_*`, are gone. Holding Shift does not floor the throttle as a car's boost does, so in the air the stick alone leans it. Its touch buttons (HOP, BRAKE) and seat hints come from the seat role `stunt`, which was `roadster`.
- **The scanner** runs while the Sentinel's lamps are on and it is not a wreck. The driver switches the lamps with L (`FLAG_LAMP`), and the server puts them out when the driver leaves, so a parked Sentinel is dark. There is no protocol change.
  - The light runs from the driver's side to the other in `SCANNER_SWEEP_MS` (0.9 s), then back.
  - Two dimmer lamps trail behind the lit one.
  - A red point light follows the lit lamp.
- **Gullwing.** It changes from `Buttons::Stunt` to `Buttons::Boost`:
  - Shift is a car's engine boost (`Boost::CAR`, from a `BOOST_FULL` tank), and its rear nozzles still puff while it is on (`THRUST_BOOST`);
  - Space is the handbrake again.

  Everything else about it is as [VEHICLES-XXIX.md](VEHICLES-XXIX.md) describes.
- **Placed** beside the Gullwing in `umea` and `vindeln`, and sold at the dealers for 350.

## Tuning

- **Size and mass.** The body is 4.7 m long and 1.8 m wide (`SCANNER_HALF_EXTENTS`), at about 1.2 tonnes. It runs on 0.33 m wheels with all four driven, the same drive as the Gullwing.
  - Flat out, the client's WASM prediction and the server drift a centimetre or two apart sideways, so the thrust fixture in `vehicle.spec.ts` allows 5 and 10 cm at its 180- and 240-tick checkpoints.
  - After the hover it lands and slides on the handbrake, and the two builds end metres apart. The last checkpoint holds only the tank.
- **Ride height.** It settles at `SCANNER_RIDE_HEIGHT` 0.437 m, measured by `ride_heights_differ_between_cars`.
- **Centre of mass.** `com_drop` 0.2 m keeps it on its wheels at full lock.
- **Doors.** It has front doors (`SCANNER_DOOR`), measured off the model.
- **Cabin.** It is a `Solid::cabin` behind glass (`Exposure::Glazed`).

## The model

```sh
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_car.py -- --only scanner --preview <dir>
```

`build_scanner` builds about 2,100 triangles with `build_saloon`:
- a sharp, low nose sloping a long way up to a raked windscreen;
- a short roof and a long fastback;
- black flush bumpers, a black tail panel and a chin spoiler;
- dish wheels.

Its parts:
- The scanner is `SCANNER_LAMPS` (8) lenses in a black slot across the nose. Each is its own node, `scanner_0` (the driver's side) to `scanner_7`, in material `scanner`.
- The six lift nozzles are `nozzle_lift_N` underneath, which `CarModel.jets` reads as it did the Gullwing's. It has no rear nozzles.
- The game paints the body `0x0e0f12`.

## Client

- `CarModel` finds the `scanner_N` nodes. `scan(lit, trail)` draws one lamp at full glow and its trail dimmer, and returns where the lit lamp is.
- `Scanners` (`entities/presenters/scanner.ts`) runs the sweep. `scannerAt(now, lamps)` works out which lamp is lit from the frame's clock, so every Sentinel sweeps in step.

## Tests

- **Sim:**
  - `a_sentinel_hops_on_run_and_brakes_on_jump` also checks that the Gullwing and the sports car brake on jump and boost on run;
  - `only_a_sentinel_has_thrusters_and_a_car_its_boost`;
  - the hop, hover, refill and fixture tests, now run on the Sentinel.
- **Server:** `a_sentinel_driver_hops_on_run_and_brakes_on_jump` and `a_gullwing_driver_brakes_on_jump_and_boosts_on_run`.
- **Client:**
  - `car.spec.ts` checks the Sentinel's wheels, doors, seats and lift nozzles, the Gullwing's rear nozzles, and that its scanner lamps run across the nose and no other car has them;
  - `scanner.spec.ts` checks the sweep, that the scanner runs only with the lamps on and the car whole, and that it is on no other car;
  - `vehicle.spec.ts` checks the prediction of the thrusters on the Sentinel.
