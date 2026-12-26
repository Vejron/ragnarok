import { Group, Material, Mesh, cylinderGeometry, sphereGeometry } from '@ragnarok/engine'
import { ModelFile } from './models'
import type { VehicleModel } from './car'
import { GMLRS_HALF_EXTENTS, MISSILE_HALF_EXTENTS } from '@/sim/consts'
/** The body's radius, metres. */
const BODY_R = 0.17

/** The motor's fire: a long tongue out of the nozzle along +Z, a white-hot core inside it, and the glare at its root. */
const FLAME = cylinderGeometry(0.01, BODY_R * 0.85, 1.5, 10)
FLAME.rotateX(Math.PI / 2)
FLAME.translate(0, 0, 0.75)
const CORE = cylinderGeometry(0.01, BODY_R * 0.45, 0.8, 8)
CORE.rotateX(Math.PI / 2)
CORE.translate(0, 0, 0.4)
const GLARE = sphereGeometry(0.24, 8, 6)

/** `missile.glb` and `gmlrs.glb` (built by `tools/vehicles/build_drones.py`): the body, nose, nozzle, canards and fins of a submarine's missile and of a HIMARS's rocket. */
export const MISSILE_MODEL = new ModelFile('missile')
export const GMLRS_MODEL = new ModelFile('gmlrs')
/** Where the nozzle ends in each, metres behind its middle. */
const NOZZLE: ReadonlyMap<ModelFile, number> = new Map([[MISSILE_MODEL, MISSILE_HALF_EXTENTS[2] * 0.8 + 0.2], [GMLRS_MODEL, GMLRS_HALF_EXTENTS[2]]])

/**
 * A guided missile, a submarine's or a HIMARS's rocket: a slim body with a pointed nose, four small canards
 * behind it and four fins at the tail, and a flickering tongue of fire out of its nozzle while its motor burns (while its
 * flier still has it). The smoke and the sparks behind it are particles (`missileExhaust`).
 */
export class MissileModel implements VehicleModel {
  readonly root = new Group()
  private readonly fire = new Material({ color: 0xff9a3a, emissive: 0xff7a1a, lit: false, blend: 'additive', opacity: 0.85, depthWrite: false })
  private readonly hot = new Material({ color: 0xfff2c8, emissive: 0xffe9a0, lit: false, blend: 'additive', opacity: 1, depthWrite: false })
  /** The fire behind the nozzle: tongue, core and glare. */
  private readonly flame = new Group()

  constructor(_id: number, file = MISSILE_MODEL) {
    this.root.add(file.clone())
    this.flame.position.set(0, 0, NOZZLE.get(file)!)
    this.root.add(this.flame)
    for (const [geometry, material] of [[FLAME, this.fire], [CORE, this.hot], [GLARE, this.fire]] as const) {
      const mesh = new Mesh(geometry, material)
      mesh.castShadow = false
      this.flame.add(mesh)
    }
  }

  /** Places the missile. `seats[0]` is its flier, or 0 once the link is lost and its motor has stopped. */
  update(position: readonly [number, number, number], rotation: readonly [number, number, number, number], _steer: number, seats: readonly number[]) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    const burning = (seats[0] ?? 0) !== 0
    this.flame.visible = burning
    if (burning) {
      const flicker = 0.85 + Math.random() * 0.3
      this.flame.scale.set(flicker, flicker, 0.8 + Math.random() * 0.6)
    }
  }

  /** Frees what this missile owns; the model's shared parts stay. */
  dispose() {
    for (const material of [this.fire, this.hot]) material.dispose()
    this.root.removeFromParent()
  }
}
