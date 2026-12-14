import type { TileGround } from '@/sim/terrain'
import { groundRasters, WANT_GARDENS, type RasterTile } from './groundrasters'

/*
 * What grows in a house's garden (GROUND-COVER.md#gardens): a flower bed along its sunniest wall and a rhubarb patch
 * out at the back. Worked out from the tile alone, with the rest of the tile (`tileprep.ts`), so the
 * beds can be painted into the ground and kept clear of grass, and the main thread is handed where
 * everything stands (`gardens.ts` draws it). Made in Rust (`crates/worldmesh/src/ground/gardens.rs`).
 */

/** What a `GardenPlan` item is. */
export const GARDEN_RHUBARB = 0
export const GARDEN_FLOWERS = 1

/** Numbers an item of `GardenPlan.items`: kind, x, z, radius (metres), height (metres) or for flowers an index into `FLOWER_COLORS`, and a seed 0 to 1. */
export const ITEM_STRIDE = 6
/** Numbers a bed of `GardenPlan.beds`: its four corners, x and z each. */
export const BED_STRIDE = 8

/** One tile's gardens. */
export interface GardenPlan {
  items: Float32Array
  beds: Float32Array
}

/** The flower colours of a bed, sRGB: a bed has two or three of them. */
export const FLOWER_COLORS = [0xe8508a, 0xf4f0e4, 0xf2c93a, 0x9a62c8, 0xd8343a, 0xf08a3c, 0xf2a6c4] as const

/**
 * The gardens of a tile's houses (those whose middle is on it), on the tile's square `place`: a garden
 * grows only on grass, in a garden, a park or the plain ground nothing covers, clear of every building
 * and of the trees in `woods` (`woodsOf`). A house with any of `graves` (x and z each) near stands in a
 * churchyard, and has none. Made in Rust (`garden_plan` in `crates/worldmesh/src/ground/gardens.rs`).
 */
export function gardenPlan(tile: RasterTile, place: { x0: number; z0: number; size: number }, ground: TileGround | null, woods: Float32Array, graves: Float32Array = new Float32Array(0)): GardenPlan {
  return groundRasters(WANT_GARDENS, tile, ground, { place, woods, graves }).gardens!
}

/** A plan with nothing in it. */
export const NO_GARDENS: GardenPlan = { items: new Float32Array(0), beds: new Float32Array(0) }
