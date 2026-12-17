import { Group, Mesh, sphereGeometry, type Geometry, type Material, type Node, Matrix4, Vector3 } from '@ragnarok/engine'
import { parseModel } from './models'
import { MATTE, litMaterial } from './lit'
import { boxUvs, camoTexture } from './camo'
import { markCreases, weatherVehicle } from './creases'
import { linksPerMetre, trackMaterial } from './tracks'
import { CAR_SEATS, KIND_TANK, TANK_MG_SEAT, TANK_TRACK_HALF } from '@/sim/consts'
import { wrapAngle } from '@/net/codec'
import type { Pintle, Turret } from '@/entities/units'
import { colorFor } from '@/profile'
import type { VehicleModel } from './car'
import { assetUrl } from '@/assets'
import { camoOf, FAR_WHEELS, lookOf, pick, slideBack, slideOf } from './looks'

export const TANK_MODEL_URL = assetUrl('models/tank.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_tank.py): the tracks' speed over them is what rolls them. */
const WHEEL_RADIUS = 0.38

/**
 * What differs between the tanks this model draws: their kind, whose look (`looks.ts`) gives its camo, its
 * gun's slide and where each seat's head shows, and how the tracks turn the wheels.
 */
export interface TankLayout {
  kind: number
  wheelRadius: number
  trackHalf: number
}

const TANK_LAYOUT: TankLayout = { kind: KIND_TANK, wheelRadius: WHEEL_RADIUS, trackHalf: TANK_TRACK_HALF }

let asset: Node | null = null

/**
 * Parses `tank.glb` (built by `tools/vehicles/build_tank.py`) for every `TankModel` to share. Its
 * materials become flat lit ones to match the rest of the scene; `paint` is replaced per tank by camo.
 */
export async function parseTankModel(data: ArrayBuffer) {
  asset = await parseTankAsset(data)
}

/**
 * Parses a tank-family `.glb` into lit materials, for `TankModel` and its kin to share, with every lit
 * part's creases marked for its weathering (`creases.ts`).
 */
export async function parseTankAsset(data: ArrayBuffer): Promise<Node> {
  // The gun is kept by name: a gun of one material (the Strv 122's bare barrel) would otherwise be joined
  // into its turret's other parts, and could not be pitched.
  const model = parseModel(data, undefined, { merge: true, keep: ['gun'] })
  // The model has no uvs: the paint gets them boxed round it, for the camo to lie on.
  const boxed = new Map<Geometry, Geometry>()
  model.traverse((node) => {
    if (!(node instanceof Mesh) || node.material.name !== 'paint') return
    let geometry = boxed.get(node.geometry)
    if (!geometry) boxed.set(node.geometry, (geometry = boxUvs(node.geometry)))
    node.geometry = geometry
  })
  markCreases(model)
  return model
}

export async function loadTankModel(url = TANK_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseTankModel(await response.arrayBuffer())
}

/**
 * A Strv 104 (a Centurion): a hull on two track runs with eight wheels each, and a turret that swings
 * on the hull with a barrel that nods, and a heavy machine gun that turns and nods on its roof. The
 * driver's head shows in a hatch, the gunner's in the turret's cupola; the machine gunner is a soldier
 * in the roof hatch (`Riders`). Wheels roll with the movement of each track (so turning on the spot rolls them
 * in opposite directions), and each track's links run round with them (`tracks.ts`), the sprocket's teeth
 * staying between the links.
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
  /**
   * The wheels of each side, and how far each turns for a turn of a road wheel (its `gearing` in the
   * model, written by `tracked_wheels` in tools/vehicles/common.py): the track goes round the sprocket
   * and the idler on its own thickness, and the sprocket turns a tooth for each link that goes by.
   */
  private readonly spinners: { node: Node; side: number; gearing: number }[] = []
  /** Its wheels as drawn from further off than `FAR_WHEELS`: plain discs that do not turn (`wheel_far`). */
  private readonly farWheels: Node | null
  /** Each side's track, its own material scrolled by how far that side has rolled (`tracks.ts`). */
  private readonly tracks: { material: Material; side: number; perMetre: number }[] = []
  private readonly heads: Mesh[] = []
  private readonly paint: Material
  /** This tank's own copies of the model's other lit materials, weathered as it is. */
  private readonly worn: Material[]
  private roll = { left: 0, right: 0 }
  private placed = false
  /** `performance.now()` of the last shot, for the barrel's recoil stroke. */
  private firedAt = -Infinity
  private lastYaw = 0
  private readonly last = new Vector3()
  private readonly forward = new Vector3()
  private readonly pivot = new Vector3()
  private readonly aim = new Vector3()
  private readonly matrix = new Matrix4()

  constructor(id: number, source: Node | null = asset, private readonly layout: TankLayout = TANK_LAYOUT) {
    if (!source) throw new Error('loadTankModel() must finish before tanks are created')
    const model = source.clone()
    this.root.add(model)
    const look = lookOf(layout.kind)
    this.paint = litMaterial({ map: camoTexture(pick(camoOf(layout.kind), id)), ...MATTE })
    model.traverse((node) => {
      if (node instanceof Mesh && node.material.name === 'paint') node.material = this.paint
      const wheel = /^wheel_([LR])_/.exec(node.name)
      if (wheel) this.spinners.push({ node, side: wheel[1] === 'L' ? -1 : 1, gearing: typeof node.userData.gearing === 'number' ? node.userData.gearing : 1 })
      const track = /^track_([LR])$/.exec(node.name)
      if (track && node instanceof Mesh && look.tracks) {
        node.material = trackMaterial(look.tracks)
        this.tracks.push({ material: node.material, side: track[1] === 'L' ? -1 : 1, perMetre: linksPerMetre(node.geometry) })
      }
    })
    // Its paint and the rest of its armour are worn by the field, each tank as much as its id says.
    this.worn = weatherVehicle(model, layout.kind, id, [this.paint])
    this.turret = model.getObjectByName('turret') ?? null
    this.gun = model.getObjectByName('gun')!
    this.gunRest = this.gun.position.z
    this.roofMount = model.getObjectByName('mg') ?? null
    this.roofGun = model.getObjectByName('mg_gun') ?? null
    this.farWheels = model.getObjectByName('wheel_far') ?? null
    this.setDistance(0)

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
    this.forward.set(0, 0, -1).applyQuaternion(this.root.quaternion)
    const yaw = Math.atan2(-this.forward.x, -this.forward.z)
    if (this.placed) {
      const ahead = this.forward.x * (position[0] - this.last.x) + this.forward.y * (position[1] - this.last.y) + this.forward.z * (position[2] - this.last.z)
      const turned = wrapAngle(yaw - this.lastYaw) * this.layout.trackHalf
      // Turning left (+yaw) holds the left track back and drives the right one on.
      this.roll.left -= (ahead - turned) / this.layout.wheelRadius
      this.roll.right -= (ahead + turned) / this.layout.wheelRadius
    }
    this.last.set(position[0], position[1], position[2])
    this.lastYaw = yaw
    this.placed = true
    for (const { node, side, gearing } of this.spinners) node.rotation.x = (side < 0 ? this.roll.left : this.roll.right) * gearing
    // The links run round each loop as far as its wheels' rims do: the ground run back as the tank goes on.
    for (const { material, side, perMetre } of this.tracks) {
      const ahead = -(side < 0 ? this.roll.left : this.roll.right) * this.layout.wheelRadius * perMetre
      // Kept within one turn of the texture, where a float's steps are fine.
      const offset = ahead - Math.floor(ahead)
      if (offset === material.uvOffset[0]) continue
      material.uvOffset[0] = offset
      material.needsUpdate()
    }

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

  /**
   * Draws its wheels for an eye `metres` off: the turning wheels near, and from further than
   * `FAR_WHEELS` the model's coarse ones in their place, which stand still.
   */
  setDistance(metres: number) {
    if (!this.farWheels) return
    const far = metres > FAR_WHEELS
    this.farWheels.visible = far
    for (const { node } of this.spinners) node.visible = !far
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
    for (const { material } of this.tracks) material.dispose()
    for (const head of this.heads) head.material.dispose()
    this.heads[0]?.geometry.dispose()
    this.root.removeFromParent()
  }
}
