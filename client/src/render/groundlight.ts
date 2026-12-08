import { Color } from '@ragnarok/engine'

/**
 * The share of the sun's light on the ground at eight points of the half-Lambert coordinate
 * (`N·L * 0.5 + 0.5`), 0..255, at the middles of its eighths, with straight lines between: low and
 * flat in shade, steepest across the middle, so a slope turned a few degrees from the noon sun (flat
 * ground there is about 0.79) shows it. The engine's `groundShare` (`Material.terrain`) is the same curve.
 */
export const TERRAIN_LEVELS = [90, 100, 115, 140, 180, 208, 235, 255] as const

/** The ground's share of the sun's light at `nDotL`, 0 to 1, as the shader works it out. */
export function terrainLight(nDotL: number): number {
  const x = Math.min(TERRAIN_LEVELS.length - 1, Math.max(0, (nDotL * 0.5 + 0.5) * TERRAIN_LEVELS.length - 0.5))
  const below = Math.floor(x)
  const above = Math.min(TERRAIN_LEVELS.length - 1, below + 1)
  return (TERRAIN_LEVELS[below]! + (TERRAIN_LEVELS[above]! - TERRAIN_LEVELS[below]!) * (x - below)) / 255
}

/**
 * WGSL for the light that falls on the terrain, for custom shaders that draw on or over it (grass,
 * water, skid marks) so they darken and colour with the time of day just as the ground does:
 * the sun (or moon) by the ground's share of it (`groundShare`), scaled by `shadow` (1 for none) and the clouds' shadow, the hemisphere fill
 * and nearby point lights. Multiply an unlit colour by `groundLight(...) / PI`, as the standard shader does.
 */
export const GROUND_LIGHT_WGSL = /* wgsl */ `
fn groundLight(world: vec3f, n: vec3f, shadow: f32) -> vec3f {
  let level = groundShare(clamp(dot(n, frame.sunDir.xyz) * 0.5 + 0.5, 0.0, 1.0));
  let hemi = mix(frame.hemiGround.rgb, frame.hemiSky.rgb, 0.5 * n.y + 0.5);
  return frame.sunColor.rgb * level * shadow * cloudShade(world) + hemi + pointLight(world, n);
}
`

/** The light on flat ground from `sun` (already scaled by its strength) at height `up` and the hemisphere's sky fill, into `out`. */
export function flatGroundLight(sun: Color, up: number, hemiSky: Color, out: Color): Color {
  const light = terrainLight(up)
  return out.set(sun.r * light + hemiSky.r, sun.g * light + hemiSky.g, sun.b * light + hemiSky.b)
}

/**
 * `color` (sRGB hex) as it looks under `tint`, the light on the ground against noon's per channel (see
 * `Sky.tint`), but never darker than `floor` of itself, so smoke and dust stay readable at night.
 */
export function tinted(color: number, tint: Color, floor = 0): number {
  if (tint.r >= 1 && tint.g >= 1 && tint.b >= 1) return color
  scratch.setHex(color)
  return scratch.set(scratch.r * Math.max(floor, tint.r), scratch.g * Math.max(floor, tint.g), scratch.b * Math.max(floor, tint.b)).getHex()
}

const scratch = new Color()
