import { Material, type MaterialParams } from '@ragnarok/engine'

/** A material lit by the sun and the sky, as everything solid in the game is. */
export function litMaterial(params: MaterialParams = {}) {
  return new Material(params)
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

/** Glass: it mirrors the sky and the ground, most seen along it, and glints with the sun (`Material.glass`). */
export const GLASSY = { glass: true } as const
