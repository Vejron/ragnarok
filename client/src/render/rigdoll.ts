import { Matrix4, Quaternion, Vector3, type Node } from '@ragnarok/engine'

/**
 * How a skinned figure is carried by a ragdoll (KNOCKDOWN.md): the parts of `crates/sim/src/ragdoll.rs`
 * as the bones their segments run between, and the bones each part drives. The soldier and the ape
 * share it: the ape's skeleton carries the soldier's names for the bones they both have (APE.md).
 */

/**
 * The parts of a ragdoll (`crates/sim/src/ragdoll.rs`, in its order), each as the bones its segment
 * runs between: the second `null` for the head, which runs its figure's head length along itself. A
 * forearm runs on to the knuckles (`palm_*`), so the hand it carries lies inside it and not in the ground.
 */
export const RAGDOLL_SEGMENTS: readonly [string, string | null][] = [
  ['thigh_L', 'thigh_R'],
  ['spine', 'neck'],
  ['head', null],
  ['upper_arm_L', 'forearm_L'],
  ['forearm_L', 'palm_L'],
  ['upper_arm_R', 'forearm_R'],
  ['forearm_R', 'palm_R'],
  ['thigh_L', 'shin_L'],
  ['shin_L', 'foot_L'],
  ['thigh_R', 'shin_R'],
  ['shin_R', 'foot_R'],
]
/** The bones a ragdoll drives, parents first, each with the part it rides on. The rest keep their pose. */
export const RAGDOLL_BONES: readonly [string, number][] = [
  ['hips', 0],
  ['spine', 1],
  ['chest', 1],
  ['neck', 1],
  ['head', 2],
  ['upper_arm_L', 3],
  ['forearm_L', 4],
  ['upper_arm_R', 5],
  ['forearm_R', 6],
  ['thigh_L', 7],
  ['shin_L', 8],
  ['thigh_R', 9],
  ['shin_R', 10],
]
/** Floats per part in a ragdoll's pose: position, then rotation x, y, z, w. */
export const RAGDOLL_POSE = 7
/** Seconds over which getting up eases out of the pose the ragdoll left. */
export const GETUP_BLEND = 0.3

/** A figure handed to a ragdoll: each bone it drives, the part it rides and its offset from that part, and which way the chest faced, as the chest sees it. */
export interface Carried {
  bones: { bone: Node; part: number; offset: Matrix4 }[]
  front: Vector3
}

const S = { at: new Vector3(), q: new Quaternion(), size: new Vector3(), matrix: new Matrix4(), one: new Vector3(1, 1, 1) }

/** Part `part` of ragdoll pose `pose` as a matrix, into `out`. */
export function partMatrix(pose: ArrayLike<number>, part: number, out = new Matrix4()): Matrix4 {
  const o = part * RAGDOLL_POSE
  return out.compose(S.at.set(pose[o]!, pose[o + 1]!, pose[o + 2]!), S.q.set(pose[o + 3]!, pose[o + 4]!, pose[o + 5]!, pose[o + 6]!), S.one)
}

/** `node`'s rotation in the world. */
export function worldRotation(node: Node): Quaternion {
  return node.getWorldQuaternion(new Quaternion())
}

/** Gives `bone` the world transform `world`, keeping its scale, and carries it to its children. */
export function setWorld(bone: Node, world: Matrix4) {
  const parent = bone.parent ? new Matrix4().fromArray(bone.parent.matrixWorld).invert() : new Matrix4()
  parent.multiply(world).decompose(S.at, S.q, S.size)
  bone.position.set(S.at.x, S.at.y, S.at.z)
  bone.quaternion.set(S.q.x, S.q.y, S.q.z, S.q.w)
  bone.updateWorldMatrix(false, true)
}

/**
 * What a ragdoll of figure `root` as it stands now is made of (`ClientSim.spawnRagdoll`): each part's
 * segment, six numbers from one joint to the next, and its right in the world, the way elbows and knees
 * bend. `headLength` is how far the head's segment runs along the head, metres; a missing bone is put at
 * `fallback`.
 */
export function ragdollSegments(root: Node, bones: ReadonlyMap<string, Node>, headLength: number, fallback: Vector3): { segments: Float32Array; side: [number, number, number] } {
  root.updateWorldMatrix(true, true)
  const segments = new Float32Array(RAGDOLL_SEGMENTS.length * 6)
  const a = new Vector3()
  const b = new Vector3()
  RAGDOLL_SEGMENTS.forEach(([from, to], i) => {
    const start = bones.get(from)
    if (start) start.getWorldPosition(a)
    else a.copy(fallback)
    const end = to === null ? null : bones.get(to)
    if (end) end.getWorldPosition(b)
    else if (start && to === null) start.localToWorld(b.set(0, headLength, 0))
    else b.copy(a).add(S.at.set(0, 0.2, 0))
    segments.set([a.x, a.y, a.z, b.x, b.y, b.z], i * 6)
  })
  // The model's right is its -X.
  const side = new Vector3(-1, 0, 0).applyQuaternion(worldRotation(root))
  return { segments, side: [side.x, side.y, side.z] }
}

/** Hands figure `root` to a ragdoll whose parts are at `pose`: each bone it drives, at its offset from its part. */
export function carry(root: Node, bones: ReadonlyMap<string, Node>, pose: ArrayLike<number>): Carried {
  root.updateWorldMatrix(true, true)
  const carried: Carried['bones'] = []
  for (const [name, part] of RAGDOLL_BONES) {
    const bone = bones.get(name)
    if (!bone) continue
    const offset = partMatrix(pose, part).invert().multiply(new Matrix4().fromArray(bone.matrixWorld))
    carried.push({ bone, part, offset })
  }
  // Which way the chest faces, as the chest sees it: whether it lands on its back or its belly.
  const chest = bones.get('chest') ?? root
  const front = new Vector3(0, 0, 1).applyQuaternion(worldRotation(root)).applyQuaternion(worldRotation(chest).invert())
  return { bones: carried, front }
}

/** Poses the bones `carried` as the ragdoll's parts are at `pose`. Whether the pose was whole. */
export function drive(carried: Carried, pose: ArrayLike<number>): boolean {
  if (pose.length < RAGDOLL_SEGMENTS.length * RAGDOLL_POSE) return false
  for (const { bone, part, offset } of carried.bones) setWorld(bone, partMatrix(pose, part, S.matrix).multiply(offset))
  return true
}

/**
 * As the ragdoll lets go of `carried`: each bone it drove as it was left, in `RAGDOLL_BONES`' order, and
 * whether the figure lies face up.
 */
export function letGo(root: Node, bones: ReadonlyMap<string, Node>, carried: Carried): { from: Matrix4[]; faceUp: boolean } {
  const from = carried.bones.map(({ bone }) => new Matrix4().fromArray(bone.matrixWorld))
  const chest = bones.get('chest') ?? root
  return { from, faceUp: carried.front.clone().applyQuaternion(worldRotation(chest)).y > 0 }
}

/**
 * Just up from a ragdoll, `time` seconds after it let go: eases each bone it drove out of where it was
 * left (`from`, from `letGo`) into the pose the clips have given it this frame.
 */
export function easeUp(root: Node, bones: ReadonlyMap<string, Node>, from: readonly Matrix4[], time: number) {
  if (time >= GETUP_BLEND) return
  const k = time / GETUP_BLEND
  const ease = k * k * (3 - 2 * k)
  root.updateWorldMatrix(true, true)
  const was = { at: new Vector3(), q: new Quaternion(), size: new Vector3() }
  const to = { at: new Vector3(), q: new Quaternion(), size: new Vector3() }
  RAGDOLL_BONES.forEach(([name], i) => {
    const bone = bones.get(name)
    const left = from[i]
    if (!bone || !left) return
    left.decompose(was.at, was.q, was.size)
    new Matrix4().fromArray(bone.matrixWorld).decompose(to.at, to.q, to.size)
    setWorld(bone, new Matrix4().compose(was.at.lerp(to.at, ease), was.q.slerp(to.q, ease), to.size))
  })
}
