import { SURFACE_MUD, SURFACE_MUD_DEEP, SURFACE_MUD_FAINT } from '@/sim/surface'
import type { TileGround } from '@/sim/terrain'
import { FLOOR_HEATH, FLOOR_LEAF, FLOOR_MIXED, FLOOR_MOSS } from './forest'
import { groundRasters, WANT_GRASS, WANT_PLAIN_GRASS, type RasterTile } from './groundrasters'

/*
 * Where a tile's grass grows, as a grid: worked out with the rest of the tile (`tileprep.ts`), off
 * the main thread, in Rust (`crates/worldmesh/src/ground/grass.rs`), and read by `Grass` (`grass.ts`).
 * The shades here are those the Rust writes (`floor_shade`, `marsh_shade`, `GARDEN_SHADE` there).
 */

/** The `PALETTE` entry of a garden's lawn, which `grass.ts` grows short. */
export const GARDEN_SHADE = 7

/**
 * The `PALETTE` entries of a forest's floor by the stand over it (`FLOOR_*`): what grows there is not
 * a meadow's grass (`grass.ts`), and `forestfloor.ts` stands its shrubs and ferns by the same cells.
 */
export const FLOOR_SHADES: Record<number, number> = { [FLOOR_MIXED]: 3, [FLOOR_HEATH]: 8, [FLOOR_MOSS]: 9, [FLOOR_LEAF]: 10 }
/** The floor (`FLOOR_*`) of a `PALETTE` entry, or undefined for ground that is no forest's. */
export const SHADE_FLOORS: Record<number, number> = Object.fromEntries(Object.entries(FLOOR_SHADES).map(([floor, shade]) => [shade, Number(floor)]))

/** The `PALETTE` entries of a marsh's sedge, by the surface's grade, which the surface grid already has. */
export const MARSH_SHADES: Record<number, number> = { [SURFACE_MUD_FAINT]: 4, [SURFACE_MUD]: 5, [SURFACE_MUD_DEEP]: 6 }

/**
 * Side of a cell of the grass's mask, metres: fine enough that the turf's edge follows a path's or a
 * wall's to within a quarter of a metre, as the painted ground does. The surface grid the physics
 * reads (`SURFACE_CELL`) is coarser.
 */
export const GRASS_CELL = 0.5

/** Where one tile has grass: `side` cells a side, `cell` metres each, the first at `(x0, z0)`. */
export interface GrassMask {
  x0: number
  z0: number
  side: number
  cell: number
  cells: Uint8Array
}

/**
 * A `GrassMask` kept small: each row as runs of one shade. Row `r`'s runs are `starts[rows[r]]` to
 * `starts[rows[r + 1]] - 1`, each the column it starts at and its shade in `shades`. Grass grows in
 * wide even stretches, so a tile's fine mask is a few kilobytes this way, not a quarter of a megabyte.
 */
export interface PackedGrassMask {
  x0: number
  z0: number
  side: number
  cell: number
  rows: Uint32Array
  starts: Uint16Array
  shades: Uint8Array
}

/** `mask` as runs (`PackedGrassMask`). */
export function packMask(mask: GrassMask): PackedGrassMask {
  const { side, cells } = mask
  const rows = new Uint32Array(side + 1)
  let runs = 0
  for (let row = 0; row < side; row++) {
    rows[row] = runs
    for (let column = 0; column < side; column++) if (column === 0 || cells[row * side + column] !== cells[row * side + column - 1]) runs++
  }
  rows[side] = runs
  const starts = new Uint16Array(runs)
  const shades = new Uint8Array(runs)
  let k = 0
  for (let row = 0; row < side; row++) {
    for (let column = 0; column < side; column++) {
      const shade = cells[row * side + column]!
      if (column > 0 && shade === cells[row * side + column - 1]) continue
      starts[k] = column
      shades[k++] = shade
    }
  }
  return { x0: mask.x0, z0: mask.z0, side, cell: mask.cell, rows, starts, shades }
}

/** The shade a packed mask has at `(x, z)`, metres; 0 outside it. */
export function packedShadeAt(mask: PackedGrassMask, x: number, z: number): number {
  const column = Math.floor((x - mask.x0) / mask.cell)
  const row = Math.floor((z - mask.z0) / mask.cell)
  if (column < 0 || row < 0 || column >= mask.side || row >= mask.side) return 0
  // The last run of the row that starts at or before the column.
  let lo = mask.rows[row]!, hi = mask.rows[row + 1]! - 1
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1
    if (mask.starts[mid]! <= column) lo = mid
    else hi = mid - 1
  }
  return mask.shades[lo]!
}

/**
 * Where grass grows on a tile, packed (`PackedGrassMask`): ground the terrain paints green (plain
 * grass, parks and woods), and sedge in a marsh, that is not a road, track, water or sand, and not under
 * a building. Paved land is left bare, and a garden is lawn up to the gravel round its houses, and none
 * in its flower `beds`. A wood's cells are those of the stand over them where the tile's `woods` are
 * given (`woodsOf`). On a grid of `GRASS_CELL`. Made in Rust (`crates/worldmesh/src/ground/grass.rs`).
 */
export function grassMask(tile: RasterTile, x0: number, z0: number, size: number, ground: TileGround | null = null, woods?: Float32Array, beds?: Float32Array): PackedGrassMask {
  const want = woods ? WANT_GRASS : WANT_PLAIN_GRASS
  return groundRasters(want, tile, ground, { place: { x0, z0, size }, ...(woods ? { woods } : {}), ...(beds ? { beds } : {}) }).grass!
}
