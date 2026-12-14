import { Group, Quaternion, Vector3, type Material, type Node } from '@ragnarok/engine'
import type { VehicleModel } from './car'
import { litMaterial } from './lit'
import { ModelFile, swapMaterial } from './models'
import { RAFT_MOTOR_SWING, RAFT_TURN_RATE, KIND_RAFT } from '@/sim/consts'
import { coatsOf, followSpeed, pick, propOf, propSpeed } from './looks'

/**
 * `raft.glb` (built by `tools/vehicles/build_raft.py`): the boat, its tubes in the material `paint`, and
 * on its transom the outboard (`motor`) with its propeller (`prop`).
 */
export const RAFT_MODEL = new ModelFile('raft')

/** How quickly the drawn tiller follows the helm, per second. */
const HELM_EASE = 6
/** How its outboard's propeller turns (`KindLook.prop`). */
const PROP = propOf(KIND_RAFT)

const ease = (from: number, to: number, rate: number) => from + (to - from) * Math.min(1, rate)

/**
 * The raft: an inflatable river-rafting boat for two, its tubes in a rafting colour running round from
 * stern to a kicked-up bow, a rubbing strake low on them and a grab line along their tops, a floor and a
 * thwart across the bow, a fuel tank and two paddles stowed inside, and a big outboard on its transom.
 *
 * The outboard swings on its bracket as its driver puts the tiller over: neither is on the wire, so the
 * helm is read from how fast the raft is turning. Its propeller spins while someone has the tiller.
 */
export class RaftModel implements VehicleModel {
  readonly root = new Group()
  /** Its tubes, in its colour. */
  private readonly rubber: Material
  private readonly motor: Node
  private readonly prop: Node
  private readonly turn = new Quaternion()
  private helm = 0
  private spin = 0
  /** How fast its propeller is drawn turning, rad/s. */
  private propSpeed = 0
  private lastYaw: number | null = null
  private lastAt = 0
  private lastPosition: [number, number, number] | null = null

  constructor(id: number) {
    const model = RAFT_MODEL.clone()
    this.root.add(model)
    this.rubber = litMaterial({ color: pick(coatsOf(KIND_RAFT), id), name: 'paint' })
    swapMaterial(model, 'paint', this.rubber)
    this.motor = model.getObjectByName('motor')!
    this.prop = model.getObjectByName('prop')!
  }

  update(position: readonly [number, number, number], rotation: readonly [number, number, number, number], _steer: number, seats: readonly number[]) {
    this.root.position.set(...position)
    this.root.quaternion.set(...rotation)
    const now = performance.now()
    const dt = this.lastAt ? Math.min(0.1, (now - this.lastAt) / 1000) : 0
    this.lastAt = now
    // Its heading, and how fast that turns: the helm the driver holds.
    this.turn.set(...rotation)
    const nose = new Vector3(0, 0, -1).applyQuaternion(this.turn)
    const yaw = Math.atan2(-nose.x, -nose.z)
    let rate = 0
    if (this.lastYaw !== null && dt > 0) {
      let change = yaw - this.lastYaw
      if (change > Math.PI) change -= 2 * Math.PI
      if (change < -Math.PI) change += 2 * Math.PI
      rate = change / dt
    }
    this.lastYaw = yaw
    const manned = (seats[0] ?? 0) !== 0
    // Turning right (the yaw falling) the outboard swings its propeller out to the right, which throws
    // the stern left.
    const wanted = manned ? Math.max(-1, Math.min(1, -rate / RAFT_TURN_RATE)) * RAFT_MOTOR_SWING : 0
    this.helm = ease(this.helm, wanted, dt * HELM_EASE)
    this.motor.rotation.y = this.helm
    // Its propeller spins while someone has the tiller, faster the faster it goes.
    let speed = 0
    if (this.lastPosition && dt > 0) speed = Math.hypot(position[0] - this.lastPosition[0], position[2] - this.lastPosition[2]) / dt
    this.lastPosition = [position[0], position[1], position[2]]
    this.propSpeed = followSpeed(this.propSpeed, propSpeed(PROP, manned, false, speed), PROP.up, PROP.down, dt)
    this.spin += this.propSpeed * dt
    this.prop.rotation.z = this.spin % (2 * Math.PI)
  }

  dispose() {
    this.rubber.dispose()
    this.root.removeFromParent()
  }
}
