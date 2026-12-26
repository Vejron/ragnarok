import { Texture } from '@ragnarok/engine'
import type { Pixels } from './terrainmesh'

/** A picture for each pattern of a wall or roof, one after another. */
export interface Layers extends Pixels {
  layers: number
}

/** A grain that shows nothing, until the pictures are made. */
const even = (): Pixels => ({ data: new Uint8Array(4).fill(128), width: 1, height: 1 })

const texture = () => new Texture(even(), { srgb: false, mipmaps: true, anisotropy: 8 })

/**
 * The grain of the ground, one pair of pictures for every tile (`Material.grain`): tufts of grass, and soil
 * with stones in it. The look worker makes them in Rust (`crates/worldmesh/src/surfaces.rs`) while the world
 * loads and hands them over (`setGrain`); until then, and where there is no worker, the ground has none.
 */
export const GRAIN = { turf: texture(), soil: texture() }

export function setGrain(turf: Pixels, soil: Pixels) {
  for (const [name, pixels] of [['turf', turf], ['soil', soil]] as const) {
    GRAIN[name].source = pixels
    GRAIN[name].needsUpdate()
  }
}

/**
 * What buildings' walls and roofs are built of (`Material.walls`): boards, brick, tiles and the rest, a picture
 * each. They come from the look worker too (`crates/worldmesh/src/surfaces/walls.rs`); until then a wall is plain.
 */
export const WALLS = new Texture({ data: new Uint8Array([128, 128, 128, 0]), width: 1, height: 1, layers: 1 }, { srgb: false, mipmaps: true, anisotropy: 8 })

export function setWalls(pictures: Layers) {
  WALLS.source = pictures
  WALLS.needsUpdate()
}
