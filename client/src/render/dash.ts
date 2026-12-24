import { Matrix4, type Node, Vector3 } from '@ragnarok/engine'
import { CAR_DIAL_TOP, DIAL_SWEEP } from '@/sim/consts'

/** How many times further the steering wheel turns than what it steers. */
const STEERING_RATIO = 4

/** What moves on a model's dash as its driver sees it: the steering wheel (`steering`) and the speedometer's needle (`needle_speed`), either of which a model may lack. */
export class Dash {
  /** Turns about its column, the node's own Z. */
  private readonly steering: Node | null
  /** Turns about the dial's face, the node's own Z. */
  private readonly needle: Node | null
  /** Where the needle turns, in the vehicle's frame (its panel hangs there, `speedoMarks`); null without one. */
  readonly speedoPivot: readonly [number, number, number] | null = null

  /** Of the model under `root`, which stands at the origin until it is first placed; `lock` is how far it steers at full lock, radians. */
  constructor(root: Node, private readonly lock: number) {
    this.steering = root.getObjectByName('steering') ?? null
    this.needle = root.getObjectByName('needle_speed') ?? null
    if (!this.needle) return
    root.updateMatrixWorld(true)
    const at = new Vector3().applyMatrix4(new Matrix4().fromArray(this.needle.matrixWorld))
    this.speedoPivot = [at.x, at.y, at.z]
  }

  /** Turns the wheel by `steer`, -1 full left to 1 full right, as seen from the driver's seat, looking along the column at its face. */
  steer(steer: number) {
    if (this.steering) this.steering.rotation.z = -steer * this.lock * STEERING_RATIO
  }

  /** Turns the needle to `speed`, m/s: clockwise as the driver looks at it, from down and to the left. */
  read(speed: number) {
    if (this.needle) this.needle.rotation.z = -(Math.max(0, Math.min(1, speed / CAR_DIAL_TOP)) - 0.5) * DIAL_SWEEP
  }
}
