# Parts that come off

A tank can have its turret shot off ([ARMOR.md](ARMOR.md)). Four other parts now come off the same way,
each with what losing it does to how the vehicle moves:

- **A plane's wings**, on the triplane and the seaplane, one side at a time. With one gone the plane
  rolls over towards the missing side and spins down; with both gone it falls like a stone.
- **A helicopter's tail rotor**, or an air ambulance's tail fan. With it gone, nothing holds the hull against the main rotor's torque
  and the helicopter spins.
- **A walker's legs**, either one. With one gone the walker topples.
- **The Ion's wings**, one side at a time ([VEHICLES-XXXIII.md](VEHICLES-XXXIII.md)). With one gone it
  loses control and tumbles to the ground.
- **A plane's propeller**, which is torn off when its engine is destroyed. The engine already stopped
  the plane's power; the propeller only shows it.

## How it plays

- **Wings.** Either side's panels (everything outboard of the fuselage) take `PLANE_WING_HP` (80) on
  the triplane and `SEAPLANE_WING_HP` (100) on the seaplane: four or five 20 mm rounds from the planes'
  own forward cannon, or a dozen from the rear gun. Every round that strikes the panels hurts them by
  what it does to the hull there, and a burst beside them hurts them as it does a tank's track.
  - Hurt (half gone), that side lifts 70 % as much. The plane is held up a little less, the stick only
    has the weaker side's authority, and the plane pulls over towards the hurt side by itself.
  - Gone, that side lifts nothing. The plane rolls towards it at up to `PLANE_LOPSIDED_ROLL` (3.5 rad/s
    at the stall speed, more faster), turns after it and drops its nose, and the stick can do nothing
    about it. The panels' solid goes with them, so later rounds pass through where they were.
  - Both gone, nothing holds it up or steers it: it noses over along its path and falls.
- **The Ion's wings.** Each takes `ION_WING_HP` (60): a handful of the Ion's own bolts. Its box
  (`ION_WING_CENTRE`, `ION_WING_HALF`) holds the wing's back and blades.
  - Hurt, the Ion pushes and turns only 70 % as hard: it is sluggish but still flies.
  - Gone, the engines hold nothing up and the stick answers nothing. It rolls over towards the missing
    side at `ION_TUMBLE_ROLL` (4.5 rad/s) and pitches over at `ION_TUMBLE_PITCH` (2 rad/s) as it falls,
    until it is down, and the crash does the rest. The wing goes as debris with its two blasters.
- **Tail rotor**, the helicopter's and the air ambulance's tail fan alike. It takes `HELI_TAIL_ROTOR_HP`
  (36): four 20 mm rounds, which do 10 each, or about a dozen rifle rounds. On the Hind it is the one part
  without armour ([HELICOPTER.md](HELICOPTER.md#armour-and-the-nose-gun)). Hurt, it has 60 % of its push
  left and still holds the hull. Gone, the main rotor's torque turns the hull `HELI_TAILLESS_TORQUE`
  (3) times harder again and nothing stops it: at a hover it spins half a turn in two seconds and up to
  about four radians a second after that. The pilot keeps the collective and the stick.
- **Legs.** Each takes `WALKER_LEG_HP` (63): seven 20 mm rounds, or one tank shell. Gone, the walker
  lets go as a wreck does, its leg's solid goes, and it falls over the side the leg was on. A hurt leg
  does nothing yet.

## Where the damage goes

Each part has health of its own, and a strike on it is its alone:

- A round that strikes a wing, a leg, a tail rotor or a turret hurts that part, and the hull not at all.
  The shooter still sees the hit and its number, and those aboard feel it.
- A shell that strikes one of them gives that part its direct hit. The hull then takes only the splash
  that reaches it, measured from its middle as any blast is (and for an armoured hull, the small share
  splash gets through). A shell bursting out on a wing tip barely touches the fuselage; one on a
  tank's turret, a metre or two above the hull, splashes it a little.
- Once a part is gone its solid goes with it (the turret, a wing, a leg), so the next round strikes
  whatever was behind it. A gone tail rotor leaves its boom, and a round there hurts the hull.
- What a round that gets into a turret does inside is unchanged: it can still smash the breech, set off
  the ammunition (which wrecks the tank) or kill the crew.

The callout names the part: "Left wing hit", "Tail rotor shot off!", "Right leg shot off!".

## How it works

- **The parts are `armor::Part`s** (`WingLeft`, `WingRight`, `LegLeft`, `LegRight`, `TailRotor`) in the
  kinds' `Armor::modules`, with the boxes of their solids. They take the tracks' slots (2 and 3), which
  none of these kinds uses, so their states travel in the two part bytes of `Damage` that already
  exist: nothing on the wire changed and there is no protocol bump. `CarCondition::of` reads each slot
  by the module in it, so a plane's slot 2 is a wing and a tank's is a track.
- **They are `Part::frail`**: outside the armour, and hurt by any round that strikes their box, for
  the damage the hull would have taken there, instead of the hull (`armor::struck_outside`, called from
  `combat::strike`, which then skips `damage_vehicle_at`). A turret strike likewise goes to
  `damage_turret` alone. Both send a `Damaged` event without touching the hull's health
  (`combat::part_struck`), so the hit marker and the number still show. A track still only gives to a
  shell of 20 mm or more (`on_outside`), and blasts near either reach them through `track_splash`.
- **A shell's direct hit** says what it struck (`combat::Struck`: the hull, the turret or a part by its
  slot, picked in `projectiles.rs` before `on_outside`, which leaves that part out). In `combat::burst`
  a struck turret or part takes the direct share, and the hull is treated as if the shell had burst
  beside it.
- **The solids that come off.** The planes' wing box is now three solids (`wing_solids` in
  `vehicles.rs`): the middle, which stays, and each side's panels, `Role::Wings`. A walker's legs are its
  `Role::Part` solids. `Armor::sheds` names the role, and `Physics::set_car_condition` switches the
  solids of that role on a gone side off, and back on once the part is put right (`Vehicle::renew`).
  A kind shot at its hit shapes (`Role::Hit`) loses those too: a hit shape whose middle is in the box
  of a part that has come off is not met once that part is gone (`HitSolid::side` in the sim), which
  is how rounds pass where an Ion's wing was.
  The helicopter's tail is one of its `Role::Hit` solids, at the end of the boom; the air
  ambulance's fan is in its fin, which is already a solid. The boom and the fin stay when the rotor goes.
- **The physics** is in `crates/sim`, so the client's prediction does the same as the server:
  `CarCondition` carries `lift` (each side's share), `tail` and `shed`. `fly_fighter` reads `lift` for
  the Ion. `wing` scales the lift by the
  two sides' mean, the stick by the weaker side, and adds the lopsided roll, turn and nose drop;
  `fly` scales the tail rotor's authority by `tail` and the main rotor's torque up as it goes; a walker
  with a side shed does not stand.
- **The client.** `Wear` hides the node that came off and throws a copy of it as debris, with the
  turret's sound, and shows it again on a repair: `wing_L`/`wing_R` and `prop` on a plane, `hip_L`/`hip_R`
  (the whole leg) on a walker, `tail_rotor` on a helicopter or an air ambulance. The planes' models split the wings into
  `wing_L` and `wing_R` for it (`tools/vehicles/build_plane.py`, `build_seaplane.py`), each with its origin
  in the middle of its panels and its aileron as a child.

## Cost

Nothing that shows. No bytes on the wire, a few multiplications a tick in functions that already run,
and solids switched on and off only when a part's state changes. On the client, a hidden node and one
piece of debris.

## Known gaps

- A stand-in for another player's plane or walker in the client's prediction (`Physics::set_neighbour`)
  keeps its wings and legs: only the vehicle's own solids are shed.
- With a seaplane's wing gone, the pontoon strut that met that lower wing is left standing.
- An Ion's blasters on a wing that is gone still fire, from where they were, as it tumbles down.
