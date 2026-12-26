import type { Material } from '../scene/material'

/**
 * What a standard surface can have that takes code of its own in the shader (`standardWgsl`). `scars` is
 * the odd one: a mesh has those, not its material, so every family that may be scarred has their code.
 */
export const PART = {
  map: 1,
  normals: 2,
  /** The ground's tone in its normal map (`Material.normalMapTone`). */
  tone: 4,
  craters: 8,
  marsh: 16,
  stones: 32,
  worn: 64,
  asphalt: 128,
  walls: 256,
  weathering: 512,
  surface: 1024,
  vests: 2048,
  /** A rim light or a highlight (`Material.rim`, `Material.gloss`). */
  shine: 4096,
  glass: 8192,
  glow: 16384,
  scars: 32768,
  grain: 65536,
} as const

/**
 * The kinds of standard surface, each drawn by a shader with only the code it may need. A tiled GPU
 * pays in every pixel for the registers and texture reads a shader's text asks for, whether or not a flag
 * skips them, so a wall does not carry the code of a vehicle's rust or a marsh's pools. A few wide kinds
 * rather than one a material: each is one more shader to compile, and a change of pipeline between draws.
 */
const FAMILIES = {
  /** Vehicles, people and props: anything that stands on the ground and is not the ground. */
  body: PART.map | PART.normals | PART.weathering | PART.surface | PART.vests | PART.shine | PART.scars,
  wall: PART.walls,
  ground: PART.map | PART.normals | PART.tone | PART.craters | PART.marsh | PART.stones | PART.grain,
  /** Roads and paths discard, along their ragged edges. */
  road: PART.map | PART.craters | PART.asphalt,
  path: PART.map | PART.craters | PART.worn | PART.grain,
  glass: PART.glass | PART.glow | PART.shine | PART.scars,
  /** For a material that mixes them: everything there is. */
  any: 131071,
} as const

export type Family = keyof typeof FAMILIES

export const FAMILY_NAMES = Object.keys(FAMILIES) as readonly Family[]

/** Whether the shader of `family` has the code for `part`. */
export const familyHas = (family: Family, part: keyof typeof PART) => (FAMILIES[family] & PART[part]) !== 0

/** The first family whose shader can draw `m`. */
export function familyOf(m: Material): Family {
  const parts =
    (m.map ? PART.map : 0) |
    (m.normalMap ? PART.normals | (m.normalMapTone ? PART.tone : 0) | (m.marsh ? PART.marsh : 0) | (m.surface ? PART.surface : 0) : 0) |
    (m.craters ? PART.craters : 0) |
    (m.stones ? PART.stones : 0) |
    (m.grain ? PART.grain : 0) |
    (m.worn ? PART.worn : 0) |
    (m.asphalt ? PART.asphalt : 0) |
    (m.walls ? PART.walls : 0) |
    (m.weathering ? PART.weathering : 0) |
    (m.vests ? PART.vests : 0) |
    (m.rim > 0 || m.gloss > 0 ? PART.shine : 0) |
    (m.glass ? PART.glass : 0) |
    (m.glow ? PART.glow : 0)
  for (const name of FAMILY_NAMES) if ((FAMILIES[name] & parts) === parts) return name
  return 'any'
}
