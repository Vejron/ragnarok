import { RangeAllocator } from './allocator'
import type { Material } from '../scene/material'

/**
 * Floats per material record: colour vec4, emissive vec4 (w the rim light), params vec4u (y the wear, z the
 * gloss and w the weathering's seed, each a float's bits) and the uv offset vec4 (xy; zw spare). Matches
 * `Material` in common.wgsl.
 */
export const MATERIAL_FLOATS = 16
const MAT_LIT = 1
const MAT_VERTEX_COLORS = 2
const MAT_FOG = 4
const MAT_NORMAL_MAP = 8
const MAT_NORMAL_TONE = 16
const MAT_CRATERS = 32
const MAT_SNOW = 64
const MAT_MARSH = 128
const MAT_STONES = 256
const MAT_WORN = 512
const MAT_WALLS = 1024
const MAT_ASPHALT = 2048
const MAT_GROUND = 4096
const MAT_ROCK = 8192
const MAT_GLOW = 16384
const MAT_TERRAIN = 32768
const MAT_VESTS = 65536
const MAT_WEATHERED = 131072
const MAT_TANGENT_NORMALS = 262144
const MAT_GLASS = 524288
const MAT_SURFACE = 1048576
const MAT_MAP_CUSTOM = 2097152
const MAT_GRAIN = 4194304

interface MaterialSlot {
  index: number
  version: number
  /** The table it was allocated in: a slot from another (a lost device's) is ignored and the record rewritten. */
  owner: MaterialTable
}

/**
 * Every material's parameters, in one storage buffer indexed by the object record. Changing a material
 * rewrites its 64 bytes; nothing is rebound.
 */
export class MaterialTable {
  buffer: GPUBuffer
  /** Bumped when `buffer` is replaced, so bind groups holding it are rebuilt. */
  generation = 0
  private data: Float32Array<ArrayBuffer>
  private words: Uint32Array
  private readonly slots = new RangeAllocator(256)
  private dirtyMin = Infinity
  private dirtyMax = -1
  private readonly live = new Set<Material>()

  constructor(private readonly device: GPUDevice) {
    this.data = new Float32Array(256 * MATERIAL_FLOATS)
    this.words = new Uint32Array(this.data.buffer)
    this.buffer = this.makeBuffer(256)
  }

  /** The material's record index, uploading it first if it is new or changed. */
  sync(material: Material): number {
    let slot = material.gpu as MaterialSlot | undefined
    if (slot && slot.owner !== this) slot = undefined
    if (slot && slot.version === material.version) return slot.index
    if (!slot) {
      let index = this.slots.alloc(1)
      if (index < 0) {
        this.grow(this.slots.capacity * 2)
        index = this.slots.alloc(1)
      }
      slot = { index, version: -1, owner: this }
      material.gpu = slot
      this.live.add(material)
    }
    if (material.disposed) {
      // Disposed materials keep drawing as they were until their meshes go; the slot is freed by `collect`.
      slot.version = material.version
      return slot.index
    }
    slot.version = material.version
    this.writeRecord(slot.index, material)
    return slot.index
  }

  /** Frees the slots of disposed materials. Call once per frame, after drawing. */
  collect() {
    for (const material of this.live) {
      if (!material.disposed) continue
      const slot = material.gpu as MaterialSlot
      this.slots.release(slot.index, 1)
      material.gpu = undefined
      this.live.delete(material)
    }
  }

  /** Uploads the records changed since the last flush. */
  flush() {
    if (this.dirtyMax < 0) return
    const start = this.dirtyMin * MATERIAL_FLOATS
    const end = (this.dirtyMax + 1) * MATERIAL_FLOATS
    this.device.queue.writeBuffer(this.buffer, start * 4, this.data, start, end - start)
    this.dirtyMin = Infinity
    this.dirtyMax = -1
  }

  get count() {
    return this.live.size
  }

  private writeRecord(index: number, m: Material) {
    const f = index * MATERIAL_FLOATS
    this.data[f] = m.color.r
    this.data[f + 1] = m.color.g
    this.data[f + 2] = m.color.b
    this.data[f + 3] = m.opacity
    this.data[f + 4] = m.emissive.r
    this.data[f + 5] = m.emissive.g
    this.data[f + 6] = m.emissive.b
    this.data[f + 7] = m.rim
    this.words[f + 8] = (m.lit ? MAT_LIT : 0) | (m.vertexColors ? MAT_VERTEX_COLORS : 0) | (m.fog ? MAT_FOG : 0) | (m.normalMap ? MAT_NORMAL_MAP : 0) | (m.normalMap && m.normalMapTone ? MAT_NORMAL_TONE : 0) | (m.craters ? MAT_CRATERS : 0) | (m.snow ? MAT_SNOW : 0) | (m.normalMap && m.marsh ? MAT_MARSH : 0) | (m.stones ? MAT_STONES : 0) | (m.worn ? MAT_WORN : 0) | (m.walls ? MAT_WALLS : 0) | (m.asphalt ? MAT_ASPHALT : 0) | (m.ground ? MAT_GROUND : 0) | (m.stones && m.rock ? MAT_ROCK : 0) | (m.glow ? MAT_GLOW : 0) | (m.terrain ? MAT_TERRAIN : 0) | (m.vests ? MAT_VESTS : 0) | (m.weathering ? MAT_WEATHERED : 0) | (m.normalMap && m.tangentNormals ? MAT_TANGENT_NORMALS : 0) | (m.glass ? MAT_GLASS : 0) | (m.surface && m.normalMap ? MAT_SURFACE : 0) | (m.mapCustom ? MAT_MAP_CUSTOM : 0) | (m.grain ? MAT_GRAIN : 0)
    const w = m.weathering
    this.data[f + 9] = w ? w.wear : 0
    // A float in a word of the params: the shader takes it back with `bitcast`.
    this.data[f + 10] = m.gloss
    this.data[f + 11] = w ? w.seed : 0
    this.data[f + 12] = m.uvOffset[0]
    this.data[f + 13] = m.uvOffset[1]
    this.data[f + 14] = 0
    this.data[f + 15] = 0
    this.dirtyMin = Math.min(this.dirtyMin, index)
    this.dirtyMax = Math.max(this.dirtyMax, index)
  }

  private grow(capacity: number) {
    const data = new Float32Array(capacity * MATERIAL_FLOATS)
    data.set(this.data)
    this.data = data
    this.words = new Uint32Array(data.buffer)
    this.slots.grow(capacity)
    this.buffer.destroy()
    this.buffer = this.makeBuffer(capacity)
    this.generation++
    this.dirtyMin = 0
    this.dirtyMax = capacity - 1
  }

  private makeBuffer(capacity: number) {
    return this.device.createBuffer({
      label: 'materials',
      size: capacity * MATERIAL_FLOATS * 4,
      usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST,
    })
  }
}

