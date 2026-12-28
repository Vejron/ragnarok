---
name: animate-soldier
description: Add or rework an animation clip of the soldier in Ragnarok: pose it in tools/character/build_character.py, check it from three views, rebuild player.glb and blend it in the client. Use when the user asks for a new movement animation (swimming, climbing, vaulting and so on) or says an existing one looks wrong, stiff or mechanical.
---

# Animating the soldier

The soldier's clips are not drawn by hand. `tools/character/build_character.py` poses the rig in code for each frame and bakes the result into `client/public/models/player.glb`. Both clients blend the clips by name through one gait in Rust (`crates/client-core/src/figure/gait.rs`, section 4).

The swimming clips (`swim_tread`, `swim_fwd`, `dive_idle`, `dive_fwd`, written up in `docs/SOLDIER.md#swimming`) are the newest and the best template. They took three rounds of corrections from the user, and every one came from something below.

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
- **Fingers pose themselves.** `bake` closes the hands on what the stance holds (`GRIP_CURL`), and near the camera the weapon's own hold (`tools/character/holds.py`, [PEOPLE.md](../../../docs/PEOPLE.md#how-each-weapon-is-held)) is laid over it: a new weapon needs a row in `HOLDS`. A clip holding something thin (a pole, a handle) is baked through `fists(fn)`, and a left hand that lets go and takes hold gives its curl at each key (`left_keys`). A clip with empty hands is baked through `empty_handed(fn, curl)`, which opens them (or hooks them, for a larger `curl`).
- **You pose the source rig; the game draws the people.** Every clip is posed on the script's own rig and then retargeted onto the game's skeleton (`dummy.PARENT`), which the men and women made with MPFB are weighted to ([PEOPLE.md](../../../docs/PEOPLE.md#the-bodies)). Arms that hold something are solved onto the source's hands. Look at the result with `--preview DIR --only <body>`, and at the source with `--preview-source DIR`. A vest is where a pose that clears the bare chest may go through.
- **Look in Mixamo and the animation library first.** Mixamo's motion capture (`mixamo.py`, `FROM_MIXAMO`) drives standing, stepping in eight ways at the walk, the run and the crouch, and the jump in its stages; Quaternius' Universal Animation Library (CC0, `library.py`, `FROM_LIBRARY`) drives swimming at the surface, getting up off the back and the zombies' standing and walking. Before posing a new move by hand, check whether Mixamo has it (download it as docs/PEOPLE.md says, add it to `mixamo.FILES` and a row to `FROM_MIXAMO`) or the library does (`Library().clips`, or https://quaternius.com/animviewer.html); a row is far less work and moves better. A row can play a stretch of a clip once (`frames`), take the empty-handed stance's clip whole (`free`), be fitted to where the client expects the body (`fit`, the library's), or borrow the stance's upper body from another clip (`upper`). With something held, the capture gives the legs and the stance's clip the upper body, so the source clip named (`upper`, or the row's own name) must exist. Judge a cycle with `--preview DIR --only <body> --strip <clip>`, and copy the speed the build prints (`SPEED ... (Mixamo's)`) into `PACES`. Check that a captured clip suits where it is played: the library's chair sitter put the feet through car floors, so `sit` is ours, posed to clear a car's floor (`FEET sit` in the build's printout).
- **Five stances.** `free_` is empty hands: give a new clip's arms something to do when `CURRENT == "free"` (they hang at rest otherwise), as `gait` and `idle` do.

## 3. Make it move like a body

- **Never ease to a stop at a key.** Keys joined by ease-in, ease-out curves stop dead at each one, and the clip reads as a robot. `keyed(t, keys)` runs one smooth periodic spline through all the keys; give it the poses of the stroke and their phases.
- **Offset the two sides.** `SWIM_SIDES` runs the right side a little behind the left.
- **Let things trail.** Wrists lag the forearm, the trunk rolls, rises and surges with the effort, and the head counters the chest.
- **Keep the cycle slow enough.** A cycle that fits the speed on paper can still look frantic. The crawl and the swim strokes are both paced below what the limbs would strictly cover.

## 4. The gait (both clients)

Both clients play `player.glb` by one gait, in Rust: `crates/client-core/src/figure/gait.rs` (`Figure::update` and `Figure::seat`) picks the clips, their weights and the turns laid over them. The browser runs it through `sim-wasm`'s `People` (`client/src/render/people.ts`), the Quest through `crates/quest/src/figures.rs` ([PEOPLE.md](../../../docs/PEOPLE.md), [PARITY.md](../../../docs/PARITY.md)).

- **Blend:** give the clip a share of the targets in `Figure::update` (or in its own function, as `swim_targets` and `ski_targets`), and take that share out of the others so the weights still sum to one.
- **Pace:** a clip the feet drive goes in `looks::figure::PACES` with the ground speed at which its feet stop sliding, as the build prints it (`SPEED ...`, how far a foot goes from coming down to lifting). Sweep a planted leg evenly (`step_sweep`, `even_angle`), not as a sine, or no one speed keeps the foot still while it is down. A blend of clips whose strides differ a lot (a sidestep and a forward jog) slides at any pace: the gait turns the legs rather than blend them (`leg_turn`). A clip that covers distance some other way advances a phase by distance, as the swim stroke (metres a cycle) does.
- **A clip played by progress** rather than by time (`car_out`, getting out of a car, which the server's `Seated.step` drives, VEHICLES.md#doors): its time is progress × duration (a hair under the duration, so it does not wrap) with all the weight at once, no blending. Make its first and last frames the poses it starts and ends from (`car_out` starts as `sit` and ends as `idle`), so the switches do not jump, and keep the root where it is: the client moves the body along the path. Play it backwards for the reverse move (getting in).
- **Switch off what fights it:** the aim lean, the landing dip and the held item (`News::weapon`), where they make no sense.
- **The runtime layer runs on top** in both clients (`crates/client-core/src/figure/ik.rs`, PEOPLE.md): the feet are stood on the slope and held where they land, both hands are laid on the weapon by its hold, and a jump in the pose is eased out. A new clip with both hands on the item must keep the left hand on the grip: the build prints `GRIP <stance>:` with every clip whose left hand strays more than 3 cm. If it leaves the gun on purpose (the crawls do), leave it out of the table's `grip_clips` in `gait.rs`. A clip where the feet are not standing on the ground (a climb, a vault) must turn the feet off through `News::feet`.
- **Who sees it:** other players get the state from a stance or flag (`entities/presenters/people.ts` in the browser, `Seen::of` in `quest/figures.rs`), and your own soldier from the predicted state (`poseLocal` in `game.ts`). Wire all three.
- **Tests:** add a test in `crates/client-core/src/figure/tests.rs` that the right clip carries the weight in the new state, and run `cargo test -p client-core -- figure` and `cargo test -p quest -- figures`.

## 5. Finish

1. Rebuild the model without `--out`, so it lands in `client/public/models/player.glb`.
2. Run `npm run build:wasm`, `npx vitest run src/__tests__/character.spec.ts` and `npm run type-check` in `client/`.
3. Add the clip to the script's docstring, and say how it is played in docs/PEOPLE.md (or the doc of the area it belongs to).
4. Tell the user it has only been seen in still frames. Motion is judged in the game, so ask them to look.
