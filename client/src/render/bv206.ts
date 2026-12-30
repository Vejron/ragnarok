import { Group, Mesh, Quaternion, Vector3, type Material, type Node } from '@ragnarok/engine'
import { assetUrl } from '@/assets'
import { BV206_BEND, BV206_JOINT, BV206_REAR_AT, BV206_RIDE_HEIGHT, BV206_TRACK_HALF, BV206_WHEEL_RADIUS, KIND_BV206 } from '@/sim/consts'
import type { Turn } from '@/sim/rear'
import { vehicleDef } from '@/sim/vehicles'
import type { VehicleModel } from './car'
import { Dash } from './dash'
import { HungDoors } from './hungdoors'
import { GLASSY, litMaterial, MATTE } from './lit'
import { coatsOf, lookOf, pick } from './looks'
import { surfaced } from './models'
import { RunningGear } from './runninggear'
import { loadSurface, plainSurface } from './baked'
import { parseTankAsset } from './tank'

export const BV206_MODEL_URL = assetUrl('models/bv206.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_bv206.py). */
const WHEEL_RADIUS = 0.19
/** How high in its car's frame the physics has a road wheel's middle on flat ground, metres. */
const SETTLED = BV206_WHEEL_RADIUS - BV206_RIDE_HEIGHT
/** How solid its windows are, 0..1 (`models::seen_through` on the Quest). */
const GLASS_OPACITY = 0.35

let asset: Node | null = null

/** What its surface is baked into: plain until it has loaded. */
export const BV206_SURFACE = plainSurface()

/** Parses `bv206.glb` (built by `tools/vehicles/build_bv206.py`) for every `Bv206Model` to share. */
export async function parseBv206Model(data: ArrayBuffer) {
  asset = await parseTankAsset(data, (source) => {
    if (source.name !== 'glass') return null
    return litMaterial({ color: source.color, name: source.name, blend: 'alpha', opacity: GLASS_OPACITY, depthWrite: false, ...GLASSY })
  }, BV206_SURFACE)
}

export async function loadBv206Model(url = BV206_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseBv206Model(await response.arrayBuffer())
  void loadSurface('bv206', BV206_SURFACE)
}

/**
 * The Bv 206: two cars on tracks with a joint between them. The rear one is the node `rear`, whose
 * origin is the joint, so turning that node bends the vehicle; each car's wheels and tracks roll with
 * its own movement, and ride the ground under it. Both are hollow, and whoever is aboard shows through the windows (`Riders`); its
 * front doors and the ward's back door swing on their hinges.
 */
export class Bv206Model implements VehicleModel {
  readonly root = new Group()
  /** Its doors, on their hinges. */
  readonly doors: HungDoors
  /** The hull frame as the rear car carries it: what is given behind the joint with the vehicle straight is placed by this. */
  readonly ward = { position: new Vector3(), quaternion: new Quaternion() }
  private readonly rear: Node
  /** Its steering wheel and its speedometer. */
  readonly dash: Dash
  private readonly paint: Material
  private readonly gear: { front: RunningGear; rear: RunningGear }
  /** What it runs on, one for each of its cars, front first. */
  readonly running: readonly RunningGear[]
  /** Where each car's road wheels are, `x` then `z` in that car's own frame, to read their springs under (`Motor.wheelHeights`). */
  readonly hubPoints: { front: Float32Array; rear: Float32Array }
  private readonly at = new Vector3()

  constructor(id: number) {
    if (!asset) throw new Error('loadBv206Model() must finish before a Bv 206 is created')
    const model = asset.clone()
    this.root.add(model)
    this.paint = litMaterial({ color: pick(coatsOf(KIND_BV206), id), ...MATTE, ...surfaced(BV206_SURFACE) })
    model.traverse((node) => {
      if (node instanceof Mesh && node.material.name === 'paint') node.material = this.paint
    })
    this.rear = model.getObjectByName('rear')!
    this.dash = new Dash(this.root, BV206_BEND)
    this.doors = new HungDoors(this.root, model, vehicleDef(KIND_BV206).doors)
    const { tracks } = lookOf(KIND_BV206)
    const gear = (prefix: string) => new RunningGear(model, tracks, WHEEL_RADIUS, BV206_TRACK_HALF, prefix, SETTLED)
    this.gear = { front: gear(''), rear: gear('rear_') }
    this.running = [this.gear.front, this.gear.rear]
    // The rear car's nodes are placed from the joint, and its springs from its own middle.
    const behind = BV206_REAR_AT[2] - BV206_JOINT[2]
    this.hubPoints = { front: this.gear.front.hubPoints, rear: this.gear.rear.hubPoints.map((at, index) => (index % 2 ? at - behind : at)) }
  }

  /** Bends it at the joint: how its rear car is turned against the front one. Set before `update`. */
  setBend(bend: Turn | null) {
    if (bend) this.rear.quaternion.set(...bend)
  }

  /** Places its front car, the rear one behind it as it is bent, rolls the wheels and tracks of both, and turns the steering wheel by `steer`, -1 to 1. */
  update(position: readonly [number, number, number], rotation: readonly [number, number, number, number], steer = 0) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    this.gear.front.follow(this.root.position, this.root.quaternion)
    // The rear car by its joint: that goes along it as far as its wheels do.
    this.at.copy(this.rear.position).applyQuaternion(this.root.quaternion).add(this.root.position)
    const { ward } = this
    this.gear.rear.follow(this.at, ward.quaternion.multiplyQuaternions(this.root.quaternion, this.rear.quaternion))
    ward.position.set(-BV206_JOINT[0], -BV206_JOINT[1], -BV206_JOINT[2]).applyQuaternion(ward.quaternion).add(this.at)
    this.dash.steer(steer)
  }

  /** Draws its wheels for an eye `metres` off (`RunningGear.setDistance`). */
  setDistance(metres: number) {
    this.gear.front.setDistance(metres)
    this.gear.rear.setDistance(metres)
  }

  /** Whether its wheels are drawn on their springs, near enough to see. */
  get rides() {
    return this.gear.front.rides
  }

  /** Lets the road wheels of one of its cars ride their springs, and its tracks with them (`RunningGear.setHeights`). */
  setHeights(car: 'front' | 'rear', heights: ArrayLike<number> | null, dt: number) {
    this.gear[car].setHeights(heights, dt)
  }

  /** Frees what this one owns; the model's geometry and other materials are shared by every Bv 206. */
  dispose() {
    this.paint.dispose()
    this.gear.front.dispose()
    this.gear.rear.dispose()
    this.root.removeFromParent()
  }
}
