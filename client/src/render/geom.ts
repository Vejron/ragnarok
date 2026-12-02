/*
 * Small geometry helpers for what breaks a building's glass on the main thread (`glass.ts`,
 * `glazing.ts`). The buildings themselves are drawn in Rust (`crates/worldmesh/src/buildings`), whose
 * `geom.rs` has the same `hash`.
 */

export type P = [number, number, number]
export type RGB = readonly [number, number, number]

/** The bits of a number, read as two 32-bit words. */
const bits = new Float64Array(1)
const words = new Uint32Array(bits.buffer)

/** FNV-1a's step over the two words of `v`'s bits, `-0` taken as `0`. */
function mix(h: number, v: number): number {
  bits[0] = v + 0
  h = Math.imul(h ^ words[0]!, 0x01000193)
  return Math.imul(h ^ words[1]!, 0x01000193)
}

/**
 * A number in [0, 1) from a point, the same on every client: a hash of the numbers' bits, so no
 * browser's `Math.sin` (nor the Rust's, `hash` in `crates/worldmesh`) can make it come out otherwise.
 */
export function hash(x: number, y: number, z: number, salt: number): number {
  let h = mix(mix(mix(mix(0x811c9dc5, x), y), z), salt)
  h = Math.imul(h ^ (h >>> 16), 0x85ebca6b)
  h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35)
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296
}

export const add = (a: readonly number[], b: readonly number[], k = 1): P => [a[0]! + b[0]! * k, a[1]! + b[1]! * k, a[2]! + b[2]! * k]
export const sub = (a: readonly number[], b: readonly number[]): P => [a[0]! - b[0]!, a[1]! - b[1]!, a[2]! - b[2]!]
export const dot = (a: readonly number[], b: readonly number[]) => a[0]! * b[0]! + a[1]! * b[1]! + a[2]! * b[2]!
export const unit = (a: readonly number[]): P => {
  const l = Math.hypot(a[0]!, a[1]!, a[2]!) || 1
  return [a[0]! / l, a[1]! / l, a[2]! / l]
}
