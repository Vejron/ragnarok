import { ConnectionHealth as Watch, correctionLimits as limits } from '@/sim/wasm/sim'

/**
 * Something wrong with the session that rejoining fixes (`client_core::health::Trouble`, NETWORKING.md,
 * "Healing"). `silent`: the server has stopped talking, so the session is closed and reconnected.
 * `reseed`: the soldier or their vehicle is corrected all the time, and the page first starts its
 * prediction afresh from the next snapshot, keeping the session. `resync`: it talks, but the page and
 * the server no longer agree, so the page rejoins afresh. `give-up`: rejoining has not helped the
 * replica, and only reloading the page might. Corrections alone never give up.
 */
export interface Trouble {
  kind: 'silent' | 'reseed' | 'resync' | 'give-up'
  reason: string
  /** What was wrong, `WHY_*`, for the server's log (`Bye::why`). */
  why: number
}

/** The size past which a correction of something moving at `speed`, m/s, is big, and past which it is a snap, metres. */
export function correctionLimits(speed: number): { big: number; snap: number } {
  const [big, snap] = limits(speed)
  return { big: big!, snap: snap! }
}

/**
 * Watches a session for being dead or out of step with the server. The judging is
 * `client_core::health`'s, the Quest's too (PARITY.md); this hands its answers on as plain objects.
 * The game tells it what happens, with the time in ms, and asks `check` once a second. Made once the
 * WASM is up.
 */
export class ConnectionHealth {
  private readonly watch = new Watch()

  /** What the last check made of it, for the HUD. */
  get state(): string {
    return this.watch.state
  }

  /** The session opened. */
  connected(now: number) {
    this.watch.connected(now)
  }

  /** The session closed. */
  disconnected() {
    this.watch.disconnected()
  }

  welcomed(now: number) {
    this.watch.welcomed(now)
  }

  /** Any message from the server. */
  heard(now: number) {
    this.watch.heard(now)
  }

  /** An input frame went out. */
  sent(seq: number, now: number) {
    this.watch.sent(seq, now)
  }

  /** A snapshot arrived; `rebuilt` when its baseline was held, with the newest input it acknowledges. */
  snapshot(now: number, rebuilt: boolean, ack: number) {
    this.watch.snapshot(now, rebuilt, ack)
  }

  /** The predicted soldier, or the vehicle they drive, was put right by `metres` while going at `speed`, m/s. */
  corrected(metres: number, now: number, speed = 0) {
    this.watch.corrected(metres, now, speed)
  }

  /** What, if anything, should be done about the session now. */
  check(now: number): Trouble | null {
    const trouble = this.watch.check(now)
    if (!trouble) return null
    const found = { kind: trouble.kind as Trouble['kind'], reason: trouble.reason, why: trouble.why }
    trouble.free()
    return found
  }

  /** What the window's corrections came to, for the console when the session is in trouble. */
  summary(now: number): { corrections: number; big: number; snaps: number; largest: number } {
    const summary = this.watch.summary(now)
    const found = { corrections: summary.corrections, big: summary.big, snaps: summary.snaps, largest: summary.largest }
    summary.free()
    return found
  }
}
