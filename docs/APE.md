# The ape

A second body for a player: a gorilla, for players in a headset, who will move it as apes do, by
their hands, pushing off the ground and swinging from what they catch hold of. The model is here,
and so is [the movement](#the-movement): the server and the native client's prediction run it, and
a test paddles an ape along a real server's street. [The Quest app](#on-the-quest) sends its
controllers as the ape's hands and draws apes, its own as two arms. It has run on a headset lying
on a desk, paddling by itself, and another ape has been seen from it. **Nobody has worn it yet**:
the numbers that decide how it feels are first guesses. [What is still to do](#still-to-do) is below.

## What it is

`client/public/models/ape.glb`, built whole by `tools/character/build_ape.py`: one skinned mesh,
`body_ape` (about 1 500 vertices, 2 900 triangles), a skeleton of 28 bones and five clips. Nothing is
fetched and nothing retargeted, unlike the soldier ([CHARACTER-LOOKS.md](CHARACTER-LOOKS.md)): the
body is lofted tubes and blobs, drawn in the colours baked into its vertices (one material, `fur`),
since the Quest's engine tints nothing.

It is a gorilla in the game's proportions: a barrel chest over a big belly, a head with a crest set
forward on no neck to speak of, arms thicker at the forearm than above the elbow and reaching 1.02 m
from shoulder to fingertip, and short bent legs. Its fur is near black with a silver saddle across
the back, and its face, chest, hands and feet are bare hide.

| | metres |
|---|---|
| Stood on its knuckles (`idle`): top of the head, eyes | 1.30, 1.10 |
| Upright as it is bound: top of the head, across the arms | 1.59, 2.68 |
| Shoulder joint as bound (out, up), and in `idle` (out, ahead, up) | 0.32, 1.12 and 0.32, 0.14, 0.87 |
| Upper arm, forearm, palm, fingers | 0.40, 0.40, 0.12, 0.10 |
| Thigh, shin | 0.26, 0.24 |

The build prints the arm, shoulder and eye numbers (`ARM`, `SHOULDER`, `EYE`); the movement and the
headset's arms will want them. The arm is about a quarter longer than a man's, so a player's own
reach always leaves its elbow bent.

## The skeleton

Conventions are the soldier's: metres, the model faces +z in the file (in Blender x is its left, -y
forward, z up), the origin on the ground between the feet. Bones the soldier also has carry the
soldier's names, so code that finds them by name (`crates/quest`'s hands, ragdoll and gibs) can be
shared when the ape is wired in.

```
root
└ hips
  ├ spine ─ chest ─┬ neck ─ head
  │                └ clavicle_L/R ─ upper_arm ─ forearm ─ hand ─┬ palm
  │                                                             ├ fingers
  │                                                             └ thumb
  └ thigh_L/R ─ shin ─ foot ─ toes
```

- It is bound upright with the arms straight out to the sides, palms down: an arm that is as often
  overhead as on the ground skins best from half way between.
- `palm` carries no skin. It marks the middle of the palm, where a controller's grip pose is.
- The four fingers are one bone, as the soldier's are.
- **The skin is soft across the elbow, wrist, knee and ankle** (two bones a vertex, eased over a few
  centimetres either side of the joint) and across the trunk's joints. At the shoulder and the hip
  the limb goes whole with its upper bone from just inside the joint, where the trunk hides its end,
  and a ball about the joint turns in place with it: a limb turned a right angle from how it was
  bound would otherwise pinch. The elbow and the knee have such a ball too.

## The clips

The arms are not posed by clips in play: they will be bent to wherever the player's hands are. The
clips are for the rest of the body, and each poses the arms too, for wherever the game is not moving
them.

| Clip | Seconds | |
|---|---|---|
| `idle` | 4, a loop | Stood on its knuckles, breathing, shifting its weight, looking about. Hands and feet stay planted |
| `air` | 2, a loop | In a leap: legs tucked up, trunk curled over them, arms ahead |
| `hang` | 3, a loop | Hanging by its hands, which hold still over its head, the legs swaying after the trunk |
| `land` | 0.8, once | From the feet touching, down into a deep crouch, and up into `idle`'s first frame |
| `sit` | 4, a loop | In a seat: the hips on it, the thighs along it, the short shins hanging short of the floor, the forearms on the thighs and the hands on the knees, breathing and looking about |

They are posed in the script by its own small skeleton solver (`Pose`), not by Blender's: the trunk
is turned first, then each limb is bent by two-bone IK onto a point (knuckles on the ground, a
wrist overhead) from where the trunk has put its shoulder or hip. Motion is sines and a spline that
does not stop at its keys.

## Building and looking at it

```sh
B=/Applications/Blender.app/Contents/MacOS/Blender
$B -b -P tools/character/build_ape.py                       # writes client/public/models/ape.glb
$B -b -P tools/character/build_ape.py -- --out /tmp/ape.glb --preview DIR
$B -b -P tools/character/build_ape.py -- --out /tmp/ape.glb --preview DIR --strip hang,land
```

`--preview` writes contact sheets into `DIR`, a row for each of five views (side, front, two
three-quarter views and from above), over a slab for the ground:

- `rest.png`, as it is bound, and `close.png`, `idle` from near.
- `idle.png`, `air.png`, `hang.png`, `land.png`, `sit.png`: four phases of each (eight with `--strip`).
- `reach.png`: **the arms where a headset will ask them to be**, both palms put overhead, ahead, on
  the ground, out to the side, across the chest and behind the hip (`REACH`). This, not a clip, is
  what the arms' skin has to survive: look here after changing the arm's rings or weights.

In the Quest's engine, on a Mac, beside a soldier for scale:

```sh
cargo run --release -p vkengine --example shot -- \
  --model client/public/models/ape.glb#body_ape@idle:0.5 \
  --model client/public/models/player.glb#body_soldier@free_idle:0.5 --out ape.png
```

`cargo test -p vkengine -- ape` reads the file as the headset will: the bones and clips are there,
every vertex's weights add up, and posed by `idle` it stands on the ground on its knuckles.

## The movement

An ape is a soldier in another mode (`sim::Character::ape`), as a skier or a ghost is. It has no
legs to walk on: the stick does nothing. What moves it is where its two hands are, which its client
sends in every input frame (`InputFrame::hands`: left then right, each from the middle of its capsule
along the world's axes, millimetres). They are part of the tick's input, not a message of their own
as a Titan's fists are, because the body follows them exactly: the client's prediction and the
server must step the same hands on the same tick.

`sim::Physics::swing` (`crates/sim/src/ape.rs`) is one tick of it, with the arithmetic that needs no
world in `shared::ape`:

1. **Gravity** pulls the body (`APE_GRAVITY`, the real 9.81 m/s² and not the game's heavy one, since
   a leap is thrown by real arms). Its velocity is `knock` and `vy`, as a ghost's is.
2. **Each hand** is a ball (`APE_HAND_RADIUS`) swept from where it was to where it is asked to be,
   no faster than `APE_HAND_SPEED` and no further from the body than `APE_REACH`. If something is in
   the way it stops there, on it. A hand that is on something stays where it is for as long as it
   is not asked away from the surface (`APE_LET_GO`): asked along it or into it, it holds.
3. **The body is moved instead.** A hand that stopped short or held on is not where the player has
   it, so the body goes the other way by the difference: push down on the ground and the ape rises,
   pull a hand back along the ground and it goes forward, hook a hand over a branch and it hangs.
   Two hands holding share the body between them. The body is a capsule (`APE_HALF_HEIGHT`,
   `APE_RADIUS`: 1.3 m tall, against the soldier's 1.7) moved by the soldier's character controller,
   so walls and vehicles stop it.
4. **The velocity** follows the body while a hand holds, eased (`APE_VELOCITY_BLEND`), and the tick
   the last hand lets go the ape is thrown with it (`APE_FLING`), up to `APE_MAX_SPEED`. A hand
   lets go by itself when the body moves away faster than the arm follows, which is what makes a
   slap at the ground a hop. In the air it flies; sat on the ground with no hand down it slides to
   a stop (`APE_GROUND_KEEP`).
5. A hand left behind because the body could not follow it (`APE_UNSTICK`) lets go.
6. **A hand that grips** (`BUTTON_GRAB_LEFT`, `BUTTON_GRAB_RIGHT`, held) takes hold of whatever it
   is on or within `APE_GRAB` of, and stays there whichever way it is pulled and wherever the body
   gets to, until the button is let go. Hand over hand, that climbs a wall or a tree's trunk; let
   go in a pull, it throws the ape as any hand does.

Nothing grips: a hand holds by being pressed on something, so an ape hangs from the top of a thing
and climbs a wall only by pressing into it.

**Knocked down** ([KNOCKDOWN.md](KNOCKDOWN.md)): a blast, a car or a Titan's fist knocks an ape down
as it does a soldier (`Character::down`, `STANCE_DOWN`). While it is down, `swing` gives way to
`tumble`. The hands hang limp at its sides and hold nothing, whatever the player does. The body
flies as it was thrown, under `APE_GRAVITY` and with no `APE_FLING`, then slides to a stop on the
ground as a knocked-down soldier does (`decay_knock`). The knockdown counts down only on the
ground. Once it is up, the hands take hold again. Both clients draw it as a ragdoll meanwhile, as
they draw a soldier: [In the browser](#in-the-browser) and [On the Quest](#on-the-quest).

### Being one

A player who joins with `ape=1` in the join query is an ape for good (`Player::ape`), and a
headset's client always does: a headset has no other body, and a browser has no way to ask for
one. There is no button.

- **Seen as an ape always.** Its `kind` is `KIND_APE` on foot, under its canopy, in the water and
  in a seat, so nobody ever sees a soldier in its place.
- **On its hands wherever it can be.** Each tick the server puts a living ape that is on foot onto
  its hands (`Physics::become_ape`, its feet where they were), which is refused under a canopy, in
  water deep enough to swim in, and as a ghost. There it moves as a soldier does: it drops in
  under a parachute steered by the stick, swims by the stick, and flies as a ghost. Landing,
  wading out and taking shape again put it back on its hands the tick after.
- **It holds what its slot says** (`Player::held`), aimed from its own eyes (`Player::eye`,
  `APE_EYE_HEIGHT`), so it fires, reloads, throws and bandages as anyone does.
- **It gets into anything.** Sitting down takes it off its hands (`vehicles::seat`), and getting
  out puts it back. In a seat it drives and works the guns as a soldier does.
- **Its body to hit** is the ape's shorter capsule while it is on its hands (`life::body_of`), its
  head from `APE_HEAD_ZONE_Y` up. It loses no limbs (`limbs::wound`): they are hurt, and stay on.
- **Dead**, it is off its hands and lies where it died, and comes back as any player does.

### Tearing

An ape tears a soldier apart with its hands (`crates/server/src/mechanics/tearing.rs`). A hand that
closes (the grip buttons, `BUTTON_GRAB_LEFT` and `BUTTON_GRAB_RIGHT`) on or within `APE_GRAB` (0.12 m)
of a soldier on foot takes hold of the part of them it is at: the head, an arm, a leg or the body,
by the zones a round is judged by ([LIMBS.md](LIMBS.md)). The hand must close there: one already
closed and moved onto someone holds nothing.

A soldier in a hand is gripped (`Player::gripped`, replicated as `gripped`): they walk nowhere and
hang from the hand, carried where it goes as they were to it when it took hold, a doll, their
feet never pushed under the ground. Of two hands on them it is the one on the body they hang from, or else the
first to take hold. Let go of, they fly off as fast as the hand was carrying them, up to `APE_THROW`
(10 m/s): a soldier can be thrown. Nobody is taken out of another ape's hands.

It takes both hands on the same soldier to tear. Pulled `APE_TEAR` (0.4 m) farther apart than they
were when the second took hold, the limb or the head in one of them comes off, as if a round had
spent all its health: a limb is lost and bleeds, a head kills (`DEATH_HEAD`), and the kill is the
ape's by `WEAPON_TEAR` ("torn apart" in the statistics). With a limb or the head in each hand, the
one pulled farther from the body is the one that goes. That hand is then empty and must close again;
two hands on the body tear nothing. An ape's own team is spared as by any weapon, and an ape torn
at keeps its limbs as it does when shot.

A hand that closes within reach of the ground or a wall also grips that, as it always does, and
then does not move however it is pulled, so a leg is best taken above the knee.

What is seen of it: the gripped soldier is held as they stand, neither walking nor falling, and what the hand they do not hang from holds is
drawn out to that hand, stretched as far as it is pulled, until it goes. On the Quest
(`crates/quest/src/grip.rs`) one in the player's own hands is drawn hung from the hand itself, not
from where the server last said that put them, the part is turned about its root and stretched
along itself to the hand, and the controllers knock as a soldier is taken and tremble harder the
nearer the part is to coming off. In the browser (`Character.pull`, `Soldiers.hang`) the limb is
bent by its two bones to the ape's palm and stretched past its length, the head goes after the
hand on a neck that gives, and a browser player who is gripped is carried as one in a Titan's fist
is: their walking is not predicted until they are let go of.

### What is replicated

An ape's `kind` is `KIND_APE`. On its hands it also has a `reach` component: its two hands as its
last tick left them, centimetres from the middle of its capsule, and `REACH_*` bits for the ones on
something. Others draw its arms to them. Its own client resumes its prediction from them
(`client_core::Client::reconcile`: a `reach` is what says it is on its hands), and fills
`Intent::reach` to move. With a `reach` its `place` is the middle of the ape's capsule,
`APE_CENTRE` (0.65 m) over its feet; without one it is a soldier's, 0.85 m over them.

### What the tests show

- `crates/sim/src/ape/tests.rs`: it falls and sits; both hands pushed down lift it and throw it up;
  a steady paddling takes it 0.65 m a stroke; a hand over the top of a wall holds it up and raises
  it; a hand pushed at a wall pushes it away.
- `crates/server/src/mechanics/movement.rs`: an ape seen as one under its canopy and on its hands
  once landed, with its gun, which it fires; a soldier who stays one; a limb that stays on; a seat
  taken and left.
- `crates/server/tests/native_client.rs`: a native client joins a real server, becomes an ape and
  paddles 4.7 m in 4 s, the server correcting its prediction by a median of 6 mm a snapshot.

## On the Quest

`crates/quest/src/ape.rs` and the app's loop (`world.rs`).

- **The app joins as an ape** (`ape=1`) and is never anything else. Whether it is on its hands
  this frame is the prediction's word (`Character::ape`), unless it sits, is dead or is a ghost,
  when nothing keeps that word right.
- **The buttons**: on its hands the right trigger fires, A reloads, B takes the next slot and
  after the last one empty hands, Y gets into and out of a vehicle, and the grips take hold. The
  left trigger does nothing. Under the canopy, in water and in a seat the sticks and buttons are
  the soldier's.
- **What it holds is in its right hand**: the soldier's weapon, held as the soldier's rig holds
  it and turned along the controller's aim (`hands::Hands::place`, with only the weapon drawn).
  Its muzzle is where the server fires from (`Intent::barrel`), and an eye behind its sights aims.
- **A grip squeezed** (the button under the middle finger, past `SQUEEZED`) has that hand take hold
  (`BUTTON_GRAB_LEFT`, `BUTTON_GRAB_RIGHT`).
- **The hands are the controllers' palms, on longer arms**, sent with every tick's input
  (`Intent::reach`) from the middle of the capsule, along the world's axes. An ape's hand is 1.35
  times as far from the player's neck (0.2 m under the eyes) as their own palm is (`APE_ARM`), so
  a player stood upright reaches the ground with hands held out ahead of them and need not
  crouch, and a swing moves the ape 1.35 times as far and as fast as the arm went. Arms left to
  hang straight down press some 0.25 m into the ground and prop the ape up by as much.
- **The play area is hung on the ape by one point of it, the `anchor`**: where the head was as the
  soldier became an ape, `APE_EYE_HEIGHT` lower. That point is the middle of the capsule for as
  long as they are an ape. So the player's eyes are an ape's 0.95 m off the ground however tall
  they stand or whether they sit, their real floor is some 0.75 m under the ape's ground, about
  where a standing player's own hands hang, and a hand held still in the room is still
  in the world. The head moves freely round the anchor: a player who walks off from where they
  stood leaves their capsule behind, and their hands reach it from further and further off, up to
  `APE_REACH`. A snap turn turns the play area about the anchor.
- **The anchor is taken again when the headset is put on and when the left stick is pressed**
  (`notice::Measuring`), while the ape is on its hands. Without it a shorter player handed a
  running game had their eyes and hands as far under the ape's as they are shorter, and their
  hands, pressed into the ground, held them there. The headset put on is the session coming into
  focus, and the measuring waits 1.5 s after it (`SETTLE`) for the headset to sit. Each measuring
  is felt as a knock in both hands and seen as "HEIGHT SET" hung ahead of the eyes for a moment
  (`notice::Notice`, a panel of the HUD's). It also brings the capsule back under a player who
  has walked off from it. Hands on the ground as the anchor moves shove the ape by the difference.
- **The player's own ape is its two arms** (`Apes::own`), drawn whenever it is alive, in a seat
  too: the ape's model with everything but the
  arms drawn down to a point, its shoulders 0.2 m under the eyes and 0.1 m behind them (`NECK`),
  turned as the head faces. A hand is drawn where its controller is, or, while it is on
  something, where the prediction stopped it, turned as the controller is held (`Hand::grip`: the
  fingers along the grip's -y, the thumb along -z, the palm facing +x for a left hand), and its
  fingers and thumb fold in as the grip is squeezed (`CURL`). An arm too short to reach its hand
  is moved out from the shoulder, which nobody sees, until it does.
- **Everyone else's ape is the whole model** (`Apes::pose`): the body in `idle` near the ground,
  `hang` off it with a hand on something or under a canopy, `air` with none, eased from one to
  the next. Knocked down or seen to drop, it is handed to `ragdoll::Dolls` as a soldier is, with
  the ape's own `Carriage` (`Apes::carriage`, the head's part 0.3 m long) and a doll key of its own
  (`APE_DOLL`). It is drawn at the ragdoll's pelvis, without its gun, and eases back into its clips
  once it is up (`Dolls::ease`). It lies on its side (`APE_LAID`) only when it was first seen dead,
  or when there was no room for a ragdoll. What it holds is at its right palm along
  the way it looks. Off its hands its arms are the clip's; on them each arm is bent from where the clip has its shoulder to the hand the server tells of (`reach`). The
  bend is two bones by `shared::vehicles::titan::bend`, the elbow out, down and back; the upper
  arm and then the forearm are each turned the least way that puts them along it, so the palm is
  on the hand to within a centimetre, and a hand further off than the arm is long is reached
  towards. The hand keeps the turn the forearm gives it: nothing tells how a hand is turned.
- **`scripts/quest-run.sh … --ape`** is for a headset on a desk: once landed the app paddles by
  itself (`rehearsed_stroke`), and says each second how fast the ape goes and
  which hands are on something. `walker … ape` (`crates/client-core/examples/walker.rs`) is an ape
  paddling up and down a line, to look at from a headset.

## In the browser

`client/src/render/ape.ts`, `entities/apes.ts` and the `Soldiers` and `Riders` presenters.

- **The model** (`ape.glb`) is asked for after the first frame, with the vehicles' (`Troop::load`).
  An ape seen before it has come is not drawn.
- **Each ape is a clone of it** (`Ape`), posed by the engine's `Animator` in the same four clips (`sit` in a seat)
  by the same rule as on the Quest, except that standing is the server's `FLAG_GROUNDED`.
- **The arms** are bent to `reach` as the Quest bends them: `bend` (`render/titan.ts`, the port of
  the shared one) with the same elbow (`APE_ELBOW`), then the upper arm and the forearm each
  turned the least way (`turnWorld`). The palms are on the hands to within a centimetre.
- **What it holds** is the soldier's weapon cut from the soldier's model as one rigid piece
  (`Troop::piece`), at the right palm along the heading and the look's pitch.
- **In a seat** it is in `sit`, with the middle of its head (0.1 m along the head from its joint)
  at the seat's head point, as on the Quest.
- **Knocked down or dying** it is a ragdoll, handed to `Ragdolls` with the soldiers by
  `Bodies.knockdowns` under a key of its own (`APE_KEY` plus its id). Its skeleton has the
  soldier's names, so the soldier's eleven parts carry it (`render/rigdoll.ts`, shared with
  `Character`), with the head's part running 0.3 m up to the crest. It puts its gun away while it is
  thrown. Up again, it has no clip of getting up, so it eases out of the pose the ragdoll left into
  its clips over `GETUP_BLEND`. A dead one lies as its ragdoll left it, frozen, until it respawns.
  It lies on its side only when there was no room for a ragdoll.
- It is always drawn whole: there is no far crowd of apes, and its mesh is never culled.

## Still to do

- **Wearing it**: the user wore it on 2026-12-08: it worked, but they had to crouch to reach the
  ground and a hard swing did not carry far. Since then the arms are longer (`APE_ARM`), the throw
  is 1.5 (`APE_FLING`, from 1.15), the top speed 12 m/s (from 8) and the slide on the ground
  longer (`APE_GROUND_KEEP` 0.95, from 0.9). Worn again, the ground was still a little far, so
  the eyes came down to 0.95 m (`APE_EYE_HEIGHT` 0.3, from 0.45) and the arms went to 1.35; that
  and the hands that turn and close have not been worn. Before that, on a desk (2026-12-08) the app became an ape, paddled at about 1.1 m/s in a
  straight line with the server putting it right by 2 to 7 cm a second at most, and drew a
  walker's ape on its knuckles with its arms down to its hands. The player's own arms were out
  of the desk's view and are unseen, and no hands have moved it. The first things to look at are
  whether the left trigger takes, whether the ground is where the hands expect it, whether the
  arms sit right under the eyes, and how a stroke feels.
- **Tearing**: worn on 2026-12-09 it worked but did not feel like tearing: the soldier stood where
  they were and a limb went. Since then they hang from the hand, the limb stretches after the other
  and the controllers tremble; that has not been worn, nor seen in a browser with a server behind
  it. There is no sound of it, the torn limb is thrown as a shot one is and not left in the hand,
  the doll hangs upright and does not swing, and a limb is always held by its wrist or ankle.
- **Always an ape** (2026-12-09) has not been worn: landing under the canopy onto its hands, the
  gun in the hand, Y into a car and out. The view drops some 0.75 m as it lands and goes onto its
  hands, and rises again when it sits.
- **On the Quest**: another player's ape's hands are not turned or closed (the wire does not carry
  it); its own body is not drawn, so looking down shows no chest; `land` is not played; nothing
  is heard or felt in the hands as they strike; a player who strays from where they landed is not
  brought back under their head; the wrist's panel hangs at the real controller, not at the ape's
  longer arm; the player's own ape in a seat is its arms alone, as on foot.
- **Tuning on a headset**: every `APE_*` constant in `crates/shared/src/consts.rs` is a first guess
  made without one. The throw, the top speed, how soon a hand lets go and the slide on the ground
  are the ones to feel.
- **The ragdoll** is the soldier's eleven capsules and weights, not shaped to the ape's barrel
  chest and long arms, and it has been seen only in the specs' numbers. Nobody has worn an ape
  being blasted, and nobody has seen one tumble.
- **In the browser**: `land` is not played; an ape has no gibs or blood, no pack, lamp or
  skis drawn on it, and makes no footfalls; a swimming one is in `air`; it has been seen in the
  specs' numbers and in still frames only.
- **In the game**: off its hands a hit on an ape is judged against the soldier's shapes round its
  `place`; a hand on a moving vehicle is left behind by it and lets go.
- **The model**: it has been looked at in still frames only, never moving and never in a headset.
  The joint balls show as bumps at the elbows and knees in some poses; fingers are one block; there
  are no gibs for it.
