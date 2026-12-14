/**
 * Disc golf on the client (GAME-MODES.md#disc-golf). A disc is thrown on the golf swing's meter (`./golf`), and
 * flies as `crates/shared/src/disc_golf.rs` says, which the client runs as it is, through the WASM
 * (`SimMotor.discPath`), for the aiming arc: nothing of the flight is written twice.
 */

import type { Strike } from './golf'
import type { Trajectory } from './grenade'
import type { Vec3 } from './motor'

/** What a throw is called, shown over the meter: by how it was let go. */
export function calledThrow(strike: Strike): string {
  if (strike.mishit) return strike.curve < 0 ? 'Early release' : 'Griplock'
  if (strike.curve === 0) return strike.power > 1 ? 'Full send, pure!' : 'Pure'
  const tilt = strike.curve < 0 ? 'hyzer' : 'anhyzer'
  if (Math.abs(strike.curve) >= 1) return strike.curve < 0 ? 'Hyzer' : 'Anhyzer'
  return `Slight ${tilt}`
}

/**
 * The aiming arc of a disc from what `SimMotor.discPath` gives (`[flying, x0, y0, z0, x1, …]`): the
 * points of its flight and of its skid, and a ring where it comes to lie. Null when there is no path.
 */
export function discArc(raw: Float32Array | number[]): Trajectory | null {
  if (raw.length < 4) return null
  const points: Vec3[] = []
  for (let i = 1; i + 2 < raw.length; i += 3) points.push([raw[i]!, raw[i + 1]!, raw[i + 2]!])
  const lie = points[points.length - 1]!
  return { points, flying: Math.min(points.length, Math.round(raw[0]!)), firstImpact: lie, burst: lie }
}
