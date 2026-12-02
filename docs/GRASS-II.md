# Turf: a dense carpet of grass

Grass used to be twelve thin blades a square metre, in patches with bare painted ground between. It is
now a closed carpet: three hundred curved blades a square metre near the eye, dark in their depths and
bright at their tips, on every lawn, park, meadow and forest floor. `client/src/render/turf.ts`.

It is all for show, as the old grass was: the server knows nothing of it, and it hides no one.

## Blades made by the vertex shader

No blade is built on the CPU. Walking through miles of meadow builds nothing.

- **One geometry of blades in a 2 m cell** (`cellGeometry`) is drawn at every cell round the camera:
  an `InstancedMesh`, each cell an instance at its ground's height. A vertex carries no shape, only its
  root's place in the cell, which side of the blade it is on, how far up it, the blade's rank and a
  draw of its own. The roots follow a low-discrepancy sequence, so any first share of them is spread
  evenly.
- **The vertex shader builds the blade** (`TURF_VERTEX_WGSL`) from where its root falls in the world.
  A hash of that place gives its facing, height, width, droop and tone, so no two cells look alike.
- **The field** (`TurfField`) tells it about the ground there: two 160×160 textures, a sample every
  half metre, 80 m across, that follow the camera.
  - `heights`: the ground's height over three bytes (a quarter of a millimetre over 4 km), and how tall
    the grass grows (0 for none) in the fourth. The shader reads four samples and blends them by hand,
    which also gives it the ground's slope.
  - `colours`: the blades' colour, the cover's shade from the old grass's palette. A blade takes the
    sample its own draw picks of the two nearest, so where two covers meet their blades mingle.
  - It is addressed by wrapping, so moving on rewrites only the strip that came into it, some 600
    samples for every 2 m walked. A tile arriving or a crater dug refills that much of it
    (`Grass.onChange`), at most 2600 samples a frame. Ground not yet filled grows nothing.
- **What grows where** is the grass's mask (`crates/worldmesh/src/ground/grass.rs`, read through `Grass.growsAt`): not on
  roads, paths, rock, craters or under a boulder. The height is by the cover (`turfHeight`): a mown
  lawn 9 cm, a park 16 cm, a meadow 20 to 46 cm by its patches, a forest's floor 12 to 26 cm by how
  much light the stand lets down. A marsh's sedge, reeds and cottongrass are still the old blades
  (`SEDGE` in `grass.ts`), and so is wheat.

## The mask: half a metre, packed

The mask is drawn in the tile worker from the same outlines that paint the ground (covers, roads by
their widths, buildings and the gravel round them, flower beds, streams), on a grid of `GRASS_CELL`
(0.5 m). So the turf ends within a quarter of a metre of a path's or a wall's painted edge. A blade
keeps 0.4 of a cell (20 cm) from bare ground. The physics' surface grid (`SURFACE_CELL`, 2 m), which
says what a boot or a tyre is on, is unchanged; the mask used to be drawn on it, which stepped the
grass's edges and kept it 0.8 m off every path.

A tile's mask is 512 × 512 cells, a quarter of a megabyte, but it is kept as runs of one shade a row
(`PackedGrassMask`), packed in the worker, and read by a binary search in the row. Over `umea`'s 285
tiles (`BENCH=1 npx vitest run tiles.bench`, `BENCH_WORLD=../worlds/umea`):

| | median | p95 | max |
|---|---|---|---|
| mask, ms a tile (worker) | 7.1 | 13.7 | 81 |
| packing, ms a tile (worker) | 0.5 | 0.6 | 1.1 |
| packed, bytes a tile | 14 900 | 32 900 | 40 500 |

The packed fine mask is about the size the coarse one was unpacked (16 KB), so nothing is kept only
for the tiles near the player. A tile takes 80 ms in the worker in all (median), so the mask adds a
tenth to it.

## Thinning with distance, without a pop

Every blade has a rank. Within `full` metres of the camera (6) all show; past it only those ranked
under (full / distance)², the ones near the cut shrinking away while the ones left grow up to three
times wider. From 72% of `far` (34 m) to `far` the last of them shrink to nothing.

A cell further off is drawn with a geometry holding only the first of the blades, with fewer segments
(`InstancedMesh.levels`): all of them with three segments and a tip, then a third with two, then a
tenth as single triangles. A level takes over where the thinning has left no more than it holds
(`levelFrom`, with a margin for the cell being judged by its middle), so the change cannot show.

Under the blades and past them the ground is drawn as a mat of small blades too: the sward, below.

## The sward: blades painted on the ground

Where the turf's blades are thin, gone with distance, or kept off (beside a path, on stony ground),
grassy ground is a fine pattern of strokes in the terrain's shader (`engine/src/materials/sward.wgsl.ts`).
It is told by the cover's colour (green over red and blue), so farmland, sand, paving and rock are
left alone.

- Four layers of strokes, 6 to 18 cm long in cells of 7 to 22 cm, each layer's grid turned to the
  others' so no rows show. A stroke a cell, at its own angle, dark at its root (`SWARD_ROOT`), bright
  and yellower at its tip (`SWARD_TIP`, `SWARD_YOUNG`), over darker gaps (`SWARD_GAP`).
- In world space, so nothing on it moves.
- A stroke's edge is as soft as the pixel is wide across it, so it is crisp without shimmering. A layer
  fades out as its cells shrink to a few pixels, to the colour the layer averages to, so no band shows
  where it goes. Past where a pixel spans 12 cm none is drawn.

An earlier try drew clumps and tufts a metre and 15 cm across, which swayed and travelled with the
gusts. Beside the blades it was far too coarse, and its movement drew the eye; it was taken out.

## Shading

Smooth, with no toon bands of its own (`TURF_WGSL`):

- lit as the ground it stands on (by the ground's normal, in its shadows and the clouds'), so the
  carpet shades as one surface and meets the painted ground beyond it;
- 0.38 of its colour at the root to 1.5 at the tip, yellower toward the tip: the shade the grass casts
  into itself, which is what makes it look deep;
- a warm glow through the blade when looking into the sun;
- a soft sheen across the blade, as a shallow trough;
- paler where a gust lays it over;
- charred where the ground under it is (`craterGrass`).

The blades take no ink line. A line round each would blacken the carpet, so the material is `inkless`
(`ShaderMaterialParams.inkless`): it writes 0 to the picture's alpha, and the ink pass skips an edge
whose nearer side did (`inkTaken` in `output.wgsl.ts`). A soldier standing in the grass keeps their
outline, since the line is the nearer thing's.

## Wind, movers and blasts

The same code as the old blades (`GRASS_LEAN_WGSL`, `writeBends`): gusts travelling downwind over a
quick sway, parting round whoever walks or drives through, laid flat by a blast's shock and springing
back, and flattened round a crater's rim.

## Cost

Measured with `gpu-bench.mjs` on `umea` at quality high, the turf hidden and shown in turn:

| | forest | vista | water | night | lawn |
|---|---|---|---|---|---|
| frame | 3.36 ms | 2.50 ms | 3.26 ms | 3.43 ms | 3.28 ms |
| of which turf | 0.26 ms | 0.35 ms | 0.28 ms | 0.26 ms | 0.38 ms |

`lawn` is a lawn that fills the view (`--at 'lawn=-540,-2000,-1.57,-0.25,1.7'`). The blades are opaque
and discard nothing, which is the cheap kind of triangle on this GPU.

The sward costs about 0.1 ms where grassy ground fills the view, timed on, off and on again:

| | vista | forest | lawn |
|---|---|---|---|
| on | 2.62 ms | 3.33 ms | 3.08 ms |
| off | 2.52 ms | 3.34 ms | 2.96 ms |
| on | 2.58 ms | 3.36 ms | 3.05 ms |

`lawn` there is the edge of the school's lawn (`--at 'lawn=-532,-1996,-1.57,-0.25,1.7'`), half of it
bare of blades. The main thread's frame and the
memory have not been measured yet (`frame-bench.mjs`, `mem-bench.mjs`).

`TURF_LITE` (medium and low quality) has 130 blades a square metre, all within 5 m and none past 22 m.

## Limits

- The blades do not take the baked darkening at a wall's foot (RENDERING.md), only the ground does.
- From high up the carpet's edge, 34 m out, can be told from the painted ground beyond it.
