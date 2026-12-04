# Vehicles XXXIII: the Ion

The Ion (`KIND_ION`, 59) is a one-seat space fighter of the arcade space games. Its pilot sits in a ball cockpit and looks out through a round, spoked window in its nose. On short pylons either side of the ball stand two dagger-shaped wings, after the interceptors of those games: a tall brace at the back, and from it an upper and a lower blade that lean in over and under the ball and run far forward to points, with a notch between them. It hovers, strafes, climbs straight up and flies its nose to wherever its pilot looks. It fires green blaster bolts from a gun at each of its four wing points, and its engines howl. It is our own design, in the spirit of those games. It is quick and fragile: a few heavy rounds bring it down, and rifles go through its thin skin to the pilot. The map editor places it (icon ◎), and nothing else does.

## Flying it

The Ion has a `Lift` of its own: `Lift::Fighter`, with the `Fighter` tuning in `crates/shared/src/vehicles/ion.rs`. `fly_fighter` in `crates/sim/src/vehicle/flight.rs` flies it:

| Control | What it does |
|---|---|
| Mouse | The nose turns to the look, and the look turns with the Ion, so pulled on back it loops ([VEHICLES-IV.md](VEHICLES-IV.md#loops)). It banks into a turn and levels its wings as it comes round |
| W / S | Open and close the throttle, which stays where it is let go (shut to wide open in two seconds) |
| A / D | Strafe sideways, at up to 16 m/s |
| Space / Shift | Climb and sink, at up to 14 m/s |
| Fire | The blasters |

Its seat is a `fighter` (`kinds/ion.ts`): the line of keys at the foot of the screen is the Ion's own, the HUD keeps the plane's nose and aim marks, and on a touch screen jump and run are UP and DOWN. In first person the pilot's eye (`ION_SEAT_HEADS`) is level with the middle of the window, so the frame sits square round the view.

- **The throttle** is `ION_THROTTLE_RATE` a second, kept in the car's `tank`. That is where a helicopter keeps its rotor speed, so it already replicates (`Thrust.air`) and the client's prediction restores it on a correction. With nobody at the controls the throttle shuts, so the Ion does not fly off when someone climbs back in.
- **The engines** push its velocity toward the velocity asked for:
  - along the nose, the throttle's share of 70 m/s (`ION_TOP_SPEED`);
  - across the nose, the strafe;
  - up and down, the climb or the sink.
- **How hard they push.** They close the gap along the nose at `ION_GRIP` a second, and three times as firmly across it and up and down (`FIGHTER_SIDE_GRIP`). So strafing and stopping are crisp, and running up to speed takes a few seconds. They never push more than 30 m/s² (`ION_MAX_ACCEL`), on top of holding the fighter up. Since that is a force integrated with gravity, a hover with the throttle shut is exact. Nothing stalls.
- **Landing.** Coming down near the ground, its sink is held to what it can still brake from at 5 m/s² (`FIGHTER_SETTLE`), to about 1.2 m/s at the last. So holding Shift settles it onto the feet of its wings slower than its belly takes harm.
- **The ceiling.** Climbing fades out over the last 20 m below 160 m above the ground (`ION_CEILING`), as it does for the drone and the plane.
- **Empty or shot out.** With nobody in it, or its engine shot out, it falls.
- **A wing shot off.** It tumbles to the ground out of control; a hurt wing leaves it sluggish ([SHOT-OFF.md](SHOT-OFF.md)).

The client flies the same function through the WASM, so the pilot's own Ion is predicted as every other flier is.

## The blasters

The four blasters fire in turn (`Muzzle::Turns`, `Show::Guns`): the upper left, the upper right, the lower left and the lower right (`ION_GUN_PIVOTS`). They are toed in, so their bolts cross the centre line 75 m ahead of the muzzles (`ION_GUN_CONVERGE`), as a fighter's wing guns are set to meet. That is a new aim, `Aim::Converge { at }`: the server lays each round from its gun to that point (`toed_in` in `gunnery.rs`), and the client's `PlaneModel` draws it the same way when given `converge`. The nose marker on the HUD sits on the crossing (`PlaneModel.gunsPoint`), so the bolts meet where it is at that range, and spread apart again past it. The server fires round n from gun n mod 4 and then counts it, and the client draws round n from the same gun, so the bolts leave the guns the server fired them from. `PlaneModel` takes two forward guns or four (`gun_L2`, `gun_R2` after `gun_L`, `gun_R`); the triplane's two now also take turns in step with the server, which they were one round out of before.
- **Rate and heat.** Twelve bolts a second between them. They jam after about three and a half seconds held, and clear as they cool.
- **What a bolt is.** On the server a bolt is a mounted gun's round (`Fire::Bullet`) of a new weapon, `WEAPON_BLASTER` (40). It flies at the bullet speed, falls a little, reaches 400 m, does 34 to a soldier and goes through 20 mm close in.
- **On the client.** The guns' shot counter (`arms`) draws each bolt from its muzzle, as the plane's rounds are drawn (`PlaneGuns` in `entities/presenters/guns.ts`):
  - a green flash (`Effects.blasterFlash`) and a green light (`BLASTER` in `render/gunfire.ts`);
  - the bolt itself, a rod of green light with a short, thick green streak behind it. `Rounds` takes the kind it draws a round as, and `BOLT` is that kind: a number the client keeps for itself, never sent;
  - the zap, a sawtooth falling steeply in pitch with a crack and a low thrum (`VehicleSounds.blaster`).
- **A strike.** Where a bolt strikes something the server sends a `shot` of weapon 40 from the Ion. The client stops the bolt there and throws green sparks and a wisp of smoke (`Effects.blasterStrike`), with a sizzle.

## The howl

The engines are an `ion` rev model (`client/src/sim/engine.ts`): they idle low in a hover, and rise with the throttle and the speed. Their sound is `ION_ENGINES` (`client/src/kinds/engines.ts`): a turbine's whine and rush, under a new layer of the engine synth, the howl (`Howl` in `client/src/sound/enginesynth.ts`).
- **What makes it.** The howl is two sawtooth voices a semitone apart, so they grind against each other, with a breath of noise. They are sung through two resonant formants (1700 and 3900 Hz at the redline, brightening with the revs), and their pitch wavers on two slow beats that never line up.
- **Its pitch** is thirty-two times the crank's turns: about 480 Hz in a hover, rising to a scream near 1.4 kHz as the Ion is pushed.
- **As it goes by.** The voice's rpm is shifted by the Doppler effect, as every engine's is, so the howl swings down past you.
- **In the air** the wind past its wings rises with its speed, as a plane's wind in the wires does.

Every other engine has no `howl` and sounds as before.

## The model

`tools/vehicles/build_ion.py` builds `client/public/models/ion.glb`, about 2,150 triangles:

```sh
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_ion.py -- --preview <dir>
```

- **What is in it.** The ball has a hatch on top, two engine ports at the back, and a window standing out of its nose as a flat face: dark, behind a thin eight-sided frame, an eight-sided ring in its middle and eight thin spokes between them. There is no glass: the window's face, and the whole model, is one-sided (`use_backface_culling`), so from the pilot's seat in first person the ball and the window's face vanish and the pilot looks out through the frame. Each wing is two thin plates, one above the pylon and one below, each leaning in towards the ball by `ION_WING_SPLAY` (0.35 m a metre, about 19°), so from ahead the wings stand like brackets either side of it, and running from the brace at the back to a point 2.8 m ahead of the ball's middle. Their faces are dark solar cells split by ribs fanning out from the root, with a heavy brace up the back and along the flat foot it stands on. A blaster's housing and barrel lie along each point.
- **Drawn as a plane.** `render/ion.ts` (`IonModel`) is a `PlaneModel`: the upper blasters carry the triplane's gun names (`gun_L`, `gun_R`), the lower two `gun_L2` and `gun_R2`, and the wings its wing names. `PlaneModel` now leaves out what a model has none of: a propeller, control surfaces, a ring gun or bombs.
- **The engine glow.** The engine ports glow blue-white while someone flies it.
- **The pilot's seat** uses the plane's `aviator` rig and role: the camera follows the look at an easy pace, with the cross where the guns point and the circle where the mouse is, and the guns' heat in the cockpit gauge. Holding aim only opens a bomb sight on a seat with an `arc` of bombs, so the Ion has none.

## What rounds meet

- **The hull box** is a 1.9 m box: the physics, which sets its mass of about 2 t.
- **The wings** stand on weightless `Role::Wings` boxes round their backs (`ION_PANEL_*`): the brace and the flat feet, which reach fore and aft of the ball's middle so that it stands level rather than tipping onto its blades.
- **The pylons** are `Role::Part`.
- **The wings can be shot off.** Each is a `Part::WingLeft` / `WingRight` module of `ION_WING_HP` (60) round its back and blades. A round that strikes it hurts the wing alone. Once it is gone, its physics box and its hit shapes go with it, and the model throws it off with its two blasters (they are children of their wing in the model).
- **Rounds** meet only its own outline (`Role::Hit`): the ball, the pylons, and for each wing a box round its back and one round its blades (`ION_BLADE_*`). A round passes through the gap between the ball and a wing, over the pylon.
- **Armour.** It is covered in 3 mm of alloy (`ALLOY`). Inside the ball are the engines at its back, the reactor under the seat, and the pilot (`Module::crew`).

## Tests

- `crates/sim/src/vehicle/tests.rs`: it hovers in place with the throttle shut; the throttle stays where it is let go; it reaches its top speed and no more; it points its nose at the look and flies there; it banks into a turn and levels after; it strafes and climbs straight up; it settles gently and level onto its wings; an empty one falls and its throttle shuts; one that loses a wing tumbles out of control and falls; and a hurt wing leaves it flying but slower to turn.
- `crates/server/src/mechanics/gunnery/tests.rs`: `an_ions_blasters_take_turns_and_strike_what_is_where_they_cross_as_bolts` and `an_ions_blasters_jam_after_a_few_seconds_held_and_clear` and `an_ions_wing_comes_off_under_its_own_kinds_bolts_and_rounds_then_pass_where_it_was`.
- `crates/server/src/mechanics/armor/tests.rs`: `rounds_meet_an_ions_ball_and_wings_and_pass_between_them` and `a_few_rifle_rounds_through_an_ions_window_hurt_its_pilot`.
- `client/src/__tests__/ion.spec.ts`: the model's muzzles, the parts it leaves out, its budget, its wings and its glow, and the seat; `rounds.spec.ts` the bolt drawn and sparked as one; `enginesynth.spec.ts` the howl's pitch, its rise and its weight over the turbine.

## Protocol

Protocol 113 adds `KIND_ION` and `WEAPON_BLASTER`. Nothing on the wire changed shape.
