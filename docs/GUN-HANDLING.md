# Gun handling: the hold, aiming, recoil and reloading

A soldier used to carry every gun in one low pose. The hands were turned however the arm solver left
them, so palms faced up and backwards and the fingers curled away from the grip. A shot leaned the
torso back a little. Aiming changed only the camera, and a reload was a bar on the HUD. Now the hands
close on the gun, the gun comes up to the eye while aim is held, every shot kicks the arms and the
gun, and a reload is played out with its sounds, for your own soldier and for everyone else's.

## The hold

The arms are posed in `tools/character/build_character.py` and retargeted onto the dummies
(CHARACTER-LOOKS.md).

- **Hands are turned, not just placed.** Each stance in `STANCES` gives, for each hand:
  - where the palm closes on what is held (`R` with `hold_r`, and `L`);
  - which way the fingers run (`way_r`, `way_l`);
  - which way the palm faces (`palm_r`, `palm_l`).

  `hand_turn` builds the hand's turn from those. The wrist goes back from the palm point along the
  hand (`wrist_of`: `PALM_REACH`, `PALM_DEPTH`), so the fist closes round the grip. Half the hand's
  twist about the forearm goes to the forearm, as a real one turns, so the wrist does not wring.
- **The rifle is held at the hip.** The right hand closes round the pistol grip, palm in. The left
  is under the handguard, palm up, its fingers round the far side. Both elbows hang down.
  - The pistol is held in two hands out in front.
  - The grenade sits in the palms, low.
  - The launcher is on the shoulder, the left hand round its front grip.
- **On the people both hands stay on the gun.** The people's shoulders are narrower than the source
  rig's, so the left wrist is solved from the people's right wrist at the source's offset between the
  hands (`grips()`), not from its own shoulder.
- **A gun not aimed is carried in the right hand alone.** A left hand reaching round the chest to a
  gun held low goes through it, under a vest the more. So the rifle's, the pistol's and the
  launcher's clips take their left arm from the empty-handed twin (`ONE_HANDED`, `free_left_arm`),
  swinging as it walks and runs, and the aim overlays bring it back onto the gun. The grips the client
  lays the left hand on (`GRIPS`) are measured before the swap, from the idles still holding the gun
  in both hands: measured after it, the rifle's grip was where an empty left hand hangs at the hip,
  and an aimed rifle was held in one hand. The crawls keep both hands, and so does a grenade held low.
- **The fingers bend at two joints.** The source curls them at one; the dummies' hands bend at the palm
  and again at the fingers. `Retarget(split=CURL_SPLIT)` shares the curl between the two, and the
  thumb's likewise, so the hand closes into a fist instead of a paddle.

`--preview DIR --zoom` frames the hands. `--gun sniper,shotgun,at_rifle` shows the rifle's clips with
each gun in turn.

## The guns

Each gun is built from parts (`build_parts`): boxes, boxes tilted about the gun's cross axis, tubes
along the barrel, rods and blobs.

| Gun | Model |
|---|---|
| AK5 | a receiver with the rear sight drum, a ribbed handguard where the left hand holds, a gas block and front sight post, a flash hider, a red dot, a curved magazine and the skeleton stock |
| Sniper | a thumbhole stock with a cheek rest, a forend with a bipod folded under it, a heavy barrel and muzzle brake, a bolt handle, and a long scope in rings |
| Shotgun | its own model: a wooden stock and pump, the barrel over its tube magazine, and a bead at the muzzle |
| AT rifle | its own model: a long barrel with a slotted muzzle brake, a bipod, a carrying handle, a scope and a box magazine |
| Revolver | an eight-sided cylinder, a ribbed barrel, a hammer and a wooden grip |

Every gun has its own muzzle bone (`muzzle_<name>`), so the flash and smoke leave the right barrel.
The AK5, sniper and AT rifle each have their magazine as a mesh of its own (`weapon_<name>_mag`) and a
loose copy bound to the left hand (`mag_<name>`), for the reload. The rifles share a magazine well
(`MAG_WELL`), 13.5 cm ahead of the grip, so one reload clip serves them all.

## Clips laid over the legs

Two kinds of clip move only the upper body, the pelvis up (`UPPER_BODY`, `OVERLAYS`):

- `aim`, `pistol_aim` and `shoulder_aim`: the item up at the eye.
- `reload`, `reload_shell` and `pistol_reload`: the reloads.

The build strips every other track from them, and strips them again from the exported model, since
Blender writes every bone's tracks into every clip (`gltf_prune.prune(only=...)`). Left in, an
overlay's standing legs held a walk's legs nearly still, and an aimed walk shuffled in short quick
steps.

The animator lays them over whatever the legs are doing. An action whose `layer` is `'over'` is not
summed with the others. Once the others are blended, it takes the bones it has tracks for its
weight's share of the way to its own pose. So a soldier walks, crouches or strafes with the gun up,
or reloads on the run.

The overlays were posed over the hips at rest, but the legs' clips turn the hips their own way: the
rifle's idle stands bladed, a walk sways, a crouch leans 17° forward. On those hips the aimed rifle
pointed 10° up and to the side standing and 13° down crouched. So as far as an overlay is in, the
client turns the pelvis to stand over the hips' rest again (`squareTrunk`), and the aimed gun points
the same way whatever the legs do.

## Aiming

While aim is held with a gun in hand, the gun comes up to the eye (`aim` and its stance's
equivalents, `AIM` in the build).

- **The rifle:** the butt goes into the right shoulder and the sight line level with the right eye.
  The trunk turns about 0.4 rad to the right, bladed, and the head tilts and nods down onto the stock.
- **The revolver:** out at arm's length at eye height.
- **The launcher:** its sight is brought to the eye.

It comes up at `RAISE_RATE` and goes down at `LOWER_RATE`. A shot from the hip stays low; only held
aim raises the gun. Up at the eye, the chest takes the whole of the look's pitch and the neck none
(`RAISED_SPINE`, `RAISED_CHEST`), so the barrel follows the look and the head rides the stock. It is
not raised lying down, swimming, falling, hanging under a canopy, golfing, poling on skis, getting up,
as a zombie or with the hands up.

Others see it too:
- The server sets `FLAG_AIMING` while a soldier holds aim (`BUTTON_ALT`) with a gun in hand.
- A soldier on foot now sends `look`, their pitch, so a raised gun points where they look.

## Recoil

A shot sets a spring going (`fire()`), a little under critical (`KICK_HZ` 6, `KICK_DAMPING` 0.55):
the gun is back in about 30 ms and settled by about 150 ms. `ArmKick` (`render/ik.ts`) uses it to
drive the right hand back along the barrel and tip the muzzle up about the hand, solving the arm to
follow. The left hand is laid on the gun after it, so it goes too. The chest rocks back with it.

| Gun | Back, m | Muzzle up, rad | Chest, rad |
|---|---|---|---|
| AK5 | 0.02 | 0.04 | 0.025 |
| Revolver | 0.03 | 0.25 | 0.03 |
| Sniper | 0.06 | 0.12 | 0.08 |
| Shotgun | 0.07 | 0.18 | 0.10 |
| AT rifle | 0.08 | 0.10 | 0.12 |
| Carl Gustaf | 0.05 | 0.06 | 0.10 |

Up at the eye a gun is braced and kicks `BRACED` (0.6) of that. This is all cosmetic: the shot leaves
from the camera, and the aim's own climb is GUNSMOKE.md's. The arm's kick runs within the runtime
layer's range (ANIMATION.md); the chest's everywhere.

Each local shot used to kick twice: once when fired (`Game.fireFeedback`) and again when the server's
bullet came back. The server's no longer kicks the local shooter.

## Reloading

Each gun's reload is a clip played by the reload's progress. Its first and last frames are the
stance's idle upper body, and it fades in and out over its first and last `RELOAD_FADE`.

| Clip | Guns | What happens | Length |
|---|---|---|---|
| `reload` | AK5, sniper, AT rifle | The gun tips onto its right side and comes up. The left hand takes the magazine out (`MAG_OUT`), lets it go (`MAG_DROP`), takes a new one from the vest pouch (`MAG_NEW`) and puts it in (`MAG_IN`). Then it reaches over to rack the charging handle (`RACK_BACK`, `RACK_GO`) | 2.0 s |
| `reload_shell` | shotgun | Four shells from the pouch into the loading port under the receiver (`SHELLS_IN`), then the pump racked | 2.4 s |
| `pistol_reload` | revolver | The gun comes in and tips muzzle up. The cylinder swings out (`CYLINDER_OUT`), the left hand goes to the pouch and back, and the cylinder is flicked shut (`CYLINDER_IN`) | 1.6 s |

The Carl Gustaf is not reloaded: its rounds are a stack.

- **The reload times are the clips' lengths.** `RELOAD_MAG_TICKS`, `RELOAD_SHELL_TICKS` and
  `RELOAD_REVOLVER_TICKS` in `crates/shared/src/items.rs` match the frame counts in `RELOAD_FRAMES`,
  so the clip runs at the speed it was keyed at. They used to be 2 to 3 s, a bar on the HUD with
  nothing to see. A spec in `character.spec.ts` keeps them equal.
- **Where the reload is.** The character runs a reload on by itself over the gun's `reloadTicks`
  (twice that with an arm gone), so it moves smoothly between snapshots. It is held just short of the
  end until the reload is over.
  - The local player's is started and put right from `vitals.progress`.
  - Another soldier's starts when their `FLAG_RELOADING` comes on.
- **The left hand turns the short way between keys.** Each reload keys the left hand by where it is
  and which way the fingers and palm face (`left_keys`), and its turn runs along the curve as a
  quaternion. The two directions used to be blended as vectors. Between two keys far apart they could
  pass through each other, and the wrist flipped in a frame: in `reload` the hand turned 177° between
  two frames coming off the charging handle (palm down) to the handguard (palm up), and 88° going from
  the magazine to the handle. Coming off the handle the hand now rolls down the gun's left side, the
  palm to the gun, in two quarter turns. No reload turns a bone more than 0.6 rad between two frames.
- **The magazine.** Between `MAG_OUT` and `MAG_IN` the gun's magazine is hidden. The loose copy shows
  in the left hand until it is let go of, and again from the pouch. The loose copy is made where the
  gun's own is at `MAG_IN`, so the swap does not jump (a spec checks it).
- **The left hand leaves the gun.** Through a reload the grip layer (ANIMATION.md) lets go of it, by
  the overlay's weight.
- **Sounds.** The clips' phases are heard (`RELOAD_SOUNDS`, `VehicleSounds.handling`):
  - the magazine out and in, the charging handle back and let go;
  - each shell and the pump;
  - the cylinder out and shut.

  They are synthesised clicks and clacks, heard to 35 m. A trigger pulled on an empty gun clicks.

## Tests

- `animator.spec.ts`: an overlay at 0, 0.5 and 1 leaves, halves and replaces the bones it drives, and
  leaves the rest.
- `character.spec.ts`, "Character’s gun handling":
  - every overlay is in the model;
  - aim brings the rifle up near the eye and ahead, and lowers it again;
  - the left hand stays on the grip while aimed and as it kicks;
  - the aimed rifle's grip is out along the gun, not where a free hand hangs;
  - an aimed walk strides out (the feet over 0.7 m apart), the overlay holding only the upper body;
  - a sniper's shot moves the muzzle back and up against a twin that does not fire, and settles
    within a quarter of a second;
  - a reload swaps the magazine and frees the left hand;
  - the loose magazine lies where the gun's does as it goes in;
  - a reload is heard in order, and runs on by itself;
  - each gun's reload time equals its clip's length.
- `game::replicate::tests::others_see_a_soldier_aim_where_they_look_and_reload_until_the_magazine_is_full`.

## Not done

- **Only still frames have been seen.** The motion wants judging in the game.
- **The guns' parts do not move.** The bolt, the pump and the cylinder stay where they are as the
  hand works them; only the magazine comes out.
- **The shells are not drawn** in the left hand.
- **A reload starts a round trip late** for the player who presses R: it waits for the server's
  reply rather than being predicted.
- **Aim and reload are not drawn in a seat.**
