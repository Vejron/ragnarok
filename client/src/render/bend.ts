import { Vector3 } from '@ragnarok/engine'

const scratch = { along: new Vector3(), side: new Vector3() }

/**
 * Two-bone IK: where the joint between a bone `a` long from `root` and one `b` long to `target` is,
 * bent towards `pole`. A target out of the bones' reach is brought to the end of it, and `end` is
 * where the second bone then ends. The ape's arms are bent by it; a Titan's limbs are bent by the
 * same IK in Rust (`shared::vehicles::titan::bend`, held to this by `titan-bend.fixture.json`).
 */
export function bend(root: Vector3, target: Vector3, a: number, b: number, pole: Vector3, joint: Vector3, end: Vector3) {
  const { along, side } = scratch
  along.subVectors(target, root)
  const reach = Math.min(Math.max(along.length(), Math.abs(a - b) + 0.01), a + b - 0.01)
  if (along.lengthSq() < 1e-8) along.set(0, -1, 0)
  along.normalize()
  // How far along the line the joint is, and how far off it.
  const foot = (a * a - b * b + reach * reach) / (2 * reach)
  const off = Math.sqrt(Math.max(0, a * a - foot * foot))
  side.copy(pole).addScaledVector(along, -pole.dot(along))
  if (side.lengthSq() < 1e-6) side.set(1, 0, 0).addScaledVector(along, -along.x)
  side.normalize()
  joint.copy(root).addScaledVector(along, foot).addScaledVector(side, off)
  end.copy(root).addScaledVector(along, reach)
}
