import { Group, type Node } from '@ragnarok/engine'
import { litMaterial } from './lit'
import { ModelFile, parseModel, plainMaterial, swapMaterial } from './models'
import { colorFor } from '@/profile'
import type { VehicleModel } from './car'

/** Props spin this fast with someone at the controls, rad/s, and wind down over about a second without. */
const PROP_SPIN = 90
const PROP_SPIN_DOWN = 1.2

/**
 * `drone.glb` (built by `tools/vehicles/build_drones.py`): the frame, its four props (`prop_FL` and the
 * rest) and the camera at the nose, in the material `light` that a drone wears in its pilot's colour.
 */
export const DRONE_MODEL = new ModelFile('drone', (data) => parseModel(data, plainMaterial, { merge: true, keep: ['light'] }))

/**
 * An FPV drone: a quad frame with a charge slung under it and a camera at the nose, lit in its pilot's
 * colour. Its props spin while it is flown and wind down once the link is lost.
 */
export class DroneModel implements VehicleModel {
  readonly root = new Group()
  /** The props, front left, front right, rear left and rear right. */
  private readonly props: Node[]
  private readonly light = litMaterial({ color: 0xffffff })
  private spin = 0
  private speed = 0
  private last = performance.now()

  constructor(_id: number) {
    const model = DRONE_MODEL.clone()
    this.root.add(model)
    swapMaterial(model, 'light', this.light)
    this.props = ['FL', 'FR', 'RL', 'RR'].map((corner) => model.getObjectByName(`prop_${corner}`)!)
  }

  /** Places the drone. `seats[0]` is its pilot, or 0 once the link is lost. */
  update(position: readonly [number, number, number], rotation: readonly [number, number, number, number], _steer: number, seats: readonly number[]) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    const now = performance.now()
    const dt = Math.min(0.1, (now - this.last) / 1000)
    this.last = now
    const pilot = seats[0] ?? 0
    this.speed = pilot !== 0 ? PROP_SPIN : Math.max(0, this.speed - (PROP_SPIN / PROP_SPIN_DOWN) * dt)
    this.spin += this.speed * dt
    this.props.forEach((prop, index) => {
      // Diagonal pairs turn opposite ways, as on a real quad.
      prop.rotation.y = index === 0 || index === 3 ? this.spin : -this.spin
    })
    if (pilot !== 0) this.light.color.setHex(colorFor(pilot))
  }

  /** Frees what this drone owns; the model's shared parts stay. */
  dispose() {
    this.light.dispose()
    this.root.removeFromParent()
  }
}
