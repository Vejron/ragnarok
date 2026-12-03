# Vehicles XXXI: wheelspin and locked brakes

Floored against a wall, a car's driven wheels now spin where it stands, the engine revs and the tyres smoke. Stood on at speed, the brakes lock the wheels: they stop turning, the car skids, leaves marks and barely steers until the brake is eased. None of the cars has ABS.

Rapier's ray-cast wheels have no spin speed of their own, so this is not a tyre model. The physics keeps one number per car, its **slip**, and both ends draw and play it.

## The slip

`Car::slip` in `crates/sim/src/vehicle.rs`, read by `Physics::car_slip`, runs from −1 to 1:

| Slip | What it means |
|---|---|
| 0 | The tyres roll with the car |
| up to 1 | Its driven tyres spin, wholly at 1 |
| down to −1 | Its wheels are locked under the brake, wholly at −1 |

Only a car on wheels that steer has one (`Lift::Wheels`, with a steered axle and no runners). A tank's tracks, a sled and everything that flies or floats keep 0.

### Spinning

The tyres spin for either of two reasons, whichever is greater:
- **Past their grip.** A rear-driven car floored on its boost, as before ([VEHICLES-XXVI.md](VEHICLES-XXVI.md)). This is still the only spin that loosens the tail.
- **Blocked.** The throttle is past half (`BLOCKED_THROTTLE`) and the car stays under 1 m/s (`BLOCKED_SPEED`). It also gathers less than a quarter (`BLOCKED_ACCEL`) of the pace its engine would give it. Then it is pushing on something: a wall, another car, a slope too steep. Its driven tyres spin up over 0.4 s (`BLOCKED_TIME`), so a car that gets away from a standstill barely chirps. Reversing into something spins them backwards. Let off, they bite again over half a second (`SPIN_FADE`).

### Locking

The brake (the throttle against the car's travel) or the handbrake locks the wheels over 0.15 s (`LOCK_TIME`), above 4 m/s (`LOCK_SPEED`). A dab shorter than that slows the car without locking them. Once locked, they stay so down to 0.3 m/s (`LOCK_STOPPED`) or until the brake is let off.
- **The brake** locks every wheel. The front wheels' side grip falls to 0.03 of rolling (`LOCKED_GRIP`), so they slide whichever way they point and the car ploughs straight on. The rear ones keep theirs, so it does not swap ends.
- **The handbrake** locks only the rear wheels, which already slide at `DRIFT_GRIP`.
- **A locked tyre** keeps 0.8 of its grip along its line (`LOCKED_FRICTION`), so a skid stops the car a little later than braking just short of one.

Pumping the brake in dabs shorter than `LOCK_TIME` keeps the steering. `a_car_on_locked_brakes_ploughs_on_where_one_braking_short_of_a_lock_turns` measures this: locked, the car turns well under half as far.

The prediction runs the same code, so a driver's own car skids and steers as the server has it.

## On the wire

`Steer.slip` (`i8 as axis`, protocol 111) replaces `Steer.spin`, which was the burnout alone, 0..255. Like the throttle, it is 0 with nobody driving ([NETWORKING.md](NETWORKING.md)).

## Drawn and heard

- **The wheels** (`CarModel.setSlip` in `render/car.ts`) roll by how far the car moved, as before, with two changes:
  - Its driven wheels add up to 12 m/s of tread (`SPIN_SURFACE`) at a slip of 1, so they spin while the car stands still. Which wheels are driven comes from the kind's `drive` (`all`, `front` or `rear`), now in `tables.generated.json`.
  - Locked wheels roll that much less, and at −1 they stand still. Under the brake that is every wheel, and on the handbrake (the throttle not against its travel) only the rear ones.
- **Smoke, squeal and marks** (`VehicleFx.wheelSlip` in `render/tyres.ts`) follow the slip as well as the slide the client sees: the driven tyres when they spin, and the locked ones when the wheels lock.
- **The revs** run up with spinning tyres, as they did for a burnout (`SPINNING` in `sim/engine.ts`). Locked wheels don't run them away, because the clutch is in.

## A fix on the way

The police van's crew walk back to its nearest door, not their own. Locked brakes changed where the van stops, and two of its officers reached one door in the same tick. Both were given the same seat, because neither's boarding had happened yet. Now `boarding` in `mechanics/emergency.rs` counts a seat already given that tick as taken. It lets anyone standing by one of their vehicle's doors take any free seat: their own first, then the one whose door is nearest.

## Tests

- `crates/sim/src/vehicle/tests.rs`:
  - `a_car_floored_against_a_wall_spins_its_driven_wheels_where_it_stands`, for a rear-driven, a front-driven and an all-wheel-driven car
  - `a_car_getting_away_from_a_standstill_does_not_spin_its_tyres_on_the_throttle`
  - `stood_on_at_speed_the_brakes_lock_the_wheels_until_it_stops`
  - `a_dab_on_the_brake_slows_the_car_without_locking_its_wheels`
  - `a_car_on_locked_brakes_ploughs_on_where_one_braking_short_of_a_lock_turns`
- `crates/server/src/mechanics/vehicles/tests.rs`: `run_alone_spins_a_740_round_and_everyone_is_told_its_tyres_spin_and_its_brakes_lock`.
- `client/src/__tests__/car.spec.ts`, "a car's wheels as its tyres slip": a rear-driven and a front-driven car spin the right pair where they stand. The brake stops every wheel, and the handbrake only the rear ones.
- `client/src/__tests__/tyres.spec.ts`: the brake marks the tarmac under all four wheels, and the handbrake under the rear pair alone.
- The scripted drive brakes and pulls the handbrake, so its checkpoints moved (`SCRIPTED_CHECKPOINTS`, `DAMAGED_CHECKPOINTS` and `vehicle.spec.ts`).
