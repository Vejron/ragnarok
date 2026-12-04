/** Small numeric helpers: the ones the rest of the client needs in more than one place. */

import { Matrix4, Quaternion, Vector3 } from '@ragnarok/engine'

export const clamp = (value: number, low: number, high: number) => Math.max(low, Math.min(high, value))

export const lerp = (a: number, b: number, t: number) => a + (b - a) * t

/** 0 below `edge0`, 1 above `edge1`, and the smooth step between them. */
export function smoothstep(edge0: number, edge1: number, x: number) {
  const t = clamp((x - edge0) / (edge1 - edge0), 0, 1)
  return t * t * (3 - 2 * t)
}

const lookRight = new Vector3()
const lookBack = new Vector3()
const lookBasis = new Matrix4()
const lookTurn = new Quaternion()

/** Anything that holds a rotation as a quaternion's four numbers: the engine's, or a camera's. */
interface QuaternionLike {
  set(x: number, y: number, z: number, w: number): unknown
}

/**
 * Sets `out` to the rotation that turns a camera (which looks along its -Z with +Y at the top of the
 * screen) to look along `dir` with `up` at the top: both unit vectors, at right angles.
 */
export function lookAlong<Q extends QuaternionLike>(out: Q, dir: Vector3, up: Vector3): Q {
  lookRight.crossVectors(dir, up)
  lookBack.copy(dir).negate()
  const turn = lookTurn.setFromRotationMatrix(lookBasis.makeBasis(lookRight, up, lookBack))
  out.set(turn.x, turn.y, turn.z, turn.w)
  return out
}
