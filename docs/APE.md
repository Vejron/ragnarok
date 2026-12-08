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
`body_ape` (about 1 500 vertices, 2 900 triangles), a skeleton of 28 bones and four clips. Nothing is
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
- `idle.png`, `air.png`, `hang.png`, `land.png`: four phases of each (eight with `--strip`).
- `reach.png`: **the arms where a headset will ask them to be**, both palms put overhead, ahead, on
  the ground, out to the side, across the chest and behind the hip (`REACH`). This, not a clip, is
  what the arms' skin has to survive: look here after changing the arm's rings or weights.

In the Quest's engine, on a Mac, beside a soldier for scale:

```sh
cargo run --release -p vkengine --example shot -- \
  --model client/public/models/ape.glb#body_ape@idle:0.5 \
  --model client/public/models/player.glb#body_soldier_m@free_idle:0.5 --out ape.png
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

### Becoming one

`BUTTON_APE` (bit 19) switches, once a press: `Physics::become_ape` and `become_soldier`, with the
feet where they were. Only a headset's client has the button. A soldier lying down, under a canopy,
swimming or missing a limb stays a soldier, and an ape stays one where a soldier would not fit
standing. An ape that dies or loses a limb is a soldier again, and so is one that gets into water
deep enough to swim in. Its hands hold nothing (`Player::held`), so it fires and builds nothing.

### What is replicated

An ape's `kind` is `KIND_APE`, and it has a `reach` component: its two hands as its last tick left
them, centimetres from the middle of its capsule, and `REACH_*` bits for the ones on something.
Others will draw its arms to them. Its own client resumes its prediction from them
(`client_core::Client::reconcile`), and fills `Intent::reach` to move. Its `place` is the middle of
the ape's capsule, `APE_CENTRE` (0.65 m) over its feet, where a soldier's is 0.85 m.

### What the tests show

- `crates/sim/src/ape/tests.rs`: it falls and sits; both hands pushed down lift it and throw it up;
  a steady paddling takes it 0.65 m a stroke; a hand over the top of a wall holds it up and raises
  it; a hand pushed at a wall pushes it away.
- `crates/server/src/mechanics/movement.rs`: the button, the empty hands, what is replicated.
- `crates/server/tests/native_client.rs`: a native client joins a real server, becomes an ape and
  paddles 4.7 m in 4 s, the server correcting its prediction by a median of 6 mm a snapshot.

## On the Quest

`crates/quest/src/ape.rs` and the app's loop (`world.rs`).

- **The left trigger, held half a second** (`APE_HELD`), makes the soldier an ape and an ape a
  soldier. A shorter press does nothing, so a finger that brushes it in a swing changes nothing.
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
- **The player's own ape is its two arms** (`Apes::own`): the ape's model with everything but the
  arms drawn down to a point, its shoulders 0.2 m under the eyes and 0.1 m behind them (`NECK`),
  turned as the head faces. A hand is drawn where its controller is, or, while it is on
  something, where the prediction stopped it, turned as the controller is held (`Hand::grip`: the
  fingers along the grip's -y, the thumb along -z, the palm facing +x for a left hand), and its
  fingers and thumb fold in as the grip is squeezed (`CURL`). An arm too short to reach its hand
  is moved out from the shoulder, which nobody sees, until it does.
- **Everyone else's ape is the whole model** (`Apes::pose`): the body in `idle` near the ground,
  `hang` off it with a hand on something, `air` with none, eased from one to the next, and each
  arm bent from where the clip has its shoulder to the hand the server tells of (`reach`). The
  bend is two bones by `shared::vehicles::titan::bend`, the elbow out, down and back; the upper
  arm and then the forearm are each turned the least way that puts them along it, so the palm is
  on the hand to within a centimetre, and a hand further off than the arm is long is reached
  towards. The hand keeps the turn the forearm gives it: nothing tells how a hand is turned.
- **`scripts/quest-run.sh … --ape`** is for a headset on a desk: once landed the app presses the
  button itself and paddles (`rehearsed_stroke`), and says each second how fast the ape goes and
  which hands are on something. `walker … ape` (`crates/client-core/examples/walker.rs`) is an ape
  paddling up and down a line, to look at from a headset.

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
- **On the Quest**: another player's ape's hands are not turned or closed (the wire does not carry it); its own body is not
  drawn, so looking down shows no chest; `land` is not played; nothing is heard or felt in the
  hands as they strike; a player who strays from where they became an ape is not brought back
  under their head; an ape that presses the button to get in a vehicle is not stopped by the
  server (the app does not send it).
- **Tuning on a headset**: every `APE_*` constant in `crates/shared/src/consts.rs` is a first guess
  made without one. The throw, the top speed, how soon a hand lets go and the slide on the ground
  are the ones to feel.
- **In the browser**: an ape is drawn there as a soldier stood on its feet
  (`entities/presenters/people.ts`). It wants the ape's model, its clips (`idle` on the ground, `air`
  and `hang` off it by `REACH_*`, `land`) and its arms to `reach`. It is not played there.
- **In the game**: a hit on an ape is judged against the soldier's shapes round its `place`; a dead
  one falls as a soldier; a hand on a moving vehicle is left behind by it and lets go.
- **The model**: it has been looked at in still frames only, never moving and never in a headset.
  The joint balls show as bumps at the elbows and knees in some poses; fingers are one block; there
  is no ragdoll or gibs for it.
