import { Group, Mesh, Quaternion, Vector3, type Material, type Node } from '@ragnarok/engine'
import { assetUrl } from '@/assets'
import { BV206_BEND, BV206_JOINT, BV206_TRACK_HALF, KIND_BV206 } from '@/sim/consts'
import type { Turn } from '@/sim/rear'
import { vehicleDef } from '@/sim/vehicles'
import type { VehicleModel } from './car'
import { weatherVehicle } from './creases'
import { Dash } from './dash'
import { HungDoors } from './hungdoors'
import { GLASSY, litMaterial, MATTE } from './lit'
import { coatsOf, lookOf, pick } from './looks'
import { RunningGear } from './runninggear'
import { parseTankAsset } from './tank'

export const BV206_MODEL_URL = assetUrl('models/bv206.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_bv206.py). */
const WHEEL_RADIUS = 0.19
/** How solid its windows are, 0..1 (`models::seen_through` on the Quest). */
const GLASS_OPACITY = 0.35

let asset: Node | null = null

/** Parses `bv206.glb` (built by `tools/vehicles/build_bv206.py`) for every `Bv206Model` to share. */
export async function parseBv206Model(data: ArrayBuffer) {
  asset = await parseTankAsset(data, (source) => {
    if (source.name !== 'glass') return null
    return litMaterial({ color: source.color, name: source.name, blend: 'alpha', opacity: GLASS_OPACITY, depthWrite: false, ...GLASSY })
  })
}

export async function loadBv206Model(url = BV206_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseBv206Model(await response.arrayBuffer())
}

/**
 * The Bv 206: two cars on tracks with a joint between them. The rear one is the node `rear`, whose
 * origin is the joint, so turning that node bends the vehicle; each car's wheels and tracks roll with
 * its own movement. Both are hollow, and whoever is aboard shows through the windows (`Riders`); its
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
  /** This one's own copies of the model's other lit materials, weathered as it is. */
  private readonly worn: Material[]
  private readonly gear: { front: RunningGear; rear: RunningGear }
  private readonly at = new Vector3()

  constructor(id: number) {
    if (!asset) throw new Error('loadBv206Model() must finish before a Bv 206 is created')
    const model = asset.clone()
    this.root.add(model)
    this.paint = litMaterial({ color: pick(coatsOf(KIND_BV206), id), ...MATTE })
    model.traverse((node) => {
      if (node instanceof Mesh && node.material.name === 'paint') node.material = this.paint
    })
    this.worn = weatherVehicle(model, KIND_BV206, id, [this.paint])
    this.rear = model.getObjectByName('rear')!
    this.dash = new Dash(this.root, BV206_BEND)
    this.doors = new HungDoors(this.root, model, vehicleDef(KIND_BV206).doors)
    const { tracks } = lookOf(KIND_BV206)
    this.gear = { front: new RunningGear(model, tracks, WHEEL_RADIUS, BV206_TRACK_HALF), rear: new RunningGear(model, tracks, WHEEL_RADIUS, BV206_TRACK_HALF, 'rear_') }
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

  /** Frees what this one owns; the model's geometry and other materials are shared by every Bv 206. */
  dispose() {
    this.paint.dispose()
    for (const material of this.worn) material.dispose()
    this.gear.front.dispose()
    this.gear.rear.dispose()
    this.root.removeFromParent()
  }
}
