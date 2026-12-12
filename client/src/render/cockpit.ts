import { Quaternion, Vector3, type Node } from '@ragnarok/engine'
import { DASH_LEAN, DIAL_SWEEP, HEIGHT_DIAL_TOP, LIFT_SWEEP, SPEED_DIAL_TOP, STICK_TILT, THROTTLE_SWEEP } from '@/sim/consts'

/**
 * What a pilot's cockpit shows: how far the stick leans right and ahead (-1..1), where the throttle stands (0..1),
 * where the lift lever stands (0 right down ..1 right up: the Ion's climb, a helicopter's collective), and the
 * dials' readings.
 */
export interface CockpitView {
  stick: readonly [number, number]
  throttle: number
  lift: number
  /** How fast the craft goes, m/s, and how high it is over the ground or the water, metres. */
  speed: number
  height: number
}

const X = new Vector3(1, 0, 0)
const Z = new Vector3(0, 0, 1)
/** The way out of the dash's face, towards the pilot's eye: a needle turns about it. */
const DASH_NORMAL = new Vector3(0, Math.sin(DASH_LEAN), Math.cos(DASH_LEAN))
const clamp01 = (value: number) => Math.max(0, Math.min(1, value))

/**
 * The pilot's cockpit inside a model (`common.cockpit` in `tools/vehicles/`, `shared::cockpit`): the dash with
 * its dials, the stick, the levers the kind flies with (a throttle, a lift lever) and the needles. It is drawn only from the pilot's seat in first
 * person, and the stick, lever and needles are moved for what they show, as the headset moves them
 * (`crates/quest/src/cockpit.rs`).
 */
export class Cockpit {
  private readonly lean = new Quaternion()
  private readonly side = new Quaternion()

  private constructor(
    private readonly root: Node,
    private readonly stick: Node,
    private readonly throttle: Node | null,
    private readonly lift: Node | null,
    private readonly needles: readonly [Node, Node],
  ) {
    root.visible = false
  }

  /** The cockpit in `model`, if it has one. */
  static of(model: Node): Cockpit | null {
    const root = model.getObjectByName('cockpit')
    const part = (name: string) => model.getObjectByName(name)
    const [stick, speed, height] = [part('stick'), part('needle_speed'), part('needle_height')]
    if (!root || !stick || !speed || !height) return null
    return new Cockpit(root, stick, part('throttle') ?? null, part('lift_lever') ?? null, [speed, height])
  }

  /** Shows it posed by `view`, or hides it for `null`. */
  show(view: CockpitView | null) {
    this.root.visible = view !== null
    if (!view) return
    // Leaning ahead is a turn about -x, and to the right one about -z.
    this.side.setFromAxisAngle(Z, -view.stick[0] * STICK_TILT)
    this.lean.setFromAxisAngle(X, -view.stick[1] * STICK_TILT)
    this.stick.quaternion.copy(this.side).multiply(this.lean)
    this.throttle?.quaternion.setFromAxisAngle(X, -(clamp01(view.throttle) - 0.5) * THROTTLE_SWEEP)
    // Built in the middle of its travel; raised, its arm turns up about +x.
    this.lift?.quaternion.setFromAxisAngle(X, (clamp01(view.lift) - 0.5) * LIFT_SWEEP)
    // A needle turns clockwise as the pilot looks at it: about the dash's normal, the other way.
    const shares = [view.speed / SPEED_DIAL_TOP, view.height / HEIGHT_DIAL_TOP]
    this.needles.forEach((needle, k) => needle.quaternion.setFromAxisAngle(DASH_NORMAL, -(clamp01(shares[k]!) - 0.5) * DIAL_SWEEP))
  }
}
