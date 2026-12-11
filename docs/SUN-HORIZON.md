# Far shadows from the sun's horizon

Past the sharp shadow map round the player (100 m a side), the sun's shadow is carried on by a
height-field form of distance-field shadows: a top-down map of how high the things that hold still
stand, and from it, for each point of the ground, how high something there must stand to see the sun.
It replaced a second, coarser shadow map (600 m, 2048², redrawn every fourth frame), and is the
`far` look option (`Look.far`, `SunShadow.far`).

## Why not a true distance field

A distance-field shadow in the full sense (a 3D signed distance field of each mesh and of the scene,
marched toward the sun from every shaded pixel) is the wrong trade on the GPUs the game is played on:
the cost of a frame there is pixels and memory traffic ([GPU-PERFORMANCE.md](GPU-PERFORMANCE.md)), and
that is a march through a 3D texture for every pixel, besides fields to make for every building, tree
and rock. But far off the world is a height field: ground, buildings that are footprints raised to
their eaves and ridges, trees as crowns over the ground. From a height field `H` and the sun, one
number a texel answers the shadow question for any height:

```
lit(x) = max over t > 0 of  H(x + t·toward the sun) − t·climb
```

where `climb` is how far the line to the sun rises per metre along the ground. A point at height `y` is
lit when `y > lit(x)`. Where the maximum was found, `t`, is how far off what hides it stands, and the
shadow's edge is softened by it, as a penumbra widens with distance from what casts it: the
distance-field shadow's soft edge, in two dimensions.

## How it is made (`engine/src/passes/horizon.ts`, `renderer.ts`)

1. **The height map.** The renderer draws the casters round the camera into a `depth32float` map from
   straight above (`vsHeight` in `shadow.wgsl.ts`, the shadow pass's casters with the same coarsest
   shapes and the same 1.5 m floor on a lone mesh's size as the old far map took), depth 0 at
   1500 m over the camera and 1 at 1500 m under it, so the nearest surface is the highest. The square
   is `farSpan` (1024 m) a side round the camera, snapped to whole texels, `farMapSize` texels a side
   (1024 on high and medium, so a metre a texel; 512 on low). It is redrawn every `farEvery` (60)
   frames, or at once when the camera has gone an eighth of the square from its centre.
2. **Only what holds still.** A mesh whose world matrix (or, instanced, whose instances) changed since
   the last time the map was drawn with it in reach is left out of it (`holdsStill`, from the node's
   `worldVersion` and the mesh's `version`): a car driving 200 m off leaves no shadow standing where it
   was a second ago, and casts again once parked. A mesh met for the first time counts as still, so a
   tile that has just come in casts at once.
3. **The horizon.** A full-screen pass over the map (`HorizonPass`) marches from each texel toward the
   sun, a texel at first and 6% more of the distance gone with each step, out to 400 m of relief over
   the sun's climb or the map's side, and writes `lit` and the distance to what set it into an
   `rg32float` map. It runs only when the height map was redrawn or the sun has turned 0.002 radians
   since it last ran (`HORIZON_STEP`, every two seconds or so of the game's hour-long day): the
   stepped direction, so edges do not creep every frame.

## How it is read (`sunshadow.wgsl.ts`)

`horizonShadow` takes the four texels round the point (pushed off the surface along its normal by a
texel and a half, as the near map's lookup is), compares the point's height with each texel's `lit`
over a soft edge of 0.4 m plus 1.5 cm a metre of distance to what casts, and blends the four. It fades
to light over the outer 15% of the square. Inside the near square it is not looked at: the near map is
sharper there, and every pixel paying for the lookup cost 0.07 ms more a frame.

The two meet in a wide band, the outer 40% of the near square (`SHADOW_FADE_FROM`, from about 30 to
50 m from the player across the sun's line, further along it, where the near map's square stretches
over the ground). Across it the near map's shadow is crossfaded with the horizon's, which counts every
caster there: a blend cannot darken twice what both hold. The near map's edge also softens away from
the player, to about 30 cm by where the band begins (as far as its filter goes before its taps leave
gaps), so a tree's sharp trunk and crown are already soft where the horizon's blob takes over. The first version swapped
the two over the outer 15% alone, fading the near map to light and adding only horizon shadows cast
from far off, so a tree's sharp shadow faded, left a lighter gap, and came back as a blob. The wider
band costs nothing measurable (`vindeln`, against far shadows off, 0.02 to 0.03 ms both ways).

## On the Quest

The headset's engine has the same far shadows past its one shadow map, read the same way, but makes
them differently: each tile's tops are worked out on the CPU as the tile is made, and the march runs on
a thread of its own, so no frame pays for either ([QUEST.md](QUEST.md#far-shadows)).

## What it cannot do

It knows only the top of things. The ground under a bridge or an overhang is in the shadow it should be
in, but the road under the bridge sees the bridge as standing on it; a wall under eaves is not shaded
by them; thin things (wires, fences, lone small meshes) cast nothing. All of it is 45 m or more from
the player and under the fog at 400 to 600 m, where none of it showed.

## What it costs

`vindeln`, quality high, `gpu-bench` (2268 × 1258), ms each frame, against the frame with far shadows off:

| | forest | vista |
|---|---|---|
| the old far map (600 m, 2048², every 4th frame) | 0.07 | 0.03 |
| the horizon, looked up in every pixel (the near square too) | 0.09 | 0.11 |
| the horizon past the near square only | 0.02 | 0.02 |
| the same, with a sparser march (6% a step, not 4%) | 0.01 | 0.01 |

The height map and the horizon cost nothing on most frames; on the frame they run, the height map is
0.13 to 0.22 ms and the horizon 0.19 to 0.20 ms (0.28 to 0.36 with steps of 4%). That is once a
second at most.

It holds 12 MB of the GPU (a 4 MB height map and an 8 MB horizon at 1024²), against the old far map's 8 MB.
The horizon is `rg32float` because a half float's metre steps at a height of 1000 m or more would show,
and so it is read with four loads rather than one filtered tap.
