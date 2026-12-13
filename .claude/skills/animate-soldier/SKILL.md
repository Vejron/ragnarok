---
name: animate-soldier
description: Add or rework an animation clip of the soldier in Ragnarok: pose it in tools/character/build_character.py, check it from three views, rebuild player.glb and blend it in the client. Use when the user asks for a new movement animation (swimming, climbing, vaulting and so on) or says an existing one looks wrong, stiff or mechanical.
---

# Animating the soldier

The soldier's clips are not drawn by hand. `tools/character/build_character.py` poses the rig in code for each frame and bakes the result into `client/public/models/player.glb`. The client (`client/src/render/character.ts`) blends the clips by name.

The swimming clips (`swim_tread`, `swim_fwd`, `dive_idle`, `dive_fwd`, written up in `docs/SWIMMING.md`) are the newest and the best template. They took three rounds of corrections from the user, and every one came from something below.

## 1. Look before you pose

Render the clip from the side, from above and from the front, and look at every view before calling it done.

```sh
B=/Applications/Blender.app/Contents/MacOS/Blender
$B -b -P tools/character/build_character.py -- --out /tmp/x.glb --preview-source DIR --only swim
$B -b -P tools/character/sheet.py -- DIR swim_fwd      # one sheet: a row a view, a column a frame
```

- **One view hides mistakes.** Arms and legs that cross the body's middle look right from the side. Only the top and front views show them.
- **Draw the reference the clip is about.** The swimming previews draw the waterline as a slab, which is how arms waving in the air were finally seen. A climb wants the wall, a vault the obstacle.
- **`--only PREFIX`** keeps the run to the shots whose names start with it. Add your clip's shots to `preview()` at the bottom of the script.
- **PIL and ImageMagick are not installed.** `sheet.py` tiles the shots with Blender's own numpy.

## 2. How the rig bites

- **`bake` sets the carry pose first.** Every frame starts from the rest pose with the arms holding a gun (`set_arms_carry`). A clip with empty hands must set every arm bone itself, or the carry pose shows through.
- **Bones turn relative to their parent.** The arms hang off the chest, so an arched or leaning trunk carries them with it. If a hand must be at a place in the world (under the water, on a rung), take the trunk's lean back out, as `stroke_arm` does with the `lean` that `swim_trunk` returns.
- **Sideways rotation flips overhead.** The `pose_rot` turn that spreads a hanging arm or leg outward pulls it inward once the limb points up or forward. Do not reason in Euler angles for a limb that leaves its rest direction: say where it points instead (`stroke_arm` takes directions in the root's frame and works for both sides).
- **Tip the body about a point.** `pitch_about(angle, pivot)` turns the root about a height on the body and not about the feet, so a flat swimmer stays where the capsule is.
- **Axes:** x is the soldier's left, -y is forward, z is up.
- **Fingers pose themselves.** `bake` closes the hands on the stance's grip (`GRIP_CURL`). A clip with empty hands is baked through `empty_handed(fn, curl)`, which opens them (or hooks them, for a larger `curl`).
- **You pose the source rig; the game draws the dummies.** Every clip is posed on the script's own rig and then retargeted onto the people's skeleton, the crash-test dummies of `dummy.py` (CHARACTER-LOOKS.md). Arms that hold something are solved onto the source's hands. Look at the result with `--preview DIR --only <body>`, and at the source with `--preview-source DIR`. The dummy has the source's proportions at 1.70 m (legs and arms x0.97), so a pose fits it as posed; a vest is where a pose that clears the bare chest may go through.
- **Look in the animation library first.** Quaternius' Universal Animation Library (CC0, `library.py`) already drives standing, the forward jog and sprint, crouching, jumping and landing, swimming at the surface, getting up off the back and the zombies' standing and walking (`FROM_LIBRARY`). A row can be fitted to where the client expects the body (`fit`), played once (`once`), or borrow the stance's upper body from another clip (`upper`). Before posing a new move by hand, check whether the library has it (`Library().clips`, or https://quaternius.com/animviewer.html); a row in `FROM_LIBRARY` is far less work and moves better. With something held, the library gives the legs and the stance's clip the upper body, so the source clip of that name must still exist. Judge a cycle with `--preview DIR --only <body> --strip <clip>`, and copy the speed the build prints (`SPEED ... (the library's)`) into `SPEED_OF`. Check that a library clip suits where it is played: its chair sitter put the feet through car floors, so `sit` is ours, posed to clear a car's floor (`FEET sit` in the build's printout).
- **Five stances.** `free_` is empty hands: give a new clip's arms something to do when `CURRENT == "free"` (they hang at rest otherwise), as `gait` and `idle` do.

## 3. Make it move like a body

- **Never ease to a stop at a key.** Keys joined by ease-in, ease-out curves stop dead at each one, and the clip reads as a robot. `keyed(t, keys)` runs one smooth periodic spline through all the keys; give it the poses of the stroke and their phases.
- **Offset the two sides.** `SWIM_SIDES` runs the right side a little behind the left.
- **Let things trail.** Wrists lag the forearm, the trunk rolls, rises and surges with the effort, and the head counters the chest.
- **Keep the cycle slow enough.** A cycle that fits the speed on paper can still look frantic. The crawl and the swim strokes are both paced below what the limbs would strictly cover.

## 4. The client

- **Blend:** give the clip a share of the `targets` map in `Character.update` (or in its own function, as `swimTargets` and `skiTargets`), and take that share out of the others so the weights still sum to one.
- **Pace:** a clip the feet drive goes in `SPEED_OF` with the ground speed at which its feet stop sliding, as the build prints it (`SPEED ...`, how far a foot goes from coming down to lifting). Sweep a planted leg evenly (`step_sweep`, `even_angle`), not as a sine, or no one speed keeps the foot still while it is down. A blend of clips whose strides differ a lot (a sidestep and a forward jog) slides at any pace: the browser turns the legs rather than blend them (`legTurn`). A clip that covers distance some other way advances a phase by distance, as `SWIM_STROKE` (metres a cycle) does.
- **A clip played by progress** rather than by time (`car_out`, getting out of a car, which the server's `Seated.step` drives, DOORS.md): set `action.time = progress × duration` (a hair under the duration, so it does not wrap) and give it all the weight at once, with no blending. Make its first and last frames the poses it starts and ends from (`car_out` starts as `sit` and ends as `idle`), so the switches do not jump, and keep the root where it is: the client moves the body along the path. Ease the progress between snapshots, which come less often than frames. Play it backwards for the reverse move (getting in).
- **Switch off what fights it:** the aim lean, the landing dip and the held item, where they make no sense.
- **The runtime layer runs on top** (`render/ik.ts`, ANIMATION.md): the feet are stood on the slope and held where they land, the left hand is laid on the stance's grip bone, and a jump in the pose is eased out. A new clip with both hands on the item must keep the left hand on the grip: the build prints `GRIP <stance>:` with every clip whose left hand strays more than 3 cm. If it leaves the gun on purpose (the crawls do), leave it out of `gripClips` in `character.ts`. A clip where the feet are not standing on the ground (a climb, a vault) must turn `Feet` off through the `wanted` weight passed to `fitFeet`.
- **Tests:** add the clip's name to the list in `client/src/__tests__/character.spec.ts`, and a test that the right clip carries the weight in the new state.
- **Who sees it:** other players get the state from a stance or flag (`people.ts`), and your own soldier from the predicted state (`poseLocal` in `game.ts`). Wire both.

## 4b. The Quest

The headset plays the same `player.glb` with its own blending ([PARITY.md](../../../docs/PARITY.md)): `crates/quest/src/figures.rs` picks the clips and their weights, on `vkengine::rig`'s mixer.

- **A clip held in each hold** goes in `HELD`, and its foot speed in `PACES` at the same index, matching `SPEED_OF`. **One that is the same whatever is held** goes in `BARE`.
- **The state that plays it** goes in `Seen::of`, read from the same stance or flag as `people.ts`, and in the gait's `step`. Give it the weight the browser's `targets` gives it.
- **A new blend rate or pace in `character.ts`:** change its copy in `figures.rs` too. They are named after the browser's.
- Run `cargo test -p quest -- figures`. If the headset can't play it yet (it has no IK layer, no lean and no held item at the eye), add a line to PARITY.md's "Not on the Quest yet".

## 5. Finish

1. Rebuild the model without `--out`, so it lands in `client/public/models/player.glb`.
2. Run `npx vitest run src/__tests__/character.spec.ts` and `npm run type-check` in `client/`.
3. Add the clip to the script's docstring and to the feature's write-up in `docs/`.
4. Tell the user it has only been seen in still frames. Motion is judged in the game, so ask them to look.
