# The far crowd

Every soldier, civilian, officer and zombie is a `Character`: a clone of `player.glb`, its 39 bones
posed by an animator, the runtime layer (ik.ts) and a few turns of its own. Near the camera that is
what it takes. Far off, where the runtime layer is already switched off (`LAYER_RANGE`, 40 m, a
scope's zoom counting as near), most of what a clone costs went on drawing it rather than posing it:
the scene's walk over its fifty-odd nodes every frame, its skinning matrices worked out and sent once
for each of its two or three meshes (`BoneTable.sync`), and a draw for each mesh in the view and the
shadows.

So past that range a character is drawn with the far crowd (`client/src/render/far.ts`) instead.

## How it works

- **The character still poses itself.** Its clips are blended and turned onto its own bones as
  before; nothing about which clip plays, how fast or how it blends changes. Once posed,
  `Character.settle` hands the pose to the far crowd and takes the clone out of the scene, so the
  scene no longer walks it or draws it.
- **The pose in one flat pass** (`FarCrowd.pose`). The model's bones come parent first and nothing but
  the bones is animated, so each bone's matrix from the model is its parent's times its own position,
  rotation and scale, and its skinning matrix that times its inverse bind. A lost limb or a lost head
  is a bone scaled to nothing, so it comes out the same. A spec (`far.spec.ts`) holds it to within
  1e-4 of the engine's own bone world × inverse bind.
- **Kept until the next pose.** A character skipping frames for distance (`skipsFrame`), or lying
  dead, keeps the pose from the model it was last given; each frame only its place in the world is
  multiplied in (`FarCrowd.add`).
- **Drawn instanced** by the engine's `InstanceSkin`: one `InstancedMesh` for each of the model's 27
  meshes, all following one skin. A character is an instance of each mesh it shows (its body, the
  gun in hand), and `InstancedMesh.skinSlots` says whose bones each instance follows, since not
  everyone shows every mesh. The outfit, gear and skin meshes get a white material of their own and
  each instance the character's colour. The instance matrix of a skinned instance only places its
  bounds: it is scaled so every mesh's sphere is 2.2 m round the middle of the body, which holds it
  lying at full length, and each instance is culled on its own (`levels = []`).
- **What it does not draw.** Things made apart from the model: skis and poles, the backpack, a
  delivery's parcel, a golf club, a disc, a lit headlamp and an open canopy. A character with any of
  them on stays a clone, as does one in a ragdoll and one the camera is near. A hit's whitening is
  not shown far off. Past `FAR_CAPACITY` (512) the rest stay clones.

## What it saves

`node client/scripts/frame-bench.mjs --scenario chaos --world umea --people 150 --cars 40 --seconds 30`
(205 soldiers drawn, 189 of them far on average), with the far crowd and without it (a `--probe` that
sets `g.crowd.far = null` before anyone is made), run one after the other on a desktop:

| | Without | With |
|---|---|---|
| Frame CPU, p50 / p95 / p99, ms | 6.6 / 8.1 / 9.5 | 5.5 / 6.8 / 7.8 |
| The scene's `updateWorld` over the run, ms | 2,000 | 460 |
| `BoneTable.sync`, ms | 820 | none |
| The renderer's `collect`, ms | 560 | not in the top twenty |
| The far crowd's matrices (`multiplyAt`), ms | none | 380 |

The animator is untouched (some 840 ms of the run either way) and is now the biggest cost of a crowd.
The bones of every far soldier are sent each frame, culled or not, so `writeBuffer` rose by about
100 ms. The run's vehicle sounds were given non-finite revs by the bench's made-up cars and threw
(`setTargetAtTime`); the probe let those through as no change for both runs.

Pictures of a crowd 50 m off with and without it show the same bodies, colours, vests and poses.

## Not done

- **Baked clips were tried and left out.** The animator sampled each moving track from a copy
  resampled once at 60 frames a second (the rate the clips are keyed at), with no search for keys and
  no slerp, past the runtime layer's range. It held the pose within 0.01 rad and a millimetre of the
  clips, but measured no faster: `sampleTrack` is some 170 ms of the 30 s run. What the animator
  costs is going through all 184 actions and all 117 bone properties on every pose, whatever plays.
  Calling `apply` in place of `update`, whose walk over the actions advances nothing as every action's
  `timeScale` is 0, measured within noise (5.5 and 5.4 ms p50) and was left out too.
  Two things found on the way: the clips are keyed at 60 frames a second, and the left hand in
  `reload` turns 177° between two keys at 1.78 s, a pop in the clip itself.
- **Boxes further out**, as osm-pirates draws its far sailors.
- **GPU time** was not measured: the vertices drawn are the same, in far fewer draws.
