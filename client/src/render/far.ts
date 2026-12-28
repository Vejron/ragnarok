import { Group, InstanceSkin, InstancedMesh, SkinnedMesh, mat4, type Color, type DetailLevel, type Geometry, type Material, type Node } from '@ragnarok/engine'
import type { People } from './people'
import { litMaterial } from './lit'
import { surfacedAs } from './models'

/**
 * The soldiers far from the camera, drawn together (docs/PEOPLE.md#the-far-crowd). Near the camera a `Character`
 * is its own skinned clone of the model, placed by the scene's walk over its fifty-odd nodes, its
 * bones sent to the GPU once for each of its meshes and each mesh drawn on its own. Past the runtime
 * layer's range (`LAYER_RANGE`) nothing is fitted to the ground or the gun, so the clone is taken out
 * of the scene and drawn here instead. A soldier's gait in the WASM (`poses`, people.ts) poses it
 * there and writes its bones' matrices in the world straight into the skin (`addPosed`); one whose
 * bones were posed here (a body lying still, or the first frame far off) has this work out their
 * skinning matrices in one flat pass over the skeleton (`pose`) and hands them to the WASM, and a
 * herd's are placed here (`add`). Every far soldier is an instance of each of
 * the model's meshes it shows, all following one `InstanceSkin`: a draw a mesh for the whole crowd,
 * and the bones sent once a soldier.
 */

/** The most soldiers drawn far at once; past it the rest are drawn as near ones are. */
export const FAR_CAPACITY = 512

/** How many a crowd draws, and its members' bounds: centred `boundsUp` above the model's origin and `boundsRadius` round, metres. */
export interface FarOptions {
  capacity: number
  boundsUp: number
  boundsRadius: number
}

/** What colours a mesh: its own vertex colours, or the soldier's outfit, gear or skin tint on them. */
const OWN = 0
const TINTED: Record<string, number> = { outfit: 1, uniform: 1, gear: 2, skin: 3 }

/**
 * A far soldier: as many as `FAR_CAPACITY`, its bounds centred 0.9 m above its model's origin and
 * reaching 2.2 m, enough for any pose, lying at full length, in a seat or climbing out of one.
 */
const SOLDIERS: FarOptions = { capacity: FAR_CAPACITY, boundsUp: 0.9, boundsRadius: 2.2 }

/** One member's part in a frame: what `FarCrowd.flush` asks of each. */
export interface FarFigure {
  /** Adds itself to the crowd for this frame (`FarCrowd.add`), if it is to be drawn. */
  drawFar(crowd: FarCrowd): void
}

/** The model's skeleton, read once: how each bone hangs from the one before it. */
interface Rig {
  /** Each bone's parent among the bones (earlier in the list), or -1 for one that hangs from the model. */
  parents: Int16Array
  /** For a bone that hangs from the model, the fixed transform from the model to its parent; else unused. */
  bases: Float32Array
  inverseBind: Float32Array
}

export class FarCrowd {
  readonly root = new Group()
  /** How many soldiers were drawn far in the last frame. */
  drawn = 0
  private readonly skin: InstanceSkin
  /** One instanced mesh for each of the model's skinned meshes, in the model's order. */
  private readonly meshes: InstancedMesh[] = []
  /** What colours each (`OWN` or a `TINTED` value). */
  private readonly tints: number[] = []
  private rigged: Rig | null = null
  private readonly members = new Set<FarFigure>()
  /**
   * The soldiers' poses in the WASM, whose memory the skin's matrices are then read from (its
   * `source`, a view taken again whenever it is read), written by it for those added by `addPosed` and
   * here for those added by `add`; null for a herd.
   */
  get poses(): People | null {
    return this.posed
  }

  set poses(poses: People | null) {
    this.posed = poses
    // Read where they are written, as late as the renderer reads them: the module's memory may grow at
    // any call into it between the flush and the frame being drawn, which empties a view taken sooner.
    // Without them the matrices go back to the skin's own array, not the memory of poses let go of.
    this.skin.source = poses ? () => poses.out() : null
  }

  private posed: People | null = null
  /** Each bone's transform from the model this pose, for `pose`. */
  private readonly world: Float32Array
  private readonly local = mat4.create()

  /**
   * Draws clones of `model`, every skinned mesh of which follows one skeleton. Soldiers by default
   * (`SOLDIERS`); a herd says how many and how big (herd.ts).
   */
  constructor(private readonly model: Node, private readonly options: FarOptions = SOLDIERS) {
    const skinned = skinnedMeshes(model)
    const skeleton = skinned[0]!.skeleton
    const bones = skeleton.bones.length
    const capacity = options.capacity
    this.world = new Float32Array(bones * 16)
    this.skin = new InstanceSkin(bones, capacity)
    const own = new Map<string, Material>()
    for (const source of skinned) {
      const tint = TINTED[source.material.name] ?? OWN
      // The tinted meshes get a white material of their own: each instance's colour is its soldier's.
      // Each keeps the model's textures: the atlas, the uniform's with its baked surface, or the one skin every far person wears.
      let material = source.material
      if (tint !== OWN) {
        material = own.get(source.material.name) ?? litMaterial({ vertexColors: true, color: 0xffffff, name: source.material.name, map: source.material.map, vests: source.material.vests, ...surfacedAs(source.material) })
        own.set(source.material.name, material)
      }
      const mesh = new InstancedMesh(source.geometry, material, capacity)
      mesh.skin = this.skin
      mesh.skinSlots = new Uint32Array(capacity)
      // Each soldier culled on its own, by the sphere its instance matrix places (`add`).
      mesh.levels = []
      mesh.castShadow = source.castShadow
      mesh.count = 0
      mesh.visible = false
      this.meshes.push(mesh)
      this.tints.push(tint)
      this.root.add(mesh)
    }
  }

  /** The model's skinned meshes in order, as `add` takes their indices; call on a clone of the model. */
  meshesOf(model: Node): SkinnedMesh[] {
    const meshes = skinnedMeshes(model)
    if (meshes.length !== this.meshes.length) throw new Error('not a clone of the far crowd’s model')
    return meshes
  }

  /** Draws `figure` here from the next frame on, until `leave`. */
  join(figure: FarFigure) {
    this.members.add(figure)
  }

  leave(figure: FarFigure) {
    this.members.delete(figure)
  }

  /** Whether there is room for one more. */
  get full() {
    return this.members.size >= this.options.capacity
  }

  /**
   * Works out the skinning matrices of a model's `bones` relative to the model, from each bone's own
   * position, rotation and scale as they were last posed, into `out`
   * (bone × inverse bind, 16 floats a bone).
   */
  pose(bones: readonly Node[], out: Float32Array) {
    const { parents, bases, inverseBind } = this.rig()
    const world = this.world
    const local = this.local
    for (let b = 0; b < bones.length; b++) {
      const bone = bones[b]!
      const p = bone.position, q = bone.quaternion, s = bone.scale
      mat4.compose(local, p.x, p.y, p.z, q.x, q.y, q.z, q.w, s.x, s.y, s.z)
      const parent = parents[b]!
      if (parent < 0) multiplyAt(world, b * 16, bases, b * 16, local, 0)
      else multiplyAt(world, b * 16, world, parent * 16, local, 0)
      multiplyAt(out, b * 16, world, b * 16, inverseBind, b * 16)
    }
  }

  /**
   * Adds a soldier for this frame: `model` is its model's matrix in the world, `skinning` its pose
   * (`pose`), `shown` the indices of the meshes it shows (`meshesOf`), and `colours` its outfit, gear
   * and skin. Returns false once the crowd is full.
   */
  add(model: Float32Array, skinning: Float32Array, shown: readonly number[], colours: readonly [Color, Color, Color]): boolean {
    const skin = this.skin
    if (skin.count >= skin.capacity) return false
    const slot = skin.count++
    const bones = skin.boneCount
    const out = skin.current()
    for (let b = 0; b < bones; b++) multiplyAt(out, (slot * bones + b) * 16, model, 0, skinning, b * 16)
    this.poses?.place(slot, -1, null)
    this.instance(slot, model, shown, colours)
    return true
  }

  /**
   * Adds a soldier posed in the WASM (`poses`) for this frame, its bones already worked out there by
   * its `key`: `model` is its model's matrix in the world, `shown` and `colours` as `add` takes them.
   * The WASM writes its matrices in the world when the crowd is flushed. Returns false once the crowd
   * is full, or without poses.
   */
  addPosed(key: number, model: Float32Array, shown: readonly number[], colours: readonly [Color, Color, Color]): boolean {
    const skin = this.skin
    if (!this.poses || skin.count >= skin.capacity) return false
    const slot = skin.count++
    this.poses.place(slot, key, model)
    this.instance(slot, model, shown, colours)
    return true
  }

  /** Slot `slot`'s instance of each mesh in `shown`: its bounds, placed by `model`, its skin slot and its colour. */
  private instance(slot: number, model: Float32Array, shown: readonly number[], colours: readonly [Color, Color, Color]) {
    // Its bounds: a sphere about the middle of the body, whichever way it is turned.
    const { boundsUp, boundsRadius } = this.options
    const cx = model[12]! + model[4]! * boundsUp
    const cy = model[13]! + model[5]! * boundsUp
    const cz = model[14]! + model[6]! * boundsUp
    for (const index of shown) {
      const mesh = this.meshes[index]!
      const i = mesh.count++
      // The instance matrix only places the bounds of a skinned instance: scaled so the geometry's
      // sphere becomes this one.
      const g = mesh.geometry.bounds
      const k = g.radius > 0 ? boundsRadius / g.radius : 1
      const m = mesh.matrices
      const o = i * 16
      m.fill(0, o, o + 16)
      m[o] = m[o + 5] = m[o + 10] = k
      m[o + 12] = cx - g.x * k
      m[o + 13] = cy - g.y * k
      m[o + 14] = cz - g.z * k
      m[o + 15] = 1
      mesh.skinSlots![i] = slot
      const tint = this.tints[index]!
      const c = mesh.colors
      if (tint === OWN) c.fill(1, i * 4, i * 4 + 4)
      else {
        const colour = colours[tint - 1]!
        c[i * 4] = colour.r
        c[i * 4 + 1] = colour.g
        c[i * 4 + 2] = colour.b
        c[i * 4 + 3] = 1
      }
    }
  }

  /** How the skeleton hangs together, read the first time a pose is worked out from bones (`pose`). */
  private rig(): Rig {
    if (this.rigged) return this.rigged
    const { bones, inverseBind } = skinnedMeshes(this.model)[0]!.skeleton
    return (this.rigged = rigOf(this.model, bones, inverseBind))
  }

  /** The geometry of each of the model's skinned meshes, in `add`'s order. */
  get geometries(): Geometry[] {
    return this.meshes.map((mesh) => mesh.geometry)
  }

  /**
   * Draws mesh `index` coarser further off (`InstancedMesh.levels`), and its shadow from `shadowLevel`.
   * A level's geometry must be skinned to the same skeleton.
   */
  setLevels(index: number, levels: DetailLevel[], shadowLevel: number) {
    const mesh = this.meshes[index]!
    mesh.levels = levels
    mesh.shadowLevel = shadowLevel
  }

  /** The number of the model's skinned meshes, as `add`'s `shown` counts them. */
  get meshCount() {
    return this.meshes.length
  }

  /** The number of bones a member's pose has (`add`'s `skinning` holds 16 numbers a bone). */
  get boneCount() {
    return this.skin.boneCount
  }

  /** Draws this frame's far soldiers: asks every member to add itself. Call once a frame, before rendering. */
  flush() {
    const poses = this.poses
    // With poses in the WASM, the matrices are written into its memory: `add` there, `addPosed` by it.
    this.skin.count = 0
    for (const mesh of this.meshes) mesh.count = 0
    for (const figure of this.members) figure.drawFar(this)
    poses?.frame(this.skin.count)
    this.drawn = this.skin.count
    this.skin.needsUpdate()
    for (const mesh of this.meshes) {
      mesh.visible = mesh.count > 0
      mesh.needsUpdate()
    }
  }

  dispose() {
    this.members.clear()
    const materials = new Set<Material>()
    this.meshes.forEach((mesh, i) => {
      if (this.tints[i] !== OWN) materials.add(mesh.material)
    })
    for (const material of materials) material.dispose()
    this.root.removeFromParent()
  }
}

/**
 * `out` from `o` = `a` from `ao` × `b` from `bo`: column-major 4×4 matrices within longer arrays, as
 * `mat4.multiply` but without a view of each, which a crowd's bones made by the hundred thousand a
 * second. `out` must not overlap either input.
 */
function multiplyAt(out: Float32Array, o: number, a: Float32Array, ao: number, b: Float32Array, bo: number) {
  const a00 = a[ao]!, a01 = a[ao + 1]!, a02 = a[ao + 2]!, a03 = a[ao + 3]!
  const a10 = a[ao + 4]!, a11 = a[ao + 5]!, a12 = a[ao + 6]!, a13 = a[ao + 7]!
  const a20 = a[ao + 8]!, a21 = a[ao + 9]!, a22 = a[ao + 10]!, a23 = a[ao + 11]!
  const a30 = a[ao + 12]!, a31 = a[ao + 13]!, a32 = a[ao + 14]!, a33 = a[ao + 15]!
  for (let c = 0; c < 4; c++) {
    const b0 = b[bo + c * 4]!, b1 = b[bo + c * 4 + 1]!, b2 = b[bo + c * 4 + 2]!, b3 = b[bo + c * 4 + 3]!
    out[o + c * 4] = a00 * b0 + a10 * b1 + a20 * b2 + a30 * b3
    out[o + c * 4 + 1] = a01 * b0 + a11 * b1 + a21 * b2 + a31 * b3
    out[o + c * 4 + 2] = a02 * b0 + a12 * b1 + a22 * b2 + a32 * b3
    out[o + c * 4 + 3] = a03 * b0 + a13 * b1 + a23 * b2 + a33 * b3
  }
}

function skinnedMeshes(model: Node): SkinnedMesh[] {
  const meshes: SkinnedMesh[] = []
  model.traverse((node) => {
    if (node instanceof SkinnedMesh) meshes.push(node)
  })
  return meshes
}

/** Reads how the skeleton hangs together. The bones must come parents first, as glTF's usually do. */
function rigOf(model: Node, bones: readonly Node[], inverseBind: Float32Array): Rig {
  const index = new Map(bones.map((bone, i) => [bone, i]))
  const parents = new Int16Array(bones.length)
  const bases = new Float32Array(bones.length * 16)
  const local = mat4.create()
  bones.forEach((bone, b) => {
    const parent = bone.parent ? index.get(bone.parent) : undefined
    if (parent !== undefined) {
      if (parent >= b) throw new Error(`bone ${bone.name} comes before its parent`)
      parents[b] = parent
      return
    }
    parents[b] = -1
    // What lies between the model and this bone (an armature) does not move: its transforms, once.
    const base = mat4.create()
    for (let node = bone.parent; node && node !== model; node = node.parent) {
      const p = node.position, q = node.quaternion, s = node.scale
      mat4.compose(local, p.x, p.y, p.z, q.x, q.y, q.z, q.w, s.x, s.y, s.z)
      mat4.multiply(base, local, base)
    }
    bases.set(base, b * 16)
  })
  return { parents, bases, inverseBind }
}
