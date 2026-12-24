import { Group, Matrix4, Mesh, Quaternion, Vector3, type Geometry, type Material, type Node } from '@ragnarok/engine'
import type { Debris } from './debris'
import { WEAR } from './looks'

/** What comes off a vehicle in a crash, or as it goes up, thrown clear of it into the `Debris`. */

/** How hard a piece is thrown away, m/s, and what share of the vehicle's velocity it keeps (`looks::wear`). */
const { flungKeeps: FLUNG_KEEPS, fling: FLING } = WEAR
/** No more lift than its direction gives it: a piece knocked off rather than blown. */
const NO_LIFT = [0, 0] as const

/** How a piece is thrown: towards `away` in the vehicle's frame, off a vehicle going at `velocity`. */
export interface Throw {
  away: Vector3
  velocity: Vector3
  /** How far up it comes to rest, metres. */
  rest: number
  /** How fast it goes towards `away`, m/s, and how much faster upwards: the least and the most of each. */
  out?: readonly number[]
  up?: readonly number[]
}

/** Throws a copy of `node`, as it hangs now on the vehicle whose root is `root`. */
export function throwNode(root: Node, node: Node, debris: Debris, thrown: Throw) {
  const loose = node.clone()
  loose.visible = true
  const holder = new Group()
  node.updateWorldMatrix(true, false)
  // In the vehicle's frame, so `throwPiece` can place it with the vehicle.
  holder.add(loose)
  const at = root.worldToLocal(node.getWorldPosition(new Vector3()))
  loose.position.set(at.x, at.y, at.z)
  loose.quaternion.copy(root.quaternion).invert().multiply(node.getWorldQuaternion(new Quaternion()))
  throwPiece(root, holder, debris, thrown)
}

/** Places `piece` (built in the frame of the vehicle whose root is `root`) where that is and throws it; `owned` is what was made for it alone. */
export function throwPiece(root: Node, piece: Node, debris: Debris, { away, velocity, rest, out = FLING, up = NO_LIFT }: Throw, owned: (Geometry | Material)[] = []) {
  root.updateMatrixWorld()
  // Recentre on its own middle, so it tumbles about itself.
  const middle = centreOf(piece)
  for (const child of piece.children) child.position.sub(middle)
  const holder = new Group()
  holder.add(piece)
  const at = middle.applyMatrix4(new Matrix4().fromArray(root.matrixWorld))
  holder.position.set(at.x, at.y, at.z)
  holder.quaternion.copy(root.quaternion)
  const throwDir = away.clone().applyQuaternion(root.quaternion)
  const fling = velocity.clone().multiplyScalar(FLUNG_KEEPS).addScaledVector(throwDir, out[0]! + Math.random() * (out[1]! - out[0]!))
  fling.y += up[0]! + Math.random() * (up[1]! - up[0]!)
  const spin = new Vector3(Math.random() - 0.5, Math.random() - 0.5, Math.random() - 0.5).multiplyScalar(10)
  debris.throw(holder, fling, spin, rest, 9, owned)
}

/** The middle of the box around every vertex under `root`, in `root`'s own frame. */
function centreOf(root: Node): Vector3 {
  root.updateMatrixWorld(true)
  const min = new Vector3(Infinity, Infinity, Infinity)
  const max = new Vector3(-Infinity, -Infinity, -Infinity)
  const v = new Vector3()
  const m = new Matrix4()
  root.traverse((node) => {
    if (!(node instanceof Mesh)) return
    m.fromArray(node.matrixWorld)
    const p = node.geometry.positions
    for (let i = 0; i < p.length; i += 3) {
      v.fromArray(p, i).applyMatrix4(m)
      min.min(v)
      max.max(v)
    }
  })
  return min.add(max).multiplyScalar(0.5)
}
