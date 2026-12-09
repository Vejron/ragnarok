# Body parts

A soldier's head, torso and each limb have health of their own. Only the torso or the head running
out kills. The server decides it all (`crates/server/src/mechanics/limbs.rs` and `damage_entity` in
`life.rs`). The movement a lost limb changes runs in the shared sim, so the local player's prediction
agrees with the server. No dice are rolled: the same hit on the same part always does the same thing.

## Health

| part | health | at zero |
|---|---|---|
| torso | `PLAYER_MAX_HP` (150), the soldier's `Health` | dies |
| head | `HEAD_HP` (75) | dies, and the head comes off |
| each arm and leg | `LIMB_HP` (60) | comes off; the soldier lives |

- A round hurts only the part it struck. What it had beyond what that part had left is lost.
- So a sniper round in the leg takes the leg but cannot kill. One in the head kills, as do three
  revolver rounds or seven AK5 rounds there.
- Weapon damage was set when a soldier had 100 / 50 / 40. With 150 / 75 / 60 (since 2026-10-29) a
  point-blank shotgun pull (120), a grenade, rocket, bomb, egg or drone at their feet (100–110) and a
  tank's HE shell (125) no longer kill a soldier at full health. Only the mortar (260) still does. They
  throw them instead (KNOCKDOWN.md).
- A blast hurts the limb nearest it, and then the torso as much: a leg when it goes off below the hips,
  an arm otherwise, on its side (`limbs::blasted`). The limb is hurt first, so a blast that kills still
  takes it off, and the ragdoll flies without it (KNOCKDOWN.md).
- A driver of the traffic at the wheel has a head too (`limbs::bodied`). Out of the car they are a
  civilian, a soldier's body with every part (TRAFFIC.md), and keep what they lost at the wheel.
- Seated players have no limbs to hit (their legs are inside), but their head can still be hit. Creatures
  have only a torso.

## Where a round lands

The hurtbox is one capsule, 0.43 m in radius, 0.3 m shorter while crouched, with the zones below 0.3 m lower. Lying down it is a capsule on its side along the heading, 1.7 m long and 0.76 m thick (`PRONE_HURT_HALF_LENGTH`, `PRONE_HURT_RADIUS`), its centre 0.3 m off the ground, and the same knocked down, still along the heading, since the server does not know how the ragdoll landed. Where on it a round struck is worked out in
the soldier's own frame (`limb_at`). The zones fit the crash-test dummy everyone is drawn as
(CHARACTER-LOOKS.md).

| zone | standing | lying down |
|---|---|---|
| head | above `HEAD_ZONE_Y`, 0.57 m over the capsule centre (the dummy's neck, 1.42 m up) | past `HEAD_ZONE_Y` towards the front |
| leg | below `HIP_ZONE_Y`, 0.05 m under the capsule centre (under the dummy's pelvis, 0.8 m up) | the back of the body |
| arm | between hip and head, `ARM_ZONE_X` (0.18 m, past the sides of the chest) or more out to the side | out to the side at the front |
| torso | everything else | everything else |

The side is the one the round struck, as the soldier faces.

A lost limb is not there to be hit (`past_lost_limbs` in `life.rs`). A round's path through the soldier
is followed in 2 cm steps, and it strikes the first point that is not where a lost limb was:
- From behind, through where a leg was, it misses and flies on to whatever is behind.
- From the side, through where an arm was, it goes on into the chest.

So all four limbs can be shot off and the soldier lives. Only the head or the torso running out kills,
and a round through empty space never reaches either.

An ape's two hands pull a limb or the head off whole ([APE.md](APE.md#tearing)).

## What a lost limb does

| lost | effect |
|---|---|
| one leg | No running, sliding or crouching. Walking is a string of hops (`HOP_SPEED` up, at `HOP_SCALE` of walking speed), and a jump is a small one (`HOP_JUMP_SPEED`). Hopping costs no stamina. |
| both legs | Lies down for good, crawling at `LEGLESS_CRAWL_SCALE` of crawling speed. No jumping. |
| one arm | Guns still fire, but the spread grows by `ONE_ARM_SPREAD`, aiming and the scope no longer steady it, the view sways (`ONE_ARM_SWAY`, carried in the look the client sends) and a reload takes `ONE_ARM_RELOAD` (2) times as long. Losing an arm drops a reload or a bandage half done. |
| both arms | Nothing can be used but a bandage. Driving still works. |

The legs' effects are `legged()` in `crates/sim/src/lib.rs`. The server copies the lost limbs into
`Character::lost` every tick, and the client's prediction reads them from its own `limbs` component.

## Bleeding, bandages and mending

- A stump bleeds, for show only: it drips and pulses red on the HUD, but costs no health.
- A bandage can be started whenever any part is hurt or lost, and with no arms.
- A finished bandage heals the torso, the head and every remaining limb by its 40, stops all bleeding
  and puts one limb back whole, a leg before an arm.
- A soldier mends by themselves (`mechanics/mend.rs`): after `MEND_DELAY_SECONDS` (5) without being
  hurt, the torso and the head heal evenly, from nothing to full in `MEND_SECONDS` (60). Any new hurt
  starts the wait again. Limbs never mend this way, and zombies do not mend at all.
- Carrying the backpack mends the head and limbs as fast as the torso.
- A new life has every part whole.

## On the wire and on screen

- `limbs` (component 7, public, absent while whole): the lost limbs (`LIMB_*`, low four bits) and the
  stumps still bleeding (the same bits above `LIMB_BLEED_SHIFT`).
- `vitals` (component 17, the owner's): `hp` is the torso's, `parts` what the head and each limb have
  left (0 for a limb lost).
- `struck` (component 23, public, absent until the first hit of a life): the hits so far this life, the
  part (`PART_TORSO`, `PART_HEAD` or a `LIMB_*` bit), how much it lost, the bearing it came from, and
  where on the body a round struck (`x, y, z`, cm from the soldier's `place`, as it stood when struck
  after lag rewind, or from their head in a seat, where a rider is drawn from; all zero for a blast).
  Protocol 54. The drivers of the traffic at their wheel carry it too, as players do.
  - Every client makes the soldier flinch there (`Character.flinch`).
  - Every client draws the wound there (`Gore.hit`): a puff of spray at the entry, a few drops kicked
    back towards the shooter, and a cone of blood out of the far side that stains the ground behind. The
    wound trickles a moment longer, pinned to the bone it is on (`Character.pin`), so it moves with the
    body.
  - The shooter's `Hit` carries the same true point (`Harm::at`, from `combat::land`), not the body's
    centre. Their damage number and a pinpoint white flash sit on it, and the soldier only faintly
    whitens.
  - Several pellets in one tick show as one wound, the last one's.
  - Shot in a seat (through a car's glass, say), the blood also lands on the inside of the vehicle
    (`spatterCar`, `render/carblood.ts`): up to three splats out of the far side of the wound onto the
    windows behind within 3 m, and two smaller ones thrown back onto the glass the round came through.
    Only glass takes it: a splat whose way meets a seat or the body first is not laid, since on the thin
    body it would show outside too. Each is a `blood` hull mark (`HullMarks`), drawn by the scar
    shader as `SCAR_BLOOD`: a ragged splat with spikes and drops thrown the way it flew and runs down
    the face. It is opaque on see-through glass, as a crack is, and goes when the vehicle is put back as new.
- A lost limb is shrunk away at its root bone (`Character.setLimbs`). With the right arm gone the
  right hand is grown back to size, because the gun is skinned to it: the gun stays in hand at the
  shoulder.
- A limb that has just come off is thrown, bleeding, and the stump sprays (`Gore.sever`). A bleeding
  stump drips.
- Blood stains the ground (`render/bloodstains.ts`, a ring of quads like the skid marks).
  - Where it comes from:
    - About 40 % of the drops thrown by a severed limb or a death leave a stain where they come down,
      laid when they land. Where and when is solved in closed form, as the particles move, with a few
      ground lookups per drop.
    - A hit's spray lays about 7 larger stains, and its wound's trickle a few more, so a firefight does
      not use up the ring in seconds.
    - A bleeding stump's drips stain where they land, and it leaves a spot under the soldier with
      every drip, a few a second.
    - A hit on a living soldier sprays out the far side, so the ground behind them is spattered.
    - A body that dies whole leaves a pool that spreads under it once it lies still.
    - A soldier with no legs who is still bleeding leaves a smear as they crawl.
  - How it looks: stains are ragged blots and streaked smears, solid with soft edges and no rim. Their
    colour, wet sheen and drying come from noise over the ground rather than from each stain, so
    stains that overlap run together into one puddle. They dry to brown-black and fade over 2 minutes,
    all in the shader. At most 2000 lie about at once; the oldest are laid over.
- Blood in the air has a particle pool of its own (1536), so it never leaves smoke and dust without
  room. Drops are beads of liquid (the engine's `drop` particle shape), whole until they reach the
  ground, where they end as their stain appears.
  - They are the size of large drops: 6 to 48 mm across (`SPRAY_DROP`, `FINE_DROP`, `GOB` and the rest in
    `render/gore.ts`), and a kill's flecks up to 74 mm. A spray throws 3.5 drops (`SPRAY_DROPS`) for each one asked of
    it, and leaves no more stains for that.
  - A spray (`Gore.mist`) is not a cloud of drops alike. About half leave in up to 7 threads, each a
    string of drops along one line with the first the largest and fastest, so the string draws out
    into an arc. A few heavy gobs fall short, and the rest is a fine spray that the air soon stops.
  - A drop is shaded as a wet ball: lit on its side toward the sun, darker through its middle than at
    its rim, with the sun's glint where it mirrors it. Its edge is one pixel wide at any distance.
  - A flying drop is drawn out along what it moves across the view in `DROP_BLUR` (14 ms), as an eye
    or a camera blurs it: a round head with a tail that thins behind it and, when long, parts into
    smaller beads.
  - A drop under 1.5 pixels across is drawn 1.5 pixels wide and fainter (`DROP_PIXELS`), so the
    spray of a hit across a field neither flickers nor is lost.
  - The water a boat's jets throw (`render/jetspray.ts`) is the same shape, and looks the same way.
  - With seven of the heaviest sprays at once, 1078 drops and their mist held 1 to 3 m from the eye,
    the blood costs the GPU 0.16 ms of a frame (`gpu-bench.mjs`, forest, 2268×1258). The flat discs
    before, larger and 616 of them, cost 0.17 ms.
- Callouts:
  - The victim reads "Left leg gone! Bandage it".
  - The shooter reads "Left leg off!" when they hurt that player in the last 1.5 s.
- The HUD shows a small figure above the health bar while any part is hurt: each part fades from white
  through amber to red as its health goes, lost limbs are faint, and bleeding ones pulse red. The health
  bar is the torso's.

## Not done

- One leg has no animation of its own: it hops on the walking clip with that leg gone.
- Bots don't change how they play: an armless bot keeps trying to fire, and none of them bandages.
