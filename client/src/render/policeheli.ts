import { Matrix4, Vector3, type Node } from '@ragnarok/engine'
import type { Turret } from '@/entities/units'
import { POLICE_HELI_GUN_LENGTH, POLICE_HELI_GUN_YAW_CENTRE, POLICE_HELI_LAMP } from '@/sim/consts'
import { assetUrl } from '@/assets'
import { LightBar, type Flasher } from './lightbar'
import { parseToonModel } from './models'
import { RotorModel, type RotorLook } from './rotor'
import { toonMaterial } from './toon'

export const POLICE_HELI_MODEL_URL = assetUrl('models/police_heli.glb')

/** Two long blades turn slower than the gunship's five, and the tail rotor about five times as fast as them. */
const ROTORS: RotorLook = { speed: 22, tail: 1.4 }
const GLASS_OPACITY = 0.35
/** How far the searchlight is dipped below the nose: a rise over a run of 1. */
const LAMP_DIP = 0.3
/** How far ahead of the lamp's middle the beam starts, metres, so it does not light the nose over it. */
const LAMP_AHEAD = 0.3
/** How far the door gun kicks back along its line when it fires, metres, and for how long, seconds. */
const RECOIL_STROKE = 0.04
const RECOIL_SECONDS = 0.05
let asset: Node | null = null

/**
 * Parses `police_heli.glb` (built by `tools/vehicles/build_police_heli.py`) for every `PoliceHeliModel` to
 * share. They all wear the one livery, so there is no paint to replace.
 */
export async function parsePoliceHeliModel(data: ArrayBuffer) {
  asset = parseToonModel(data, (source) => {
    if (source.name !== 'glass') return null
    return toonMaterial({ color: source.color, name: source.name, blend: 'alpha', opacity: GLASS_OPACITY, depthWrite: false })
  }, { merge: true })
}

export async function loadPoliceHeliModel(url = POLICE_HELI_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parsePoliceHeliModel(await response.arrayBuffer())
}

/**
 * A Huey in police white, blue and yellow: skids, a long boom, a wide two-blade rotor, a searchlight fixed
 * under the nose, two blue beacons on the roof and a heavy machine gun on a post in the open right-hand
 * door, which the gunner (seat 1) swings round that side. The cabin's box and the tail's solids are the
 * physics hull; the rotor is drawn only.
 */
export class PoliceHeliModel extends RotorModel implements Flasher {
  private readonly turret: Node
  private readonly gun: Node
  private readonly gunRest: number
  private readonly lights: LightBar
  /** `performance.now()` of the last round, for the gun's kick. */
  private firedAt = -Infinity
  private readonly pivot = new Vector3()
  private readonly aim = new Vector3()
  private readonly matrix = new Matrix4()
  private readonly beam = { at: new Vector3(), direction: new Vector3() }

  constructor() {
    if (!asset) throw new Error('loadPoliceHeliModel() must finish before police helicopters are created')
    const model = asset.clone()
    super(model, ROTORS)
    this.turret = model.getObjectByName('turret')!
    this.gun = model.getObjectByName('gun')!
    this.gunRest = this.gun.position.z
    this.lights = new LightBar(model)
    // Out of the door until the server says where it points.
    this.turret.rotation.y = POLICE_HELI_GUN_YAW_CENTRE
  }

  /** Places the helicopter, turns its rotors and the door gun: `turret` is its angles in the hull frame. */
  override update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    steer: number,
    seats: readonly number[],
    turret?: Turret | null,
  ) {
    super.update(position, rotation, steer, seats)
    this.turret.rotation.y = turret?.yaw ?? POLICE_HELI_GUN_YAW_CENTRE
    this.gun.rotation.x = turret?.pitch ?? 0
    const since = (performance.now() - this.firedAt) / 1000
    this.gun.position.z = this.gunRest + (since < RECOIL_SECONDS ? RECOIL_STROKE * (1 - since / RECOIL_SECONDS) : 0)
  }

  /** A round was just fired: the gun kicks back. */
  recoil() {
    this.firedAt = performance.now()
  }

  /** The gun in world space as of the last `update`: its pivot and the unit aim direction. */
  barrel() {
    this.root.updateMatrixWorld(true)
    this.gun.getWorldPosition(this.pivot)
    this.aim.set(0, 0, -1).transformDirection(this.matrix.fromArray(this.gun.matrixWorld))
    return { origin: this.pivot.clone(), direction: this.aim.clone() }
  }

  /** Where rounds leave the gun in world space. */
  muzzle() {
    const { origin, direction } = this.barrel()
    return origin.addScaledVector(direction, POLICE_HELI_GUN_LENGTH)
  }

  /** From just ahead of the lamp under the nose, along it and dipped towards the ground ahead. */
  searchlight() {
    const { position, quaternion } = this.root
    const [x, y, z] = POLICE_HELI_LAMP
    this.beam.at.set(x, y, z - LAMP_AHEAD).applyQuaternion(quaternion)
    this.beam.at.x += position.x
    this.beam.at.y += position.y
    this.beam.at.z += position.z
    this.beam.direction.set(0, -LAMP_DIP, -1).normalize().applyQuaternion(quaternion)
    return this.beam
  }

  get hasBeacons(): boolean {
    return this.lights.complete
  }

  flash(lit: 0 | 1 | null): Vector3 | null {
    return this.lights.flash(lit, this.root)
  }
}
