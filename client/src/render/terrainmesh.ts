import type { TileGround } from '@/sim/terrain'
import {
  CROP_NONE,
  COVER_ASPHALT,
  COVER_FARM,
  COVER_GARDEN,
  COVER_INDUSTRIAL,
  COVER_MARSH,
  COVER_MARSH_DEEP,
  COVER_MARSH_FAINT,
  COVER_GOLF_BUNKER,
  COVER_GOLF_FAIRWAY,
  COVER_GOLF_GREEN,
  COVER_GOLF_TEE,
  COVER_PARK,
  COVER_ROCK,
  COVER_SAND,
  COVER_THICKET_FIGHT,
  COVER_THICKET_SLOW,
  COVER_THICKET_WALK,
  COVER_URBAN,
  COVER_WATER,
  COVER_WOOD,
  DECK_ASPHALT,
  type TileData,
} from '@/world'
import { FLOOR_HEATH, FLOOR_LEAF, FLOOR_MOSS, FOREST_CELL, STAND_FLOORS, WOOD_STRIDE, forestOf, standOf } from './forest'
import { applyMoves, frayMoves } from './groundrasters'
import { winter } from './season'
import type { Sphere } from '@ragnarok/engine'
import { relief_pixels, terrain_mesh } from '@/sim/wasm/sim'
import type { Terrain } from '@/sim/terrain'

/*
 * A tile's terrain as plain arrays, as part of preparing a tile (`tileprep.ts`): in the tile worker
 * (`tile.worker.ts`) or, without one, on the main thread. Nothing here touches the engine or the DOM, so it runs in a worker.
 */

/**
 * The colours of the ground, sRGB: what the ground is under the blades, seen from standing height, and
 * not the colour a map gives it. Open ground nothing covers is meadow. The painted layers
 * (`COVER_LAYERS`) vary each about these.
 */
export const GRASS_COLOR = 0x799f55

export const COVER_COLORS: Record<number, number> = {
  [COVER_WATER]: 0x5cc0f0,
  // A forest's floor: needles, moss and bilberry, in the shade.
  [COVER_WOOD]: 0x56733c,
  [COVER_PARK]: 0x85a95c,
  [COVER_FARM]: 0xc9c98a,
  [COVER_SAND]: 0xd8cfae,
  // Paving round shops and schools.
  [COVER_URBAN]: 0xb9b5ab,
  // A car park: the roads' own asphalt, so its aisles do not stand out from it.
  [COVER_ASPHALT]: DECK_ASPHALT,
  // A garden's lawn: mown, a little yellower than a meadow.
  [COVER_GARDEN]: 0x80a856,
  // Gravel and packed earth.
  [COVER_INDUSTRIAL]: 0xa39d92,
  [COVER_THICKET_SLOW]: 0x4f7040,
  [COVER_THICKET_WALK]: 0x466639,
  [COVER_THICKET_FIGHT]: 0x3b5a32,
  [COVER_MARSH]: 0x6f8f6a,
  [COVER_MARSH_DEEP]: 0x5f7f5e,
  [COVER_MARSH_FAINT]: 0x83a36c,
  // Grey granite and gneiss, the sea's and the ice's smooth slabs.
  [COVER_ROCK]: 0xb6b5b2,
  // Mown short, so a shade richer than the park round them, the green the richest.
  [COVER_GOLF_FAIRWAY]: 0x86d063,
  [COVER_GOLF_TEE]: 0x7ccb5c,
  [COVER_GOLF_GREEN]: 0x62c457,
  [COVER_GOLF_BUNKER]: 0xf2e2b2,
}

/** The gravel round a house in a garden (`APRON_WIDTH`), sRGB. */
export const GRAVEL_COLOR = 0xaaa192

/** A garden's flower bed (`gardenplan.ts`): dug soil, and its edge. */
const BED_COLOR = 0x4d3b2b
const BED_EDGE = 0x3a2c20

/** How far out from a house's walls its gravel reaches in a garden, metres. */
export const APRON_WIDTH = 2

/**
 * One layer of the variation painted over a cover's flat colour: a noise that repeats every `period`
 * metres, with features `period / cells` metres across. Without a `tint` it lightens and darkens the
 * ground by up to `strength` (0 to 1); with one it lays patches of that colour (sRGB) over `share`
 * of the ground, `strength` opaque.
 */
interface CoverLayer {
  period: number
  cells: number
  strength: number
  tint?: number
  share?: number
}

/** Meadow, and the open ground nothing covers: drifts of richer and drier grass. */
const MEADOW_LAYERS: readonly CoverLayer[] = [
  { period: 256, cells: 12, strength: 0.3 },
  { period: 64, cells: 20, strength: 0.16 },
  { period: 128, cells: 14, strength: 0.3, tint: 0x9aa85a, share: 0.3 },
]

/** What is painted over each cover's colour, in order. A cover not here is left flat. */
const COVER_LAYERS: Record<number, readonly CoverLayer[]> = {
  [COVER_PARK]: MEADOW_LAYERS,
  // Moss in its greens, and the brown of needles and bare earth under the densest trees.
  [COVER_WOOD]: [
    { period: 128, cells: 18, strength: 0.3 },
    { period: 96, cells: 22, strength: 0.4, tint: 0x6b6a3e, share: 0.3 },
    { period: 64, cells: 26, strength: 0.35, tint: 0x5f8a3c, share: 0.25 },
  ],
  [COVER_THICKET_SLOW]: [{ period: 128, cells: 18, strength: 0.28 }],
  [COVER_THICKET_WALK]: [{ period: 128, cells: 18, strength: 0.28 }],
  [COVER_THICKET_FIGHT]: [{ period: 128, cells: 18, strength: 0.28 }],
  // A lawn: mown even, with dry and worn patches.
  [COVER_GARDEN]: [
    { period: 128, cells: 14, strength: 0.14 },
    { period: 64, cells: 22, strength: 0.3, tint: 0xa9b060, share: 0.22 },
  ],
  // Slabs a few metres across in paler and darker stone, pale grey-green and dark lichen on them, and
  // now and then the pink of a granite.
  [COVER_ROCK]: [
    { period: 96, cells: 28, strength: 0.16 },
    { period: 128, cells: 12, strength: 0.28, tint: 0xbfa9a0, share: 0.2 },
    { period: 64, cells: 36, strength: 0.5, tint: 0xcbcfc2, share: 0.2 },
    { period: 64, cells: 44, strength: 0.45, tint: 0x77777a, share: 0.12 },
  ],
  [COVER_SAND]: [{ period: 128, cells: 16, strength: 0.14 }],
  [COVER_FARM]: [{ period: 256, cells: 10, strength: 0.14 }],
  [COVER_URBAN]: [{ period: 64, cells: 24, strength: 0.1 }],
  [COVER_ASPHALT]: [{ period: 64, cells: 24, strength: 0.06 }],
  [COVER_INDUSTRIAL]: [
    { period: 64, cells: 24, strength: 0.18 },
    { period: 128, cells: 14, strength: 0.3, tint: 0x8a8272, share: 0.25 },
  ],
  [COVER_MARSH]: [{ period: 128, cells: 20, strength: 0.2 }],
  [COVER_MARSH_DEEP]: [{ period: 128, cells: 20, strength: 0.2 }],
  [COVER_MARSH_FAINT]: [{ period: 128, cells: 20, strength: 0.2 }],
}

/**
 * A wood's floor under each stand (`forest.ts`), sRGB, and what is painted over it. A wood with too
 * few trees near to say (`FLOOR_MIXED`) keeps `COVER_WOOD`'s.
 */
export const FLOOR_COLORS: Record<number, number> = {
  // Pine heath: dry and open, the olive of lingonberry and heather.
  [FLOOR_HEATH]: 0x6d7648,
  // Under spruce: moss, deep green in the shade.
  [FLOOR_MOSS]: 0x4a6c35,
  // Under birch: grass and herbs, the freshest green in the wood.
  [FLOOR_LEAF]: 0x6b9549,
}

const FLOOR_LAYERS: Record<number, readonly CoverLayer[]> = {
  // Cushions of pale reindeer lichen a metre or two across, mats of dark lingonberry, and needles.
  [FLOOR_HEATH]: [
    { period: 128, cells: 18, strength: 0.28 },
    { period: 64, cells: 14, strength: 0.4, tint: 0x4f6a3a, share: 0.3 },
    { period: 64, cells: 22, strength: 0.4, tint: 0x8a6c44, share: 0.2 },
    { period: 64, cells: 40, strength: 0.6, tint: 0xb4bca2, share: 0.2 },
  ],
  // Feather moss in brighter drifts, damp hollows gone dark, and bare needles in the deepest shade.
  [FLOOR_MOSS]: [
    { period: 128, cells: 18, strength: 0.3 },
    { period: 128, cells: 14, strength: 0.5, tint: 0x34492a, share: 0.22 },
    { period: 64, cells: 30, strength: 0.45, tint: 0x6f9a3e, share: 0.28 },
    { period: 64, cells: 26, strength: 0.4, tint: 0x5c5034, share: 0.14 },
  ],
  // Lusher and drier grass, and last year's leaves.
  [FLOOR_LEAF]: [
    { period: 128, cells: 16, strength: 0.3 },
    { period: 64, cells: 20, strength: 0.4, tint: 0x58a03e, share: 0.25 },
    { period: 64, cells: 28, strength: 0.4, tint: 0x97824a, share: 0.2 },
  ],
}

/**
 * What a tree drops round its foot, by its stand (the order of `STAND_FLOORS`): its colour (sRGB),
 * how opaque at the trunk, and how far out it lies as a share of the crown's radius. A spruce's
 * needles lie thick in its own deep shade, a pine's thin and rust-brown, a birch's leaves pale.
 */
const LITTER: readonly { color: number; strength: number; reach: number }[] = [
  { color: 0x8c6c44, strength: 0.45, reach: 0.75 },
  { color: 0x6e5236, strength: 0.7, reach: 1.05 },
  { color: 0x94864f, strength: 0.3, reach: 0.85 },
]
/** No tree's litter lies nearer in than this, metres: a young tree drops some too. */
const LITTER_MIN = 0.9
/** Texels across a litter's picture, which is drawn at each tree's size. */
const LITTER_PIXELS = 64

/** A canvas `pixels` square with its context, or null where there is none to make (tests). */
function scratchCanvas(pixels: number): Painter | null {
  const canvas = typeof OffscreenCanvas !== 'undefined' ? new OffscreenCanvas(pixels, pixels) : typeof document !== 'undefined' ? Object.assign(document.createElement('canvas'), { width: pixels, height: pixels }) : null
  return (canvas?.getContext('2d') as Painter | null | undefined) ?? null
}

/** Each stand's litter as a soft disc, made once. */
let litters: (CanvasImageSource | null)[] | undefined

function litterDiscs(): (CanvasImageSource | null)[] {
  litters ??= LITTER.map(({ color }) => {
    const ctx = scratchCanvas(LITTER_PIXELS)
    if (!ctx) return null
    const half = LITTER_PIXELS / 2
    const rgb = `${color >> 16}, ${(color >> 8) & 255}, ${color & 255}`
    const fade = ctx.createRadialGradient(half, half, 0, half, half, half)
    fade.addColorStop(0, `rgba(${rgb}, 1)`)
    fade.addColorStop(0.45, `rgba(${rgb}, 0.8)`)
    fade.addColorStop(1, `rgba(${rgb}, 0)`)
    ctx.fillStyle = fade
    ctx.fillRect(0, 0, LITTER_PIXELS, LITTER_PIXELS)
    return ctx.canvas
  })
  return litters
}

/**
 * The floors of a tile's stands, to lay over its woods: each stand's ground (`FLOOR_COLORS` and its
 * layers) as opaque as the stand's share of the trees there, fading between the cells of the forest's
 * grid, and over it each tree's litter. Clear where no stand is. Null where there is no canvas.
 */
function paintFloors(woods: Float32Array, x0: number, z0: number, size: number, pixels: number): CanvasImageSource | null {
  const forest = forestOf(woods, x0, z0, size)
  const out = scratchCanvas(pixels), stand = scratchCanvas(pixels), mask = scratchCanvas(forest.n)
  if (!out || !stand || !mask) return null
  const scale = pixels / size
  const { n, shares } = forest
  const whole = (ctx: Painter) => () => {
    ctx.beginPath()
    ctx.rect(0, 0, pixels, pixels)
  }
  STAND_FLOORS.forEach((floor, k) => {
    const image = mask.createImageData(n, n)
    let any = false
    for (let i = 0; i < n * n; i++) {
      const share = Math.round(shares[i * 3 + k]! * 255)
      any ||= share > 0
      image.data.set([255, 255, 255, share], i * 4)
    }
    if (!any) return
    mask.putImageData(image, 0, 0)
    stand.globalCompositeOperation = 'source-over'
    stand.fillStyle = css(FLOOR_COLORS[floor]!)
    stand.fillRect(0, 0, pixels, pixels)
    paintLayers(stand, FLOOR_LAYERS[floor]!, 64 + floor, x0, z0, scale, whole(stand))
    // Kept only where the stand is: a grid cell's share, smoothed out to its neighbours'.
    stand.globalCompositeOperation = 'destination-in'
    stand.imageSmoothingEnabled = true
    stand.drawImage(mask.canvas, 0, 0, n, n, 0, 0, n * FOREST_CELL * scale, n * FOREST_CELL * scale)
    out.drawImage(stand.canvas, 0, 0)
  })
  const discs = litterDiscs()
  for (let i = 0; i < woods.length; i += WOOD_STRIDE) {
    const k = standOf(woods[i + 3]!)
    const disc = k === undefined ? null : discs[k]
    if (k === undefined || !disc) continue
    const radius = Math.max(LITTER_MIN, woods[i + 2]! * LITTER[k]!.reach) * scale
    out.globalAlpha = LITTER[k]!.strength
    out.drawImage(disc, (woods[i]! - x0) * scale - radius, (woods[i + 1]! - z0) * scale - radius, radius * 2, radius * 2)
  }
  out.globalAlpha = 1
  return out.canvas
}

/** Texels along a layer's noise tile. */
const LAYER_PIXELS = 256

/** A hash of a lattice point to [0, 1), the same in every worker so tiles painted apart agree. */
function layerHash(i: number, j: number, salt: number): number {
  let h = (Math.imul(i, 0x9e3779b1) ^ Math.imul(j, 0x85ebca77) ^ Math.imul(salt, 0xc2b2ae3d)) >>> 0
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d)
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39)
  return ((h ^ (h >>> 15)) >>> 8) / 16777216
}

/**
 * A noise, 0 to 1, at each texel of a square tile that repeats at its edges: `cells` lattice cells
 * across, and a second octave of twice as many at half the weight.
 */
export function layerNoise(cells: number, salt: number, pixels = LAYER_PIXELS): Float32Array {
  const out = new Float32Array(pixels * pixels)
  const octave = (n: number, x: number, z: number, seed: number) => {
    const i = Math.floor(x), j = Math.floor(z)
    const u = x - i, v = z - j
    const su = u * u * (3 - 2 * u), sv = v * v * (3 - 2 * v)
    const at = (di: number, dj: number) => layerHash((i + di) % n, (j + dj) % n, seed)
    const top = at(0, 0) + (at(1, 0) - at(0, 0)) * su
    return top + (at(0, 1) + (at(1, 1) - at(0, 1)) * su - top) * sv
  }
  for (let row = 0; row < pixels; row++) {
    for (let column = 0; column < pixels; column++) {
      const x = (column / pixels) * cells, z = (row / pixels) * cells
      out[row * pixels + column] = (octave(cells, x, z, salt) * 2 + octave(cells * 2, x * 2, z * 2, salt + 101)) / 3
    }
  }
  return out
}

type Painter = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D

/** Each layer's noise tile as a canvas, made once and kept: they are the same for every tile. */
const layerTiles = new Map<CoverLayer, CanvasImageSource | null>()

/**
 * A layer's tile to fill with: grey about the middle for a layer that lightens and darkens (laid with
 * `overlay`, which leaves the ground as it is under mid-grey), or its tint, opaque over its share of
 * the ground and clear over the rest. Null where there is no canvas to make it on.
 */
function layerTile(layer: CoverLayer, salt: number): CanvasImageSource | null {
  const made = layerTiles.get(layer)
  if (made !== undefined) return made
  const canvas = typeof OffscreenCanvas !== 'undefined' ? new OffscreenCanvas(LAYER_PIXELS, LAYER_PIXELS) : typeof document !== 'undefined' ? Object.assign(document.createElement('canvas'), { width: LAYER_PIXELS, height: LAYER_PIXELS }) : null
  const ctx = canvas?.getContext('2d') as Painter | null | undefined
  if (!canvas || !ctx) {
    layerTiles.set(layer, null)
    return null
  }
  const noise = layerNoise(layer.cells, salt)
  const image = ctx.createImageData(LAYER_PIXELS, LAYER_PIXELS)
  // The noise of two octaves keeps to the middle: this much of it is under each level, near enough.
  const level = 0.5 + (0.5 - (layer.share ?? 0)) * 0.5
  for (let k = 0; k < noise.length; k++) {
    const value = noise[k]!
    if (layer.tint === undefined) {
      const grey = Math.round(Math.min(1, Math.max(0, 0.5 + (value - 0.5) * 2.2)) * 255)
      image.data.set([grey, grey, grey, 255], k * 4)
    } else {
      const cover = Math.min(1, Math.max(0, (value - level) / 0.08))
      image.data.set([layer.tint >> 16, (layer.tint >> 8) & 255, layer.tint & 255, Math.round(cover * 255)], k * 4)
    }
  }
  ctx.putImageData(image, 0, 0)
  layerTiles.set(layer, canvas)
  return canvas
}

/**
 * Paints a cover's layers over what the current path of `ctx` holds (`outline` lays it), each
 * anchored to the world, so a patch carries on across the edge of a tile into the next one's painting.
 */
function paintLayers(ctx: Painter, layers: readonly CoverLayer[], kind: number, x0: number, z0: number, scale: number, outline: () => void) {
  layers.forEach((layer, index) => {
    const tile = layerTile(layer, kind * 16 + index)
    const pattern = tile && ctx.createPattern(tile, 'repeat')
    if (!pattern) return
    const zoom = (layer.period * scale) / LAYER_PIXELS
    const wrap = (at: number) => -(((at % layer.period) + layer.period) % layer.period) * scale
    pattern.setTransform({ a: zoom, b: 0, c: 0, d: zoom, e: wrap(x0), f: wrap(z0) })
    ctx.save()
    ctx.globalCompositeOperation = layer.tint === undefined ? 'overlay' : 'source-over'
    ctx.globalAlpha = layer.strength
    ctx.fillStyle = pattern
    outline()
    ctx.fill('evenodd')
    ctx.restore()
  })
}

/**
 * The ground under standing crops (`TileData.crops`): straw, a shade under the ears' own colour, so
 * that what shows between the stalks from above is more field and not pale earth, and the lid that
 * stands for the field far off (`croplid.ts`) meets it without a line.
 */
export const CROP_GROUND_COLOR = 0xe2c86c

/** Texels per metre of terrain. */
const TEXELS_PER_METRE = 4

/**
 * The vertical error the drawn terrain may have against the heights, metres, by level of detail
 * (0 nearest). Physics keeps every sample; the mesh drops those it can do without (`terrainBuffers`).
 * Mirrors `TERRAIN_LOD_ERRORS` in `crates/worldmesh/src/terrain.rs`.
 */
export const TERRAIN_LOD_ERRORS = [0.04, 0.15, 0.5, 1.0] as const

/** Distances from the viewer to a tile's nearest edge past which it drops to the next level, metres. */
export const TERRAIN_LOD_RANGES = [150, 300, 380] as const
/** A tile changes level only once this far past the range, so one at the border does not flicker between two. */
const LOD_HYSTERESIS = 20

/**
 * Distance from the viewer to a tile's nearest edge past which its buildings are drawn as shells, metres:
 * each one's own walls and roof with no windows cut, frames, eaves or rooms (`shell_mesh` in
 * `crates/worldmesh/src/buildings`). Well inside the fog, where a window's reveal is a pixel or two.
 */
export const SHELL_RANGE = 200

/** Whether a tile `distance` metres away draws its buildings as shells, `current` being whether it does now. */
export function shelled(distance: number, current?: boolean): boolean {
  const far = distance > SHELL_RANGE
  if (current === undefined || far === current) return far
  return Math.abs(distance - SHELL_RANGE) > LOD_HYSTERESIS ? far : current
}

/** The level of detail (into `TERRAIN_LOD_ERRORS`) for a tile `distance` metres away, at `current` now. */
export function terrainLevel(distance: number, current?: number): number {
  let level = 0
  while (level < TERRAIN_LOD_RANGES.length && distance > TERRAIN_LOD_RANGES[level]!) level++
  if (current === undefined || level === current) return level
  const range = TERRAIN_LOD_RANGES[Math.min(level, current)]!
  return Math.abs(distance - range) > LOD_HYSTERESIS ? level : current
}

export interface TerrainBuffers {
  positions: Float32Array
  normals: Float32Array
  uvs: Float32Array
  indices: Uint32Array
  /** Its vertices in the renderer's layout and its bounds, once the tile worker has packed it (`pack`). */
  packed?: ArrayBuffer
  bounds?: Sphere
}

/** RGBA8 pixels, rows top to bottom (the engine's `PixelData`). */
export interface Pixels {
  data: Uint8Array
  width: number
  height: number
}

/**
 * Whether the terrain splits the cell at `column`, `row` of its sample grid along the diagonal from
 * its first corner to its last (`(column, row)` to `(column + 1, row + 1)`) rather than across, where
 * it is meshed in full: RTIN's smallest triangles alternate, so the diagonals meet in the middle of
 * every two cells by two. Anything drawn on the ground's cells that must meet the terrain along the
 * same lines (the water's shoreline) splits them so too.
 */
export function splitsAlongMainDiagonal(column: number, row: number): boolean {
  return ((column + row) & 1) === 0
}

/**
 * One tile's terrain as indexed triangles, in world coordinates, with UVs running 0..1 over the tile
 * for its cover texture and relief map (`reliefPixels`), which carry its colour and its shading.
 *
 * Made in Rust (`crates/worldmesh/src/terrain.rs`, through the WebAssembly module, QUEST.md), which
 * the Quest client meshes its tiles with too: the grid simplified (RTIN, as Mapbox's Martini) to within
 * `maxError` metres of every sample, cut back to the tile when its side is not `2^k + 1` samples, with
 * a skirt under each edge, since a neighbour simplified otherwise does not meet it exactly. The module
 * must be initialised first: the tile worker awaits it, and on the main thread `SimMotor.create` has.
 */
export function terrainBuffers(ground: TileGround, maxError = 0): TerrainBuffers {
  const mesh = terrain_mesh(ground.heights, ground.side, ground.x0, ground.z0, ground.cell, maxError)
  try {
    return { positions: mesh.takePositions(), normals: mesh.takeNormals(), uvs: mesh.takeUvs(), indices: mesh.takeIndices() }
  } finally {
    mesh.free()
  }
}

/** Side of the square cover texture for a tile `size` metres across, pixels. */
export function coverPixels(size: number): number {
  return Math.min(1024, Math.max(128, 2 ** Math.round(Math.log2(size * TEXELS_PER_METRE))))
}

const css = (color: number) => `#${color.toString(16).padStart(6, '0')}`

/** What of a tile its cover is painted from: the cover, the crops on it, the houses a garden has gravel round, the trees of its woods and its flower beds. */
export type CoverSource = Pick<TileData, 'cover'> & Partial<Pick<TileData, 'crops'>> & {
  buildings?: readonly { footprint: readonly (readonly [number, number])[]; holes?: readonly (readonly (readonly [number, number])[])[] }[]
  /** The tile's trees (`woodsOf`), for the floors of its woods. */
  woods?: Float32Array
  /** Its gardens' flower beds (`GardenPlan.beds`), dug soil. */
  beds?: Float32Array
}

/**
 * Paints a tile's ground cover, seen from above, into `ctx`, `pixels` square. Canvas `(0, 0)` is
 * the tile's `(x0, z0)` corner, which is UV `(0, 0)` with `flipY` off.
 */
export function paintCover(
  ctx: Painter,
  tile: CoverSource,
  x0: number,
  z0: number,
  size: number,
  pixels: number,
) {
  const scale = pixels / size
  const at = ([x, z]: readonly [number, number]) => [(x - x0) * scale, (z - z0) * scale] as const

  ctx.fillStyle = css(GRASS_COLOR)
  ctx.fillRect(0, 0, pixels, pixels)
  paintLayers(ctx, MEADOW_LAYERS, -1, x0, z0, scale, () => {
    ctx.beginPath()
    ctx.rect(0, 0, pixels, pixels)
  })

  // Where crops stand, and a cell further every way: a field's ground is straw to the edge it was
  // drawn with, not to the steps its cells make, so the farmland is painted again in straw inside this.
  const crops = winter ? undefined : tile.crops
  let sown: Path2D | null = null
  if (crops && typeof Path2D !== 'undefined') {
    sown = new Path2D()
    const n = Math.round(Math.sqrt(crops.length))
    const cell = pixels / n
    for (let row = 0; row < n; row++) {
      for (let column = 0; column < n; column++) {
        if (crops[row * n + column] === CROP_NONE) continue
        const from = column
        while (column + 1 < n && crops[row * n + column + 1] !== CROP_NONE) column++
        sown.rect((from - 1) * cell, (row - 1) * cell, (column + 3 - from) * cell, 3 * cell)
      }
    }
  }

  // The floors of the woods' stands, painted once and laid into each wood.
  const floors = tile.woods && tile.woods.length > 0 && tile.cover.some(({ kind }) => kind === COVER_WOOD) ? paintFloors(tile.woods, x0, z0, size, pixels) : null

  for (const { kind, rings } of tile.cover) {
    const outline = () => {
      ctx.beginPath()
      for (const ring of rings) {
        ring.forEach((p, i) => (i === 0 ? ctx.moveTo(...at(p)) : ctx.lineTo(...at(p))))
        ctx.closePath()
      }
    }
    ctx.fillStyle = css(COVER_COLORS[kind] ?? GRASS_COLOR)
    outline()
    ctx.fill('evenodd')
    const layers = COVER_LAYERS[kind]
    if (layers) paintLayers(ctx, layers, kind, x0, z0, scale, outline)
    if (kind === COVER_WOOD && floors) {
      ctx.save()
      outline()
      ctx.clip('evenodd')
      ctx.drawImage(floors, 0, 0)
      ctx.restore()
    }
    if (kind === COVER_GARDEN && tile.buildings?.length) {
      // Gravel round each house, as far as the garden goes: a line along its walls, half of it under the house.
      ctx.save()
      outline()
      ctx.clip('evenodd')
      ctx.strokeStyle = css(GRAVEL_COLOR)
      ctx.lineWidth = APRON_WIDTH * 2 * scale
      ctx.lineJoin = 'round'
      ctx.beginPath()
      for (const { footprint, holes } of tile.buildings) {
        for (const ring of [footprint, ...(holes ?? [])]) {
          ring.forEach((p, i) => (i === 0 ? ctx.moveTo(...at(p)) : ctx.lineTo(...at(p))))
          ctx.closePath()
        }
      }
      ctx.stroke()
      ctx.restore()
    }
    if (kind !== COVER_FARM || !sown) continue
    // Straw under the crops (not in winter: the stubble stands in snow). The covers painted after
    // this one, the woods and water over the field, still go over it.
    ctx.save()
    ctx.clip(sown)
    ctx.fillStyle = css(CROP_GROUND_COLOR)
    outline()
    ctx.fill('evenodd')
    ctx.restore()
  }

  // The line where natural ground meets natural ground is frayed (`fray.ts`): each texel near it may
  // take the colour of one a little way off.
  const moves = frayMoves(tile, x0, z0, size, pixels)
  if (moves.length > 0 && 'getImageData' in ctx) {
    const image = ctx.getImageData(0, 0, pixels, pixels)
    applyMoves(image.data, 4, moves)
    ctx.putImageData(image, 0, 0)
  }

  // Flower beds, dug dark soil edged a shade darker, over whatever the garden was. Not under a winter's snow.
  const beds = winter ? undefined : tile.beds
  if (beds && beds.length > 0) {
    ctx.fillStyle = css(BED_COLOR)
    ctx.strokeStyle = css(BED_EDGE)
    ctx.lineWidth = Math.max(1, 0.08 * scale)
    for (let i = 0; i + 8 <= beds.length; i += 8) {
      ctx.beginPath()
      for (let k = 0; k < 4; k++) (k === 0 ? ctx.moveTo : ctx.lineTo).call(ctx, ...at([beds[i + k * 2]!, beds[i + k * 2 + 1]!]))
      ctx.closePath()
      ctx.fill()
      ctx.stroke()
    }
  }

  paintOcclusion(ctx, tile, x0, z0, scale, pixels)
}

/** How far from a wall the ground is darkened by the house shutting out the sky, metres. */
export const FOOT_SHADE_REACH = 2.8
/** How much darker the ground is right at a wall's foot, 0..1 (one house; two close together darken it more). */
export const FOOT_SHADE = 0.45
/** How many bands the darkening at a wall's foot is painted in: about one a texel. */
const FOOT_SHADE_STEPS = 9
/** How much darker the ground is under the middle of a lone tree's crown, 0..1. */
export const TREE_SHADE = 0.2
/** How far out from the trunk a lone tree's crown darkens the ground, in crown radii. */
const TREE_SHADE_REACH = 1.35

/** A soft black disc, darkest in the middle, made once: the ground under a tree. */
let treeShadeDisc: CanvasImageSource | null | undefined

function treeShade(): CanvasImageSource | null {
  if (treeShadeDisc !== undefined) return treeShadeDisc
  const ctx = scratchCanvas(LITTER_PIXELS)
  if (!ctx) return (treeShadeDisc = null)
  const half = LITTER_PIXELS / 2
  const fade = ctx.createRadialGradient(half, half, 0, half, half, half)
  fade.addColorStop(0, 'rgba(0, 0, 0, 1)')
  fade.addColorStop(0.5, 'rgba(0, 0, 0, 0.75)')
  fade.addColorStop(1, 'rgba(0, 0, 0, 0)')
  ctx.fillStyle = fade
  ctx.fillRect(0, 0, LITTER_PIXELS, LITTER_PIXELS)
  return (treeShadeDisc = ctx.canvas)
}

/**
 * The ground darkened where what stands on it shuts out the sky: along the foot of every house's
 * walls, fading out over `FOOT_SHADE_REACH`, and under each tree outside the woods (a wood's floor has
 * its own shade). Painted in thin black bands, each house's on its own, so where two houses stand
 * close their darkening adds up, as a narrow gap between them sees little sky. It is in the cover's
 * colour, so it costs the frame nothing; the sun still lights it, as the lighting has no ambient term of
 * its own to take it from.
 */
export function paintOcclusion(ctx: Painter, tile: CoverSource, x0: number, z0: number, scale: number, pixels: number) {
  const at = ([x, z]: readonly [number, number]) => [(x - x0) * scale, (z - z0) * scale] as const
  ctx.save()
  ctx.fillStyle = 'black'
  ctx.strokeStyle = 'black'
  ctx.lineJoin = 'round'

  const woods = tile.woods
  const disc = woods && woods.length > 0 ? treeShade() : null
  if (woods && disc) {
    // Outside the woods only: the frame round the tile with each wood cut out of it.
    ctx.save()
    ctx.beginPath()
    ctx.rect(0, 0, pixels, pixels)
    for (const { kind, rings } of tile.cover) {
      if (kind !== COVER_WOOD) continue
      for (const ring of rings) {
        ring.forEach((p, i) => (i === 0 ? ctx.moveTo(...at(p)) : ctx.lineTo(...at(p))))
        ctx.closePath()
      }
    }
    ctx.clip('evenodd')
    ctx.globalAlpha = TREE_SHADE
    for (let i = 0; i < woods.length; i += WOOD_STRIDE) {
      const radius = woods[i + 2]! * TREE_SHADE_REACH * scale
      if (radius <= 0) continue
      ctx.drawImage(disc, (woods[i]! - x0) * scale - radius, (woods[i + 1]! - z0) * scale - radius, radius * 2, radius * 2)
    }
    ctx.restore()
  }

  // Each band takes this much off what is left, so the bands together take `FOOT_SHADE` at the wall.
  ctx.globalAlpha = 1 - Math.pow(1 - FOOT_SHADE, 1 / FOOT_SHADE_STEPS)
  for (const { footprint, holes } of tile.buildings ?? []) {
    for (let k = 1; k <= FOOT_SHADE_STEPS; k++) {
      // Each band is a line along the walls, half of it under the house; the widest reaches furthest.
      ctx.lineWidth = ((FOOT_SHADE_REACH * k) / FOOT_SHADE_STEPS) * 2 * scale
      ctx.beginPath()
      for (const ring of [footprint, ...(holes ?? [])]) {
        ring.forEach((p, i) => (i === 0 ? ctx.moveTo(...at(p)) : ctx.lineTo(...at(p))))
        ctx.closePath()
      }
      ctx.stroke()
    }
  }
  ctx.restore()
}

/**
 * The grounds `around` holds round `ground`'s tile, up to nine with its own, as the WebAssembly module's
 * meshing takes them: by `(col, row)`, their corners, and their heights one after another. Each keeps its
 * own corner, since a height is rounded from its own tile's origin (`heightIn`).
 */
export function groundsAround(ground: TileGround, around?: Terrain): { keys: Int32Array; origins: Float64Array; heights: Float32Array } {
  const keys: number[] = []
  const origins: number[] = []
  const grounds: TileGround[] = []
  if (around) {
    const col = Math.round((ground.x0 + around.halfExtent) / around.tileSize)
    const row = Math.round((ground.z0 + around.halfExtent) / around.tileSize)
    for (let dr = -1; dr <= 1; dr++) {
      for (let dc = -1; dc <= 1; dc++) {
        const near = around.get(col + dc, row + dr)
        if (!near || near.side !== ground.side) continue
        keys.push(col + dc, row + dr)
        origins.push(near.x0, near.z0)
        grounds.push(near)
      }
    }
  }
  const heights = new Float32Array(grounds.length * ground.side * ground.side)
  grounds.forEach((near, k) => heights.set(near.heights, k * ground.side * ground.side))
  return { keys: Int32Array.from(keys), origins: Float64Array.from(origins), heights }
}

/**
 * The tile's shading: an object-space normal map with the baked tone (`tone_of` in `crates/worldmesh/src/relief.rs`) in alpha,
 * at half scale (the material doubles it: `normalMapTone`). Texel `k` of a row covers `[k, k + 1]` of
 * the `n` texels over the tile, which UV `0..1` spans with `flipY` off; object space is world space, as
 * the mesh is built in world coordinates. There is a texel a cell, or one a slope sample where the
 * tile has a finer `detail` slope map. The normals need only the tile's own heights, but the tone
 * looks 6 m past the edge, into `around` (the neighbours it holds): when a neighbour
 * arrives, pass the tile's map as `previous` and only the texels that near the edge are worked out again.
 *
 * Made in Rust (`crates/worldmesh/src/relief.rs`, through the WebAssembly module, QUEST.md), with the
 * grounds `around` holds round the tile copied in.
 */
export function reliefPixels(ground: TileGround, around?: Terrain, detail?: Int8Array, previous?: Pixels): Pixels {
  const grounds = groundsAround(ground, around)
  const data = relief_pixels(ground.heights, ground.side, ground.x0, ground.z0, ground.cell, detail ?? new Int8Array(), previous?.data ?? new Uint8Array(), around !== undefined, around?.halfExtent ?? 0, around?.tileSize ?? 1, grounds.keys, grounds.origins, grounds.heights)
  const n = Math.round(Math.sqrt(data.length / 4))
  return { data, width: n, height: n }
}
