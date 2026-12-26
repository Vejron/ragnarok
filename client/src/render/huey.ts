import { Matrix4, Vector3, type Node } from '@ragnarok/engine'
import type { Turret } from '@/entities/units'
import { HUEY_GUN_LENGTH, HUEY_GUN_YAW_CENTRE, KIND_HUEY } from '@/sim/consts'
import { assetUrl } from '@/assets'
import { loadSurface, plainSurface } from './baked'
import { parsePaintedModel } from './models'
import { RotorModel } from './rotor'
import { GLASSY, MATTE, litMaterial } from './lit'
import { rotorOf, searchlightOf, slideBack, slideOf } from './looks'

export const HUEY_MODEL_URL = assetUrl('models/huey.glb')

/** What its surface is baked into: plain until it has loaded. */
export const HUEY_SURFACE = plainSurface()
/** How its panes are drawn: the windows, and the green ones over the pilots, too dark to mirror the sky. */
const PANES: Record<string, object> = { glass: { opacity: 0.35, ...GLASSY }, tint: { opacity: 0.7, ...MATTE } }
/** Where the searchlight fixed under the nose is, how far ahead of it its beam starts, and how far it is dipped (`looks`). */
const LAMP = (() => {
  const searchlight = searchlightOf(KIND_HUEY)
  if (!('nose' in searchlight)) throw new Error('its searchlight is fixed under its nose')
  return searchlight
})()
let asset: Node | null = null

/**
 * Parses `huey.glb` (built by `tools/vehicles/build_huey.py`) for every `HueyModel` to share. Its `airframe` is
 * painted from the model's picture, matt, over its baked surface: they all wear the one livery.
 */
export async function parseHueyModel(data: ArrayBuffer) {
  asset = await parsePaintedModel(data, (source) => {
    const pane = PANES[source.name]
    if (pane) return litMaterial({ color: source.color, name: source.name, blend: 'alpha', depthWrite: false, ...pane })
    return source.map ? litMaterial({ color: source.color, name: source.name, map: source.map, ...MATTE }) : null
  }, { merge: true, surface: HUEY_SURFACE })
}

export async function loadHueyModel(url = HUEY_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseHueyModel(await response.arrayBuffer())
  void loadSurface('huey', HUEY_SURFACE)
}

/**
 * An army Huey: skids, a long boom, a wide two-blade rotor, a searchlight fixed under the nose and a heavy
 * machine gun on a post in the open right-hand door, which the gunner (seat 1) swings round that side. The
 * cabin's box and the solids of its roof and tail are the physics hull; the rotor is drawn only.
 */
export class HueyModel extends RotorModel {
  private readonly turret: Node
  private readonly gun: Node
  private readonly gunRest: number
  /** `performance.now()` of the last round, for the gun's kick. */
  private firedAt = -Infinity
  private readonly pivot = new Vector3()
  private readonly aim = new Vector3()
  private readonly matrix = new Matrix4()
  private readonly beam = { at: new Vector3(), direction: new Vector3() }

  constructor() {
    if (!asset) throw new Error('loadHueyModel() must finish before Hueys are created')
    const model = asset.clone()
    super(model, rotorOf(KIND_HUEY))
    this.turret = model.getObjectByName('turret')!
    this.gun = model.getObjectByName('gun')!
    this.gunRest = this.gun.position.z
    // Out of the door until the server says where it points.
    this.turret.rotation.y = HUEY_GUN_YAW_CENTRE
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
    this.turret.rotation.y = turret?.yaw ?? HUEY_GUN_YAW_CENTRE
    this.gun.rotation.x = turret?.pitch ?? 0
    const since = (performance.now() - this.firedAt) / 1000
    this.gun.position.z = this.gunRest + slideBack(slideOf(KIND_HUEY), since)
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
    return origin.addScaledVector(direction, HUEY_GUN_LENGTH)
  }

  /** From just ahead of the lamp under the nose, along it and dipped towards the ground ahead. */
  searchlight() {
    const { position, quaternion } = this.root
    const [x, y, z] = LAMP.nose
    this.beam.at.set(x, y, z - LAMP.ahead).applyQuaternion(quaternion)
    this.beam.at.x += position.x
    this.beam.at.y += position.y
    this.beam.at.z += position.z
    this.beam.direction.set(0, -LAMP.dip, -1).normalize().applyQuaternion(quaternion)
    return this.beam
  }
}
