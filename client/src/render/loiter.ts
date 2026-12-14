import { Group, type Node } from '@ragnarok/engine'
import { litMaterial } from './lit'
import { ModelFile, parseModel, plainMaterial, swapMaterial } from './models'
import { colorFor } from '@/profile'
import type { VehicleModel } from './car'
import { followSpeed, propOf, propSpeed } from './looks'
import { KIND_LOITER } from '@/net/codec'

/** How its pusher prop turns (`KindLook.prop`): at speed at once with someone at the controls, winding down over about two seconds without. */
const PROP = propOf(KIND_LOITER)

/**
 * `loiter.glb` (built by `tools/vehicles/build_drones.py`): the wing and body, the pusher `prop` at the tail
 * and the lamp on the nose, in the material `light` that a drone wears in its pilot's colour.
 */
export const LOITER_MODEL = new ModelFile('loiter', (data) => parseModel(data, plainMaterial, { merge: true, keep: ['light'] }))

/**
 * A loitering drone: a delta wing with a cylinder body, wingtip fins and a pusher prop at the tail,
 * with a light in its pilot's colour on the nose. The prop spins while it is flown and winds down
 * once the link is lost.
 */
export class LoiterModel implements VehicleModel {
  readonly root = new Group()
  private readonly prop: Node
  private readonly light = litMaterial({ color: 0xffffff })
  private spin = 0
  private speed = 0
  private last = performance.now()

  constructor(_id: number) {
    const model = LOITER_MODEL.clone()
    this.root.add(model)
    swapMaterial(model, 'light', this.light)
    this.prop = model.getObjectByName('prop')!
  }

  /** Places the drone. `seats[0]` is its pilot, or 0 once the link is lost. */
  update(position: readonly [number, number, number], rotation: readonly [number, number, number, number], _steer: number, seats: readonly number[]) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    const now = performance.now()
    const dt = Math.min(0.1, (now - this.last) / 1000)
    this.last = now
    const pilot = seats[0] ?? 0
    this.speed = followSpeed(this.speed, propSpeed(PROP, pilot !== 0, false, 0), PROP.up, PROP.down, dt)
    this.spin += this.speed * dt
    this.prop.rotation.z = this.spin
    if (pilot !== 0) this.light.color.setHex(colorFor(pilot))
  }

  /** Frees what this drone owns; the model's shared parts stay. */
  dispose() {
    this.light.dispose()
    this.root.removeFromParent()
  }
}
