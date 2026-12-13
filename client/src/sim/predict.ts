import { Soldier } from './wasm/sim'
import { fillSoldier, stateOf, timedPhysics as timed, type CharacterState, type SimMotor, type Vec3 } from './motor'
import { HOTBAR_SLOTS, ITEM_NONE } from './items'
import type { InputFrame } from '@/net/codec'

/**
 * Client-side prediction for the local player: `client_core::predict::Predictor`, which the Quest
 * runs too, inside the physics' WASM (`crates/sim-wasm/src/predict.rs`).
 *
 * Every tick the input is applied locally right away and kept until the server acknowledges it.
 * When a snapshot arrives, the authoritative state replaces ours, the acknowledged inputs are
 * dropped and the rest are replayed on top. Whatever difference remains is not snapped but kept
 * as a visual offset that decays, so small corrections never pop. How fast an input walks and
 * whether it leaves skis their poles is the Rust's rule, from the hotbar and backpack the game
 * gives it (`loadout`).
 */
export class Predictor {
  /** State after the newest input: read afresh after each step, so a new object each time. */
  state: CharacterState
  /** State one tick earlier, so rendering can blend between ticks. */
  previous: CharacterState
  /** What crosses to the WASM and back. */
  private readonly soldier = new Soldier()
  private readonly items = new Uint8Array(HOTBAR_SLOTS)
  private readonly drawn = new Float32Array(3)

  /** Starts predicting the soldier of `motor`'s world from `initial`, with nothing pending. */
  constructor(private readonly motor: SimMotor, initial: CharacterState) {
    timed(() => motor.sim.predictStart(fillSoldier(this.soldier, initial)))
    this.state = this.read()
    this.previous = this.state
  }

  private read(): CharacterState {
    this.motor.sim.predictState(this.soldier)
    return stateOf(this.soldier)
  }

  private readPrevious(): CharacterState {
    this.motor.sim.predictPrevious(this.soldier)
    return stateOf(this.soldier)
  }

  /**
   * What the soldier has about them from now on, read each time an input is stepped, the first time
   * and every replay alike: the item in each hotbar slot (`ITEM_*`) and whether they carry the backpack.
   */
  loadout(hotbar: readonly { item: number }[], carrying: boolean) {
    for (let slot = 0; slot < HOTBAR_SLOTS; slot++) this.items[slot] = hotbar[slot]?.item ?? ITEM_NONE
    this.motor.sim.predictLoadout(this.items, carrying)
  }

  /** Applies one new input locally, at server tick `tick` (the server's tick about now), if known. */
  apply(input: InputFrame, tick: number | null = null) {
    timed(() => this.motor.sim.predictApply(input.seq, input.strafe, input.forward, input.yaw, input.buttons, input.pitch, input.view, input.slot, input.collective, tick))
    this.previous = this.state
    this.state = this.read()
  }

  /**
   * Remembers an input without simulating it, while the player is in a car and the soldier does
   * not move. If the player steps out before the server's ack catches up, these inputs are
   * replayed over the state it reports.
   */
  record(input: InputFrame, tick: number | null = null) {
    this.motor.sim.predictRecord(input.seq, input.strafe, input.forward, input.yaw, input.buttons, input.pitch, input.view, input.slot, input.collective, tick)
  }

  /** Drops inputs the server has applied, without touching the simulated state. */
  acknowledge(ack: number) {
    this.motor.sim.predictAcknowledge(ack)
  }

  /** Forgets unsent or unacknowledgeable inputs, e.g. those made while offline. */
  clearPending() {
    this.motor.sim.predictClearPending()
  }

  get pendingCount(): number {
    return this.motor.sim.predictPending()
  }

  /** Size of the last correction, metres, for the HUD. */
  get lastCorrection(): number {
    return this.motor.sim.predictLastCorrection()
  }

  /**
   * Rewinds to the server's state as of input `ack`, at server tick `tick` if known, then replays
   * everything newer, each input at the tick it was first stepped at, so a swimmer floats on the same
   * waves as before rather than all on the snapshot's.
   */
  reconcile(ack: number, authoritative: CharacterState, tick: number | null = null) {
    timed(() => this.motor.sim.predictReconcile(ack, fillSoldier(this.soldier, authoritative), tick))
    this.state = this.read()
    this.previous = this.readPrevious()
  }

  /** Puts the soldier at `(x, y, z)`, metres, at once: for a dev or bench script that moves the player about. */
  place(x: number, y: number, z: number) {
    this.motor.sim.predictPlace(x, y, z)
    this.state = this.read()
    this.previous = this.readPrevious()
  }

  /** The server tick of the position `renderPosition(alpha)` draws, blended as it is; null unknown. */
  renderTick(alpha: number): number | null {
    return this.motor.sim.predictRenderTick(alpha) ?? null
  }

  /** Position to draw: blended between the last two ticks, plus the decaying correction offset. */
  renderPosition(alpha: number, dtSeconds: number): Vec3 {
    this.motor.sim.predictRenderPosition(alpha, dtSeconds, this.drawn)
    return [this.drawn[0]!, this.drawn[1]!, this.drawn[2]!]
  }
}
