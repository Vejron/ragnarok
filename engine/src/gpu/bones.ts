import type { Node } from '../scene/node'
import type { InstanceSkin, SkinnedMesh } from '../scene/skin'
import { RangeAllocator } from './allocator'

interface BoneSlot {
  first: number
  count: number
  /** The frame it was last drawn in, and written: once a frame however many passes draw it. */
  seen: number
}

/**
 * One skeleton's matrices as they are drawn: its bones, their inverse binds and which of them the
 * camera does not see. The meshes of one body (clones on one cloned skeleton, whose `Skeleton.remap`
 * gives each its own array of the same bones) agree on all three and share one, written once a frame.
 */
interface Pose extends BoneSlot {
  /** The bones of the mesh it was made for, to match other meshes against; written from each mesh's own. */
  bones: readonly Node[]
  /** Its first bone, which it is found by. */
  root: Node | undefined
  inverse: Float32Array
  hidden: Uint8Array | null
  /** Released by `sweep`: a mesh still pointing at it must find another. */
  freed: boolean
}

/** What a skinned mesh was last found to follow: its pose, and the arrays it was matched by. */
interface Follower {
  pose: Pose
  bones: readonly Node[]
  inverse: Float32Array
  hidden: Uint8Array | null
  seen: number
}

/** An instance skin's bones, and the skin's version last written. */
interface SkinSlot extends BoneSlot {
  version: number
}

/** Frames a skinned mesh may go undrawn before its bone matrices are freed. */
const RETAIN_FRAMES = 120

/**
 * Matrices between two ranges written in a frame below which they go up in one `writeBuffer`: up to
 * 4 KB more sent saves a call.
 */
const MERGE_GAP = 64

/**
 * The skinning matrices of every skinned mesh drawn this frame (bone world × inverse bind), in one
 * storage buffer, each with whether the camera sees its bone in the first column's w (`modelMatrix`).
 * Each skeleton keeps its slice across frames so its meshes' object records do not change; the
 * matrices themselves are rewritten every frame one of its meshes is drawn, and only what was written
 * goes up to the GPU. A body's meshes share their skeleton's slice; the instance skins (a crowd's
 * bones, large) are kept from the top of the table and the skeletons from the bottom, so the near
 * bodies' slices lie together and go up in few writes.
 */
export class BoneTable {
  buffer: GPUBuffer
  generation = 0
  /** Bytes sent to the GPU by the last `flush`, and in how many writes. */
  uploadedBytes = 0
  uploads = 0
  private data: Float32Array<ArrayBuffer>
  private readonly slots: RangeAllocator
  private readonly followers = new Map<SkinnedMesh, Follower>()
  private readonly poses = new Set<Pose>()
  /** The shared poses by their first bone, to find a mesh's among. */
  private readonly byRoot = new Map<Node | undefined, Pose[]>()
  private readonly skins = new Map<InstanceSkin, SkinSlot>()
  /** The ranges written this frame, first matrix and one past the last, in the order written. */
  private readonly starts: number[] = []
  private readonly ends: number[] = []
  private written = 0
  /** The table was made again larger: all of it goes up. */
  private full = false

  constructor(private readonly device: GPUDevice, capacity = 1024) {
    this.slots = new RangeAllocator(capacity)
    this.data = new Float32Array(capacity * 16)
    this.buffer = this.makeBuffer(capacity)
  }

  /** Writes the mesh's skinning matrices (once a frame for all meshes of its pose); returns the index of its first one. */
  sync(mesh: SkinnedMesh, frame: number): number {
    const skeleton = mesh.skeleton
    const bones = skeleton.bones
    const hidden = mesh.hiddenBones
    let f = this.followers.get(mesh)
    if (
      !f || f.pose.freed || f.pose.count !== bones.length ||
      f.bones !== bones || f.inverse !== skeleton.inverseBind || f.hidden !== hidden
    ) {
      f = { pose: this.find(bones, skeleton.inverseBind, hidden), bones, inverse: skeleton.inverseBind, hidden, seen: frame }
      this.followers.set(mesh, f)
    }
    f.seen = frame
    const pose = f.pose
    // Drawn in the shadow pass and the main pass alike, and by every mesh of the body: one write a frame.
    if (pose.seen === frame) return pose.first
    pose.seen = frame
    const inverse = skeleton.inverseBind
    const d = this.data
    for (let b = 0; b < bones.length; b++) {
      const a = bones[b]!.matrixWorld
      const o = (pose.first + b) * 16
      const io = b * 16
      for (let c = 0; c < 4; c++) {
        const b0 = inverse[io + c * 4]!, b1 = inverse[io + c * 4 + 1]!, b2 = inverse[io + c * 4 + 2]!, b3 = inverse[io + c * 4 + 3]!
        d[o + c * 4] = a[0]! * b0 + a[4]! * b1 + a[8]! * b2 + a[12]! * b3
        d[o + c * 4 + 1] = a[1]! * b0 + a[5]! * b1 + a[9]! * b2 + a[13]! * b3
        d[o + c * 4 + 2] = a[2]! * b0 + a[6]! * b1 + a[10]! * b2 + a[14]! * b3
        d[o + c * 4 + 3] = a[3]! * b0 + a[7]! * b1 + a[11]! * b2 + a[15]! * b3
      }
      // The first column's w, nought in an affine matrix, carries whether the camera sees the bone
      // (`SkinnedMesh.hiddenBones`): blended by the vertex's weights it is how much of the vertex is hidden.
      d[o + 3] = hidden?.[b] ? 1 : 0
    }
    this.mark(pose.first, bones.length)
    return pose.first
  }

  /**
   * Writes the bones of the first `count` instances of `skin` (`InstanceSkin.count`) (once a frame, and only when it has
   * changed); returns the index of its first one. Room is kept for all its instances.
   */
  syncSkin(skin: InstanceSkin, count: number, frame: number): number {
    const size = skin.boneCount * skin.capacity
    let slot = this.skins.get(skin)
    if (!slot) {
      slot = { first: this.alloc(size, true), count: size, seen: -1, version: -1 }
      this.skins.set(skin, slot)
    }
    if (slot.seen === frame) return slot.first
    slot.seen = frame
    if (slot.version === skin.version) return slot.first
    slot.version = skin.version
    const used = Math.min(count, skin.capacity) * skin.boneCount
    if (!used) return slot.first
    this.data.set(skin.current().subarray(0, used * 16), slot.first * 16)
    this.mark(slot.first, used)
    return slot.first
  }

  /** Sends what was written this frame to the GPU. */
  flush() {
    this.uploadedBytes = 0
    this.uploads = 0
    if (this.full) {
      this.write(0, this.slots.capacity)
    } else if (this.written) {
      // Sorted by where they start (by insertion: they come mostly in order, and are few), then
      // joined where they touch or nearly do.
      const starts = this.starts, ends = this.ends
      for (let i = 1; i < this.written; i++) {
        const s = starts[i]!, e = ends[i]!
        let j = i - 1
        while (j >= 0 && starts[j]! > s) {
          starts[j + 1] = starts[j]!
          ends[j + 1] = ends[j]!
          j--
        }
        starts[j + 1] = s
        ends[j + 1] = e
      }
      let a = starts[0]!, b = ends[0]!
      for (let i = 1; i < this.written; i++) {
        if (starts[i]! <= b + MERGE_GAP) {
          b = Math.max(b, ends[i]!)
        } else {
          this.write(a, b)
          a = starts[i]!
          b = ends[i]!
        }
      }
      this.write(a, b)
    }
    this.full = false
    this.written = 0
  }

  sweep(frame: number) {
    if (frame % 30) return
    for (const [mesh, f] of this.followers) if (frame - f.seen >= RETAIN_FRAMES) this.followers.delete(mesh)
    // A pose is seen whenever any of its meshes is, so it outlives the last of them.
    for (const pose of this.poses) if (frame - pose.seen >= RETAIN_FRAMES) this.free(pose)
    for (const [skin, slot] of this.skins) {
      if (frame - slot.seen < RETAIN_FRAMES) continue
      this.slots.release(slot.first, slot.count)
      this.skins.delete(skin)
    }
  }

  /** The shared pose these bones, inverse binds and hidden bones are drawn by, made if none is. */
  private find(bones: readonly Node[], inverse: Float32Array, hidden: Uint8Array | null): Pose {
    const root = bones[0]
    let list = this.byRoot.get(root)
    if (list) {
      for (const pose of list) {
        if (pose.inverse !== inverse || pose.hidden !== hidden || pose.count !== bones.length || pose.bones.length !== bones.length) continue
        let same = true
        for (let b = 1; b < bones.length && same; b++) same = pose.bones[b] === bones[b]
        if (same) return pose
      }
    } else {
      this.byRoot.set(root, (list = []))
    }
    const pose = { first: this.alloc(bones.length, false), count: bones.length, seen: -1, bones, root, inverse, hidden, freed: false }
    this.poses.add(pose)
    list.push(pose)
    return pose
  }

  private free(pose: Pose) {
    this.slots.release(pose.first, pose.count)
    this.poses.delete(pose)
    pose.freed = true
    const list = this.byRoot.get(pose.root)
    const i = list ? list.indexOf(pose) : -1
    if (i < 0) return
    list!.splice(i, 1)
    if (!list!.length) this.byRoot.delete(pose.root)
  }

  private mark(first: number, count: number) {
    this.starts[this.written] = first
    this.ends[this.written] = first + count
    this.written++
  }

  /** Sends matrices `from` to `to` (one past the last) to the GPU. */
  private write(from: number, to: number) {
    this.device.queue.writeBuffer(this.buffer, from * 64, this.data, from * 16, (to - from) * 16)
    this.uploadedBytes += (to - from) * 64
    this.uploads++
  }

  /** `count` matrices from the bottom, or from the top when `high`, the table made larger until they fit. */
  private alloc(count: number, high: boolean): number {
    let first = high ? this.slots.allocHigh(count) : this.slots.alloc(count)
    while (first < 0) {
      const capacity = Math.max(this.slots.capacity * 2, this.slots.capacity + count)
      const data = new Float32Array(capacity * 16)
      data.set(this.data)
      this.data = data
      this.slots.grow(capacity)
      this.buffer.destroy()
      this.buffer = this.makeBuffer(capacity)
      this.generation++
      this.full = true
      first = high ? this.slots.allocHigh(count) : this.slots.alloc(count)
    }
    return first
  }

  private makeBuffer(capacity: number) {
    return this.device.createBuffer({ label: 'bones', size: capacity * 64, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST })
  }
}
