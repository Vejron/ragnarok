/** Ground height under `(x, z)`, metres. */
export type Height = (x: number, z: number) => number

/** Unit surface normal at `(x, z)` from central differences `step` metres apart. */
export function normalAt(height: Height, x: number, z: number, step: number): [number, number, number] {
  return unitNormal(height(x + step, z), height(x - step, z), height(x, z + step), height(x, z - step), step)
}

/** `normalAt` from its four heights. */
function unitNormal(east: number, west: number, south: number, north: number, step: number): [number, number, number] {
  const dx = (east - west) / (2 * step)
  const dz = (south - north) / (2 * step)
  const inv = 1 / Math.sqrt(dx * dx + 1 + dz * dz)
  return [-dx * inv, inv, -dz * inv]
}

/** Direction the baked light comes from: the sun's azimuth, lower than the sun so slopes read. */
const LIGHT = (() => {
  const [x, , z] = [70, 80, 55]
  const along = Math.hypot(x, z)
  const lift = (25 * Math.PI) / 180
  return [(x / along) * Math.cos(lift), Math.sin(lift), (z / along) * Math.cos(lift)] as const
})()
const FLAT_LIGHT = LIGHT[1]
const smooth = (low: number, high: number, v: number) => {
  const t = Math.min(Math.max((v - low) / (high - low), 0), 1)
  return t * t * (3 - 2 * t)
}

/**
 * A brightness multiplier baked into the terrain, from the normal and height at a point and the mean
 * height on a ring 6 m round it: hillshade from a low light, darker on steep ground and in hollows,
 * brighter on rises. The relief map bakes the same (`relief.rs` in `crates/worldmesh`); the deck tracks
 * on bridges use this copy.
 */
export function toneOf(normal: readonly [number, number, number], height: number, mean: number): number {
  const [nx, ny, nz] = normal
  const shade = 1 + 0.8 * (nx * LIGHT[0] + ny * LIGHT[1] + nz * LIGHT[2] - FLAT_LIGHT)
  const steep = 1 - 0.3 * smooth(0.002, 0.2, 1 - ny)
  const cavity = 1 + Math.min(Math.max((height - mean) * 0.05, -0.18), 0.08)
  return Math.min(Math.max(shade * steep * cavity, 0.55), 1.2)
}
