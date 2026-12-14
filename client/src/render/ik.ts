/**
 * Turning bones in the world's axes, and the two-bone solver that bends a limb onto a point: what an
 * ape's pull on a soldier's limb or head (`Character.pull`) and the ape's own arms are bent with. The runtime layer near the camera (the feet, the grip, the kick, the inertia and the sway) is
 * Rust, `client_core::figure::ik`, laid in the WASM with the gait (people.ts); the same solver is in it.
 *
 * Everything works on world rotations taken from the bones' world matrices, so it holds whatever the
 * bones' own axes are. Nothing here allocates.
 */
import { Quaternion, Vector3, type Node } from '@ragnarok/engine'

const EPS = 1e-6
const S = {
  a: new Quaternion(),
  b: new Quaternion(),
  e: new Quaternion(),
  u: new Vector3(),
  v: new Vector3(),
  w: new Vector3(),
  x: new Vector3(),
  y: new Vector3(),
  z: new Vector3(),
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v))

/** The rotation of column-major matrix `m`, its scale taken out. */
export function rotationOf(m: ArrayLike<number>, out: Quaternion): Quaternion {
  const sx = Math.hypot(m[0]!, m[1]!, m[2]!) || 1
  const sy = Math.hypot(m[4]!, m[5]!, m[6]!) || 1
  const sz = Math.hypot(m[8]!, m[9]!, m[10]!) || 1
  const m00 = m[0]! / sx, m10 = m[1]! / sx, m20 = m[2]! / sx
  const m01 = m[4]! / sy, m11 = m[5]! / sy, m21 = m[6]! / sy
  const m02 = m[8]! / sz, m12 = m[9]! / sz, m22 = m[10]! / sz
  const trace = m00 + m11 + m22
  if (trace > 0) {
    const s = 0.5 / Math.sqrt(trace + 1)
    return out.set((m21 - m12) * s, (m02 - m20) * s, (m10 - m01) * s, 0.25 / s)
  }
  if (m00 > m11 && m00 > m22) {
    const s = 2 * Math.sqrt(1 + m00 - m11 - m22)
    return out.set(0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s)
  }
  if (m11 > m22) {
    const s = 2 * Math.sqrt(1 + m11 - m00 - m22)
    return out.set((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s)
  }
  const s = 2 * Math.sqrt(1 + m22 - m00 - m11)
  return out.set((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s)
}

/** `node`'s rotation in the world, its world matrix brought up to date first. */
export function worldRotation(node: Node, out: Quaternion): Quaternion {
  node.updateWorldMatrix(true, false)
  return rotationOf(node.matrixWorld, out)
}

/** Turns `bone` by `delta`, a rotation in world axes about its own joint. */
export function turnWorld(bone: Node, delta: Quaternion) {
  const parent = bone.parent ? worldRotation(bone.parent, S.a) : S.a.identity()
  // In the parent's axes the turn is P⁻¹ D P, and it goes on before the bone's own rotation.
  const local = S.b.copy(parent).invert().multiply(delta).multiply(parent)
  bone.quaternion.premultiply(local)
}

/**
 * Solves a two-bone chain (thigh and shin, upper arm and forearm) so its end reaches `target`, as far
 * as the bones reach: the turns in world axes that the root bone takes (`root`, about the root joint)
 * and the middle one takes before it (`mid`, about the middle joint). The chain bends the way it bends
 * already, or towards `bend` when it is straight. All points are in the world.
 */
export function twoBone(a: Vector3, b: Vector3, c: Vector3, target: Vector3, bend: Vector3, root: Quaternion, mid: Quaternion) {
  const lab = a.distanceTo(b)
  const lcb = b.distanceTo(c)
  const lat = clamp(a.distanceTo(target), EPS, lab + lcb - 1e-4)
  const ac = S.u.subVectors(c, a).normalize()
  const ab = S.v.subVectors(b, a).normalize()
  const ba = S.w.copy(ab).negate()
  const bc = S.x.subVectors(c, b).normalize()
  const at = S.y.subVectors(target, a).normalize()
  const acAb0 = Math.acos(clamp(ac.dot(ab), -1, 1))
  const baBc0 = Math.acos(clamp(ba.dot(bc), -1, 1))
  const acAt0 = Math.acos(clamp(ac.dot(at), -1, 1))
  const acAb1 = Math.acos(clamp((lcb * lcb - lab * lab - lat * lat) / (-2 * lab * lat), -1, 1))
  const baBc1 = Math.acos(clamp((lat * lat - lab * lab - lcb * lcb) / (-2 * lab * lcb), -1, 1))
  // The plane the chain bends in, and the one that swings it onto the target.
  const axis0 = S.z.crossVectors(ac, ab)
  if (axis0.lengthSq() < 1e-8) axis0.crossVectors(ac, bend)
  axis0.normalize()
  mid.setFromAxisAngle(axis0, baBc1 - baBc0)
  root.setFromAxisAngle(axis0, acAb1 - acAb0)
  const axis1 = S.w.crossVectors(ac, at)
  if (axis1.lengthSq() > 1e-10) root.premultiply(S.e.setFromAxisAngle(axis1.normalize(), acAt0))
}
