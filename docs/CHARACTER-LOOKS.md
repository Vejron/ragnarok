# Character looks

Everyone on foot is drawn from one model, `client/public/models/player.glb`: nine bodies on one
skeleton, sharing every clip. The bodies are classic crash-test dummies, made in code
(`tools/character/dummy.py`): a yellow shell in rigid segments, black joints between them,
black-and-yellow targets and a blank face, 1.70 m tall with a person's proportions, on the game's own
skeleton, so every clip, the ragdoll, the gibs, the IK and the first-person arms work on them. Only the
ape is not one.

Every body is the same dummy. What it wears over the shell says who it is:

| Look | Bodies (picked by id) | Wears |
|---|---|---|
| `soldier` | `body_soldier` | An olive helmet and a vest with pouches. The player's colour is on the helmet band and both armbands. |
| `officer` (`KIND_OFFICER`) | `body_officer` | A yellow high-visibility vest with reflective bands, a navy peaked cap with a chequered band. |
| `medic` (`KIND_MEDIC`) | `body_medic` | A yellow-green high-visibility vest with a reflective band, green over the shoulders and a white cross on the back. |
| `civilian` (`KIND_CIVILIAN`, zombies) | `body_civilian_tee`, `_jacket`, `_shirt`, `_vest`, `_beanie`, `_cap` | A T-shirt; a jacket with a zip; a shirt with a collar and a tie; a sleeveless vest and a flat cap; a jumper and a knitted hat; a T-shirt and a baseball cap. The top is tinted per person. A zombie wears one in rags. |

The client picks the look from the entity's `Kind` (`lookOf` in `render/character.ts`): on foot in
`people.ts`, in a seat in `riders.ts`. The local player is a soldier. A civilian's body and top colour
are picked from their id (`pick`), so they look the same every time and to everyone. Every shell is the
dummy's yellow (`DUMMY_SKIN`), a zombie's grey-green.

## The dummy

`dummy.py` works in metres in the game's frame. The bare head's top is `HEIGHT` (1.70 m), as tall as
the capsule a soldier moves with; the soldier's helmet and the knitted hat stand 3 cm over it. Every
segment is bound whole to one bone, as a dummy's are rigid, and its end is a round hidden in the segment
above at rest, so a bent knee or elbow stays closed.

- **Proportions** are the source rig's, on which every clip is posed, scaled to 1.70 m (legs and arms
  x0.97): the hip joints at 0.875 m, the knees at 0.465 m, the shoulder joints at 1.36 m and 0.24 m out,
  the neck at 1.42 m, the head's joint at 1.475 m. The clips fit it as they were posed.
- **The skeleton** is the game's: `dummy.PARENT`, the bone names the browser, the ragdoll, the gibs and
  the Quest app find bones by. It stands in a T-pose at rest, arms out level and palms down, as the clips
  are moved by.
- **The segments** are lofts of rounded sections (`Builder.loft`), shaded smooth: the pelvis on `hips`,
  the black lumbar spine on `spine`, the ribcage with its rounded shoulders on `chest`, the black
  rubber neck in rings on `neck`, the head on `head`, the limbs on theirs, each joint a black ball or
  pin on the segment below it.
- **The face** is blank, a brow, a nose and a chin in the shell, with ears.
- **Targets**, four quarters of black and yellow (`target`), are on both sides of the head, the
  chest, the hips and the knees.
- **The hands** are mittens curled down and back under the palm, on `hand_*`, round where a held grip
  runs, with a thumb along the front. `palm_*`, `fingers_*` and `thumb*_*` are still in the skeleton,
  with nothing on them, so the clips' curls move nothing.
- **What a body wears** is more lofts on the bone it goes with. A vest or a top follows the chest's
  sections a little proud of them (`over_chest`); a band of colour has its own rings, so its edges are
  sharp (`bands`). Sleeves go over the shoulder's ball and down the arm (`sleeve`). A print (a collar, a
  tie, a zip, a cross) is a flat plate a hair proud of the chest (`front_strip`, `plate`).
- **Seated**, the head is 0.79 m over the seat. A seated body is placed by its head (`SIT_HEAD`), so in
  a car its head is at the window and what is under the seat is inside the car; on a chair lift it sits
  on the seat (`HEAD_OVER_SEAT` in `render/lifts.ts`).

## Building it

```sh
Blender -b -P tools/character/build_character.py [-- --out x.glb --preview DIR --only soldier --strip walk_fwd]
```

The build needs Quaternius' Universal Animation Library 1 and 2, the free "Standard" tier
(CC0). itch.io will not hand them to a script, so download both zips by hand from
[UAL 1](https://quaternius.itch.io/universal-animation-library) and
[UAL 2](https://quaternius.itch.io/universal-animation-library-2) into `.cache/characters/ual/`,
named as itch.io names them. `library.py` reads the clips straight out of the zips.

`build_character.py` runs in three stages:

1. **The source rig.** The game's own rig, with its procedural clips posed in code, as it always
   was (the animate-soldier skill). Its body (`bodies.py`) is not drawn; it settles the lying clips
   on the ground.
2. **The people** (`dummy.py`): the dummies, every body on the one skeleton, in the game's three
   materials, `outfit`, `gear` and `skin`.
3. **The clips** (`retarget.py`):
   - Every source clip is moved onto the people's skeleton. A bone turns as its source turns away
     from a pose both rigs share (the T-pose: the people stand in it at rest, the source rig is posed
     into it).
   - The hips move as the source's, scaled by leg length (`legs x0.972`).
   - Where the hands hold something, the arms are then solved onto where the source's hands are
     (scaled by arm length, `arms x0.970`), so guns stay in both hands. A gun not aimed is then
     carried in the right hand alone, the left arm taken from the empty-handed clip (`ONE_HANDED`,
     [GUN-HANDLING.md](GUN-HANDLING.md)). The dummy's chest under a vest is deeper than the source's,
     so the right hand, and the gun with it, is held `GRIP_AHEAD` (3 cm) further out in front of it.
   - The Universal Animation Library's hand-keyed clips replace ours where it has one
     (`FROM_LIBRARY`, `library.py`):

     | Ours | The library's | Speed |
     |---|---|---|
     | `idle` | `Idle_Loop` | |
     | `walk_fwd` (the game's 4 m/s walk) | `Jog_Fwd_Loop` | 5.03 m/s |
     | `run_fwd` | `Sprint_Loop` | 7.74 m/s |
     | `crouch_idle`, `crouch_fwd` | `Crouch_Idle_Loop`, `Crouch_Fwd_Loop` | 0.70 m/s, a deep sneak played about three times over at 2 m/s |
     | `zombie_idle`, `zombie_walk` | `Zombie_Idle_Loop`, `Zombie_Walk_Fwd_Loop` | 0.99 m/s |
     | `jump_air` | `Jump_Loop` | |
     | `jump_land` (new: played once when a fall faster than 3 m/s lands standing still; on the move the crouch dip stays) | `Jump_Land` | |
     | `swim_tread`, `swim_fwd` | `Swim_Idle_Loop`, `Swim_Fwd_Loop` (a front crawl), their heads on ours | 2.72 m a stroke |
     | `getup_back` | `LayToIdle`, played once | |

     The free tier has no strafes, backwards steps, crawl, zombie attack, getting up off the belly or
     diving, so those stay ours.
     With empty hands, and for a zombie, the clip is the library's whole. With something held, the
     library's hips and legs carry the stance's own upper body, turned in the world as the stance's
     clip turns it (`fixed` in `retarget.py`), so the gun stays level and in both hands however far
     the library's trunk leans. Stepping cycles are turned to start where ours do, so they blend in
     step with our strafes.
   - Some are fitted to where the client expects the body (the `fit` in `FROM_LIBRARY`). The
     client puts a swimmer by the water line, so the library's swimmers are moved until their
     heads ride where ours do: the head out of the water, 1.3 m over the origin. The build prints
     how far each moved.
   - `sit` is ours, not the library's. The library's sitter is on a chair, with its shins
     straight down, and in a car its feet went through the floor. Ours sits as in a car: the knees
     up and the shins slanting forward, the feet flat 0.24 m over the origin and 0.6 m ahead of the
     hips (`SIT_FEET_LIFT`, `SIT_FEET_AHEAD`). The build prints where the soles come
     (`FEET sit`): 0.93 m under the head's middle and 0.65 m ahead of it. That is 3 to 7 cm over
     the floor of every saloon, the jeep, the vans and the aircraft. The floors of the sports car's
     back seat, the scanner (0.88 m under its head points) and the roadster (0.78 m) are higher,
     and the soles touch or sink into them. `car_out` starts from the same legs.
   - A clip the library has and we have not (`jump_land`) takes its held upper body from the
     stance's idle (`upper`).
   - The library's speeds come from its root-motion clips (`Library.travel`), scaled by leg length.
     The build prints them as `SPEED ... (the library's)`.
   - The people's limbs are not the source rig's, so a body the source laid on the ground floats over
     it or sinks into it once retargeted (an armed crawl, propped on the elbows, by 0.25 m). The build
     measures the soldier's posed body and puts these clips back on the ground (`on_the_ground`,
     printed as `GROUND ...`). Each crawl is moved as a whole, so the lowest point of its cycle touches
     the ground; getting up and the slide are raised wherever they would go through it. A new clip
     that lies on the ground goes in that list.
   - The guns are made where the source's hand holds them and moved with the wrist onto the people's
     right hand, with the muzzle bones.

The clips come in five stances: `rifle` (no prefix), `pistol_`, `hold_`, `shoulder_`, and `free_` for
empty hands. With empty hands the arms hang and swing: the library's own arms in its clips, a swing
against the legs in ours. The client plays `free` when nothing is held.

`--preview DIR` renders every body standing and in the clips that bend it furthest (run, crouch, sit,
getting out of a car, crawling, a zombie's walk and claw, treading water), a gun in hand.
`--strip walk_fwd,zombie_walk` renders those clips at eight phases instead, from the side and at
three-quarters, for judging a cycle.
`--preview-source DIR` renders the source rig's own clips, for working on one.

## Numbers the client takes from the build

- `SIT_HEAD` and `STAND_HEAD` come from the build's `HEAD sit` and `HEAD idle`, plus 0.1 m from the
  head bone to the middle of the dummy's head.
- `SIT_HEAD_BACK`: seated, the head sits 8 mm behind the model's origin.
- `HEAD_OVER_SEAT` (`render/lifts.ts`) is `SIT_HEAD` over the build's `SEAT sit`, the underside of the
  hips and thighs.
- `LIE_BACK`: lying in `crawl_idle`, the hips are 0.875 m ahead of the feet.
- `SPEED_OF`: `walk_fwd`, `run_fwd` and `crouch_fwd` are the library's, as the build prints them
  (`SPEED ... (the library's)`). The build measures the procedural strides (`SPEED ...`) by how far a
  foot goes from coming down to lifting, over the half cycle it is down: `walk_back` 3.31,
  `walk_left`/`walk_right` 1.80, `run_back` 5.66 and `run_left`/`run_right` 3.48 m/s. The crouch's
  steps back and to the side (0.57 and 0.51 m/s) are kept at 1.71 and 1.49, played slower than their
  feet rather than thirteen steps a second.
- **The procedural strides sweep a planted leg evenly** (`step_sweep`, `even_angle`): the foot goes
  under the body at one speed while it is down, then swings back through the air easing in and out.
  Swung as a sine, it went fastest under the hips and nearly stopped at the ends of its step, so it
  slid about 10 cm to and fro at any one speed, and a measure of the frames it was lowest in read the
  fast middle: `walk_back` at 5.42 m/s and `walk_left` at 2.07, where the client then had 3.66 and
  2.97.
- **Going fast to the side, the legs turn** (`legTurn`): a sidestep covers half a metre a step, so at
  4 m/s it would take seven a second. From 2.6 to 3.4 m/s the legs come round to where they go, up to
  a quarter turn, and step in the forward clips, the waist and chest twisting back to the look so the
  gun points where it did. Going back past about 100° from the look they turn the other way and
  backpedal straight along it. An aimed rifle's strafe (2.4 m/s) stays a sidestep, its feet matching
  the ground at 4.4 steps a second. Turning all the way matters: a blend of the sidestep and a forward
  stride four times its length slides whatever pace it is played at.
- The paces, the swimmer's stroke, a zombie's walk and how a figure lies are one table for both
  clients, `looks::figure` (`PACES`, `SWIM`, `ZOMBIE_WALK_SPEED`, `LIE_BACK`), which the browser reads
  as `PERSON` from `looks.generated.json`. The Quest's figures have no waist twist, so they face where
  their legs do: the legs do not turn, and their sidesteps keep the old 2.97 and 5.6 m/s, their feet
  sliding (each such pace is a `ByClient`).
- `ZOMBIE_WALK_SPEED` is `SPEED zombie_walk`, and `SWIM.stroke` is `STROKE swim_fwd`.

## Materials

Three, each a character's own copy:

- `outfit`: white shades, tinted per look. That is the player's colour on a soldier's patches, a
  civilian's top from `CIVILIAN_TOPS`, white on a uniform, rags on a zombie.
- `gear`: the final colours, dulled on a zombie.
- `skin`: white, the dummy's shell, tinted its yellow (`DUMMY_SKIN`), or grey-green on a zombie. The Quest app, which
  tints no skin, draws it in the same yellow (`SKIN_YELLOW` in `crates/vkengine/src/models.rs`).

A hit's flash whitens all three.

## Adding a body or a look

1. Write a function in `dummy.py` that makes it (`dummy`, then what it wears: a vest or a top, a hat,
   prints), and add it to `BODIES`.
2. Add the body to the look's list in `looks::figure` (`SOLDIER`, `OFFICER`, `MEDIC`, `CIVILIAN`), and
   run `UPDATE_PARITY=1 cargo test -p looks`, which writes it into `looks.generated.json` for the
   browser (`PERSON.people`); the Quest reads it as it is.
3. Rebuild, and look at `--preview DIR --only <body>`.

## After the clips

What moves the bones after the clips (feet on the slope, the left hand on the gun) is in
[ANIMATION.md](ANIMATION.md). It needs the grip bones the build makes (`GRIPS`): `grip`, `grip_pistol`,
`grip_hold` and `grip_shoulder` on the right hand, where each stance's idle lays the left hand.

## Still to come

- **More library clips:** `Jump_Start` (the game's jump leaves the ground at once, so a wind-up
  would lag it), `Driving_Loop` (the client does not know who drives, nor where each car's wheel
  is) and the paid tiers' strafes and crawl.
