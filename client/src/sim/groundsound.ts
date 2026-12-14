import { SURFACE_ASPHALT, SURFACE_DIRT, SURFACE_GRASS, SURFACE_SAND, SURFACE_WATER, surfaceWetness } from './surface'

/**
 * What the ground sounds like: the class of what is underfoot or under the wheels. How each is heard
 * rolling over it is `client_core::audible`'s (`rolling` in `revs.rs`).
 */

/** What is underfoot, as it is heard. */
export type Ground = 'tarmac' | 'gravel' | 'grass' | 'sand' | 'mud' | 'snow' | 'ice' | 'water'
/** Every ground, in the order `looks::ground::Ground::ALL` has them: a ground's number in the WASM is its place here. */
export const GROUNDS: readonly Ground[] = ['tarmac', 'gravel', 'grass', 'sand', 'mud', 'snow', 'ice', 'water']
/** Each ground's number in the WASM (`GROUNDS`). */
export const GROUND_INDEX: Readonly<Record<Ground, number>> = { tarmac: 0, gravel: 1, grass: 2, sand: 3, mud: 4, snow: 5, ice: 6, water: 7 }
/** What a foot comes down on: the ground, water over the ankles, or a floor above the terrain. */
export type Footing = Ground | 'wade' | 'floor'

/**
 * The ground a `SURFACE_*` is heard as. Dirt is gravel: the tracks and farm roads are gravel. In a
 * winter world everything off the ploughed roads is under snow, the marsh is frozen, and so is the water
 * when the lakes are (`iced`).
 */
export function groundOf(surface: number, winter: boolean, iced: boolean): Ground {
  if (surface === SURFACE_WATER) return iced ? 'ice' : 'water'
  if (surface === SURFACE_ASPHALT) return 'tarmac'
  if (winter) return surfaceWetness(surface) > 0 ? 'ice' : 'snow'
  if (surfaceWetness(surface) > 0) return 'mud'
  if (surface === SURFACE_DIRT) return 'gravel'
  if (surface === SURFACE_SAND) return 'sand'
  if (surface === SURFACE_GRASS) return 'grass'
  return 'grass'
}
