import { coverSurface, surfaceWetness } from '@/sim/surface'
import type { TileData } from '@/world'
import { groundRasters, WANT_WET } from './groundrasters'
import type { Pixels } from './terrainmesh'

/*
 * Where a marsh's pools and tussocks lie. The terrain shader grows them from the same field
 * (`engine/src/materials/marsh.wgsl.ts`), so the sedge, the splashes and the mud agree with what is
 * drawn. Nothing here touches the scene, so it runs in the tile worker too.
 */

/** How wet a cover kind is, 0 to 1: 0 for anything but marsh. */
export function marshWetness(kind: number): number {
  return surfaceWetness(coverSurface(kind) ?? -1)
}

/** The engine's noise map (`noisePixels` in `engine/src/materials/noise.wgsl.ts`), which repeats every 256 cells. */
function hash(ix: number, iz: number): number {
  let h = Math.imul(ix & 255, 0x8da6b343) ^ Math.imul(iz & 255, 0xd8163841)
  h = Math.imul(h ^ (h >>> 13), 0x5bd1e995)
  return ((h ^ (h >>> 15)) >>> 24) / 255
}

/** Smooth value noise at world `(x, z)`, 0 to 1, one cell a unit. As `noiseValue` in WGSL. */
export function value(x: number, z: number): number {
  const cx = Math.floor(x), cz = Math.floor(z)
  const fx = x - cx, fz = z - cz
  const ux = fx * fx * (3 - 2 * fx), uz = fz * fz * (3 - 2 * fz)
  const a = hash(cx, cz), b = hash(cx + 1, cz), c = hash(cx, cz + 1), d = hash(cx + 1, cz + 1)
  const top = a + (b - a) * ux
  return top + (c + (d - c) * ux - top) * uz
}

/** The marsh's lie at world `(x, z)`, 0 to 1: pools in the lows, tussocks on the highs. As `marshField` in WGSL. */
export function marshField(x: number, z: number): number {
  return 0.65 * value(x * 0.6, z * 0.6) + 0.35 * value(x * 1.8 + 17, z * 1.8 + 31)
}

/** The field under which ground this wet (0 to 1) is open water. As `marshPoolLevel` in WGSL. */
export function marshPoolLevel(wet: number): number {
  return wet * 0.5
}

/** Whether `(x, z)` on ground this wet is in a pool. */
export function inMarshPool(x: number, z: number, wet: number): boolean {
  return wet > 0 && marshField(x, z) < marshPoolLevel(wet)
}

/**
 * How wet each texel of an `n`-texel square map over a tile is, 0 to 255, or null on a tile with no
 * marsh: covers painted in their order, frayed, then one texel of blur, so the shader's edges fade.
 * Made in Rust (`wetness_pixels` in `crates/worldmesh/src/ground`).
 */
export function wetnessPixels(tile: Pick<TileData, 'cover'>, x0: number, z0: number, size: number, n: number): Uint8Array | null {
  return groundRasters(WANT_WET, tile, null, { place: { x0, z0, size }, wetTexels: n }).wet ?? null
}

/**
 * A relief map (`reliefPixels`) as a marsh's terrain reads it (`MAT_MARSH`): the normal's x and z in
 * red and green, the wetness in blue, the tone left in alpha. `wet` is `wetnessPixels` at the map's size.
 */
export function packMarsh(relief: Pixels, wet: Uint8Array): Pixels {
  const { data, width, height } = relief
  const out = new Uint8Array(data.length)
  for (let k = 0, p = 0; k < width * height; k++, p += 4) {
    out[p] = data[p]!
    out[p + 1] = data[p + 2]!
    out[p + 2] = wet[k]!
    out[p + 3] = data[p + 3]!
  }
  return { data: out, width, height }
}
