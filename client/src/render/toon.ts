import { Material, Ramp, type MaterialParams } from '@ragnarok/engine'

/** Hard bands of light from the shaded side to the lit one: the cel look, nothing blended between them. */
export const CEL_RAMP = new Ramp(new Uint8Array([96, 150, 205, 255]))

/** A toon material banded by the cel ramp, unless `params` brings its own ramp. */
export function toonMaterial(params: MaterialParams = {}) {
  return new Material({ ramp: CEL_RAMP, ...params })
}

/**
 * What moves through the world (soldiers, vehicles, animals) is drawn with a rim light, so it stands
 * out from the ground and the trees behind it. The world itself (terrain, buildings) has none.
 */
export const FIGURE = { rim: 0.8 } as const

/** A vehicle's paint: the figure's rim and a hard spot of sunlight on its curves. */
export const PAINTED = { rim: 0.8, gloss: 0.7 } as const

/** Paint gone matte for camouflage: barely a highlight. */
export const MATTE = { rim: 0.8, gloss: 0.15 } as const

/** Glass: the brightest, tightest highlight. */
export const GLASSY = { gloss: 1 } as const
