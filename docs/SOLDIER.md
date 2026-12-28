# The soldier

The rules of a soldier's body, as the server runs them and the client predicts them: body parts and
their health, being knocked down, swimming and drowning, coming back as a ghost, and the first-person
view and gyro aim. How the soldier is modelled, animated and thrown as a ragdoll is
[PEOPLE.md](PEOPLE.md). An ape is a soldier in another mode ([APE.md](APE.md)).

## Body parts

A soldier's head, torso and each limb have health of their own. Only the torso or the head running out
kills. The server decides it all (`crates/server/src/mechanics/limbs.rs`, and `damage_entity` in
`life.rs`). The movement a lost limb changes runs in the shared sim, so prediction agrees with the
server. No dice are rolled: the same hit on the same part always does the same thing.

### Health

| Part | Health | At zero |
|---|---|---|
| torso | `PLAYER_MAX_HP` (150), the soldier's `Health` | dies |
| head | `HEAD_HP` (75) | dies, and the head comes off |
| each arm and leg | `LIMB_HP` (60) | comes off; the soldier lives |

- A round hurts only the part it struck; what it had beyond what that part had left is lost. So a
  sniper round in the leg takes the leg but cannot kill, and one in the head kills.
- Most blasts and a point-blank shotgun pull do not kill a soldier at full health; they throw them
  ([Knockdown](#knockdown)). Only the mortar still kills outright.
- A blast hurts the limb nearest it, and then the torso as much: a leg when it goes off below the hips,
  an arm otherwise, on its side (`limbs::blasted`). The limb is hurt first, so a blast that kills still
  takes it off, and the ragdoll flies without it.
- **Cover** stops a blast. What it does to a body, hurt and throw alike, is the share of four points of
  the body (its two ends and its two sides) that it reaches with nothing in the way (`life::exposure`):
  behind the ground, a building, bricks, a tree, a rock or a wall it does nothing, and with half the body
  showing, half. It spreads from 0.3 m over where it burst (`Blast::heart`), so a dip in the ground is no
  cover, but crouching in a trench or a deep crater is. A house's wall or bricks within 0.37 of its radius
  are blown open and cover nobody (`Blast::breach`): 1.8 m for a grenade, 2.6 m for a tank's HE shell. A
  bridge covers however near it is, and vehicles and fences never do.
- A driver of the traffic at the wheel has a head too (`limbs::bodied`). Out of the car they are a
  civilian with every part ([TRAFFIC.md](TRAFFIC.md)), and keep what they lost at the wheel.
- Seated players have no limbs to hit (their legs are inside), but their head can be hit. Creatures
  have only a torso. An ape's limbs are hurt but never come off.

### Where a round lands

The hurtbox is one capsule, 0.43 m in radius, 0.3 m shorter while crouched, with the zones 0.3 m lower.
Lying down, or knocked down, it is a capsule on its side along the heading, 1.7 m long and 0.76 m thick
(`PRONE_HURT_HALF_LENGTH`, `PRONE_HURT_RADIUS`), its centre 0.3 m off the ground; the server does not
know how a ragdoll landed. Where on it a round struck is worked out in the soldier's own frame
(`limb_at`), with zones fitted to the people's bodies:

| Zone | Standing | Lying down |
|---|---|---|
| head | above `HEAD_ZONE_Y`, 0.57 m over the capsule centre (the neck, 1.42 m up) | past `HEAD_ZONE_Y` towards the front |
| leg | below `HIP_ZONE_Y`, 0.05 m under the centre (under the pelvis, 0.8 m up) | the back of the body |
| arm | between hip and head, `ARM_ZONE_X` (0.18 m) or more out to the side | out to the side at the front |
| torso | everything else | everything else |

The side is the one the round struck, as the soldier faces.

**A lost limb is not there to be hit** (`past_lost_limbs`). A round's path through the soldier is
followed in 2 cm steps, and it strikes the first point that is not where a lost limb was: from behind
through where a leg was, it flies on; from the side through where an arm was, it goes into the chest. So
all four limbs can be shot off and the soldier lives.

An ape's two hands pull a limb or the head off whole ([APE.md](APE.md#tearing)).

### What a lost limb does

| Lost | Effect |
|---|---|
| one leg | No running, sliding or crouching. Walking is a string of hops (`HOP_SPEED` up, at `HOP_SCALE` of walking speed), and a jump is a small one (`HOP_JUMP_SPEED`). Hopping costs no stamina. |
| both legs | Lies down for good, crawling at `LEGLESS_CRAWL_SCALE` of crawling speed. No jumping. |
| one arm | Guns still fire, but a shotgun's pellets spread wider by `ONE_ARM_SPREAD` and aiming no longer tightens them, the view sways (`ONE_ARM_SWAY`, carried in the look the client sends) and a reload takes `ONE_ARM_RELOAD` (2) times as long. Losing an arm drops a reload or a bandage half done. |
| both arms | Nothing can be used but a bandage. Driving still works. |

The legs' effects are `legged()` in `crates/sim/src/lib.rs`. The server copies the lost limbs into
`Character::lost` every tick; the client's prediction reads them from its own `limbs` component.

### Bleeding, bandages and mending

- A stump bleeds for show only: it drips and pulses red on the HUD, but costs no health.
- A bandage can be started whenever any part is hurt or lost, and with no arms. A finished one heals the
  torso, the head and every remaining limb by its 40, stops all bleeding and puts one limb back whole, a
  leg before an arm (`limbs::bandaged`).
- A soldier mends by themselves (`mechanics/mend.rs`): after `MEND_DELAY_SECONDS` (5 s) unhurt, the
  torso and head heal evenly, from nothing to full in `MEND_SECONDS` (60 s). Any new hurt starts the
  wait again. Limbs never mend this way, and bots (the police too) and zombies do not mend at
  all. Carrying the backpack mends the head and limbs as fast as the torso.
- In a battle a side's [ambulance](GAME-MODES.md#the-ambulance) heals every part, the limbs too, of anyone
  beside it or in it, and puts lost limbs back one by one (`mechanics/aid.rs`).
- A new life has every part whole (`limbs::restore`).

### On the wire

- `limbs` (public, absent while whole): the lost limbs (`LIMB_*`, low four bits) and the stumps still
  bleeding (the same bits above `LIMB_BLEED_SHIFT`).
- `vitals` (the owner's): `hp` is the torso's, `parts` what the head and each limb have left.
- `struck` (public, absent until the first hit of a life): the hits so far this life, the part
  (`PART_TORSO`, `PART_HEAD` or a `LIMB_*` bit), how much it lost, the bearing it came from, and where on
  the body a round struck (cm from the soldier's `place` as it stood after lag rewind, or from their
  head in a seat; zero for a blast). The traffic's drivers carry it too. The shooter's `Hit` carries the
  same point (`Harm::at`).

### Wounds and blood

- **Every client flinches the soldier** where `struck` says (`Character.flinch`) and draws the wound
  there (`Gore.hit`): a puff of spray at the entry, drops kicked back towards the shooter, and a cone of
  blood out of the far side that stains the ground behind. The wound trickles a moment longer, pinned
  to its bone (`Character.pin`). The shooter's damage number and a pinpoint flash sit on the true point.
  Several pellets in one tick show as one wound.
- **Shot in a seat**, the blood also lands inside the vehicle (`spatterCar`, `render/carblood.ts`): up to
  three splats on the windows behind within 3 m and two on the glass the round came through, each a
  `blood` hull mark drawn by the scar shader as `SCAR_BLOOD`. Only glass takes it. It goes when the
  vehicle is put back as new.
- **A lost limb** is cut away at its stump ([PEOPLE.md](PEOPLE.md#lost-limbs-and-the-head)); the piece is
  thrown, bleeding, and the stump sprays (`Gore.sever`), then drips.
- **Blood on the ground** (`render/bloodstains.ts`, a ring of 2,000 stains): where drops land (solved
  in closed form as they fly), round a hit, under a dripping stump, as a pool under a body that dies
  whole, and as a smear behind a legless soldier crawling. Their colour, sheen and drying come from noise
  over the ground, so overlapping stains run together; they dry to brown-black and fade over 2 minutes.
- **Blood in the air** has a particle pool of its own. Drops are beads of liquid (the engine's `drop`
  shape) of 6 to 48 mm (`SPRAY_DROP`, `FINE_DROP`, `GOB` in `render/gore.ts`); a spray (`Gore.mist`)
  leaves partly in threads along one line, with heavy gobs falling short and a fine spray. A drop is
  blurred along its motion over `DROP_BLUR` (14 ms) and never drawn under `DROP_PIXELS` (1.5 pixels)
  wide, so a far hit neither flickers nor is lost.
- **Callouts**: the victim reads "Left leg gone! Bandage it"; the shooter "Left leg off!".
- **The HUD** shows a small figure over the health bar while any part is hurt: each part fades from
  white through amber to red, lost limbs are faint, bleeding ones pulse. The health bar is the torso's.

## Knockdown

A blast, or a car, that throws a soldier hard enough knocks them down: they fly, land, slide to rest and
get up where they lie. A person gets up as soon as they have come to rest; a bot lies there for a moment
first. Everyone sees them tumble as a ragdoll, and every death is a ragdoll too
([PEOPLE.md](PEOPLE.md#ragdolls)). Civilians are knocked down, thrown and killed as soldiers are. An ape
is knocked down as well ([APE.md](APE.md#the-movement)).

### When, and for how long

- **A blast** throws every soldier out to twice the radius it hurts them in (`BLAST_PUSH_REACH`,
  `blast_at` and `blast_push` in `crates/server/src/mechanics/combat.rs`). The push is
  `knock × (1 − (distance / reach)²)`, at most `KNOCK_MAX_SPEED` (20 m/s), plus a hop, so it still knocks
  soldiers down well outside where the blast hurts. Cover takes its share off ([Body parts](#body-parts)).
- **A push of at least `KNOCKDOWN_POWER`** (7 m/s) knocks them down. A weaker one only shoves.
- **How long they lie there** (`mechanics::lies_for`) only counts on the ground, so the flight comes on top:
  - A person lies until they have come to rest: `KNOCKDOWN_SETTLE_TICKS` after they slide no faster than
    `KNOCKDOWN_REST_SPEED`, 0.5 to 0.7 s after landing.
  - A bot, a zombie or a civilian lies for `KNOCKDOWN_MIN_TICKS` (48, 0.8 s) at 7 m/s, rising evenly to
    `KNOCKDOWN_MAX_TICKS` (150, 2.5 s) at 20 m/s (`shared::movement::knockdown_ticks`).
- **Getting up** takes `GETUP_TICKS` (90, 1.5 s) for everyone but an ape, as long as the clip of it. They
  stay on the spot meanwhile.
- **A car** that hits a soldier throws them at 1.1 times its speed (`knock_players` in
  `mechanics/vehicles.rs`). Any car going 2 m/s or more knocks them down, a bot for the full 2.5 s from
  18 m/s (65 km/h). What it takes off rises with the square of the speed over 3 m/s, to all of a soldier's
  health at 25 m/s (90 km/h): about 6 % at 30 km/h, 30 % at 54 km/h and 60 % at 72 km/h.
- **Bailing out** of a four-wheeled car faster than `BAIL_SPEED` (6 m/s) throws the soldier out at its
  speed and knocks them down for as long as that speed would ([VEHICLES.md](VEHICLES.md)).
- An open canopy is lost. A soldier lying prone is stood up to be thrown, unless they have no legs.

| Blast (damage radius, knock at the centre) | Knocked down out to |
|---|---|
| AP shell (3 m, 8 m/s) | 2.1 m |
| Autocannon (2.3 m, 9 m/s) | 2.2 m |
| Grenade (5 m, 12 m/s) | 6.5 m |
| Rocket (5 m, 16 m/s) | 7.5 m |
| Bomb, hen's egg (6 m, 16 m/s) | 9 m |
| HE shell (7 m, 18 m/s) | 10.9 m |
| Mortar (11 m, 30 m/s) | 19.3 m |

### What it takes away

`Character::down` (`crates/sim/src/lib.rs`) counts the ticks until they are on their feet: lying
(`Character::lying`) until the last `GETUP_TICKS`, which are the getting up. While it is over 0, for players
and bots alike:

- **Movement**: input is replaced by nothing, facing as they were. Gravity, the throw and collisions
  carry on, and on the ground the throw slides to a stop at `KNOCK_KEEP_GROUND`. The server and the
  prediction run the same step.
- **Items**: `use_item` refuses everything; a reload or bandage in progress is interrupted.
- **Vehicles**: they cannot board one.

On the wire, `flags.stance` is `STANCE_DOWN` while they lie, and leaves it as they start to get up (a
legless soldier who is down is still prone, which prediction works out from their `limbs`); the owner's
`vitals.down` carries the ticks left for prediction; and `motion` carries the throw, which launches the
ragdoll and draws it along.

## Swimming

Deep water floats a soldier off their feet. They swim at the surface with their head out, dive by
looking down, and hold their breath for 30 s before they drown.

### When a soldier swims

`Character::swimming` is set in `Physics::move_character_scaled` (`crates/sim/src/lib.rs`) by
`shared::swim::swims`, the same step on the server and in prediction. It reads the water over the
soldier's feet (`Physics::water_over_feet`): more than `SWIM_DEPTH` (1.3 m) starts swimming, less than
`SWIM_LEAVE_DEPTH` (1.1 m) stops it. The gap keeps it from flickering on a bank; walking out up a
shelving shore happens by itself. Frozen water is not water to the sim.

A swimmer floats with their capsule centre `SWIM_FLOAT` (0.45 m) under the surface, which puts the eye
just out and leaves exactly `SWIM_DEPTH` over the feet.

### Waves

Depths, the float height and whether the eyes are under all go by the surface with its waves
(`Physics::surface_at`, `shared::waves`, on the step's tick: `set_tick`), so a floating swimmer rides the
swell; the waves die away towards the shore. Prediction sets the sim's tick to its estimate of the
server's before each step and keeps it with the input, so a replay floats on the same waves
(`Predictor.reconcile`). A swimmer is drawn as of an earlier tick than the water, so they are carried by
how much the water under them has risen since (`Game.rewave`) and bob exactly with the water as drawn
([WATER.md](WATER.md)).

### Moving

`Physics::swim` with `shared::swim::swim_velocity`. Gravity is off.

| Input | At the surface | Under (more than `SWIM_UNDER`, 0.9 m, below the float height) |
|---|---|---|
| W/A/S/D | swim flat at `SWIM_SPEED` (2 m/s) | forward follows the look, pitch and all |
| Shift | `SWIM_FAST_SPEED` (3.2 m/s), spending stamina as running does | the same |
| Space | nothing: the water holds you at the float height | kick up at `SWIM_RISE` (1.6 m/s) |
| C | sink at `SWIM_SINK` (1.4 m/s) | the same |
| Nothing | sprung to the float height (`SWIM_BUOYANCY`) | drift up at `SWIM_DRIFT` (0.5 m/s) |

- **Diving**: at the surface, swimming forward while looking down more than `SWIM_DIVE_PITCH` (0.9 rad,
  near your own feet) takes you under, as does C. A dive goes down at least `SWIM_DUCK` (1.5 m/s) until
  it is `SWIM_UNDER` down; short of that, a swimmer who stops diving floats back up. So nobody hangs just
  under the surface with their eyes going in and out, refilling their breath.
- **Vertical speed** comes round to what is wanted at `SWIM_ACCEL` plus `SWIM_DRAG` for every m/s it is
  off: a fall into deep water is braked hard, a stroke changes gently.
- **Collisions**: the bed, rocks and hulls still block, through the walking controller's passes.
- **Climbing out**: in water, and on foot within `WADE_REACH` (1 m) of it, the controller climbs steps of
  `SWIM_CLIMB` (0.6 m) and slopes up to `SWIM_CLIMB_DEG` (75°). A swimmer standing on a bank above the
  float height is not pulled back down.
- **What a swimmer cannot do**: lie down, open a canopy (an open one closes on landing in water) or ski.
  Knockback dies out at `SWIM_KNOCK_KEEP` a tick, and a knockdown wears off as on the ground.

### Breath and drowning

`crates/server/src/mechanics/breath.rs`, server only.

- While the eyes are under the surface, waves and all (`Physics::submerged`: the standing eye, or the
  prone one, so lying face down in a deep enough puddle counts), `Player::breath` counts down from
  `BREATH_FULL` (1,800 ticks, 30 s). With the eyes out it comes back `BREATH_REFILL` a tick (empty to
  full in 5 s).
- With no air left, `DROWN_DAMAGE` (15) comes off the torso every `DROWN_EVERY` ticks (1 s), so full
  health lasts 10 s. The kill has no killer and the weapon `WEAPON_DROWN`; the feed reads
  "<victim> drowned".
- Breath is refilled when dead and while seated. The owner's `Vitals::breath` (0..255 of `BREATH_FULL`)
  drives the HUD's BREATH gauge, shown while the air is not full and reading DROWNING once it is out.

### The gun is put away

While swimming the server refuses all item use (`use_item` in `combat.rs`), the client predicts no shot,
aim or scope, and `flags` carries no held item. The hotbar selection is kept, and the gun is back in hand
on land.

### On the wire

`STANCE_SWIM` (5) is swimming with the head out, `STANCE_DIVE` (6) with the eyes under; both take
precedence over every other stance, and a swimmer is never shown crouching. Reconcile rebuilds
`Character::swimming` from them; the WASM `Soldier` carries it as `swimming`.

### Swimming clips

Four clips, shared by every stance since nothing is held. They are the template for a new clip (the
animate-soldier skill).

| Clip | What it is |
|---|---|
| `swim_tread` | The animation library's `Swim_Idle_Loop`: upright with the head and shoulders out, arms sculling, legs kicking |
| `swim_fwd` | The library's `Swim_Fwd_Loop`: a front crawl along the surface, the head breaking it |
| `dive_idle` | Flat under the water about `DIVE_PIVOT`, near the capsule centre, sculling slowly |
| `dive_fwd` | An underwater breaststroke: a pull to the thighs, a frog kick and a long glide |

The surface pair are fitted so the head rides out of the water 1.3 m over the origin
([PEOPLE.md](PEOPLE.md#fitting-clips-to-the-world)). The underwater pair are posed in
`tools/character/build_character.py`, which also still poses a surface pair as the place the library's
are fitted to:

- **Arms**: `stroke_arm` takes directions in the root's frame and takes the chest's lean back out, so an
  arched back does not lift the arms out of the water.
- **Curves**: `keyed` runs a smooth periodic spline through the stroke's keys, so nothing stops dead at
  one.
- **Life**: the right side runs a little behind the left, the wrists trail the arms, and the trunk rolls,
  surges and rises with the stroke.

The gait blends them (`swim_targets` in `crates/client-core/src/figure/gait.rs`): surface or under picks
the pair and speed picks still or stroking; the strokes advance with the water covered, `SWIM.stroke`
(2.8 m) a cycle; a diver tips about the middle of the body towards where it swims, up to
`DIVE_TILT_MAX`. The aim lean and the landing dip switch off, and the twist is kept at the surface only.
`--strip swim_tread,swim_fwd,dive_fwd` draws each clip through its cycle with the surface line, on the
people; `--preview-source DIR --only swim` (or `--only dive`) draws the source rig's own.

### Effects

A swimmer pushes a small wake into the wave field (`Surroundings.wade` in `client/src/surroundings.ts`).
A body whose centre is more than `DIVE_DEPTH` (1.2 m) under leaves the surface still. Under water the
camera is fogged (`Scene.setUnderwater`).

## Ghosts

A killed player, after `RESPAWN_TICKS` (3 s) lying dead, rises out of the body as a ghost: a churning
shadow with a violet rim and two dim eyes, which flies anywhere and touches nothing. When they choose,
and where nobody is waiting to be ambushed, it takes shape again as the soldier, with everything they
carried. The parachute drop is for joining the game (and so for changing entry points, on the settings
page) and for a ghost that gives itself up. Bots, zombies and bus drivers do not become ghosts: they come
back at a spawn point.

### Flying

| Key | Does |
|---|---|
| W/A/S/D | fly where you look (up and down too) and sideways |
| Space / C or Ctrl | rise / sink |
| E (use) | take shape here, once allowed |
| G (chute) | give up the ghost: drop by parachute at your next entry point with your loadout afresh |

A ghost flies at `GHOST_SPEED` (20 m/s), rises and sinks at `GHOST_CLIMB` (10 m/s), and eases to the
speed it wants at `GHOST_ACCEL` (60 m/s²) (`shared::ghost::ghost_velocity`, `Physics::fly_ghost`). It goes
through buildings, trees, vehicles and water, but is kept between `GHOST_FLOOR` (0.6 m) and
`GHOST_CEILING` (150 m) over the bare ground under it (`Physics::ground_under`, which ignores buildings,
trees and placed cubes), and inside the playable square.

It is dead the whole time: nothing can hurt it, and it can pick up, board, use or fire nothing, since
every such mechanic asks whether the player is alive. The server's interest centre follows it.

### Taking shape

- **Not straight away**: only after `GHOST_MIN_TICKS` (5 s) as one.
- **Keep-out**: not within `GHOST_KEEPOUT` (40 m along the ground) of a living enemy: any living player,
  bot or zombie not on its team. Bus drivers and the dead do not count.
- **Somewhere to stand**: the ground under it must pass `spawn::usable`: inside the world, dry, and at
  least a metre clear of every building.
- **Slowly, and seen**: taking shape lasts `GHOST_FORM_TICKS` (2 s). The ghost drops to the ground and
  everyone round sees a dark swirl closing in and rising into a column. It is still dead meanwhile, so it
  can neither act nor be shot; an enemy who walks up does not stop it, as the swirl is the warning.
- **Seen while flying**: every player sees every ghost within the interest radius.

A ghost still one after `GHOST_TICKS` (30 s) takes shape where it is if it may, and drops at an entry
point if not. Taking shape gives back full health, every limb and the hotbar as it was at death; a drop
gives the player's own loadout afresh instead.

### On the wire

- `STANCE_GHOST` (8) and `STANCE_FORM` (9) in `flags.stance`. The dead bit stays set; the client draws a
  ghostly stance as a cloud (`entities/presenters/ghosts.ts`, `render/ghost.ts`), never as a body.
- The owner's `vitals` carry `ghost` (whole seconds left as one) and `block` (`GHOST_BLOCK_*`: none, too
  soon, enemy near, no ground), which the HUD shows (`hud/panels.ts`); the cloud's eyes turn red for the
  owner while blocked.
- `sim::Character::ghost` is predicted like any other field (the WASM `Soldier`'s `ghost`), rebuilt from
  `STANCE_GHOST` when reconciling; the prediction steps while a ghost although the player is dead.

The server side is `crates/server/src/mechanics/ghosts.rs` (the `Ghost` component, rising, the keep-out,
taking shape, the drop); `combat.rs` raises a due player as a ghost (`ghosts::haunts`) instead of placing
them at a spawn.

## First person

B switches the whole game between third and first person, on foot and in every seat. The choice is
remembered (`Controls.firstPerson` in `client/src/controls.ts`); on a touch screen it is a checkbox in the
pause screen's Controls panel, and it is in the settings page's Controls card. The Quest is always in
first person ([QUEST.md](QUEST.md)).

### On foot

The camera is at the eye (`EYE_HEIGHT` over the capsule, lower crouched or lying), looking along the look
(`Game.aimCamera`, through `Scene.scopeFrom`). Aim held still narrows the view, a scope still zooms, and
the camera still follows a golf ball or a thrown disc.

A gun with sights (`SIGHTS` in `render/character.ts`) is held low and ready at the bottom of the view,
`FIRST_PERSON_READY` of the way up to the eye. Part of the way up, the clips' blend points the barrel
off to the right, so the pose layer turns the gun hand to lay it along the look (`ik`'s `level`, by
`News::level`): a shot from the hip leaves the way the gun points. A reload lets go of it. Holding aim brings it the rest of the way with the same
aim overlay as behind the shoulder, and the eye moves from the head to behind the sights
(`Character.sightEye`, `Game.behindSights`). Each gun's eye is a distance back from its muzzle and a
height over its bore:

| Gun | Back from the muzzle (m) | Over the bore (m) | Where |
|---|---|---|---|
| Shotgun | 0.85 | 0.07 | Down the rib to the bead, clear of the stock |
| Revolver | 0.78 | 0.03 | At arm's length |
| Ak 5, Psg 90 | 0.78, 1.02 | 0.125, 0.115 | Over the top of the scope: aiming with them goes on in behind its lens ([PEOPLE.md](PEOPLE.md#scopes)) |
| AT rifle | 1.25 | 0.09 | Over the barrel |
| K98 | 1.1 | 0.045 | Over the notch of its rear sight and the post at the muzzle |

The Carl Gustaf has no sight eye: its shoulder pose does not hold the tube level, so the eye stays in the
head.

The server shoots from the head's eye along the look, some 10 cm under the eye behind the sights. So the
view from the sights turns a little onto what the head's ray meets (or a point `SIGHT_CONVERGE`, 300 m,
out), and the middle of the screen is where the round goes.

### Lying down

The crawl clips lie face down from the feet at the model's origin, so the body is drawn `LIE_BACK`
further back, hips over the capsule's centre, matching the lying hurtbox. The eye is over the head at the
front of the body (`PRONE_EYE_AHEAD`), on the server (`eye_offset`, `Player::eye`) and the client
(`Game.eyeAt`), so shots, bricks, thrown arcs and the camera all start at the head, with the arms and
the gun in view ahead.

### Hiding the body

On foot only the forearms, the hands and what they hold are drawn (`ARMS_ONLY`): the clips pose the body
to be seen from behind, and an eye inside it saw the chest twist, the shoulders rise into view and the
legs stride below. The cut is at the elbow, so a look straight down finds sleeves ending at the cuff. The
whole body still casts its shadow and shows in the water's mirror image. The headlamp is not drawn, but
its beam still shines from the head.

The hiding is on the GPU, per bone (`SkinnedMesh.hiddenBones`): the bone table writes it into the w of
the matrix's first column, nought in an affine matrix (`engine/src/gpu/bones.ts`), and the vertex stage
moves a vertex mostly on hidden bones to the eye (`skinHidden`), so its triangles are seen edge on and
cover nothing. Nothing is discarded, so the tiled GPU keeps its hidden-surface removal. The shadow and
mirror passes draw it all.

In a seat the body is drawn whole but for the head, folded away at the neck (`Character.eyesInside`):
the legs and the arms on the wheel help place the eye in the cab.

### In a seat

Each camera rig in `client/src/cameras.ts` has a first-person view:

| Rig | First person |
|---|---|
| `drive` | From the seat's eye, fixed to the hull (`fromHull`): the look turns with the vehicle and eases back ahead when the mouse rests, and the view climbs, dips and rolls with it |
| `pilot`, `aviator` | From the pilot's seat along the same easy view as behind, rolled with the airframe (`fpvFrom`) |
| `gun`, `tanker`, `pintle`, `walker` | From the gun's sight, `SIGHT_EYE_UP` over its pivot (`overSight`); with aim held on a seat with a sight it zooms with the range readout |
| `passenger` | From the head, where the passenger's own shots leave |
| `mortar` | From the crew's head behind it; laying from above (aim held) is unchanged |
| `titan` | The cockpit view in its head ([TITAN.md](TITAN.md)) |
| `fpv`, `periscope` | Always first person |

The seat's eye (`seatEye`) is the first of: the occupant's head, when they show in the seat (`seatHead`);
the seat's own `eye` in `SeatView`, in the hull's frame; or a point `HATCH_UP` over the top of the hull's
box and `HATCH_AHEAD` of its half-length forward, as a head out of a hatch would be. The tanks, the Pbv,
the Strf, the AMV and the hen have sealed crews with no head point, so their drivers use the hatch; a
sealed seat that looks wrong is fixed with an `eye` row in its `kinds/<kind>.ts`. A car seen from its own
seats shows its inside, its wheel and its instruments ([VEHICLES.md](VEHICLES.md)).

### The server's side

On foot the server builds the crosshair's ray from the pivot behind the right shoulder (`Player::pivot`),
which from the eye would put shots 0.6 m right of the crosshair up close. So the client holds
`BUTTON_FIRST_PERSON` in its input while in first person, and the server acts on it:

- `combat::aim` treats it as it does a scope: the shot leaves the eye (the head, in a seat) along the
  look.
- `building::aim` follows the ray from the eye, and the client's `Bricklayer` does the same from the
  frame's buttons, so the ghost cube and the predicted brick match.
- `gunnery::wanted` lays a reticle mount from its sight's eye, so a gunner in first person hits what the
  middle of the screen is on.

On foot the client draws no blocked-shot mark in first person, since the eye's line is the crosshair's.

## Gyro aim

On a phone, gyro aim turns the view by turning the phone, so the right thumb can stay on FIRE. Dragging
still works, and the two add: the drag makes the big turns, the gyroscope the fine ones. It is client
only: the gyroscope feeds `InputController.turnBy`, the same yaw and pitch the mouse and the touch drag
change, so prediction, the server and the wire do not know it exists.

### Modes

Picked in Controls on the pause screen (touch devices only) or on the settings page, stored with the
controls in `localStorage` (`client/src/controls.ts`).

| Mode | The gyroscope turns the view |
|---|---|
| Off (the default) | never |
| While aiming | while AIM is held |
| Always | whenever the game is played, on foot or in a seat |

It is off by default, because iOS asks permission and a view that moves when the player shifts their
grip surprises anyone who did not ask. It never turns the view with the map up. Sensitivity is 0.25× to
3× of `GYRO_GAIN` (1.5).

### The sums

`client/src/sim/gyro.ts`. `gyroTurn` integrates `devicemotion`'s `rotationRate` since the last reading;
rates have nothing to recentre and do not jump where an angle wraps. Browsers label the rates in axis
order, `alpha` about x (right in portrait), `beta` about y, `gamma` about z (out of the screen); read the
older spec's way, turning and tilting swap in landscape.

- **Screen axes**: `screen.orientation.angle` θ turns the device's axes into the screen's: right is
  (cos θ, −sin θ, 0) and up is (sin θ, cos θ, 0).
- **Yaw** is the turn about the world's vertical, taken from gravity (`accelerationIncludingGravity`,
  smoothed by `followGravity`), so a phone tilted back or flat in the lap still turns the way the player
  turns, and a steering-wheel roll does nothing. Browsers disagree on the accelerometer's sign, so the up
  vector is flipped to face the player's side of the phone. Without an accelerometer the screen's up
  stands in.
- **Pitch** is the turn about the screen's right-hand edge: tipping the top away raises the view.
- **Deadzone**: rates under `GYRO_DEADZONE` (0.6°/s) are ignored, so a phone held still neither drifts
  nor keeps resetting the pause that lets a car's camera swing back behind it.
- **Gaps**: at most `GYRO_MAX_DT` (0.1 s) is integrated between readings, and the first reading after an
  idle spell only sets the clock, so a stalled frame or a hidden tab does not throw the view.

`turnBy` applies the game's `lookScale`, as the mouse does, so a zoomed scope is no twitchier.

### Permission

iOS hands over the motion sensors only after `DeviceMotionEvent.requestPermission()`, called from a tap,
for that page load. Two taps ask: choosing a mode in the pause screen's Controls, and the tap that starts
play, if a mode is set. Refused, the mode falls back to Off for the session and the pause screen says so.
Only a real phone checks the feel: Chrome's sensor emulation sets orientation, not `rotationRate`.

## Not done

- **One leg** has no animation of its own: it hops on the walking clip with that leg gone.
- **Bots** do not change how they play with lost limbs (an armless bot keeps trying to fire, none
  bandages), and have no idea of water: one that walks into deep water swims by the same physics but
  does not plan for it.
- **Water**: no bubbles, no muffled sound, and no ladders: nothing climbs a jetty's sheer side higher
  than `SWIM_CLIMB`.
