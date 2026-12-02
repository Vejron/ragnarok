import { COVER_ROCK, type TileData } from '@/world'
import type { TileGround } from '@/sim/terrain'
import { groundRasters, WANT_STONES } from './groundrasters'
import type { Pixels } from './terrainmesh'

/*
 * The maps of a tile's ground that its terrain is drawn with, worked out in the tile worker
 * (`prepareTile`) so the frame a tile arrives in does not: the stony ground, the shore and bare rock.
 * Nothing here touches the scene or the GPU.
 */

/**
 * The range of heights above the water near it that the stones texture's blue channel spans, metres
 * (`stonesTexture`; the terrain's shader reads it back in `engine/src/materials/standard.wgsl.ts`,
 * and `SHORE_ABOVE` in `surface.rs` writes it).
 * Wider than the wet band, so the texture's filtering interpolates the height between texels rather
 * than a value clamped at both: a bank rises a metre and more across a texel.
 */
export const SHORE_ABOVE: readonly [number, number] = [-1, 3]

/** Whether a tile has bare rock for the terrain's shader to draw (`stonesTexture`'s alpha). */
export const hasRock = (tile: Pick<TileData, 'cover'>): boolean => tile.cover.some((cover) => cover.kind === COVER_ROCK)

/**
 * The tile's stony ground, shore and bare rock as the pixels of a texture for the terrain's shader
 * (`stonesTexture`): how stony in red, a boulder field's blocks in green, in blue how far above the
 * water near it the ground is (over `SHORE_ABOVE`, all of it where it is higher or there is none), for
 * the wet band along the shore, and in alpha how much of the ground is bare rock (`COVER_ROCK`). Null
 * when the tile has none of them. Made in Rust (`stones_pixels` in `crates/worldmesh/src/ground/surface.rs`).
 */
export function stonesPixels(tile: Pick<TileData, 'stones' | 'cover' | 'water'>, ground: TileGround): Pixels | null {
  return groundRasters(WANT_STONES, tile, ground).stones ?? null
}
