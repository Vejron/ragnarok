/**
 * The rear car of a vehicle built of two (`VehicleDef.rear`, the Bv 206; VEHICLES.md#built-of-two): where it is when the
 * vehicle is bent at its joint. As `crates/sim/src/vehicle/rear.rs` has it.
 */

import { Quaternion, Vector3 } from '@ragnarok/engine'
import { vehicleDef } from './vehicles'

/** A turn as a unit quaternion, x, y, z, w. */
export type Turn = readonly [number, number, number, number]

/** Where one car of a vehicle is: its box's middle, its heading (soldier convention) and how it is turned. */
export interface CarAt {
  x: number
  y: number
  z: number
  yaw: number
  rotation: Turn
}

const at = new Vector3()
const front = new Quaternion()
const turned = new Quaternion()
const forward = new Vector3()

/** Where the rear car of a vehicle of `kind` is, its front car at `(x, y, z)` turned by `rotation` and the rear one by `bend` against it; null for one that is all one body. */
export function rearOf(kind: number, x: number, y: number, z: number, rotation: Turn, bend: Turn | null): CarAt | null {
  const rear = vehicleDef(kind).rear
  if (!rear || !bend) return null
  front.set(...rotation)
  turned.set(...bend)
  bent(at.set(...rear.at), rear.joint, turned).applyQuaternion(front)
  turned.premultiply(front)
  forward.set(0, 0, -1).applyQuaternion(turned)
  return { x: x + at.x, y: y + at.y, z: z + at.z, yaw: Math.atan2(-forward.x, -forward.z), rotation: [turned.x, turned.y, turned.z, turned.w] }
}

/** Turns `point`, in the front car's frame, by `turn` about `joint`, in place. */
function bent(point: Vector3, joint: readonly [number, number, number], turn: Quaternion): Vector3 {
  point.set(point.x - joint[0], point.y - joint[1], point.z - joint[2]).applyQuaternion(turn)
  return point.set(point.x + joint[0], point.y + joint[1], point.z + joint[2])
}

/** How a vehicle stands, for `carried`: its front car's pose, and its bend if it is built of two. */
export interface Stood {
  kind: number
  x: number
  y: number
  z: number
  rotation: Turn
  bend: Turn | null
}

/** Where `point` of the world goes with whatever stands on the vehicle there as it moves from `from` to `to`: on its rear car, with that. */
export function carried(from: Stood, to: Stood, point: readonly [number, number, number]): [number, number, number] {
  const joint = vehicleDef(from.kind).rear?.joint
  const local = new Vector3(point[0] - from.x, point[1] - from.y, point[2] - from.z).applyQuaternion(new Quaternion(...from.rotation).invert())
  if (joint && from.bend && to.bend) {
    const behind = local.clone().sub(new Vector3(...joint)).applyQuaternion(new Quaternion(...from.bend).invert())
    if (behind.z > 0) local.copy(behind).applyQuaternion(new Quaternion(...to.bend)).add(new Vector3(...joint))
  }
  local.applyQuaternion(new Quaternion(...to.rotation))
  return [to.x + local.x, to.y + local.y, to.z + local.z]
}
