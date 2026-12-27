# Titan

The Titan (`KIND_TITAN`, `crates/shared/src/vehicles/titan.rs`) is a robot about fifty metres high
with one pilot sealed in its head. The pilot walks it and moves its two fists: it punches, picks up
soldiers and vehicles and throws them, and crushes what it steps on. Beside its right forearm it carries
a six-barrel rotary cannon, and a pod over each shoulder holds six of the submarine's guided
missiles. Everyone else has to bring it down with shells, rockets, bombs and torpedoes.

It is piloted with mouse and keyboard in the browser, and from the Quest with the pilot's own hands as
its fists (`fists_from_hands`; the triggers fire the gun and launch a missile,
[QUEST.md](QUEST.md#the-titan)). What all vehicles share is in [VEHICLES.md](VEHICLES.md), and the
other kinds in [VEHICLE-KINDS.md](VEHICLE-KINDS.md).

## In play

- **Size.** Its torso's middle stands about 33 m up (`TITAN_RIDE_HEIGHT`) and its head near 50 m. Its
  feet are about 14 m apart. It goes through what stands in its way rather than round it
  ([What it goes through](#what-it-goes-through)). Only the map editor places it.
- **Boarding.** E on the ground between its feet climbs in, and E again sets the pilot down in front
  of them.
- **Walking.** W and S walk it at up to about 40 km/h, half that backwards; A and D turn it. It takes a
  few seconds to get going and to stop, and walks one foot at a time in long, slow steps
  ([The walk](#the-walk)).
- **Crouching.** Holding C (`Buttons::Stride`) bends its legs: the torso comes down about 19 m and
  leans forward, which brings its fists to the ground up to about 14 m ahead.
- **The camera** sits far behind and above its shoulders and looks where the mouse looks, free of
  where the legs face. The fists go to what the middle of the screen is on: the ground there, or a
  point out along the look.
- **Looking out of the head.** B, the first-person switch ([SOLDIER.md](SOLDIER.md)), looks out from
  the head. The look turns with the Titan and swings to either side; the eye leans and crouches with
  the torso. Looking down, the eye leans out of the visor (`cockpitEye`) rather than pitching with the
  head, so it sees further down than the head turns.
- **Its head turns to where its pilot looks**, for everyone to see, within `TITAN_HEAD_TURN`,
  `TITAN_HEAD_DOWN` and `TITAN_HEAD_UP` at `TITAN_HEAD_SLEW`. The server turns it from the pilot's
  input (`titans::turn_head`) and sends it in the `titan` component; the pilot's own client turns it at
  once (`TitanModel.lookTo`). Rounds meet the head where it is when it faces ahead.
- **The searchlight** in its visor (L) shines the way the head faces, far and narrow. It is the
  Titan's lamps (`FLAG_LAMP`), and goes out when the pilot leaves or the Titan is wrecked.
- **Kills** by its fists, feet and slam are its pilot's as `WEAPON_TITAN`, its gun's as
  `WEAPON_ROTARY`, and its missiles' as the submarine's missile's are.

## The fists

Under mouse and keyboard the fists are worked by `client_core::titan::Guard`, which the browser runs
through `sim-wasm`'s `TitanGuard`:

- **The guard.** With no button held both fists are up and open, out towards what the pilot looks at,
  between its head and an opponent it faces.
- **Left click** throws the left fist at the point, closed: a punch. It comes back when let go.
- **Right click** fires the gun beside the right forearm ([The rotary cannon](#the-rotary-cannon)).
- **Shift** reaches both hands out to the point, open. An open hand does no harm, however fast.
- **Shift and a left click** closes the left hand on what is there. Let go of Shift and the arm comes
  back in with it; let go of the button and the hand opens.
- **Shift and a right click** throws the right fist, gun and all, as a punch. The gun hand never grips
  (`holds_gun`).

What the fists do is decided by the server alone, in `crates/server/src/mechanics/titans.rs`, a
`Mechanic` that runs before the vehicles':

- **A punch** is a closed, empty fist moving faster than a punch's threshold.
  - A soldier in its way is thrown, knocked down and hurt by the fist's speed: any real punch kills.
    The fist pushes a soldier along ahead of it, so a punch counts when the soldier is within the
    fist's next two ticks of travel.
  - A vehicle is shoved by the fist as by anything solid, and hurt by its speed.
  - A building or placed cubes lose a bite, as if rammed by something forty times a car's weight
    (`Body::ram`). A tree is felled.
  - Another Titan is boxed with ([Titan against Titan](#titan-against-titan)).
- **A grip** holds the nearest soldier close to the fist, or else a vehicle up to a tank's weight.
  A held soldier stands on the fist (the `held` component): they can look about and shoot, but not
  walk or get off. A held vehicle is fixed to the fist, crew and all. When the hand opens they fly on
  at the fist's speed: slowly, a soldier is put down; faster, they are knocked down and hurt.

## The feet

Each foot is solid, and stands on the ground, whatever is on it. Where one comes down, soldiers under
the sole are crushed and those further out thrown off their feet unhurt, and a vehicle under it is
crushed where it stands: the foot goes down over it (`Physics::tread`) rather than shoot it out from
under the sole. A foot on its way there kicks what it meets.

What is round it feels the weight (`stomp` in `titans.rs`):

- **The ground keeps the print** (`press`). It is dug as a crater is (`World::dig_crater`,
  `TITAN_PRINT_RADIUS` and `TITAN_PRINT_DEPTH`) about the middle of the sole, which is
  `TITAN_SOLE_AHEAD` ahead of the ankle, and the foot goes down with the ground, as it does whenever the
  ground under it gives way. It is marked with the shape of the sole and heals as craters do
  ([DESTRUCTION.md](DESTRUCTION.md#strike)). A bridge and water take none.
- **Vehicles standing near are jolted** (`jolt`): one within `TITAN_JOLT_RADIUS` with a wheel on the
  ground goes up off its springs, the side nearer the foot first, and a heavy one the less. Traffic on
  its rails is not.
- **It is heard** by the server's minds as a noise of `HEAR_STOMP`: drivers close by flee and those in earshot hurry,
  animals bolt, zombies and the other side's bots come to look, and its own side's do not.
- **People get out of its way.** A bot on foot dodges the feet of a Titan walking at it as it does a
  vehicle, from further to either side, and civilians run from one with a pilot aboard within 70 m.
- **On the clients** each foot that comes down, and a landing too soft to be a slam, booms
  (`titan_step`), drives a ring of dust out along the ground and shakes what is near: the browser's
  view, and both hands of a Quest player, on foot as well as piloting. The numbers are
  `crates/looks/src/footfall.rs`; `Vehicles.tread` in the browser and `effects::tread` on the Quest
  draw it. The server sends nothing for it but the print.

## What it goes through

Its arms, legs and torso are solid, and nothing it can break holds it up or stops it.

- **In the physics** its hull and feet leave houses, trees, fences and placed cubes out of what they
  touch (`giant_groups` and `footing` in `crates/sim/src/vehicle/limbs.rs`; `HOUSE_GROUP` is the group of the
  houses that can be cut and the cubes). So it walks on the ground through a house, and its pilot's
  prediction meets none of it. The ground, a bridge, a rock, a mast and a building without cells
  hold it as they do anything.
- **The server breaks what is in the way** (`Smash` in `mechanics/titans/smash.rs`), ten times a second. Each
  part (`Physics::giant_parts`: arms and fists, legs and soles, and `TITAN_TRUNK` for the torso) is a
  capsule, swept to where it will be by the next look, so that a wall bursts as the part comes to it. A
  building loses the cells in the capsule (`World::gouge`), what they held up comes down after them
  ([DESTRUCTION.md](DESTRUCTION.md)), and what it throws goes the way the part does. Trees and fences fall that way too. A part
  that hardly moves breaks nothing, so a Titan stands still in a ruin without bringing more of it down.
- **A bridge is only walked on.** A fist bites it.
- **A leg swinging low kicks**, from `TITAN_KICK_SPEED`: soldiers and animals in front of it are thrown the way
  it goes and hurt by its speed. An arm does no such thing: an open hand can reach down among people.
- **Vehicles meet its limbs as solids.** A car driven into a leg or a helicopter flown into an arm crashes on
  it, and one a foot swings into is sent flying; how hard decides the damage, as in any crash
  ([VEHICLES.md](VEHICLES.md)), and it is the Titan's pilot's doing.
- **A wrecked Titan** breaks what it falls on in the same way.
- **On the clients** the pieces fly as after any blast. A big enough hole also sends `WEAPON_SMASH`, which
  is heard as masonry coming down (`SMASHED` in `crates/looks/src/footfall.rs`).

## Flying and the slam

- **Thrusters** on its back and calves (`TITAN_JETS`, its `Gait::jets`). Space on the ground leaps about 10 m up
  for a share of the fuel. Space held in the air fires the thrusters: they climb, carry it along with
  W and S, turn it with A and D and keep it level, up to a ceiling over the ground. Let go, or out of
  fuel, it falls; held on the way down they slow a fall.
- **The fuel** is the kind's `Spec::tank`, which comes back on the ground in about ten seconds. It
  replicates and is restored in the prediction as the hen's stamina is (`thrust`). `jet` in
  `crates/sim/src/vehicle/flight.rs` runs after `walk`, as the hen's `flap` does.
- **Off the ground** is a fourth `Step`, `Airborne`, from when the torso is lifted clear of every foot
  that carried it (a leap or a blast). The feet hang under the hips; when one meets the ground both are
  planted there, and `LimbsPose::impact` is how fast it was falling. The leg springs take the landing.
- **The slam.** Falling slower than `TITAN_SLAM_SPEED` it sets down as a footfall. Faster, it is
  a slam (`slam` in `titans.rs`): a blast without fire under it, through `blast_sparing`, which leaves
  out the Titan and whoever it holds. Its reach and harm grow with the fall's speed, up to
  `TITAN_SLAM_FULL` (a fall of about 60 m). Soldiers are hurt and thrown, and knocked off their feet
  out to twice as far; vehicles are thrown out and up and badly hurt (again by the slam's own strength,
  `Physics::knock_car`, since a blast shoves every vehicle alike); buildings lose a bite and trees
  fall.
- **On the client** the flames are `thrusterFlame`, out of the two nozzles under its pods and the two behind
  its calves (`TITAN_BACK_NOZZLE`, `TITAN_CALF_NOZZLE`), and the dust `slamDust`
  (`client/src/render/tyres.ts`). `TitanModel` reports a landing once with how fast it came down
  (`takeSlam`), and the presenter adds the thud, a boom and a shake of cameras close by. The server
  sends no event for a slam: the client reads it from how fast it saw the Titan come down.

## Weapons

Both are rows of `MountDef` in `titan.rs`, worked by `Gunnery` like any other vehicle's guns. Neither
works while it is fallen (`Need::Upright`) or while its pilot is away flying a missile.

### The rotary cannon

- **What it fires.** A heavy round (`PROJECTILE_ROTARY`) at `TITAN_ROUND_SPEED`, slow enough to be
  seen to fly, drawn as big as a mortar bomb. It bursts on what it meets (`TITAN_ROUND_RADIUS`) with
  more than a tank's armour-piercing shell, but against a wall bites a fraction of what a mortar bomb
  does.
- **Rate and heat.** About two and a half rounds a second (`TITAN_GUN_COOLDOWN`); its six barrels
  (`TITAN_GUN_BARRELS`) turn a sixth of a turn between rounds. Held, it jams (`TITAN_GUN_HEAT`) and
  clears once cool.
- **Where the rounds go.** The way the forearm points, along a line `TITAN_GUN_OUT` outside it
  (`titan::gun_line`), as the arm is bent at that moment (`Muzzle::Fist`, `Physics::arm_gun`), appearing at
  the muzzles `TITAN_GUN_LENGTH` past the fist. The arm aims it, so the mount is `Aim::Fixed`. Under mouse
  and keyboard the gun's own line is laid on what the middle of the screen is on (`lay_forearm` in
  `crates/client-core/src/titan.rs`). The fist lags the mouse, so the HUD draws a second, open cross
  where the barrel points now (`titanSight` in `client/src/gauges.ts`).
- **The trigger** is right click (`BUTTON_ALT`), but not while Shift is held
  (`Need::Released(BUTTON_RUN)`).
- **Its own fist.** A ray that ignores a vehicle passes through that vehicle's own fists and feet
  (`cast_ray_hit`), so the fist beside the gun never stops its round.
- **Drawn** as the vehicle's `turret`: the guns presenter draws the flash, the barrels turning and the
  bang from its shot counter, and the fist kicks once for each round counted, up to
  `client_core::mounted::MOST_ROUNDS` a frame.

### The missile pods

- **A launch.** G (`BUTTON_CHUTE`) sends a guided missile (`KIND_MISSILE`, `Fire::Guided`) out of the next
  tube in the faces of its two pods (`Muzzle::Rack`, `TITAN_TUBE_AT`), ahead and up at `TITAN_TUBE_PITCH`.
  The pods take turns, from their tops. Which tube is next goes by how many are left, and each client
  draws as many missiles in the pods, so the one that flies is the one that is gone. The pilot flies it from its nose as the
  submarine's weapons officer does (`drones::launch_at`, flown from the Titan's seat); their body stays
  in the Titan, and when the missile ends they are back.
- **Meanwhile the Titan stands**: a vehicle gets a driver's controls only while the driver sits in it,
  and its arms hang once the pilot stops sending hands.
- **Reloading.** Twelve tubes, regrowing one every `TITAN_TUBE_RELOAD`, fired at least a second apart. They
  show as the vehicle's `arms` rack, twelve pips over the gun's heat bar.

## Titan against Titan

- **A fist stops where it meets another Titan.** Its move is swept each tick against the other's
  shape: its torso's `Role::Hit` solids, its legs and arms bent as drawn, and its fists
  (`Physics::obstacles`, `step_limbs` in `crates/sim/src/vehicle/limbs.rs`). It rests at the last clear
  spot while its pilot pushes into it. The contact is reported once (`LimbsPose::contacts`) and not
  again until the fist is drawn back clear, so following through is one blow.
- **The blow** (`Physics::land_blow`, from `spar` in `titans.rs`):
  - A punch landing clean on its body or legs shoves it back by `TITAN_PUNCH_KNOCK` of the fist's
    speed and rocks it by `TITAN_PUNCH_ROCK` times the turn of that push (`Physics::punch_car`). A full
    punch to the head rocks it several degrees and shoves it a step; it is hurt as a vehicle is, of
    which it feels a tenth.
  - One landing on its guard, an arm or a fist, swings that arm away (`Physics::knock_fist`), but
    not so far that the same punch goes on past it, and passes on only `TITAN_BLOCK_SHARE` of the shove
    and the damage.
  - An open hand, or a slow fist, only pushes (`TITAN_PUSH_SHARE`). The puncher is pushed back by
    `TITAN_PUNCH_RECOIL` of what it gave.
- A run of clean punches on one still rocking can fell it, and it gets up as from any great blow.

## What hurts it

- **Toughness.** It has the most health a vehicle can have and feels a tenth of any hit
  (`Body::tough`), rounded: a rifle or machine-gun round is nothing, and it takes about 25 tank shells.
  Walking into things does not hurt it. Its plates are 50 to 90 mm, so armour-piercing rounds still
  have to get through.
- **The reactor** is in its chest behind the round light. Shot out, the
  Titan falls.
- **Blasts and blows.** A blast shoves it a twenty-fifth as hard as a walker (`Gait::blast_share`). A
  great enough blow staggers or fells it, and it gets up by itself. Wrecked, it falls over, burns, and
  is put back at its place like any vehicle.
- **A round's knock.** A shell, rocket or cannonball that strikes a vehicle pushes it where it struck
  (`Burst::hit_knock`, `Physics::strike_car`). A legged kind takes its `blast_share` of the push and
  its `hit_share` of the turn, so a shell on a Titan's chest rocks it a couple of degrees without
  sliding it back. The point it is turned about is first taken into its hull's box (`rocking` in
  `crates/sim/src/vehicle.rs`), so a round on its shin rocks it as if it struck the hip, and while it
  stands its planted feet hold its heading.

## How it is built

- **The torso is a dynamic body** held up by leg springs, as a walker's hull is (`Lift::Walker`,
  `walk` in `crates/sim/src/vehicle/flight.rs`), kept upright by a capped torque so it can be knocked
  over. Its springs go to its planted feet, not to ray casts down from the hips.
- **The fists and feet are kinematic bodies** of their own (`crates/sim/src/vehicle/limbs.rs`), which
  the torso does not feel. A fist goes where it is asked within its arm's reach (`TITAN_UPPER_ARM_LENGTH`
  and `TITAN_FOREARM_LENGTH`) and outside the torso's box, at a capped acceleration; with nobody aboard,
  fallen or wrecked, it hangs. They shove any dynamic body they meet, but the Titan's own hull leaves
  their group (`LIMB_GROUP`) out of what it touches.
- **The arms and legs between** are bent to the fists and feet by two-bone IK, as they are drawn, with a
  kinematic capsule along each bone (`Physics::bones`) in the same group. A vehicle in a fist does not
  push against the forearm it lies along. The hull has thighs of its own besides, short enough to clear
  the ground when it crouches.
- **The hands.** The pilot's client sends where it wants the fists, in the hull frame, and which hands
  are closed, in a `ClientHands` message every tick while piloting.
- **What everyone sees.** The `titan` component carries the fists, the feet, which hands are closed
  and full, where it is in its walk (`step`, `weight`) and the head's turn. `client_core::titan::Animated`
  bends the limbs to them, turns the head, knocks the arms struck by rounds, kicks the gun's fist, sets
  the feet down and aims the searchlight: natively on the Quest, and in the browser through
  `sim-wasm`'s `TitanFrames`, whose numbers `TitanModel` (`client/src/render/titan.ts`) places the
  model's nodes by.
- **Prediction.** The pilot's own Titan is predicted as any driven vehicle is
  (`crates/client-core/src/drive.rs`), its feet put back to the server's at every snapshot before the
  replay (`Physics::set_feet`). Its fists are predicted from the pilot's hands and moved only when the
  server has one far from where it was predicted (`FIST_PUT_RIGHT`). The browser still draws the fists
  where the server has them.

## The walk

The feet lead (`Gait::feet`, a `Feet`; `step_limbs` and the planted branch of `walk`).

- **A step has three parts** (`Step`): both feet planted; the weight shifting off the foot that is to
  step; that foot in the air. A foot is due once the torso has gone half a stride past it, or has no
  foot ahead to go onto; the stride is how far it goes in a step's time, within limits. In the air the
  foot heads for where its hip will be when it lands plus half a stride, worked out again every tick,
  so it lands right however the pilot steers. At rest a foot well out of place is due; turning, it
  leads the turn. With the stick let go it only brings its feet back under it, unless it is moving fast.
- **What the feet do to the torso**, each by the share of the weight on it: the leg is a strut that
  holds the pelvis at `sqrt(length² − out²)` over a foot `out` away, so the torso rises over the
  planted foot; it sways towards the foot that carries it; and it goes slower straight over a foot
  than between two.
- **Uneven ground.** The leg it stands on bends to let the other foot down, by up to `TITAN_STOOP`. Over a
  deeper drop it has nothing to step on: it walks off the edge, falls, and lands on its feet, as a slam
  when the fall is long enough.
- **A foot points the way it was put down** while the torso turns over it; the client works this out
  again from `step` for the drawing.
- The walker, the hen and the tupp have no `Feet`, and `walk` takes their simpler path.

## Where rounds meet it

Its physics box does not match its shape, so rounds are not shot at its physics
(`Physics::cast_ray_hit`, `Physics::armor_strike`) but at:

- **the torso as built**: about twenty `Role::Hit` solids in `titan.rs` from the numbers in
  `build_titan.py`, the chest and waist as `Shape::Frustum`s. A `Role::Hit` solid is never a collider;
- **its arms and legs as drawn**: a capsule along each bone (`Physics::hit_bones`), bent by the same
  two-bone IK as the clients' (`titan::bend` in `crates/shared`, with `TITAN_ELBOW_POLE` and
  `TITAN_KNEE_POLE`, from the shoulders and from `TITAN_HIP`). The shared crate writes its inputs and answers to
  `client/src/__tests__/titan-bend.fixture.json`, which the browser's `client/src/render/bend.ts` is
  checked against;
- **its fists and feet**, which are colliders anyway.

Other queries (a soldier walking into it, a car's wheels) still meet the box. A strike on any of it is
a strike on the hull for its armour.

## Legs as data

A legged kind's legs are a `Gait` on its `Spec`. `Gait::WALKER` is the walker's, the hen's and the
tupp's; `TITAN_GAIT` adds a crouch (`crouch`, `crouch_lean`), `rise` (the fastest its legs straighten,
so standing up does not throw it into the air), a `getup_share` over 1 eased back as it comes upright,
`blast_share` and `hit_share`, `feet` and `jets`. `Spec::arms` is its fists' reach and speed. Its
`GIANT` body rams buildings as nothing else does, takes no crash damage, and is not `heavy`: that is a
tracked hull's shape, and its limbs go through the trees.

## The model

`tools/vehicles/build_titan.py` builds `client/public/models/titan.glb`:

```sh
/Applications/Blender.app/Contents/MacOS/Blender -b -P tools/vehicles/build_titan.py
```

A blue and off-white machine with yellow accents over a gunmetal frame: a wedge of a chest with a round
light between two framed intakes, a segmented waist, armour standing out over the shoulders, a missile pod
over each that runs down the back into a thruster, pods with thrusters of their own on the calves, and
toed feet. Every Titan is painted the same.

- **Three pictures** come from one bake over one layout ([VEHICLES.md](VEHICLES.md#baked-surfaces)): its colours,
  2048 texels inside the `.glb`, and the relief and surface beside it. The panels' gaps, bolts, louvres,
  grilles, stripes, lettering, chipped edges and rust are in them alone. A texel is about 4 cm. The bake
  takes some minutes; `--plain` leaves it out. The chest's light, the visor and the insides of the
  thrusters are unlit materials of their own.
- **Triangles.** At most 25,000. Its big plates are cut into a grid after the bake (`DENT_GRID`) for shells'
  dents ([VEHICLES.md](VEHICLES.md)).
- **Nodes.** Every limb is its own node hanging straight down from its joint (`shoulder_L/R`, `upper_L/R`,
  `fore_L/R`, `fist_L/R` with `open_` and `closed_` fingers, `thigh_L/R`, `shin_L/R`, `foot_L/R`), none
  another's child. The armour over a shoulder follows the upper arm part of the way. `head` turns on the
  neck. `gun_R` and `barrels_R` are children of the right fist, and the client turns the barrels about the
  gun's line. `missile_1` to `missile_12` are the missiles in its pods in the order they go.

## Not done

- **The browser's pilot sees their fists a round trip late**, since it draws them where the server has
  them rather than where the prediction does.
- **The arms do not swing with the walk.**
- **In the air** its fists do nothing special, and do not hit harder for the fall.
- **Another player's Titan has no limbs in a client's own physics**, only its hull: a soldier or a
  helicopter one predicts goes into its leg or arm until the server puts it right.
- **Bots do not pilot it**, and only get out from under its feet: they do not keep away from it.
- **Not tuned by play.** Its damage, toughness and speed are first guesses held by tests.
