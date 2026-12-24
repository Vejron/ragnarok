import { driverNews } from './wasm/sim'
import { SCANNER_AIR } from './consts'
import { timedPhysics as timed, type Neighbour, type SimMotor, type VehiclePose } from './motor'
import type { CarvedBuilding, ClientHands, InputFrame } from '@/net/codec'
import type { DriveState } from '@/entities/units'
import type { Turn } from './rear'

/** A drawn vehicle: world pose and front wheel steering as a fraction of the lock. */
export interface DrivenPose {
  position: [number, number, number]
  rotation: [number, number, number, number]
  steer: number
  /** How the rear car of one built of two is turned against its front one; no turn for any other. */
  bend: Turn
}

/** How fast the rear car of a vehicle built of two turns about the world's axes, rad/s, as a snapshot has it. */
export type Swing = readonly [number, number, number]

/** A Titan's feet as a snapshot has them: where each is in the world (left, right), and its `step` and `weight`. */
export interface Feet {
  at: readonly [readonly [number, number, number], readonly [number, number, number]]
  step: number
  weight: number
}

/** A Titan's fists as a snapshot has them: where each is (left, right), metres in its hull's frame. */
export type Fists = readonly [readonly [number, number, number], readonly [number, number, number]]

/** The holes in buildings as `ClientSim::driverTakeRams` gives them, as a `Carved` message would tell of them. */
function ramsOf(numbers: Float64Array): CarvedBuilding[] {
  const rams: CarvedBuilding[] = []
  for (let at = 0; at + 8 <= numbers.length; ) {
    const [col, row, index, x, y, z, blasted, fell] = numbers.subarray(at, at + 8) as unknown as [number, number, number, number, number, number, number, number]
    const cells = [...numbers.subarray(at + 8, at + 8 + blasted + fell)]
    rams.push({ col, row, index, point: [x, y, z], blasted: cells.slice(0, blasted), fell: cells.slice(blasted) })
    at += 8 + blasted + fell
  }
  return rams
}

/**
 * Client-side prediction of the vehicle the local player drives: `client_core::drive::Driver`, which
 * the Quest runs too, inside the physics' WASM (`crates/sim-wasm/src/predict.rs`), in the same world
 * as the soldier, where the vehicle stands in for its snapshot solid while it is predicted. Inputs
 * are applied at once and replayed over each authoritative state, as the soldier's are; what is left
 * of a correction is kept as a visual offset that decays. The vehicles near it are simulated beside
 * it, and walls it rams break at once, as they will on the server.
 */
export class VehicleDriver {
  /** Told of each hole the predicted vehicle breaks in a building, at once: it is drawn ahead of the server's word. */
  onBreach: (holes: readonly CarvedBuilding[]) => void = () => {}
  /** Told when the holes the server never confirmed are closed again. */
  onForget: () => void = () => {}
  /** The bits of what a call came to (`NEWS_*` in `predict.rs`). */
  private readonly forgot: number
  private readonly breached: number
  /** What crosses to the WASM: a snapshot's damage, and the pose drawn. */
  private readonly damage = new Uint8Array(16)
  private readonly drawn = new Float32Array(12)

  /** Starts predicting afresh on `motor`'s world, driving nothing and with nothing pending. */
  constructor(private readonly motor: SimMotor) {
    ;[this.forgot, this.breached] = driverNews() as unknown as [number, number]
    timed(() => motor.sim.driverStart())
  }

  /** Whether a vehicle is being predicted, and which. */
  get driving(): number | null {
    return this.motor.sim.driverDriving() ?? null
  }

  /** The predicted vehicle's air tank or stamina (0..1) and its `THRUST_*` flags; null for a kind without either. */
  get thrust(): { air: number; flags: number } | null {
    const air = this.motor.sim.driverAir()
    return air === undefined ? null : { air, flags: this.motor.sim.driverFiring() }
  }

  /** How fast the predicted vehicle goes, m/s; 0 when none is. */
  get speed(): number {
    return this.motor.sim.driverSpeed()
  }

  /** How hard the driver works the predicted vehicle's engine, -1..1: the throttle, or a helicopter's collective. */
  get throttle(): number {
    return this.motor.sim.driverThrottle()
  }

  /** The lift axis of the newest input, -1..1: an aeroplane's throttle, Space (+1, full) or Shift (-1, cut). */
  get lift(): number {
    return this.motor.sim.driverLift()
  }

  /** Size of the last correction, metres. */
  get lastCorrection(): number {
    return this.motor.sim.driverLastCorrection()
  }

  /** Forgets inputs that were never sent, e.g. those made while offline. */
  clearPending() {
    this.motor.sim.driverClearPending()
  }

  /** Drops the inputs the server has applied; once it is well past the newest ram without a word of its hole, gives up on the holes. */
  acknowledge(ack: number) {
    this.tell(timed(() => this.motor.sim.driverAcknowledge(ack)))
  }

  /**
   * What a Titan's pilot asks of its fists from now on, as their `hands` message carries it, or
   * nothing: given before the tick's `apply`, the predicted fists move at once.
   */
  hands(hands: ClientHands | null) {
    const h = hands
    this.motor.sim.driverHands(h?.lx ?? 0, h?.ly ?? 0, h?.lz ?? 0, h?.rx ?? 0, h?.ry ?? 0, h?.rz ?? 0, h?.flags ?? 0)
  }

  /** Applies one new input to the predicted vehicle, if there is one, and remembers it either way. */
  apply(input: InputFrame) {
    this.tell(timed(() => this.motor.sim.driverApply(input.seq, input.strafe, input.forward, input.yaw, input.buttons, input.pitch, input.view, input.slot, input.collective)))
  }

  /**
   * Rewinds to the server's state as of input `ack` and replays everything newer. `tick` is the
   * snapshot's: the server's next step, which the first replayed input is, so the waves on open water
   * are where the server has them. `feet` are a Titan's, which it stands on: without them the replay
   * would walk it on from wherever this client's own copy of them had got to; `fists` its fists,
   * against which the predicted ones are put right; `swing` how fast the rear car of one built of two
   * turns. `others` are every other vehicle of the same
   * snapshot: the ones near it are rewound and replayed with it, so that what it rams gives way as it
   * does on the server.
   */
  reconcile(ack: number, vehicle: VehiclePose, drive: DriveState, tick?: number, feet?: Feet | null, others: readonly Neighbour[] = [], fists: Fists | null = null, swing: Swing | null = null) {
    const sim = this.motor.sim
    const news = timed(() => {
      for (const car of others) {
        sim.driverOffer(car.id, car.kind, car.x, car.y, car.z, car.qx, car.qy, car.qz, car.qw, car.vx, car.vz, car.steer, car.throttle, car.driven, car.hp, this.damageOf(car.damage), car.fuel === 0)
        if (car.bend) sim.driverOfferBend(...car.bend)
      }
      if (feet) sim.driverFeet(feet.at[0][0], feet.at[0][1], feet.at[0][2], feet.at[1][0], feet.at[1][1], feet.at[1][2], feet.step, feet.weight)
      if (fists) sim.driverFists(fists[0][0], fists[0][1], fists[0][2], fists[1][0], fists[1][1], fists[1][2])
      if (vehicle.bend && swing) sim.driverBent(...vehicle.bend, ...swing)
      // The wire carries a share of full (`air_byte` on the server).
      const tank = vehicle.air !== null ? vehicle.air * SCANNER_AIR : Number.NaN
      return sim.driverReconcile(ack, vehicle.id, vehicle.kind, vehicle.x, vehicle.y, vehicle.z, vehicle.qx, vehicle.qy, vehicle.qz, vehicle.qw, drive.vx, drive.vy, drive.vz, drive.wx, drive.wy, drive.wz, drive.steer, drive.spin, tank, vehicle.hp, this.damageOf(vehicle.damage), vehicle.fuel === 0, tick)
    })
    this.tell(news)
  }

  /** Stops predicting: the player left the driver's seat. The next snapshot makes the vehicle, and those simulated beside it, solids again. */
  leave() {
    this.tell(timed(() => this.motor.sim.driverLeave()))
  }

  /** The pose to draw, between the last two ticks, plus the decaying correction. */
  pose(alpha: number, dtSeconds: number): DrivenPose | null {
    const d = this.drawn
    if (!this.motor.sim.driverPose(alpha, dtSeconds, d)) return null
    return { position: [d[0]!, d[1]!, d[2]!], rotation: [d[3]!, d[4]!, d[5]!, d[6]!], steer: d[7]!, bend: [d[8]!, d[9]!, d[10]!, d[11]!] }
  }

  dispose() {
    this.leave()
  }

  /** A snapshot's damage slots as they cross to the WASM, in the one array kept for it (the WASM reads as many as it has slots). */
  private damageOf(damage: readonly number[]): Uint8Array {
    for (let slot = 0; slot < this.damage.length; slot++) this.damage[slot] = damage[slot] ?? 0
    return this.damage
  }

  /** Passes on what a call came to: the holes given up on first, then the new ones. */
  private tell(news: number) {
    if (news & this.forgot) this.onForget()
    if (news & this.breached) this.onBreach(ramsOf(this.motor.sim.driverTakeRams()))
  }
}
