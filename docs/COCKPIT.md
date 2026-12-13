# Cockpits

The pilots of the Ion, the Anvil, the triplane, the seaplane and the three helicopters (the gunship,
the police helicopter and the air ambulance) sit in a cockpit. It has a stick in the middle, levers
for the left hand to the left of the seat, and a dash with two dials: speed on the left and height
on the right. Each craft has the levers it flies with:

| Craft | Throttle lever | Lift lever |
|---|---|---|
| Ion, Anvil | Speed | Raised to climb, lowered to sink; springs back to the middle |
| Triplane, seaplane | Three notches: cut, cruise, full | None |
| Helicopters | None: the rotor is governed | The collective, which stays where it is left |

The stick is the nose for the Ion and the Anvil, the control column for the aeroplanes and the
cyclic for a helicopter. Only
the pilot sees it, and only in first person (B in the browser, and always in the headset). Nobody
else sees into the craft.

The cockpit is mainly for the Quest: there the player reaches out, closes a grip on the stick or the
lever, and flies by moving it. In the browser it is drawn and moves with the flying, but the mouse
and keys still fly it.

## Layout

`crates/shared/src/cockpit.rs` lays the cockpit out from the pilot's eye (`seat_heads[0]`). One
layout therefore fits every craft that has one, and `cockpit(kind)` names those craft and which
levers each has (`Cockpit::throttle` and `Cockpit::lift` are `None` where it has none). The same
numbers build the models (`tools/vehicles/common.py`, `cockpit`, which each craft's
`build_<kind>.py` calls with the levers it has). A test in `crates/quest/src/models.rs` checks that each
model's nodes stand where the table says.

| Part | Where, from the eye | Moves |
|---|---|---|
| Stick | Its foot 0.78 m down and 0.30 m ahead; 0.36 m tall | Leans up to 20° ahead or to the side (`STICK_TILT`) |
| Throttle lever | Its pivot 0.28 m left, 0.72 m down and 0.10 m ahead; 0.28 m long | Swings 0.9 rad from shut, leaning back, to full, leaning ahead |
| Lift lever | Its hinge 0.42 m left, 0.66 m down and 0.02 m behind; its arm 0.34 m long, running ahead to the grip | Rises 0.88 rad (`LIFT_SWEEP`) from right down to right up, about a middle 0.45 rad above level; the grip rises 0.3 m |
| Dials | 0.16 m either side, 0.36 m down and 0.48 m ahead, on a dash leaning back to face the eye | Each needle sweeps 270° clockwise from down-left: speed to 300 km/h, height to 500 m |

The model nodes are:

- `cockpit`, a child of `hull`, holds the dash and the dial faces.
- `dial_marks` holds the dials' tick marks: flat faces seen only from the seat.
- `stick`, `throttle` and `lift_lever` (where the craft has them), `needle_speed` and
  `needle_height` are under `cockpit`. Each has its origin on the point it turns about.

The Anvil's pilot sat above its armoured head. A well is now cut down into the head under the canopy
(`WELL` in `build_anvil.py`), so the stick and the lever stand in it. The canopy's dark glass still
covers the well from outside.

The aeroplanes' fuselages were closed under a lid painted on the decking. Their pilot's well is cut
out of the fuselage (`common.cut_well`, on the fuselage alone and on the triplane's middle wing where
it runs through: the cut goes wrong through solids run into each other), with a wooden coaming round
it and the windscreen moved to its front edge. The triplane's guns were shortened at the breech so
they stand ahead of the dash.

The gunship's pilot sat above a closed deck under their glass. Its fuselage loft is now a solid of
its own, and a well is cut into it at the pilot's station before it is joined to the rest of the
hull. The police helicopter and the air ambulance are open cabins, so their cockpits stand in them
as they are, ahead of their own panels; the pilot sits on the right, so the lift lever stands at
the middle of the cabin.

## The Quest: taking hold

`crates/quest/src/cockpit.rs` handles grabbing; `world.rs` wires it in where a pilot's controls are
read.

- **Taking hold.** A grip that closes within 12 cm (`GRAB_REACH`) of the stick's handle or a
  lever's grip takes that control, and the hand feels a tick. Of two in reach it takes the nearer.
  - Either hand can take either control.
  - A grip already closed when the hand reaches a control takes nothing.
  - Letting go is felt too.
- **The stick.** The hand's move since its grip closed, in the hull's frame, leans the stick.
  - 10 cm ahead or to the side is full travel (`STICK_TRAVEL`).
  - That is the right thumbstick pushed as far, so `flying::fly` makes the same nose look from it.
  - Let go, the stick springs back to the middle.
  - The hand on the stick fires with its trigger.
  - In the Ion and the Anvil its thumbstick is the stick's hat: to the side it pushes the craft
    sideways, and up or down past half way it climbs or sinks. The other craft's sticks have none.
  - In a helicopter the stick is the cyclic: the same as the right thumbstick, ahead to pitch the
    nose down and to the side to bank.
- **The lever.** Pushed ahead it opens the throttle, and pulled back it shuts it.
  - The knob's whole arc is the whole throttle.
  - Let go, the lever stays where it was left.
  - The held throttle is not on the wire. Each frame the client sends, as the input's forward axis,
    the rate that brings the throttle predicted for the craft (`Physics::car_throttle`) to the
    lever, as fast as the craft's `throttle_rate` allows (`cockpit::forward`). The throttle
    therefore follows the lever over a second or two, as the browser's W does.
  - Left alone, and once the throttle has reached it, the lever follows the throttle. The left
    thumbstick still sets the throttle, and the lever shows what it set.
- **The lift lever.** The hand's move since its grip closed, in the hull's frame, is sent as the
  hand on the invisible left-grip lever's is (`flying::Sticks::lever`), so `flying::fly` reads it
  the same way.
  - The Ion and the Anvil climb while it is held 5 cm up (`flying::PUSHED`) and sink while it is
    held 5 cm down. Its move ahead is left out, since the throttle lever sets the speed. To the side
    it pushes the craft sideways. Let go, it springs back to the middle.
  - In a helicopter it is the collective (`flying::Lever`): it follows the hand up and down over
    its 0.3 m of travel (`LEVER_TRAVEL`) and stays where it is let go. To the side it works the
    pedals. Taking the seat in the air starts it at the hover, as before, and the left thumbstick
    still moves it, so the lever drawn is always the collective's value.
- **An aeroplane's lever.** An aeroplane's throttle has three settings in the physics: cut, cruise
  and full (Shift, nothing and Space in the browser). Its lever clicks into three notches to match
  (`Pilot::aeroplane`, `cockpit::notch`): back cuts the engine, upright cruises and ahead runs at
  full. It starts at cruise, follows the hand while held and drops into the nearest notch when let
  go. It is sent as `BUTTON_RUN` or `BUTTON_JUMP`, held for as long as it stays there; the left
  thumbstick pushed past half way overrides it while it is pushed. The stick has no hat in an
  aeroplane.
- **The dials.**
  - Speed comes from the driven vehicle's prediction.
  - Height is the hull's bottom over the ground or the water under it.
  - The figures, such as "212 km/h" and "84 m", are printed under the needles on a HUD panel laid
    on the dash.

The invisible left-grip lever is not used in a cockpit: there the lift lever stands in for it.
Other craft, such as the submarine, keep it.

## The browser

`client/src/render/cockpit.ts` finds the nodes and poses them:

- the stick leans with the craft's measured turn rates;
- the throttle lever stands at the replicated throttle (`Steer.throttle`), and an aeroplane's at the
  notch its pilot's Space or Shift holds;
- the lift lever is held up or down by the Ion's or the Anvil's Space or Shift, and stands at a
  helicopter's collective as predicted (the driver's `lift`);
- the needles read speed and height.

A helicopter's stick stands upright: the browser's pilot flies by the keys, and nothing measures its
lean. `PlaneModel.showCockpit` and `RotorModel.showCockpit` show the cockpit only while `VehicleWorld.piloting()` is this vehicle:
the player is alive, in seat 0, and in first person.

## Cars

A car's driver has a steering wheel and a speedometer, not a cockpit's stick and levers. Every
car's model (`tools/vehicles/build_car.py`, `cockpit`) has:
- a `steering` node, the wheel, upright and facing the driver, with its origin at the middle of its
  rim;
- a `needle_speed` node, the speedometer's needle, on the left of the two dials on the dash. A car
  with no dash has a small pod with one dial on top of the column, behind the wheel's top.

On the Quest (`crates/quest/src/wheel.rs`):
- **Taking hold.** A grip that closes within 8 cm (`WHEEL_REACH`) of the rim, in or out of the
  wheel's plane, takes the wheel, with a tick in the hand. Either hand or both can hold it.
- **Turning.** The wheel turns as far round its column as the hands go round it; with both hands
  on it, by what they do together. It turns at most `STEERING_RATIO` times the front wheels' lock
  either way. The turn over that is the input's steer axis, clockwise to the right, so the drawn
  wheel is where the hands have it.
- **Letting go.** The wheel springs back to the middle and the thumbstick steers again.
- **Pedals.** In a driver's seat with no weapon of its own, the triggers are the pedals: the right
  one accelerates and the left one brakes and then reverses, each as far as it is pulled (past 5%).
  The brake wins when both are pulled. The thumbstick drives when neither is pulled. A driver who
  has a gun of their own fires with the right trigger as before.
- **The speedometer.** Its needle reads the car's speed, to 160 km/h (`CAR_DIAL_TOP`). The figure,
  such as "84 km/h", is printed under it. It is drawn for everyone riding in the car.

The rim's radius is measured from the model (`models::steering_of`). The hands are taken into the
model's frame from the driver's eye (`seat_heads[0]`), with the model sitting `centre` under the
hull's middle. In the browser the needle turns with the speed the car is drawn going
(`CarModel.setSpeed`).

## Adding a cockpit to another craft

1. Call `common.cockpit(Part, hull_obj, eye, materials, throttle=..., lift=...)` in its Blender
   script. `eye` is its pilot's `seat_heads[0]`. Its `MATERIALS` need a `dial` and a `needle`. A
   script whose own `Part` changes `box` passes `common.Part`. Cut a well if the hull's top is above
   the controls.
2. Name the kind, with the levers it has, in `shared::cockpit::cockpit`.
3. If it is flown as none of `Lift::Fighter`, `Lift::Wing` and `Lift::Rotor`, map the stick and the
   levers to its own controls where `world.rs` builds the cockpit's intent. The throttle servo needs
   a held throttle the physics can report.
4. Its browser model calls `Cockpit.of` and shows it from the presenter, as `RotorModel` does.
