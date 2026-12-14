import type { ClientSim, People as WasmPeople, Tell } from '@/sim/wasm/sim'
import type { GunHandling } from '@/vehicleaudio'

/** How many numbers an op laid on the bones is, as `client_core::figure::far` has them: what it is and four numbers of its own. */
export const OP = 5
/** A slot drawn: its soldier's key, or -1, and its model's matrix, 16 numbers. */
const PLACED = 17
/** A joint's place in its parent: x, y, z, its turn x, y, z, w, and its scale x, y, z. */
export const LOCAL = 10
/** The ops the bones keep (`far::SCALE` and `far::PLACE`): a scale and a place, laid on again once `pull` lets go of them. */
export const OP_SCALE = 3
export const OP_PLACE = 4
/**
 * What is seen of a soldier, written before each `update` and `seat` (`people.rs`'s `SEEN`), and where
 * each number of what comes back of it is (`people.rs`'s `news`), which a Rust test reads here.
 */
const SEEN = 20
/** 0 on foot, 1 in a seat. */
const SEEN_SEATED = 0
/** On foot: the capsule's centre x, y, z; yaw; vx, vz, vy; grounded; pitch; crouching, sliding, prone, the chute open, a frame skipped and a ragdoll's. */
const SEEN_AT = 1
const SEEN_YAW = 4
const SEEN_VX = 5
const SEEN_VZ = 6
const SEEN_VY = 7
const SEEN_GROUNDED = 8
const SEEN_PITCH = 9
const SEEN_CROUCHING = 10
const SEEN_SLIDING = 11
const SEEN_PRONE = 12
const SEEN_CHUTE = 13
const SEEN_SKIP = 14
/** In a seat: the head x, y, z; the vehicle's turn x, y, z, w; yaw and pitch; standing; a frame skipped; a door, its step, side and spot x, y, z. */
const SEEN_HEAD = 1
const SEEN_ROTATION = 4
const SEEN_SEAT_YAW = 8
const SEEN_SEAT_PITCH = 9
const SEEN_STANDING = 10
const SEEN_SEAT_SKIP = 11
const SEEN_DOOR = 12
const SEEN_DOOR_STEP = 13
const SEEN_DOOR_SIDE = 14
const SEEN_DOOR_SPOT = 15
const SEEN_DT = 19
export const NEWS_OFFSET = 0
export const NEWS_ORIENTATION = 3
export const NEWS_RAISED = 7
export const NEWS_READY = 8
/** The item in hand, the magazine in the gun, a loose one, a club, a disc, the skis, the poles, a pack and a parcel shown, 1 or 0 each. */
export const NEWS_SHOWN = 9
export const NEWS_PACK_Y = 18
export const NEWS_PARCEL_Z = 19
export const NEWS_ARMS_ONLY = 20
export const NEWS_HERRING = 21
export const NEWS_SKI_RISE = 22
export const NEWS_CROUCH = 23
export const NEWS_PHASE = 24
/** How much the double poling, striding and climbing clips count, three numbers. */
export const NEWS_POLES = 25
export const NEWS_RELOAD = 28
export const NEWS_RISING = 29
export const NEWS_DT = 30
export const NEWS_OPS = 31
export const NEWS_STEPS = 32
export const NEWS_HANDLINGS = 33
/** How far the feet lowered the model this frame, metres (0 or less), laid on in the WASM near the camera: added to its y after `NEWS_OFFSET`. */
export const NEWS_LOWERED = 34
export const NEWS_STEP = 35
export const NEWS_HANDLING = 43
/** What a ragdoll does with it as it is posed: 0 nothing, 2 one moves it, 3 it lies dead as one left it (`DOLL_*`). */
export const NEWS_HELD = 51
/** 1 if the pose was made for its own bones (`boneLocals`), 0 if into the far crowd's skin. */
export const NEWS_BONES = 52
/** Of a body a ragdoll moves (`doll`): where its model stands x, y, z, how it is turned x, y, z, w, and where its pelvis is x, y, z. */
export const NEWS_DOLL_AT = 53
export const NEWS_DOLL_TURN = 56
export const NEWS_DOLL_PELVIS = 60
const NEWS_LEN = 63
/** What a ragdoll does with a soldier or an ape (`People.doll`): nothing, one made this frame moves it, one moves it, it lies dead as one left it. */
export const DOLL_NONE = 0
export const DOLL_MADE = 1
export const DOLL_MOVING = 2
export const DOLL_LYING = 3
/** Added to an ape's key for its ragdoll, so it is never a soldier's (`people.rs`'s `APE`). */
export const APE_KEY = 1073741824
/** The most ops written for a soldier's bones a frame. */
const BONE_OPS = 96
/** The gun's sounds by their codes in the news (`Handling`'s order). */
export const HANDLINGS: readonly GunHandling[] = ['mag_out', 'mag_in', 'rack', 'release', 'shell', 'pump', 'cylinder_out', 'cylinder_in']

/**
 * The people in the WASM (PEOPLE.md, PEOPLE.md#the-far-crowd, `sim-wasm`'s `People`): every soldier's gait
 * (`client_core::figure::gait`) and pose. A `Character` tells it what it is doing (`tell`) and what is
 * seen of it each frame (`update`, `seat`), and reads back what came of it (`news`): its pose for its
 * own bones (`boneLocals` and `boneOps`), near the camera with the runtime layer on it
 * (`client_core::figure::ik`, on the ground `setGround` gives), or, far off, nothing, for it is posed
 * into the skin kept by its key. When the far crowd draws (`frame`), the WASM writes each drawn soldier's matrices in the
 * world into its own memory, which the far crowd's skin is a view of (`out`).
 *
 * Its memory may grow at any call into the module, which leaves every view of it empty: each view is
 * taken again when that has happened.
 */
export class People {
  /** How many joints a soldier has. */
  readonly joints: number
  /** How many soldiers can be drawn at once. */
  readonly capacity: number
  private places: Float32Array
  private outView: Float32Array
  private seenView: Float64Array
  private newsView: Float64Array
  private localsView: Float32Array
  private opsView: Float32Array
  private apeLocalsView: Float32Array | null = null
  private names: string[] | null = null
  private readonly free: number[] = []
  private keys = 0
  private disposed = false

  constructor(private readonly wasm: WasmPeople, private readonly memory: WebAssembly.Memory, capacity: number) {
    this.joints = wasm.joints()
    this.capacity = capacity
    this.places = this.view(wasm.placesPtr(), capacity * PLACED)
    this.outView = this.view(wasm.outPtr(), capacity * this.joints * 16)
    this.seenView = new Float64Array(memory.buffer, wasm.seenPtr(), SEEN)
    this.newsView = new Float64Array(memory.buffer, wasm.newsPtr(), NEWS_LEN)
    this.localsView = this.view(wasm.localsPtr(), this.joints * LOCAL)
    this.opsView = this.view(wasm.opsPtr(), BONE_OPS * OP)
  }

  /**
   * Poses for the soldier's model `glb` (the bytes of `player.glb`), drawing as many as `capacity` at
   * once. Only its skeleton and clips are handed to the WASM (`rigOnly`).
   */
  static create(make: new (glb: Uint8Array, capacity: number) => WasmPeople, memory: WebAssembly.Memory, glb: Uint8Array, capacity: number): People {
    return new People(new make(rigOnly(glb), capacity), memory, capacity)
  }

  private view(at: number, length: number) {
    return new Float32Array(this.memory.buffer, at, length)
  }

  /**
   * The views of the module's memory, taken again if it has grown. Growing empties every view of the
   * memory before, which is cheaper to ask of a view than whether its buffer is the memory's now.
   */
  private fresh() {
    if (this.places.length !== 0) return
    this.places = this.view(this.wasm.placesPtr(), this.capacity * PLACED)
    this.outView = this.view(this.wasm.outPtr(), this.capacity * this.joints * 16)
    this.seenView = new Float64Array(this.memory.buffer, this.wasm.seenPtr(), SEEN)
    this.newsView = new Float64Array(this.memory.buffer, this.wasm.newsPtr(), NEWS_LEN)
    this.localsView = this.view(this.wasm.localsPtr(), this.joints * LOCAL)
    this.opsView = this.view(this.wasm.opsPtr(), BONE_OPS * OP)
    if (this.apeLocalsView) this.apeLocalsView = this.view(this.wasm.apeLocalsPtr(), this.wasm.apeJoints() * LOCAL)
  }

  /** The index of joint `name`, or -1. */
  joint(name: string): number {
    return this.wasm.joint(name)
  }

  /** A key for a new soldier, kept until `release`. */
  key(): number {
    return this.free.pop() ?? this.keys++
  }

  /** Forgets the soldier of `key`, its pose and its gait, and frees the key. */
  release(key: number) {
    if (this.disposed) return
    this.wasm.forget(key, true)
    this.free.push(key)
  }

  /** Soldier `id`'s gait is here from now on, by `key` (`key`), begun as it is first seen. The news is of it as it starts. */
  add(key: number, id: number) {
    this.wasm.add(key, id)
  }

  /** Tells soldier `key` `what` (`Tell`), with its numbers (NaN for one left out); what it gives back. The news is of it after. */
  tell(key: number, what: Tell, a = 0, b = 0, c = 0, d = 0): number {
    return this.wasm.tell(key, what, a, b, c, d)
  }

  /**
   * Moves soldier `key` on, on foot, to what is seen of it (`Character.update`'s arguments, `skip` a
   * frame skipped for distance). Whether it was posed: then,
   * with `bones`, its pose to draw on its bones is in `boneLocals` and the ops that made it in `boneOps`,
   * `near` the camera with the runtime layer on it (`client_core::figure::ik`), else it is posed for the
   * far crowd.
   */
  update(key: number, x: number, y: number, z: number, yaw: number, vx: number, vz: number, vy: number, grounded: boolean, pitch: number, crouching: boolean, sliding: boolean, prone: boolean, chute: boolean, skip: boolean, dt: number, bones: boolean, near: boolean): boolean {
    this.fresh()
    const s = this.seenView
    s[SEEN_SEATED] = 0
    s[SEEN_AT] = x
    s[SEEN_AT + 1] = y
    s[SEEN_AT + 2] = z
    s[SEEN_YAW] = yaw
    s[SEEN_VX] = vx
    s[SEEN_VZ] = vz
    s[SEEN_VY] = vy
    s[SEEN_GROUNDED] = grounded ? 1 : 0
    s[SEEN_PITCH] = pitch
    s[SEEN_CROUCHING] = crouching ? 1 : 0
    s[SEEN_SLIDING] = sliding ? 1 : 0
    s[SEEN_PRONE] = prone ? 1 : 0
    s[SEEN_CHUTE] = chute ? 1 : 0
    s[SEEN_SKIP] = skip ? 1 : 0
    s[SEEN_DT] = dt
    return this.wasm.update(key, bones, near)
  }

  /**
   * Moves soldier `key` on in a seat: its head at (x, y, z), the vehicle turned by `rotation`, aiming at
   * `yaw` and `pitch`, standing in the seat or not, getting out by `door` or not. As `update` otherwise.
   */
  seat(key: number, x: number, y: number, z: number, rotation: { x: number; y: number; z: number; w: number }, yaw: number, pitch: number, standing: boolean, skip: boolean, door: { step: number; side: number; spot: { x: number; y: number; z: number } } | null, dt: number, bones: boolean, near: boolean): boolean {
    this.fresh()
    const s = this.seenView
    s[SEEN_SEATED] = 1
    s[SEEN_HEAD] = x
    s[SEEN_HEAD + 1] = y
    s[SEEN_HEAD + 2] = z
    s[SEEN_ROTATION] = rotation.x
    s[SEEN_ROTATION + 1] = rotation.y
    s[SEEN_ROTATION + 2] = rotation.z
    s[SEEN_ROTATION + 3] = rotation.w
    s[SEEN_SEAT_YAW] = yaw
    s[SEEN_SEAT_PITCH] = pitch
    s[SEEN_STANDING] = standing ? 1 : 0
    s[SEEN_SEAT_SKIP] = skip ? 1 : 0
    s[SEEN_DOOR] = door ? 1 : 0
    s[SEEN_DOOR_STEP] = door?.step ?? 0
    s[SEEN_DOOR_SIDE] = door?.side ?? 0
    s[SEEN_DOOR_SPOT] = door?.spot.x ?? 0
    s[SEEN_DOOR_SPOT + 1] = door?.spot.y ?? 0
    s[SEEN_DOOR_SPOT + 2] = door?.spot.z ?? 0
    s[SEEN_DT] = dt
    return this.wasm.update(key, bones, near)
  }

  /**
   * Soldier `key` is seen this frame as far as ragdolls go (SOLDIER.md#knockdown): knocked `down` or `dead`,
   * where the server has it (`x`, `y`, `z`), how it moves as a knockdown or death starts (`Motion`'s
   * knock and vy) and the limbs it has lost. Told for every soldier drawn, before `ragdolls`.
   */
  fallen(key: number, down: boolean, dead: boolean, x: number, y: number, z: number, vx: number, vy: number, vz: number, lost: number) {
    this.wasm.fallen(key, down, dead, x, y, z, vx, vy, vz, lost)
  }

  /** Ape `key` is seen this frame as far as ragdolls go, as `fallen`; `intact` while it is drawn. */
  apeFallen(key: number, intact: boolean, down: boolean, dead: boolean, x: number, y: number, z: number, vx: number, vy: number, vz: number) {
    this.wasm.apeFallen(key, intact, down, dead, x, y, z, vx, vy, vz)
  }

  /** Soldier `key` was killed in `style` (`DEATH_*`), the blow going towards `yaw` (0 faces -Z) at `power` m/s: its ragdoll is thrown by it. */
  kill(key: number, style: number, yaw: number, power: number) {
    this.wasm.kill(key, style, yaw, power)
  }

  /**
   * Brings the ragdolls into line with those seen this frame (`fallen`) and runs them on by `dt` among
   * the scenery of `sim`, the camera at `eye`; with no `sim` (the physics is not up yet) every death is
   * laid. How many move.
   */
  ragdolls(sim: ClientSim | null, eye: readonly number[], dt: number): number {
    return sim ? this.wasm.ragdolls(sim, eye[0]!, eye[1]!, eye[2]!, dt) : this.wasm.ragdollsAlone(eye[0]!, eye[1]!, eye[2]!, dt)
  }

  /**
   * What a ragdoll does with soldier `key` (or ape, `APE_KEY` added) after `ragdolls` (`DOLL_*`): one
   * that moves it has its pose in `boneLocals` (an ape's in `apeLocals`) and where it stands in the news
   * (`NEWS_DOLL_*`).
   */
  doll(key: number): number {
    return this.wasm.doll(key)
  }

  /** What a ragdoll does with soldier `key` (or ape, `APE_KEY` added) now: `DOLL_NONE`, `DOLL_MOVING` or `DOLL_LYING`. */
  held(key: number): number {
    return this.wasm.held(key)
  }

  /** Lets every ragdoll go: a new world. */
  clearRagdolls() {
    this.wasm.clearRagdolls()
  }

  /** The apes' rig, from the bytes of `ape.glb`, so their ragdolls can be made: the names of its joints, in its order. */
  setApe(glb: Uint8Array): string[] {
    this.wasm.setApe(rigOnly(glb))
    this.apeLocalsView = this.view(this.wasm.apeLocalsPtr(), this.wasm.apeJoints() * LOCAL)
    return Array.from({ length: this.wasm.apeJoints() }, (_, i) => this.wasm.apeJoint(i))
  }

  /** A ragdoll's pose of the ape last asked of (`doll`), `LOCAL` numbers a joint of its rig. */
  apeLocals(): Float32Array {
    this.fresh()
    return this.apeLocalsView!
  }

  /** Ape `key`'s pose as drawn now, upright, its model at `at` turned by `turn`: what a ragdoll is made of. */
  apePose(key: number, at: { x: number; y: number; z: number }, turn: { x: number; y: number; z: number; w: number }, locals: Float32Array) {
    this.wasm.apePose(key, at.x, at.y, at.z, turn.x, turn.y, turn.z, turn.w, locals)
  }

  /** Eases ape `key`'s pose `locals`, just up from a ragdoll, out of how the ragdoll left it. Whether it is easing. */
  apeEase(key: number, at: { x: number; y: number; z: number }, turn: { x: number; y: number; z: number; w: number }, locals: Float32Array): boolean {
    return this.wasm.apeEase(key, at.x, at.y, at.z, turn.x, turn.y, turn.z, turn.w, locals)
  }

  /** Ape `key` respawned, or (`forgetApe`) is gone. */
  apeRespawned(key: number) {
    this.wasm.apeRespawned(key)
  }

  forgetApe(key: number) {
    if (!this.disposed) this.wasm.forgetApe(key)
  }

  /** Lets go of everything soldier `key`'s runtime layer in the WASM holds: a ragdoll has its bones, it lies dead, or it is not drawn. */
  unlayer(key: number) {
    this.wasm.unlayer(key)
  }

  /** The terrain's height under (x, z) the near soldiers' feet are stood on, NaN where it is not known; null where nothing is. */
  setGround(ground: ((x: number, z: number) => number) | null) {
    this.wasm.setGround(ground ? { at: ground } : undefined)
  }

  /** What came of the last `update`, `seat` or `tell` (`NEWS_*`): read it before the next. */
  news(): Float64Array {
    this.fresh()
    return this.newsView
  }

  /** The pose for the bones of the soldier last posed with them, `LOCAL` numbers a joint: the one to draw. */
  boneLocals(): Float32Array {
    this.fresh()
    return this.localsView
  }

  /** What was laid on those bones after the squared trunk, `OP` numbers each, as many as the news says (`NEWS_OPS`). */
  boneOps(): Float32Array {
    this.fresh()
    return this.opsView
  }

  /** Soldier `key`'s clips as it last mixed them: each one's name, how far into it, seconds, how much it counts, and whether it is an overlay. For the specs. */
  drawn(key: number): { name: string; time: number; weight: number; over: boolean }[] {
    const names = (this.names ??= Array.from({ length: this.wasm.clips() }, (_, i) => this.wasm.clipName(i)))
    const out = new Float64Array(4 * 256)
    const count = Math.min(this.wasm.drawn(key, out), 256)
    return Array.from({ length: count }, (_, i) => ({ name: names[out[i * 4]!]!, time: out[i * 4 + 1]!, weight: out[i * 4 + 2]!, over: out[i * 4 + 3] === 1 }))
  }

  /** The weight of each clip in soldier `key`'s blend, by name (the overlays left out): for the specs and debugging. */
  weights(key: number): Map<string, number> {
    const names = (this.names ??= Array.from({ length: this.wasm.clips() }, (_, i) => this.wasm.clipName(i)))
    const weights = new Float64Array(names.length)
    this.wasm.weights(key, weights)
    const blend = new Map<string, number>()
    names.forEach((name, i) => {
      if (!OVERLAID.has(name)) blend.set(name, weights[i]!)
    })
    return blend
  }

  /** Soldier `key`'s pose as last posed for the far crowd, into `out` (`LOCAL` numbers a joint): false if it has none. */
  locals(key: number, out: Float32Array): boolean {
    return this.wasm.localsOf(key, out)
  }

  /** A buffer `locals` can fill. */
  localsBuffer(): Float32Array {
    return new Float32Array(this.joints * LOCAL)
  }

  /** Gives soldier `key` the skin `skin`, made on its own bones (bone × inverse bind from the model, 16 numbers a bone). */
  setSkinning(key: number, skin: Float32Array) {
    this.wasm.setSkinning(key, skin)
  }

  /** Slot `slot` this frame is soldier `key` (-1 for one whose matrices are written by hand), its model's matrix `model`. */
  place(slot: number, key: number, model: Float32Array | null) {
    this.fresh()
    const p = this.places
    const at = slot * PLACED
    p[at] = key
    if (model) p.set(model, at + 1)
  }

  /** The matrices of every slot, where the far crowd's skin reads them: a view taken again after any call into the module. */
  out(): Float32Array {
    this.fresh()
    return this.outView
  }

  /** Places the first `placed` slots in the world. */
  frame(placed: number) {
    this.wasm.frame(placed)
  }

  dispose() {
    if (this.disposed) return
    this.disposed = true
    this.wasm.free()
  }
}

/** The overlays, which a blend's weights leave out. */
const OVERLAID = new Set(['aim', 'pistol_aim', 'shoulder_aim', 'reload', 'reload_shell', 'pistol_reload'])

/** What a `.glb` file's description holds that `rigOnly` reads or writes. */
interface Gltf {
  nodes?: unknown[]
  skins?: { joints: number[]; inverseBindMatrices?: number }[]
  animations?: { samplers: { input: number; output: number }[] }[]
  accessors: { bufferView?: number; byteOffset?: number }[]
  bufferViews: { byteOffset?: number; byteLength: number; byteStride?: number }[]
}

/**
 * Of the binary glTF `glb`, only what the rig is read from (`Rig::from_glb`): its nodes, its first
 * skin, its clips and the numbers they hold, in a `.glb` of their own. The soldier's file is 10 MB,
 * nearly all of it meshes and pictures, and what is handed to the WASM is copied into its memory,
 * which never shrinks again: this is about 2 MB.
 */
export function rigOnly(glb: Uint8Array): Uint8Array {
  const words = new DataView(glb.buffer, glb.byteOffset, glb.byteLength)
  const jsonLength = words.getUint32(12, true)
  const json = JSON.parse(new TextDecoder().decode(glb.subarray(20, 20 + jsonLength))) as Gltf
  const binAt = 20 + jsonLength + 8
  const bin = glb.subarray(binAt, binAt + (binAt <= glb.byteLength ? words.getUint32(binAt - 8, true) : 0))
  // Each accessor the rig reads, and the views they lie in, laid end to end on four-byte bounds.
  const accessors: Gltf['accessors'] = []
  const views: Gltf['bufferViews'] = []
  const viewOf = new Map<number, number>()
  const parts: Uint8Array[] = []
  let length = 0
  const kept = new Map<number, number>()
  const keep = (index: number): number => {
    const known = kept.get(index)
    if (known !== undefined) return known
    const accessor = { ...json.accessors[index]! }
    const old = accessor.bufferView
    if (old !== undefined) {
      let view = viewOf.get(old)
      if (view === undefined) {
        const { byteOffset = 0, byteLength, byteStride } = json.bufferViews[old]!
        viewOf.set(old, (view = views.length))
        views.push({ byteOffset: length, byteLength, ...(byteStride ? { byteStride } : {}) })
        parts.push(bin.subarray(byteOffset, byteOffset + byteLength))
        length += (byteLength + 3) & ~3
      }
      accessor.bufferView = view
    }
    accessors.push(accessor)
    kept.set(index, accessors.length - 1)
    return accessors.length - 1
  }
  const skin = json.skins?.[0]
  const skins = skin ? [{ joints: skin.joints, ...(skin.inverseBindMatrices !== undefined ? { inverseBindMatrices: keep(skin.inverseBindMatrices) } : {}) }] : []
  const animations = (json.animations ?? []).map((animation) => ({ ...animation, samplers: animation.samplers.map((sampler) => ({ ...sampler, input: keep(sampler.input), output: keep(sampler.output) })) }))
  const description = new TextEncoder().encode(JSON.stringify({ asset: { version: '2.0' }, nodes: json.nodes, skins, animations, accessors, bufferViews: views, buffers: [{ byteLength: length }] }))
  const described = (description.length + 3) & ~3
  const out = new Uint8Array(12 + 8 + described + 8 + length)
  const head = new DataView(out.buffer)
  head.setUint32(0, 0x46546c67, true)
  head.setUint32(4, 2, true)
  head.setUint32(8, out.length, true)
  head.setUint32(12, described, true)
  head.setUint32(16, 0x4e4f534a, true)
  out.fill(0x20, 20, 20 + described)
  out.set(description, 20)
  head.setUint32(20 + described, length, true)
  head.setUint32(24 + described, 0x004e4942, true)
  let at = 28 + described
  for (const part of parts) {
    out.set(part, at)
    at += (part.length + 3) & ~3
  }
  return out
}
