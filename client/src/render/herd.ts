import { Animator, Color, Geometry, Group, InstancedMesh, Mesh, SkinnedMesh, mat4, simplifyParts, type AnimationClip, type DetailLevel, type Node } from '@ragnarok/engine'
import { FarCrowd } from './far'

/**
 * Every animal of one kind, drawn together (docs/PEOPLE.md#herds). An animal has a handful of clips and no
 * layer, aim or limbs of its own over them, so each clip is baked once into every bone's skinning
 * matrix at `BAKE_FPS`, and an animal's pose is a weighted sum of its clips' nearest frames: no
 * skeleton, animator or clone of the model per animal. Matrices summed are not turns blended, though:
 * between two poses far apart (a walk and a gallop) a limb cuts the corner and shrinks. While no clip
 * has `SOLE` of the weight, the pose is made the slow way instead, on one model the herd keeps for it. They are all instances of the model's meshes
 * (`FarCrowd`), a draw a mesh for the whole herd, whatever its size. A rigid part riding on a bone (the
 * stag's antlers) has its place from the model baked with the bones, and is an instance of its own.
 * Further off each is drawn from coarser copies of the model (`LEVELS`), made when it loads.
 */

/** Frames a second each clip is baked at. */
export const BAKE_FPS = 30
/**
 * The coarser copies of the model an animal is drawn with further off: from how far, metres (scaled
 * by the renderer's `detail`), the share of the triangles kept at most, and the furthest the surface
 * may move, metres, which is about a pixel at that distance on a Retina laptop. Shadows are cast from
 * the first of them on (`SHADOW_LEVEL`).
 */
const LEVELS = [
  { from: 25, ratio: 0.5, error: 0.02 },
  { from: 60, ratio: 0.2, error: 0.06 },
  { from: 120, ratio: 0.08, error: 0.15 },
]
const SHADOW_LEVEL = 1

/** The most animals of a kind drawn at once. */
export const HERD_CAPACITY = 1024
/**
 * The share of the weight one clip must have for the pose to be summed from the baked matrices; short
 * of it (a cross-fade), the clips are blended on the herd's own model by its animator.
 */
const SOLE = 0.95

/** One clip baked: its length, seconds, its frames, and each frame's skinning matrices from the model (bone × 16). */
interface Baked {
  duration: number
  frames: number
  matrices: Float32Array
  /** Each frame's place of every rigid part from the model (part × 16). */
  parts: Float32Array
}

/** A clip of an animal's blend: its name, where it is, seconds, and how much it counts. */
export interface Playing {
  name: string
  time: number
  weight: number
}

export class Herd {
  readonly crowd: FarCrowd
  /** Everything it draws: the crowd's meshes and the rigid parts'. */
  readonly root = new Group()
  /** The bones of the model, 16 numbers each in a pose. */
  readonly bones: number
  /** The rigid parts on the model's bones, one instanced mesh each. */
  readonly parts: InstancedMesh[] = []
  private readonly baked = new Map<string, Baked>()
  /** How long a pose (`pose`) is: the bones' matrices, then the rigid parts'. */
  readonly poseSize: number
  private readonly place = mat4.create()
  /** The model the clips were baked on, kept to pose a cross-fade on (`SOLE`): its animator, bones and rigid parts. */
  private readonly body: Node
  private readonly animator: Animator
  private readonly skeleton: { bones: Node[]; inverseBind: Float32Array }
  private readonly rigid: Mesh[]
  private readonly skinning = mat4.create()
  private readonly rigidGeometries: Geometry[]
  /** Whether its coarser copies are made (`coarsen`); until then every animal is drawn whole. */
  coarse = false

  /** Bakes `clips` of `model`; each animal's bounds centred `up` above its feet and `radius` round, metres. */
  constructor(model: Node, clips: AnimationClip[], up: number, radius: number) {
    this.crowd = new FarCrowd(model, { capacity: HERD_CAPACITY, boundsUp: up, boundsRadius: radius })
    this.root.add(this.crowd.root)
    this.bones = this.crowd.boneCount
    const body = model.clone()
    let skinned: SkinnedMesh | null = null
    const rigid: Mesh[] = []
    body.traverse((node) => {
      if (!skinned && node instanceof SkinnedMesh) skinned = node
      else if (node instanceof Mesh && !(node instanceof SkinnedMesh)) rigid.push(node)
    })
    for (const part of rigid) {
      const mesh = new InstancedMesh(part.geometry, part.material, HERD_CAPACITY)
      mesh.castShadow = part.castShadow
      mesh.levels = []
      mesh.count = 0
      mesh.visible = false
      this.parts.push(mesh)
      this.root.add(mesh)
    }
    this.poseSize = (this.bones + rigid.length) * 16
    this.rigidGeometries = rigid.map((part) => part.geometry)
    const { bones, inverseBind } = (skinned as unknown as SkinnedMesh).skeleton
    const animator = new Animator(body, clips)
    this.body = body
    this.animator = animator
    this.skeleton = { bones, inverseBind }
    this.rigid = rigid
    for (const action of animator.actions.values()) {
      action.timeScale = 0
      action.weight = 0
    }
    const skinning = mat4.create()
    for (const clip of clips) {
      const action = animator.action(clip.name)!
      const duration = clip.duration || 1
      const frames = Math.max(2, Math.round(duration * BAKE_FPS) + 1)
      const matrices = new Float32Array(frames * this.bones * 16)
      const parts = new Float32Array(frames * rigid.length * 16)
      action.weight = 1
      for (let f = 0; f < frames; f++) {
        action.time = (duration * f) / (frames - 1)
        animator.apply()
        body.updateWorld(true)
        for (let b = 0; b < this.bones; b++) {
          mat4.multiply(skinning, bones[b]!.matrixWorld, inverseBind.subarray(b * 16, b * 16 + 16))
          matrices.set(skinning, (f * this.bones + b) * 16)
        }
        rigid.forEach((part, p) => parts.set(part.matrixWorld, (f * rigid.length + p) * 16))
      }
      action.weight = 0
      this.baked.set(clip.name, { duration, frames, matrices, parts })
    }
  }

  /**
   * Makes the coarser copies of the model's meshes (`LEVELS`) and has them drawn by distance: the skinned
   * parts made coarser together, as one surface, and each rigid part on its own. Some 25 ms of work a
   * model, so it is done after loading rather than in it (`loadAnimalModels`).
   */
  coarsen() {
    if (this.coarse) return
    this.coarse = true
    const rigid = this.rigidGeometries
    const skinned = this.crowd.geometries
    const levels = simplifyParts(skinned, LEVELS)
    skinned.forEach((_, i) => this.crowd.setLevels(i, levelsOf(levels.map((parts) => parts[i]!)), SHADOW_LEVEL))
    rigid.forEach((geometry, p) => {
      const mesh = this.parts[p]!
      mesh.levels = levelsOf(simplifyParts([geometry], LEVELS).map((parts) => parts[0]!))
      mesh.shadowLevel = SHADOW_LEVEL
    })
  }

  /** The clips baked. */
  get clips(): string[] {
    return [...this.baked.keys()]
  }

  /**
   * Writes the pose of `playing` into `out` (`poseSize` numbers, from the model): each clip between its
   * two nearest frames, summed by weight, the weights made to add up to one; the bones' skinning
   * matrices first, then the rigid parts' places. Times past a clip's end are held there; a looping
   * clip's time is given within it.
   */
  pose(playing: readonly Playing[], out: Float32Array) {
    out.fill(0, 0, this.poseSize)
    let total = 0
    let most = 0
    for (const { weight } of playing) {
      if (weight <= 0) continue
      total += weight
      most = Math.max(most, weight)
    }
    if (total <= 0) return
    if (most < SOLE * total) return this.blendSlowly(playing, out)
    const bones = this.bones * 16
    const parts = this.parts.length * 16
    for (const { name, time, weight } of playing) {
      const clip = this.baked.get(name)
      if (!clip || weight <= 0) continue
      const w = weight / total
      const along = (Math.min(Math.max(time, 0), clip.duration) / clip.duration) * (clip.frames - 1)
      const f0 = Math.min(clip.frames - 2, Math.floor(along))
      const t = along - f0
      const w0 = w * (1 - t)
      const w1 = w * t
      blend(out, 0, clip.matrices, f0 * bones, bones, w0, w1)
      blend(out, bones, clip.parts, f0 * parts, parts, w0, w1)
    }
  }

  /** A cross-fade: the clips blended by the animator on the herd's own model, and the pose read off it. */
  private blendSlowly(playing: readonly Playing[], out: Float32Array) {
    for (const action of this.animator.actions.values()) action.weight = 0
    for (const { name, time, weight } of playing) {
      const action = this.animator.action(name)
      if (!action || weight <= 0) continue
      action.weight = weight
      action.time = time
    }
    this.animator.apply()
    this.body.updateWorld(true)
    const { bones, inverseBind } = this.skeleton
    bones.forEach((bone, b) => {
      mat4.multiply(this.skinning, bone.matrixWorld, inverseBind.subarray(b * 16, b * 16 + 16))
      out.set(this.skinning, b * 16)
    })
    this.rigid.forEach((part, p) => out.set(part.matrixWorld, (bones.length + p) * 16))
  }

  /** Starts a frame: no rigid parts drawn yet. */
  private begin() {
    for (const mesh of this.parts) mesh.count = 0
  }

  /**
   * Draws an animal this frame: `model` is where it is in the world and `pose` its pose (`pose`).
   * Returns false once the herd is full. Called from its `drawFar`, inside `flush`.
   */
  draw(model: Float32Array, pose: Float32Array): boolean {
    if (!this.crowd.add(model, pose, this.shown, NO_COLOURS)) return false
    const place = this.place
    const at = this.bones * 16
    this.parts.forEach((mesh, p) => {
      mat4.multiply(place, model, pose.subarray(at + p * 16, at + p * 16 + 16))
      mesh.matrices.set(place, mesh.count++ * 16)
    })
    return true
  }

  /** Draws this frame's animals: asks every one in the crowd to add itself (`draw`). Once a frame, before rendering. */
  flush() {
    this.begin()
    this.crowd.flush()
    for (const mesh of this.parts) {
      mesh.visible = mesh.count > 0
      mesh.needsUpdate()
    }
  }

  /** Every skinned mesh of the model, by its index in the crowd: an animal shows them all. */
  private get shown(): readonly number[] {
    return (this.allShown ??= Array.from({ length: this.crowd.meshCount }, (_, i) => i))
  }

  private allShown: number[] | null = null

  dispose() {
    this.crowd.dispose()
    this.root.removeFromParent()
  }
}

/** The levels of a mesh from its coarser copies, in `LEVELS` order; a part with nothing left (an eye far off) draws nothing. */
function levelsOf(copies: (Geometry | null)[]): DetailLevel[] {
  return copies.map((geometry, i) => ({ geometry: geometry ?? NOTHING, from: LEVELS[i]!.from }))
}

/** A single triangle with no area: what a level draws of a part that has gone. */
const NOTHING = new Geometry({ positions: new Float32Array(9), joints: new Uint8Array(12), weights: new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]), indices: new Uint32Array([0, 1, 2]) })

/** No tints: an animal's meshes keep their own colours. */
const NO_COLOURS = [new Color(), new Color(), new Color()] as const

/** Adds `w0` of the `size` numbers at `from` in `source`, and `w1` of the `size` after them, into `out` at `at`. */
function blend(out: Float32Array, at: number, source: Float32Array, from: number, size: number, w0: number, w1: number) {
  const next = from + size
  for (let i = 0; i < size; i++) out[at + i] = out[at + i]! + source[from + i]! * w0 + source[next + i]! * w1
}
