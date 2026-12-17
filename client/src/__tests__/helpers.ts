import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { Mesh, SkinnedMesh, type Node, type XYZ, Matrix4, Vector3 } from '@ragnarok/engine'
import type { ModelFile } from '@/render/models'
import type { Crowd } from '@/render/character'
import init, { People } from '@/sim/wasm/sim'

/** An axis-aligned box, empty until a point is put in it. */
export class Box {
  readonly min = new Vector3(Infinity, Infinity, Infinity)
  readonly max = new Vector3(-Infinity, -Infinity, -Infinity)

  expandByPoint(point: XYZ): this {
    this.min.min(point)
    this.max.max(point)
    return this
  }

  getCenter(out: Vector3) {
    return out.addVectors(this.min, this.max).multiplyScalar(0.5)
  }

  getSize(out: Vector3) {
    return out.subVectors(this.max, this.min)
  }
}

/** The axis-aligned box around every vertex under `root`, with skinned meshes posed by their bones. */
export function boxOf(root: Node): Box {
  root.updateMatrixWorld(true)
  const box = new Box()
  const v = new Vector3()
  const world = new Matrix4()
  const bone = new Matrix4()
  const inverse = new Matrix4()
  const sum = new Vector3()
  root.traverse((node) => {
    if (!(node instanceof Mesh) || !node.visible) return
    const { positions, joints, weights } = node.geometry
    const count = positions.length / 3
    if (node instanceof SkinnedMesh && joints && weights) {
      // The bones need not be under `root`: brought up to date as the renderer does before it draws.
      for (const bone of node.skeleton.bones) bone.updateWorldMatrix(true, false)
      for (let i = 0; i < count; i++) {
        sum.set(0, 0, 0)
        for (let k = 0; k < 4; k++) {
          const w = weights[i * 4 + k]!
          if (w === 0) continue
          const j = joints[i * 4 + k]!
          bone.fromArray(node.skeleton.bones[j]!.matrixWorld).multiply(inverse.fromArray(node.skeleton.inverseBind, j * 16))
          sum.add(v.fromArray(positions, i * 3).applyMatrix4(bone).multiplyScalar(w))
        }
        box.expandByPoint(sum)
      }
    } else {
      world.fromArray(node.matrixWorld)
      for (let i = 0; i < count; i++) box.expandByPoint(v.fromArray(positions, i * 3).applyMatrix4(world))
    }
  })
  return box
}

/** Whether `node` is part of a pilot's cockpit, which is drawn only for the pilot (`render/cockpit.ts`). */
export function inCockpit(node: Node): boolean {
  for (let at: Node | null = node; at; at = at.parent) if (at.name === 'cockpit') return true
  return false
}

/** The triangles under `root`. */
export function triangleCount(root: Node): number {
  let count = 0
  root.traverse((node) => {
    if (node instanceof Mesh) count += node.geometry.indexCount / 3
  })
  return count
}

/** The triangles under `root` that are drawn: none under a node that is hidden. */
export function drawnTriangleCount(root: Node): number {
  if (!root.visible) return 0
  let count = root instanceof Mesh ? root.geometry.indexCount / 3 : 0
  for (const child of root.children) count += drawnTriangleCount(child)
  return count
}

/** Reads each of `models` from `public/models`, as the game loads them before it draws anything. */
export function readModels(...models: ModelFile[]) {
  for (const model of models) {
    const bytes = readFileSync(resolve(process.cwd(), `public/models/${model.file}.glb`))
    // A copy made here, so it is an ArrayBuffer of the realm the loader checks against.
    const copy = new Uint8Array(bytes.length)
    copy.set(bytes)
    model.read(copy.buffer)
  }
}

/**
 * Gives `crowd` the people in the WASM (`Crowd.posed`), which every character moves and is posed by:
 * call once its model is in (`asset` or `use`), before any character is made.
 */
export async function posed(crowd: Crowd): Promise<Crowd> {
  const { memory } = await init()
  crowd.posed(People, memory)
  return crowd
}
