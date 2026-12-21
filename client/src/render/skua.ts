import { Group, type Node, Matrix4, Quaternion, Vector3 } from '@ragnarok/engine'
import { parsePaintedModel, unlitMaterial } from './models'
import { GLASSY, MATTE, litMaterial } from './lit'
import { THRUST_BRAKE, THRUST_LIFT } from '@/net/codec'
import { KIND_SKUA, KIND_SKUA_ROBOT, SKUA_ARM_DROP, SKUA_ARM_PIVOT, SKUA_ARM_X, SKUA_GUN_CONVERGE, SKUA_GUN_PIVOTS } from '@/sim/consts'
import type { Arms, Turret } from '@/entities/units'
import { initSync, FoldFrames } from '@/sim/wasm/sim'
import type { VehicleModel } from './car'
import { assetUrl } from '@/assets'
import { AMOUNT, BEGAN, FEET_DOWN, LIFT, PART, PARTS } from '@/sim/layout/fold.generated'

export const SKUA_MODEL_URL = assetUrl('models/skua.glb')
let asset: Node | null = null
/** The model's file, which each Skua's `FoldFrames` reads its folding nodes from. */
let file: Uint8Array | null = null

/** How solid the canopy is: what is behind it shows through the rest, as the Quest's `models::seen_through`. */
const GLASS_OPACITY = 0.45

/**
 * Parses `skua.glb` (built by `tools/vehicles/build_skua.py`) for every `SkuaModel` to share. Its
 * `armour` is painted from the model's picture, matt; its `lamp` material is unlit, and its `glass`
 * (the canopy) seen through. Its parts are not merged: each is placed by itself as it folds.
 */
export async function parseSkuaModel(data: ArrayBuffer) {
  file = new Uint8Array(data.slice(0))
  asset = await parsePaintedModel(data, (source) => {
    if (source.name === 'lamp') return unlitMaterial(source)
    if (source.name === 'glass') return litMaterial({ color: source.color, name: source.name, blend: 'alpha', opacity: GLASS_OPACITY, depthWrite: false, ...GLASSY })
    if (source.name === 'armour') return litMaterial({ color: source.color, name: source.name, map: source.map, ...MATTE })
    return null
  })
}

export async function loadSkuaModel(url = SKUA_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseSkuaModel(await response.arrayBuffer())
}

/** The module's memory, set up before any Skua is drawn (`Game.start`, the specs' setup): `initSync` hands back what was made then. */
let wasmMemory: WebAssembly.Memory | null = null
const memory = () => (wasmMemory ??= initSync({ module: new Uint8Array() }).memory)

/** A mount turned by `yaw` and `pitch` from the hull, as a rotation in the hull's frame. */
const turned = (yaw: number, pitch: number) => new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), yaw).multiply(new Quaternion().setFromAxisAngle(new Vector3(1, 0, 0), pitch))

/**
 * A Skua, in either of its forms and in between: a jet (`KIND_SKUA`) whose nose stands up as a chest,
 * whose nacelles hang down as legs and whose arms come out from under it as it becomes a walking robot
 * (`KIND_SKUA_ROBOT`), and back. Nothing here decides where a part is: each frame's parts come from
 * `client_core::fold::Folder` in the WASM (`FoldFrames`), which runs the fold from the kind it is told,
 * walks the legs over the ground and turns the body and the arms to where the guns point, and this
 * places the model's nodes where it says. The mesh is `skua.glb`; its nodes are named in `build_skua.py`.
 */
export class SkuaModel implements VehicleModel {
  readonly root = new Group()
  /** Its folding nodes in the order a frame has them. */
  private readonly nodes: Node[]
  private readonly feet: Node[]
  /** Its frames, worked in the WASM, and a view of the numbers each writes, renewed when the module's memory grows. */
  private readonly frames: FoldFrames
  private values: Float32Array | null = null
  /** The kind it is drawn as, and how far the ground is under its hull's middle, metres (infinite over none). */
  private kind = KIND_SKUA
  private drop = Infinity
  /** Its thrusters' `THRUST_*` flags, which its legs are drawn by. */
  private flags = 0
  /** How its guns are turned from the hull as drawn, radians: the robot's, which its body and arms follow. */
  private aim: [number, number] = [0, 0]
  /** How far into its robot form it is drawn, 0 the jet to 1. */
  amount = 0
  /** When the frame before was drawn, ms. */
  private stamp = 0
  private steps: { at: [number, number, number]; weight: number }[] = []
  private began = false

  constructor() {
    if (!asset || !file) throw new Error('loadSkuaModel() must finish before Skuas are created')
    const model = asset.clone()
    this.root.add(model)
    this.frames = new FoldFrames(file)
    this.nodes = this.frames.names().map((name) => {
      const node = model.getObjectByName(name)
      if (!node) throw new Error(`skua.glb has no node ${name}`)
      return node
    })
    this.feet = ['foot_L', 'foot_R'].map((name) => model.getObjectByName(name)!)
  }

  /** The kind it is drawn as from the next `update` on, how far under its hull's middle the ground is, metres, and its thrusters' `THRUST_*` flags. */
  setForm(kind: number, drop: number, flags = 0) {
    this.kind = kind
    this.drop = drop
    this.flags = flags
  }

  /** Its folding parts, each placed by itself: all of them come off when it goes up. */
  get parts(): readonly Node[] {
    return this.nodes
  }

  /** Whether it is drawn as the robot, or on its way to it. */
  get walking() {
    return this.kind === KIND_SKUA_ROBOT
  }

  /**
   * The robot's cannon, as drawn raised to fire: with `side` 1 the place the one on its right forearm
   * turns about (-1 its left forearm, which has none), 0 the point between them where its body turns,
   * and the way it points.
   */
  barrel(side = 0): { origin: Vector3; direction: Vector3 } {
    this.root.updateWorldMatrix(true, false)
    const world = new Matrix4().fromArray(this.root.matrixWorld)
    const turn = turned(this.aim[0], this.aim[1])
    const origin = new Vector3(side * SKUA_ARM_X, side === 0 ? 0 : -SKUA_ARM_DROP, 0).applyQuaternion(turn).add(new Vector3(...SKUA_ARM_PIVOT)).applyMatrix4(world)
    const direction = new Vector3(0, 0, -1).applyQuaternion(turn).transformDirection(world)
    return { origin, direction }
  }

  /** Nothing of its guns runs back when they fire. */
  recoil() {}

  /**
   * The jet's forward cannon that fires round `round` of its counter, as drawn: its muzzle in the world,
   * and the way it points, toed in to where the two cross ahead of the nose, as the server lays them.
   */
  forwardGun(round: number): { origin: Vector3; direction: Vector3 } {
    this.root.updateWorldMatrix(true, false)
    const world = new Matrix4().fromArray(this.root.matrixWorld)
    const [x, y, z] = SKUA_GUN_PIVOTS[round % SKUA_GUN_PIVOTS.length]!
    const origin = new Vector3(x, y, z).applyMatrix4(world)
    const direction = new Vector3(0, 0, z - SKUA_GUN_CONVERGE).applyMatrix4(world).sub(origin).normalize()
    return { origin, direction }
  }

  /** Where in the world the jet's cannon cross ahead of its nose, as of the last `update`. */
  gunsPoint(): Vector3 {
    this.root.updateWorldMatrix(true, false)
    return new Vector3(0, 0, SKUA_GUN_PIVOTS[0][2] - SKUA_GUN_CONVERGE).applyMatrix4(new Matrix4().fromArray(this.root.matrixWorld))
  }

  /** The footfalls since the last call, for the thud that goes with each. */
  takeSteps() {
    const steps = this.steps
    this.steps = []
    return steps
  }

  /** Whether a fold has begun since the last call, for the sound of it. */
  takeFold() {
    const began = this.began
    this.began = false
    return began
  }

  /** The thrusters firing for `flags` (`THRUST_*`), where it was last placed: one under each of the robot's feet, blowing the way its sole faces, which is down but while they slow it from flying speed. */
  jets(flags: number): { at: Vector3; direction: Vector3 }[] {
    if (!(flags & (THRUST_LIFT | THRUST_BRAKE)) || !this.walking) return []
    this.root.updateWorldMatrix(true, false)
    const world = new Matrix4().fromArray(this.root.matrixWorld)
    return this.feet.map((foot) => ({
      at: new Vector3(foot.position.x, foot.position.y, foot.position.z).applyMatrix4(world),
      direction: flags & THRUST_BRAKE ? new Vector3(0, 0, 1).applyQuaternion(foot.quaternion).applyQuaternion(this.root.quaternion) : new Vector3(0, -1, 0),
    }))
  }

  /** The numbers the last frame wrote, read where they are in the module's memory. */
  private frameValues(): Float32Array {
    const buffer = memory().buffer
    if (this.values?.buffer !== buffer) this.values = new Float32Array(buffer, this.frames.outPtr(), PARTS + this.nodes.length * PART)
    return this.values
  }

  /** Places the Skua and each of its parts as far through its fold as it is. `steer`, `seats` and `arms` are unused. */
  update(position: readonly [number, number, number], rotation: readonly [number, number, number, number], _steer?: number, _seats?: readonly number[], turret?: Turret | null, _arms?: Arms | null) {
    const [x, y, z] = position
    const [qx, qy, qz, qw] = rotation
    this.root.position.set(x, y, z)
    this.root.quaternion.set(qx, qy, qz, qw)
    const now = performance.now()
    const seconds = Math.max(0.004, Math.min(0.1, (now - this.stamp) / 1000))
    this.stamp = now
    // The robot's body and arms follow its guns; the jet's are fixed along its nose.
    this.aim = this.walking && turret ? [turret.yaw, turret.pitch] : [0, 0]
    this.frames.frame(this.kind, x, y, z, qx, qy, qz, qw, this.drop, this.aim[0], this.aim[1], this.walking && turret ? turret.shots : 0, this.flags, seconds)
    const v = this.frameValues()
    // It rides its legs: lower as its feet spread in a stride.
    this.root.position.y = y + v[LIFT]!
    this.amount = v[AMOUNT]!
    if (v[BEGAN] === 1) this.began = true
    this.nodes.forEach((node, index) => {
      const at = PARTS + index * PART
      node.position.set(v[at]!, v[at + 1]!, v[at + 2]!)
      node.quaternion.set(v[at + 3]!, v[at + 4]!, v[at + 5]!, v[at + 6]!)
    })
    // A foot that came down: a footfall, on the ground under it.
    this.feet.forEach((foot, side) => {
      if (v[FEET_DOWN + side] !== 1) return
      const sole = new Vector3(foot.position.x, foot.position.y, foot.position.z).applyQuaternion(this.root.quaternion)
      this.steps.push({ at: [x + sole.x, y - this.drop, z + sole.z], weight: 1 })
    })
  }

  dispose() {
    this.frames.free()
    this.root.removeFromParent()
  }
}
