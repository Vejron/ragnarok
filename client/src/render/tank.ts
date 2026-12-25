import { Group, Mesh, sphereGeometry, type Geometry, type Material, type Node, Matrix4, Vector3 } from '@ragnarok/engine'
import { parseModel, surfaced, type Surface } from './models'
import { loadSurface, plainSurface } from './baked'
import { MATTE, litMaterial } from './lit'
import { boxCustom, boxUvs, camoTexture } from './camo'
import { markCreases, weatherVehicle } from './creases'
import { RunningGear } from './runninggear'
import { CAR_SEATS, KIND_TANK, TANK_MG_SEAT, TANK_TRACK_HALF } from '@/sim/consts'
import type { Pintle, Turret } from '@/entities/units'
import { colorFor } from '@/profile'
import type { VehicleModel } from './car'
import { assetUrl } from '@/assets'
import { camoOf, coatsOf, lookOf, pick, slideBack, slideOf } from './looks'

export const TANK_MODEL_URL = assetUrl('models/tank.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_tank.py): the tracks' speed over them is what rolls them. */
const WHEEL_RADIUS = 0.38

/**
 * What differs between the tanks this model draws: their kind, whose look (`looks.ts`) gives its paint, its
 * gun's slide and where each seat's head shows, how the tracks turn the wheels, and what its surface is baked
 * into, for one that has one.
 */
export interface TankLayout {
  kind: number
  wheelRadius: number
  trackHalf: number
  surface?: Surface
}

/** What its surface is baked into: plain until it has loaded. */
export const TANK_SURFACE = plainSurface()
const TANK_LAYOUT: TankLayout = { kind: KIND_TANK, wheelRadius: WHEEL_RADIUS, trackHalf: TANK_TRACK_HALF, surface: TANK_SURFACE }

let asset: Node | null = null

/**
 * Parses `tank.glb` (built by `tools/vehicles/build_tank.py`) for every `TankModel` to share. Its
 * materials become flat lit ones to match the rest of the scene; `paint` is replaced per tank by its own.
 */
export async function parseTankModel(data: ArrayBuffer) {
  asset = await parseTankAsset(data, undefined, TANK_SURFACE)
  // Its uvs are the baked surface's, so the camo's go beside them.
  boxPaint(asset, boxCustom)
}

/**
 * Parses a tank-family `.glb` into lit materials, for `TankModel` and its kin to share, with every lit
 * part's creases marked for its weathering (`creases.ts`). `convert` can swap a material, as `parseModel`'s.
 * `surface` is what its surface is baked into, for a model laid out for one: its paint keeps its uvs, and it is
 * not weathered, so nothing of it is marked.
 */
export async function parseTankAsset(data: ArrayBuffer, convert?: (source: Material) => Material | null, surface?: Surface): Promise<Node> {
  // The gun is kept by name: a gun of one material (the Strv 122's bare barrel) would otherwise be joined
  // into its turret's other parts, and could not be pitched. So is a rear car, which bends.
  const model = parseModel(data, convert, { merge: true, keep: ['gun', 'rear'], surface })
  if (surface) return model
  // Any other model has no uvs: the paint gets them boxed round it, for the camo to lie on.
  boxPaint(model, boxUvs)
  markCreases(model)
  return model
}

/** Gives every painted part of `model` its place on the camo by `box` (`boxUvs`, or `boxCustom` beside a baked surface). */
function boxPaint(model: Node, box: (geometry: Geometry) => Geometry) {
  const boxed = new Map<Geometry, Geometry>()
  model.traverse((node) => {
    if (!(node instanceof Mesh) || node.material.name !== 'paint') return
    let geometry = boxed.get(node.geometry)
    if (!geometry) boxed.set(node.geometry, (geometry = box(node.geometry)))
    node.geometry = geometry
  })
}

export async function loadTankModel(url = TANK_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseTankModel(await response.arrayBuffer())
  void loadSurface('tank', TANK_SURFACE)
}

/**
 * A Strv 104 (a Centurion): a hull on two track runs with eight wheels each, and a turret that swings
 * on the hull with a barrel that nods, and a heavy machine gun that turns and nods on its roof. The
 * driver's head shows in a hatch, the gunner's in the turret's cupola; the machine gunner is a soldier
 * in the roof hatch (`Riders`). Its wheels and tracks roll with its movement (`RunningGear`).
 */
export class TankModel implements VehicleModel {
  readonly root = new Group()
  /** The turret node; a turretless tank (the Strv S) has none. */
  private readonly turret: Node | null
  private readonly gun: Node
  private readonly gunRest: number
  /** The roof gun: what turns and what nods; a tank without one (the Strv S) has neither. */
  private readonly roofMount: Node | null
  private readonly roofGun: Node | null
  private readonly gear: RunningGear
  private readonly heads: Mesh[] = []
  private readonly paint: Material
  /** This tank's own copies of the model's other lit materials, weathered as it is. */
  private readonly worn: Material[]
  /** `performance.now()` of the last shot, for the barrel's recoil stroke. */
  private firedAt = -Infinity
  private readonly pivot = new Vector3()
  private readonly aim = new Vector3()
  private readonly matrix = new Matrix4()

  constructor(id: number, source: Node | null = asset, private readonly layout: TankLayout = TANK_LAYOUT) {
    if (!source) throw new Error('loadTankModel() must finish before tanks are created')
    const model = source.clone()
    this.root.add(model)
    const look = lookOf(layout.kind)
    // A plain coat or camouflage, whichever its look says; on a baked surface the camo has its own place (`boxCustom`).
    const coat = look.paint && 'camo' in look.paint ? { map: camoTexture(pick(camoOf(layout.kind), id)), mapCustom: !!layout.surface } : { color: pick(coatsOf(layout.kind), id) }
    this.paint = litMaterial({ ...coat, ...MATTE, ...surfaced(layout.surface) })
    model.traverse((node) => {
      if (node instanceof Mesh && node.material.name === 'paint') node.material = this.paint
    })
    // Its paint and the rest of its armour are worn by the field, each tank as much as its id says.
    this.worn = weatherVehicle(model, layout.kind, id, [this.paint])
    this.turret = model.getObjectByName('turret') ?? null
    this.gun = model.getObjectByName('gun')!
    this.gunRest = this.gun.position.z
    this.roofMount = model.getObjectByName('mg') ?? null
    this.roofGun = model.getObjectByName('mg_gun') ?? null
    this.gear = new RunningGear(model, look.tracks, layout.wheelRadius, layout.trackHalf)

    const headGeometry = sphereGeometry(0.2, 12, 10)
    for (let seat = 0; seat < CAR_SEATS; seat++) {
      const head = new Mesh(headGeometry, litMaterial({ color: 0xffffff }))
      head.userData.head = true
      head.visible = false
      head.castShadow = true
      this.heads.push(head)
      if (seat === 0 && look.driverHead) {
        head.position.set(...look.driverHead)
        this.root.add(head)
      } else if (seat === TANK_MG_SEAT) {
        // Drawn as the soldier they are, since they can be shot.
        continue
      } else if (seat === 1 && this.turret && look.gunnerHead) {
        head.position.set(...look.gunnerHead)
        this.turret.add(head)
      }
    }
  }

  /**
   * Places the tank and animates it. `turret` is the gun's angles in the hull frame; `seats` the
   * occupant ids, 0 for empty (seat 0 drives, seat 1 works the gun). `steer` is unused: a tank
   * turns by the difference between its tracks, which is read off the movement.
   */
  update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    _steer: number,
    seats: readonly number[],
    turret?: Turret | null,
  ) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    this.gear.follow(this.root.position, this.root.quaternion)

    // A turretless tank's gun is fixed in the hull, whatever yaw it is sent.
    if (this.turret) this.turret.rotation.y = turret?.yaw ?? 0
    this.gun.rotation.x = turret?.pitch ?? 0
    // The barrel slides back and eases home over a third of a second.
    this.gun.position.z = this.gunRest + slideBack(slideOf(this.layout.kind), (performance.now() - this.firedAt) / 1000)
    this.heads.forEach((head, seat) => {
      if (!head.parent) return
      const occupant = seats[seat] ?? 0
      head.visible = occupant !== 0
      if (occupant !== 0) {
        head.material.color.setHex(colorFor(occupant))
        head.material.needsUpdate()
      }
    })
  }

  /** Draws its wheels for an eye `metres` off (`RunningGear.setDistance`). */
  setDistance(metres: number) {
    this.gear.setDistance(metres)
  }

  /** Points the roof gun: its angles are from the turret. */
  setPintle(pintle: Pintle | null) {
    if (!this.roofMount || !this.roofGun) return
    this.roofMount.rotation.y = pintle?.yaw ?? 0
    this.roofGun.rotation.x = pintle?.pitch ?? 0
  }

  /** The roof gun in world space as of the last `update`: where it turns and the unit aim direction; null without one. */
  pintleBarrel() {
    if (!this.roofGun) return null
    this.root.updateMatrixWorld(true)
    this.roofGun.getWorldPosition(this.pivot)
    this.aim.set(0, 0, -1).transformDirection(this.matrix.fromArray(this.roofGun.matrixWorld))
    return { origin: this.pivot.clone(), direction: this.aim.clone() }
  }

  /** Whether the turret is on, for a tank that has one. */
  get turretOn() {
    return this.turret?.visible ?? false
  }

  /** Shows the turret, or hides it once it has been shot off. */
  setTurret(on: boolean) {
    if (this.turret) this.turret.visible = on
  }

  /**
   * A copy of the turret, with the gun, as it stands now in the world, for flying off as debris; null
   * for a tank with none or one that is already off. Add the copy to the scene and throw it.
   */
  turretCopy(): Node | null {
    if (!this.turret?.visible) return null
    this.root.updateMatrixWorld(true)
    const copy = this.turret.clone()
    // The gunner's head stays with the crew who died with it.
    copy.traverse((node) => {
      if (node.userData.head) node.visible = false
    })
    copy.setFromMatrix(this.turret.matrixWorld)
    return copy
  }

  /** A shell was just fired: the barrel kicks back. */
  recoil() {
    this.firedAt = performance.now()
  }

  /** The barrel in world space as of the last `update`: the turret ring and the unit aim direction. */
  barrel() {
    this.root.updateMatrixWorld(true)
    this.gun.getWorldPosition(this.pivot)
    this.aim.set(0, 0, -1).transformDirection(this.matrix.fromArray(this.gun.matrixWorld))
    return { origin: this.pivot.clone(), direction: this.aim.clone() }
  }

  /** Frees what this tank owns; the model's geometry and other materials are shared by every tank. */
  dispose() {
    this.paint.dispose()
    for (const material of this.worn) material.dispose()
    this.gear.dispose()
    for (const head of this.heads) head.material.dispose()
    this.heads[0]?.geometry.dispose()
    this.root.removeFromParent()
  }
}
