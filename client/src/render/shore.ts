import type { TileGround } from '@/sim/terrain'
import { groundRasters, WANT_SHORE } from './groundrasters'

/*
 * Where a tile's ground meets its water, for what gets wet there: the ground and the painted stones in
 * the terrain's shader, and the rocks' feet (`rocks.ts`, `stones.ts`). The level of the water near each
 * cell of a grid over the tile, spread out from the water itself.
 */

/** Metres from the water that still know its level (`SHORE_REACH` in `surface.rs`). */
export const SHORE_REACH = 12

/** The level of the water within `SHORE_REACH` of each of `n × n` cells over the tile, NaN where there is none. */
export interface Shore {
  x0: number
  z0: number
  size: number
  n: number
  levels: Float32Array
}

/**
 * `ground`'s shore, from `water` (the tile's, on the ground's samples), or null when the tile has no
 * water: made in Rust (`shore_of` in `crates/worldmesh/src/ground/surface.rs`).
 */
export function shoreOf(ground: TileGround, water: Float32Array): Shore | null {
  return groundRasters(WANT_SHORE, { cover: [], water }, ground).shore ?? null
}

/** The water's level near `(x, z)`, or NaN where there is none within reach. */
export function shoreLevelAt(shore: Shore, x: number, z: number): number {
  const i = Math.floor(((x - shore.x0) / shore.size) * shore.n), j = Math.floor(((z - shore.z0) / shore.size) * shore.n)
  if (i < 0 || j < 0 || i >= shore.n || j >= shore.n) return NaN
  return shore.levels[j * shore.n + i]!
}

/** How wet a rock or the ground is, metres above the water, from the line the water reaches and the spray over it. */
export const WET_HEIGHT = 0.3
