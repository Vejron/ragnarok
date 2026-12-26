import { Group, type Node, Matrix4, Quaternion, Vector3 } from '@ragnarok/engine'
import { parsePaintedModel, unlitMaterial } from './models'
import { loadSurface, plainSurface } from './baked'
import { MATTE, litMaterial } from './lit'
import { THRUST_LIFT } from '@/net/codec'
import { TITAN_EYE, TITAN_HEAD_PIVOT, TITAN_TUBES } from '@/sim/consts'
import { SCHEMA } from '@/net/components.generated'
import type { Arms, Titan, Turret } from '@/entities/units'
import { initSync, TitanFrames, type Others } from '@/sim/wasm/sim'
import { clamp } from '@/math'
import type { VehicleModel } from './car'
import { assetUrl } from '@/assets'
import { PART, FISTS, GUN, NOZZLES, NOZZLE_COUNT, SOLES, CLOSED, FEET_DOWN, LANDED, BARRELS, LAMP, LEN as FRAME_LEN } from '@/sim/layout/titan.generated'

export const TITAN_MODEL_URL = assetUrl('models/titan.glb')
let asset: Node | null = null

/** What its surface is baked into: plain until it has loaded. */
export const TITAN_SURFACE = plainSurface()
/** The materials that shine by themselves: the light in its chest, its visor and the insides of its thrusters. */
const UNLIT = new Set(['lamp', 'visor', 'ember'])

/**
 * Parses `titan.glb` (built by `tools/vehicles/build_titan.py`) for every `TitanModel` to share. Its
 * `armour` is painted from the model's picture, matt, over its baked surface (`UNLIT` is the rest). Its
 * parts are not merged: each limb is placed by itself.
 */
export async function parseTitanModel(data: ArrayBuffer) {
  asset = await parsePaintedModel(data, (source) => (UNLIT.has(source.name) ? unlitMaterial(source) : litMaterial({ color: source.color, name: source.name, map: source.map, ...MATTE })), { surface: TITAN_SURFACE })
}

export async function loadTitanModel(url = TITAN_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseTitanModel(await response.arrayBuffer())
  void loadSurface('titan', TITAN_SURFACE)
}

/**
 * Where each thing a frame says starts in `TitanFrames`' numbers (`crates/sim-wasm/src/titan.rs`, as
 * `PARTS`, `FISTS` and the rest there): every part, seven numbers each (where it is and how it is turned
 * in the hull's frame), the torso, the head and then each side's in the order `SIDE_PARTS` has them; then each fist, the gun's line,
 * the thrusters' nozzles, each sole from the hull's middle along the world's axes, which hands are closed, which feet came down, the landing speed
 * (NaN for none), the barrels' turn, the head's yaw and pitch, and the searchlight's place and way. A test
 * there holds each of these, and the gaze's modes below, to the Rust's.
 */
/** The parts of each side in the order the frame has them after the torso and the head (`client_core::titan::Part`). */
const SIDE_PARTS = ['shoulder', 'upper', 'fore', 'fist', 'thigh', 'shin', 'foot'] as const
/** A frame's gaze: none, slewed as the server turns the head, or there at once. */
const GAZE_SLEW = 1
const GAZE_SNAP = 2

/** The `titan` component's fields in wire order, as `TitanFrames.frame` reads a list of them. */
const TITAN_FIELDS = SCHEMA.find((component) => component.name === 'titan')!.fields.map((field) => field.name as keyof Titan)

/** A `titan` component as the list of its fields in wire order that `TitanFrames.frame` reads: for the specs, which give a Titan its limbs by hand. */
export function titanLimbs(titan: Titan): Float32Array {
  return Float32Array.from(TITAN_FIELDS, (name) => titan[name])
}

/** No limbs: a Titan the server has said nothing of, which hangs its arms. */
const HANGING = new Float32Array(0)

/** The module's memory, set up before any Titan is drawn (`Game.start`, the specs' setup): `initSync` hands back what was made then. */
let wasmMemory: WebAssembly.Memory | null = null
const memory = () => (wasmMemory ??= initSync({ module: new Uint8Array() }).memory)

/** A head turned by `[yaw, pitch]` from the hull, as a rotation in the hull's frame. */
const headTurned = ([yaw, pitch]: readonly [number, number]) => new Quaternion().setFromAxisAngle(new Vector3(0, 1, 0), yaw).multiply(new Quaternion().setFromAxisAngle(new Vector3(1, 0, 0), pitch))

/**
 * Where the pilot's eye is in the hull's frame when the head is turned by `head` (`titanHeadTurn`): `TITAN_EYE`,
 * and `ahead` metres out of the visor from it, carried round the neck with the head.
 */
export function headEye(head: readonly [number, number], ahead = 0): Vector3 {
  const pivot = new Vector3(...TITAN_HEAD_PIVOT)
  return new Vector3(TITAN_EYE[0], TITAN_EYE[1], TITAN_EYE[2] - ahead).sub(pivot).applyQuaternion(headTurned(head)).add(pivot)
}

/** How far ahead of `TITAN_EYE` the cockpit's eye is looking level, metres: out of the visor. */
const COCKPIT_AHEAD = 0.7
/** How much further ahead it goes looking straight down, metres: past the chest, which then stays below and behind it. */
const COCKPIT_LEAN = 3.6

/**
 * Where the cockpit view's eye is in the hull's frame for a pilot looking `pitch` radians up (+) or down
 * from a head turned by `head`: at the visor, carried round the neck by the head's yaw but not dropped
 * by its pitch, which would sink it behind the chest; looking down it leans out ahead instead.
 */
export function cockpitEye(head: readonly [number, number], pitch: number): Vector3 {
  const down = clamp(-pitch / (Math.PI / 2), 0, 1)
  return headEye([head[0], 0], COCKPIT_AHEAD + COCKPIT_LEAN * down)
}

/**
 * A Titan: its torso on the hull, its head turned to where its pilot looks, and its arms and legs bent by
 * IK to where the server has its fists and feet. Nothing here decides where a limb is: each frame's
 * parts come from `client_core::titan::Animated` in the WASM (`TitanFrames`), which reads the limbs from
 * everyone else as last sampled, and this places the model's nodes where it says. With no word from the
 * server yet the arms hang and the legs stand straight under the hips. The mesh is `titan.glb`; its
 * nodes are named in `build_titan.py`.
 */
export class TitanModel implements VehicleModel {
  readonly root = new Group()
  /** The armour over each shoulder, and the arms. */
  private readonly shoulder: Node[]
  private readonly upper: Node[]
  private readonly fore: Node[]
  private readonly fist: Node[]
  private readonly open: Node[]
  private readonly closed: Node[]
  private readonly head: Node
  /** Each side's placed parts in the order a frame has them (`SIDE_PARTS`), left then right. */
  private readonly sides: Node[][]
  /** Its frames, worked in the WASM, and a view of the numbers each writes, renewed when the module's memory grows. */
  private readonly frames = new TitanFrames()
  private values: Float32Array | null = null
  /** Where its limbs come from: everyone else as last sampled, by this Titan's id, or a list of a `titan` component's fields (`titanLimbs`); none, and it hangs them. */
  private source: Others | Float32Array | null = null
  /** Where its own pilot looks, for the next frame drawn: the head's turn from the hull, and whether it is there at once. */
  private gaze: { turn: readonly [number, number]; snap: boolean; inside: boolean } | null = null
  private readonly beam = { at: new Vector3(), direction: new Vector3() }
  /** The searchlight's place and way in the hull's frame, as drawn. */
  private readonly lamp = [new Vector3(), new Vector3(0, 0, -1)] as const
  /** Each fist's middle in the hull frame, as drawn. */
  private readonly fists = [new Vector3(), new Vector3()]
  /** The gun's line in the hull frame, as drawn: the point on it abreast of its fist, and the way it points. */
  private readonly gun = [new Vector3(), new Vector3(0, 0, -1)] as const
  /** Its thrusters' nozzles in the hull frame, as drawn, on its back and behind its calves: the middle of each one's mouth, and the way its flame goes. */
  private readonly nozzles = Array.from({ length: NOZZLE_COUNT }, () => [new Vector3(), new Vector3(0, -1, 0)] as const)
  /** Each sole from the middle of the hull along the world's axes, as drawn. */
  private readonly soleOffsets = [new Vector3(), new Vector3()]
  /** The rotary cannon's barrels (`barrels_R`). */
  private readonly barrels: Node
  /** The missiles in its pods, in the order they are fired. */
  private readonly missiles: Node[]
  /** When the frame before was drawn, ms. */
  private stamp = 0
  private slammed: { at: [number, number, number]; speed: number } | null = null
  private steps: { at: [number, number, number]; weight: number }[] = []

  constructor(private readonly id: number) {
    if (!asset) throw new Error('loadTitanModel() must finish before Titans are created')
    const model = asset.clone()
    this.root.add(model)
    const pair = (name: string) => ['L', 'R'].map((label) => model.getObjectByName(`${name}_${label}`)!)
    this.shoulder = pair('shoulder')
    this.upper = pair('upper')
    this.fore = pair('fore')
    this.fist = pair('fist')
    this.open = pair('open')
    this.closed = pair('closed')
    const parts = SIDE_PARTS.map(pair)
    this.sides = [0, 1].map((side) => parts.map((nodes) => nodes[side]!))
    this.head = model.getObjectByName('head')!
    this.barrels = model.getObjectByName('barrels_R')!
    this.missiles = Array.from({ length: TITAN_TUBES }, (_, tube) => model.getObjectByName(`missile_${tube + 1}`)!)
  }

  /**
   * A round struck `node`, part of this model, going along `way` (unit, the hull's frame), with
   * `strength` (1 a shell through): an arm it struck swings back with the blow and comes back.
   */
  recoil(node: Node, way: Vector3, strength: number) {
    for (let at: Node | null = node; at && at !== this.root; at = at.parent) {
      for (let index = 0; index < 2; index++) {
        const high = at === this.shoulder[index] || at === this.upper[index]
        if (!high && at !== this.fore[index] && at !== this.fist[index]) continue
        // A blow on the forearm or the fist swings it further than one by the shoulder.
        this.frames.knock(index, high, way.x, way.y, way.z, strength)
        return
      }
    }
  }

  /**
   * Where its limbs come from: everyone else (`Others`), as their last `sampleAll` drew this Titan, or a
   * list of a `titan` component's fields (`titanLimbs`); null before the server has said.
   */
  setLimbs(source: Others | Float32Array | null) {
    this.source = source
  }

  /**
   * Its own pilot looks so that the head is turned by `turn` (`titanHeadTurn`) in the next frame drawn, sooner
   * than the server says so. With `snap` the head is there at once, as it must be for a pilot looking out
   * of it; without, it turns as fast as the server turns it. With `inside` the pilot looks out from the
   * cockpit, and the head they sit in is not drawn for that frame.
   */
  lookTo(turn: readonly [number, number], snap: boolean, inside = false) {
    this.gaze = { turn, snap, inside }
  }

  /**
   * The searchlight in its visor: from just ahead of the visor, the way the head faces, as of the last
   * `update`. The vectors are reused by the next call.
   */
  searchlight(): { at: Vector3; direction: Vector3 } {
    this.root.updateWorldMatrix(true, false)
    const world = new Matrix4().fromArray(this.root.matrixWorld)
    this.beam.at.copy(this.lamp[0]).applyMatrix4(world)
    this.beam.direction.copy(this.lamp[1]).transformDirection(world)
    return this.beam
  }

  /** The middle of fist `hand` (0 left) in the world, as drawn. */
  fistWorld(hand: number): Vector3 {
    this.root.updateWorldMatrix(true, false)
    return this.fists[hand]!.clone().applyMatrix4(new Matrix4().fromArray(this.root.matrixWorld))
  }

  /**
   * The gun beside its forearm, as drawn: the point on its line abreast of the fist, in the world, and the way it
   * points. Its rounds leave `TITAN_GUN_LENGTH` further along it.
   */
  barrel(): { origin: Vector3; direction: Vector3 } {
    this.root.updateWorldMatrix(true, false)
    const world = new Matrix4().fromArray(this.root.matrixWorld)
    return { origin: this.gun[0].clone().applyMatrix4(world), direction: this.gun[1].clone().transformDirection(world) }
  }

  /** `rounds` left the gun since the frame before: each kicks the gun arm's fist back along the gun's line and turns its barrels on to the next, at most four of them (`client_core::mounted::MOST_ROUNDS`). */
  kick(rounds = 1) {
    this.frames.kick(rounds)
  }

  /** The footfalls since the last call, for the thud that goes with each. */
  takeSteps() {
    const steps = this.steps
    this.steps = []
    return steps
  }

  /** The landing out of the air since the last call, if there was one: where, and how fast it came down, m/s. */
  takeSlam() {
    const slammed = this.slammed
    this.slammed = null
    return slammed
  }

  /** Where the middle of each sole is in the world, left then right, where it was last placed. */
  soles(): Vector3[] {
    return this.soleOffsets.map((sole) => sole.clone().add(this.root.position))
  }

  /** The thrusters firing for `flags` (`THRUST_*`), where it was last placed: the mouths of the two on its back and the two behind its calves, and the ways they blow. */
  jets(flags: number): { at: Vector3; direction: Vector3 }[] {
    if (!(flags & THRUST_LIFT)) return []
    const { position, quaternion } = this.root
    return this.nozzles.map(([mouth, way]) => ({ at: mouth.clone().applyQuaternion(quaternion).add(position), direction: way.clone().applyQuaternion(quaternion) }))
  }

  /** The numbers the last frame wrote, read where they are in the module's memory. */
  private frameValues(): Float32Array {
    const buffer = memory().buffer
    if (this.values?.buffer !== buffer) this.values = new Float32Array(buffer, this.frames.outPtr(), FRAME_LEN)
    return this.values
  }

  /** Places the Titan, bends its limbs to where they are and shows the missiles it has left of `arms`. `steer`, `seats` and `turret` are unused. */
  update(position: readonly [number, number, number], rotation: readonly [number, number, number, number], _steer = 0, _seats: readonly number[] = [], _turret: Turret | null = null, arms: Arms | null = null) {
    const [x, y, z] = position
    const [qx, qy, qz, qw] = rotation
    this.root.position.set(x, y, z)
    this.root.quaternion.set(qx, qy, qz, qw)
    const now = performance.now()
    const seconds = Math.max(0.004, (now - this.stamp) / 1000)
    this.stamp = now
    // The head: where the server has turned it, or for its own pilot where they look now.
    const gaze = this.gaze
    this.gaze = null
    const mode = gaze ? (gaze.snap ? GAZE_SNAP : GAZE_SLEW) : 0
    const [yaw, pitch] = gaze?.turn ?? [0, 0]
    const source = this.source
    if (source instanceof Float32Array || !source) this.frames.frame(source ?? HANGING, x, y, z, qx, qy, qz, qw, seconds, mode, yaw, pitch)
    else this.frames.frameOf(source, this.id, x, y, z, qx, qy, qz, qw, seconds, mode, yaw, pitch)
    const v = this.frameValues()
    const place = (node: Node, at: number) => {
      node.position.set(v[at]!, v[at + 1]!, v[at + 2]!)
      node.quaternion.set(v[at + 3]!, v[at + 4]!, v[at + 5]!, v[at + 6]!)
    }
    // The head turns on its neck; the torso is the hull's.
    this.head.quaternion.set(v[PART + 3]!, v[PART + 4]!, v[PART + 5]!, v[PART + 6]!)
    this.head.visible = !gaze?.inside
    for (let side = 0; side < 2; side++) {
      const nodes = this.sides[side]!
      for (let part = 0; part < SIDE_PARTS.length; part++) place(nodes[part]!, (2 + side * SIDE_PARTS.length + part) * PART)
      this.fists[side]!.set(v[FISTS + side * 3]!, v[FISTS + side * 3 + 1]!, v[FISTS + side * 3 + 2]!)
      this.soleOffsets[side]!.set(v[SOLES + side * 3]!, v[SOLES + side * 3 + 1]!, v[SOLES + side * 3 + 2]!)
      const gripping = v[CLOSED + side] === 1
      this.open[side]!.visible = !gripping
      this.closed[side]!.visible = gripping
      // A foot that came down: a footfall, where it stands.
      if (v[FEET_DOWN + side] === 1) {
        const sole = this.soleOffsets[side]!
        this.steps.push({ at: [x + sole.x, y + sole.y, z + sole.z], weight: 1 })
      }
    }
    const line = ([from, way]: readonly [Vector3, Vector3], at: number) => {
      from.set(v[at]!, v[at + 1]!, v[at + 2]!)
      way.set(v[at + 3]!, v[at + 4]!, v[at + 5]!)
    }
    line(this.gun, GUN)
    this.nozzles.forEach((nozzle, index) => line(nozzle, NOZZLES + index * 6))
    const fired = arms ? TITAN_TUBES - arms.bombs : 0
    this.missiles.forEach((missile, tube) => (missile.visible = tube >= fired))
    // Out of the air onto its feet: how hard it landed, between them.
    const landed = v[LANDED]!
    if (!Number.isNaN(landed)) {
      const [left, right] = this.soleOffsets
      this.slammed = { at: [x + (left!.x + right!.x) / 2, y + (left!.y + right!.y) / 2, z + (left!.z + right!.z) / 2], speed: landed }
    }
    // The barrels come round about the gun's line (their own Y).
    this.barrels.rotation.y = v[BARRELS]!
    line(this.lamp, LAMP)
  }

  dispose() {
    this.frames.free()
    this.root.removeFromParent()
  }
}
