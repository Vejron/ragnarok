# Herds

Deer and stags (`crates/server/src/mechanics/wildlife.rs`) used to be drawn as soldiers are: each a
clone of its model, posed every frame at any distance by an animator over its 38 to 46 bones, walked
by the scene's update of its fifty-odd nodes, and its bones sent to the GPU and drawn on their own.
That is fine for the handful a world had (two in `umea`, about forty in `vindeln`), and too dear for
the herds of a couple of hundred reindeer a world may want.

Now every animal of a kind is drawn by its herd (`client/src/render/herd.ts`).

## How it works

- **Clips baked once.** An animal has five clips (`idle`, `graze`, `walk`, `gallop`, `death`) and
  nothing laid over them: no aim, no turns of its own, no limbs to lose. So each clip is baked when the
  model loads, 30 frames a second, into every bone's skinning matrix from the model, and into the place
  of each rigid part riding on a bone (the stag's antlers).
- **A pose is a weighted sum.** `AnimalModel` still chooses its clips as before (by the speed the
  interpolator reports and the server's grazing flag) and keeps each clip's time itself, the walk and
  the gallop sped up or slowed with the ground speed. Its pose is the nearest two baked frames of each
  clip, summed by weight. It has no model, skeleton or animator of its own.
- **Cross-fades the slow way.** Summed matrices are not blended turns: between a walk and a gallop a
  leg cuts the corner and shrinks, by up to 15 cm half way. While no clip has 95% of the weight
  (`SOLE`), the herd poses the animal on the one model it keeps for that, with its animator, as an
  animal used to be posed, and reads the pose off it. A cross-fade takes a third of a second.
- **Far off, posed less often.** As a soldier is (`animationFocus`): every frame within the quality's
  animation radius, every second frame within twice it, every fourth beyond. It is placed where it is
  every frame.
- **Coarser further off.** From 25 m an animal is drawn from a copy with half its triangles, from
  60 m a fifth and from 120 m about a twelfth (`LEVELS` in herd.ts), and its shadow from the first of
  them on. Each copy may move the surface by no more than about a pixel at the distance it starts at
  on a Retina laptop (2, 6 and 15 cm). They are made from the model as it loads, by the engine's
  `simplifyParts` (`engine/src/scene/simplify.ts`): edges collapsed one end onto the other, least
  change to the surface first, so a copy keeps a subset of the model's own vertices with their joints
  and weights, and is moved by the same bones. A model comes in a part for each of its colours; they
  are made coarser together, as one surface, so they cannot come apart where they meet. Far off the
  eyes go altogether. The work is some 25 ms a model, done just after loading
  (`loadAnimalModels`), and until it is done every animal is drawn whole.
- **Drawn in one go.** The herd is a `FarCrowd` (far.ts): one instanced mesh for each of the model's
  skinned meshes, all following one `InstanceSkin`, and one for each rigid part. Every animal is culled
  on its own, by a sphere 2.2 m round the middle of its body. The animals presenter flushes each herd
  once all its animals are updated (`Animals.end`). A herd draws up to `HERD_CAPACITY` (1,024) of a
  kind.

`animal.spec.ts` holds the herd's pose to the engine's own skinning: within 2 cm between two baked
frames, and as the animator blends a cross-fade.

## What it saves

`node client/scripts/frame-bench.mjs --scenario chaos --world umea --deer 200 --seconds 30` feeds 200
deer and stags in herds of 25, each herd grazing, walking and galloping by turns, eight seconds of
each. Before is this tree with `animal.ts` and `presenters/animals.ts` as they were, run alternately
with after, on a desktop:

| Frame CPU, ms | p50 | p95 | p99 |
|---|---|---|---|
| Each animal its own clone | 7.3, 7.4 | 8.4, 8.6 | 9.2, 10.0 |
| Herds | 3.0, 2.9 | 3.8, 3.9 | 4.8, 4.9 |

The animals' share of the frame (`frame.people`, where they are presented) went from 4.9 s of the run
to 1.2 s. Gone from the profile: `BoneTable.sync` (1.9 s), `Animator.apply` (1.6 s), `sampleTrack`
(1.1 s), the scene's `updateWorld` (1.2 s down to 0.14) and the renderer's `collect` (0.6 s). What is
left is the herds' sums (`blend`, 0.28 s) and placing the bones (0.26 s). Pictures of a herd from 30 m
with and without show the same animals, coats, antlers and shadows. GPU time was not measured.

## What the GPU pays

`client/scripts/herd-extra.mjs` puts a herd in front of the camera for `gpu-bench.mjs` (`--extra`),
timed alternately with the frame without it. On an Apple M5 Pro at a Retina laptop's size (`high`,
2268×1258), five rounds of 60 frames, the frame's GPU time with the herd added, ms:

| Animals | `forest` (umea's spawn) | `vista` |
|---|---|---|
| 500 | +1.8 | +0.9 |
| 1,000 | +3.5 | +1.9 |
| 2,000 | +7.0 | +3.7 |
| 2,000, casting no shadows | +6.6 | +3.4 |
| 2,000, posed and sent every frame | +7.3 | +5.6 |

- **It is the vertices.** The cost grows with the number of animals and not with the pixels: at a
  quarter of the pixels (`--scale 1`, 1512×839) 2,000 cost 6.8 ms against 7.0. A deer is 2,100
  triangles and a stag 3,700, every vertex skinned by four bones, all of them drawn at any distance,
  so 2,000 animals are some 6 million skinned triangles. `vista` costs less because more of the band
  falls outside its view.
- **Shadows are a small part**, 0.3 to 0.4 ms of the 7.
- **Sending the bones is not the problem yet.** Posing 2,000 and sending their 5 MB of bones every
  frame added 0.3 ms in `forest`. The 1.9 ms in `vista` is mostly the posing on the main thread,
  which with the game's loop stopped skips no frames for distance.

That was drawing every animal whole at any distance. With the coarser copies (the `nolod` variant
of `herd-extra.mjs` draws them whole again, in the same run):

| 2,000 animals, ms added | `forest` | `vista` |
|---|---|---|
| Whole at any distance | +7.1 | +3.7 |
| Coarser further off | +0.9 | +0.6 |
| Coarser, and posed and sent every frame | +5.0 | +5.3 |

Six to eight times less, and 500 cost 0.15 to 0.2 ms. What is left for thousands is the main
thread: posing every one and sending its bones every frame came to some 4 ms for 2,000 here, where
the game's loop, stopped by the bench, would pose the far ones only every second or fourth frame.

Pictures of a herd from 12 to 20 m drawn whole, as the game draws it, and with every animal forced to
its coarsest copy show the same animals; the coarsest loses its eyes and some roundness, and keeps its
legs, head and antlers, with no holes.

## Not done

- The bones of every animal are sent every frame, seen or not, from the model's place in the world.
  Sent relative to the model, and only when it is posed, a far animal would send them a quarter as
  often, and the main thread would not place every bone of every animal every frame. It is the next
  thing for thousands.
- The coarser copies swap in a frame, with no fade between them.
- The server sends each animal as an entity of its own, so thousands would fill the snapshots. A
  snapshot of 1,200 bytes at 30 Hz holds some 165 moving entities, and what does not fit is shed
  farthest first, so a herd grazing near a player would crowd out the fight further off. For herds of
  that size the server would send the herd (where it is, how it moves, its seed) and let each client
  place its animals, or send animals after everything else.
