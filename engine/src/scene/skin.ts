import type { Geometry } from './geometry'
import type { Material } from './material'
import { Mesh } from './mesh'
import type { Node } from './node'

/** The bones a skinned mesh follows, and each bone's inverse bind matrix (column-major, 16 floats each). */
export class Skeleton {
  constructor(public bones: Node[], readonly inverseBind: Float32Array) {}

  /** The same skeleton on other bones: those `map` takes these bones to. */
  remap(map: Map<Node, Node>): Skeleton {
    return new Skeleton(this.bones.map((bone) => map.get(bone) ?? bone), this.inverseBind)
  }
}

/**
 * The bones of many instances at once, for an `InstancedMesh` whose geometry is skinned (`joints` and
 * `weights`): instance `i` is moved by matrices `i * boneCount` to `(i + 1) * boneCount - 1`, each a
 * skinning matrix (bone × inverse bind) in world space, as a `SkinnedMesh`'s are. Instanced meshes that
 * share one skin share its bones: a crowd split by material is posed once, and a mesh not every one of
 * them shows says which of the skin's instances each of its own follows (`InstancedMesh.skinSlots`).
 * Each instance's own matrix (`InstancedMesh.matrices`) then only places its bounds, for culling and
 * levels of detail, so its bounds must hold every pose: scale the instance matrix, or set
 * `Geometry.bounds` by hand.
 */
export class InstanceSkin {
  /** The matrices, `boneCount × 16` numbers an instance, unless `source` gives them. */
  readonly matrices: Float32Array
  /**
   * Where the matrices are read from instead of `matrices`, or null: asked each time they are read, so
   * it can hand out a view of memory something else writes them into and may move (the far crowd's
   * poses in the WASM, whose memory growing empties every view taken of it before,
   * `client/src/render/people.ts`).
   */
  source: (() => Float32Array) | null = null
  /** How many instances are posed: the bones of the first `count` are uploaded. */
  count = 0
  /** Bumped by `needsUpdate`, so the renderer uploads the bones again. */
  version = 0

  constructor(readonly boneCount: number, readonly capacity: number) {
    this.matrices = new Float32Array(boneCount * capacity * 16)
  }

  /** The matrices as they are now: `source`'s, or `matrices`. */
  current(): Float32Array {
    return this.source ? this.source() : this.matrices
  }

  /** Call after changing `matrices`. */
  needsUpdate() {
    this.version++
  }
}

/**
 * A mesh deformed by a skeleton: each vertex is moved by up to four bones. Its own transform is ignored
 * for drawing (the bones are in world space), as glTF specifies; it still places the mesh for culling.
 */
export class SkinnedMesh extends Mesh {
  /**
   * Bones, by index in the skeleton, whose part of the mesh the camera does not see: 1 hides a bone, 0
   * shows it. A vertex that mostly follows hidden bones is drawn at the eye, so every triangle it is
   * part of is seen edge on and covers nothing. The shadow passes and the mirror image still draw it
   * all: a body seen from its own eyes keeps its shadow and reflection. Null shows every bone.
   */
  hiddenBones: Uint8Array | null = null

  constructor(geometry: Geometry, material: Material, public skeleton: Skeleton) {
    super(geometry, material)
  }

  protected override cloneSelf(): Node {
    const copy = new SkinnedMesh(this.geometry, this.material, this.skeleton)
    copy.castShadow = this.castShadow
    copy.receiveShadow = this.receiveShadow
    copy.renderOrder = this.renderOrder
    copy.frustumCulled = this.frustumCulled
    copy.tint.set(this.tint)
    copy.hiddenBones = this.hiddenBones
    return copy
  }

  protected override afterClone(map: Map<Node, Node>) {
    this.skeleton = this.skeleton.remap(map)
  }
}
