# Cockpits

The pilots of the Ion, the Anvil, the triplane and the seaplane sit in a cockpit. It has a stick in
the middle, a throttle lever to the left of the seat (the left hand works the throttle, the right
the stick), and a dash with two dials: speed on the left and height on the right. Only
the pilot sees it, and only in first person (B in the browser, and always in the headset). Nobody
else sees into the craft.

The cockpit is mainly for the Quest: there the player reaches out, closes a grip on the stick or the
lever, and flies by moving it. In the browser it is drawn and moves with the flying, but the mouse
and keys still fly it.

## Layout

`crates/shared/src/cockpit.rs` lays the cockpit out from the pilot's eye (`seat_heads[0]`). One
layout therefore fits every craft that has one, and `cockpit(kind)` names those craft: the Ion,
the Anvil, the triplane and the seaplane. The same numbers build the models
(`tools/vehicles/common.py`, `cockpit`, which `build_ion.py`, `build_anvil.py`, `build_plane.py` and
`build_seaplane.py` call). A test in `crates/quest/src/models.rs` checks that each
model's nodes stand where the table says.

| Part | Where, from the eye | Moves |
|---|---|---|
| Stick | Its foot 0.78 m down and 0.30 m ahead; 0.36 m tall | Leans up to 20° ahead or to the side (`STICK_TILT`) |
| Throttle lever | Its pivot 0.28 m left, 0.72 m down and 0.10 m ahead; 0.28 m long | Swings 0.9 rad from shut, leaning back, to full, leaning ahead |
| Dials | 0.16 m either side, 0.36 m down and 0.48 m ahead, on a dash leaning back to face the eye | Each needle sweeps 270° clockwise from down-left: speed to 300 km/h, height to 500 m |

The model nodes are:

- `cockpit`, a child of `hull`, holds the dash and the dial faces.
- `dial_marks` holds the dials' tick marks: flat faces seen only from the seat.
- `stick`, `throttle`, `needle_speed` and `needle_height` are under `cockpit`. Each has its origin
  on the point it turns about.

The Anvil's pilot sat above its armoured head. A well is now cut down into the head under the canopy
(`WELL` in `build_anvil.py`), so the stick and the lever stand in it. The canopy's dark glass still
covers the well from outside.

The aeroplanes' fuselages were closed under a lid painted on the decking. Their pilot's well is cut
out of the fuselage (`common.cut_well`, on the fuselage alone and on the triplane's middle wing where
it runs through: the cut goes wrong through solids run into each other), with a wooden coaming round
it and the windscreen moved to its front edge. The triplane's guns were shortened at the breech so
they stand ahead of the dash.

## The Quest: taking hold

`crates/quest/src/cockpit.rs` handles grabbing; `world.rs` wires it in where a pilot's controls are
read.

- **Taking hold.** A grip that closes within 12 cm (`GRAB_REACH`) of the stick's handle or the
  lever's knob takes that control, and the hand feels a tick.
  - Either hand can take either control.
  - A grip already closed when the hand reaches a control takes nothing.
  - Letting go is felt too.
- **The stick.** The hand's move since its grip closed, in the hull's frame, leans the stick.
  - 10 cm ahead or to the side is full travel (`STICK_TRAVEL`).
  - That is the right thumbstick pushed as far, so `flying::fly` makes the same nose look from it.
  - Let go, the stick springs back to the middle.
  - The hand on the stick fires with its trigger.
  - Its thumbstick is the stick's hat: to the side it pushes the craft sideways, and up or down
    past half way it climbs or sinks.
- **The lever.** Pushed ahead it opens the throttle, and pulled back it shuts it.
  - The knob's whole arc is the whole throttle.
  - Let go, the lever stays where it was left.
  - The held throttle is not on the wire. Each frame the client sends, as the input's forward axis,
    the rate that brings the throttle predicted for the craft (`Physics::car_throttle`) to the
    lever, as fast as the craft's `throttle_rate` allows (`cockpit::forward`). The throttle
    therefore follows the lever over a second or two, as the browser's W does.
  - Left alone, and once the throttle has reached it, the lever follows the throttle. The left
    thumbstick still sets the throttle, and the lever shows what it set.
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

The invisible left-grip lever (`flying::Sticks::lever`) is not used in a cockpit. Other craft keep
it.

## The browser

`client/src/render/cockpit.ts` finds the nodes and poses them:

- the stick leans with the craft's measured turn rates;
- the lever stands at the replicated throttle (`Steer.throttle`), and an aeroplane's at the notch
  its pilot's Space or Shift holds;
- the needles read speed and height.

`PlaneModel.showCockpit` shows the cockpit only while `VehicleWorld.piloting()` is this vehicle:
the player is alive, in seat 0, and in first person.

## Adding a cockpit to another craft

1. Call `common.cockpit(Part, hull_obj, eye, materials)` in its Blender script. `eye` is its pilot's
   `seat_heads[0]`. Its `MATERIALS` need a `dial` and a `needle`. Cut a well if the hull's top is
   above the controls.
2. Name the kind in `shared::cockpit::cockpit`.
3. If it is flown as neither a `Lift::Fighter` nor a `Lift::Wing`, map the stick and the lever to
   its own controls where `world.rs` builds the cockpit's intent. The throttle servo needs a held
   throttle the physics can report.
