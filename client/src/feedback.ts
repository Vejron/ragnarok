import { HitFeedback as Shown } from '@/sim/wasm/sim'

/** `Hit` roles and kinds, as in `crates/shared/src/protocol.rs`. */
export const HIT_DEALT = 0
export const HIT_TAKEN = 1
export const HIT_KILL = 2

/** What a `Hit` message says, with the bearing already in radians (null: no direction). */
export interface HitMessage {
  role: number
  kind: number
  amount: number
  weapon: number
  bearing: number | null
}

/** Kinds, as in `Hit`. */
export const HIT_VEHICLE = 1
export const HIT_ROOSTER = 3
export const HIT_DEER = 4

export interface MarkerView {
  /** 0 as it appears, 1 as it ends. */
  progress: number
  kill: boolean
  /** Damage dealt in the burst of hits this marker shows. */
  amount: number
}

export interface ArcView {
  /** Clockwise from straight up, radians: where the harm came from on the screen. */
  angle: number
  alpha: number
}

export interface HitView {
  marker: MarkerView | null
  /** Strength of the red screen-edge flash, 0..1. */
  vignette: number
  arcs: ArcView[]
}

/**
 * What the player sees of the hits they deal and take: a marker at the crosshair, a flash at the
 * screen edges and arcs towards where harm came from. Fed `Hit` messages, read each frame. What is
 * shown is `client_core::feedback`'s, the Quest's too (PARITY.md); this unpacks it. Made once the
 * WASM is up.
 */
export class HitFeedback {
  private readonly shown = new Shown()

  receive(hit: HitMessage, now: number) {
    this.shown.receive(hit.role, hit.kind, hit.amount, hit.bearing ?? Number.NaN, now)
  }

  /** Forgets everything, e.g. on respawning or disconnecting. */
  clear() {
    this.shown.clear()
  }

  /** What to draw at `now`, with the camera looking along `yaw` (0 faces -Z, + turns left). */
  view(now: number, yaw: number): HitView {
    const packed = this.shown.view(now, yaw)
    const arcs: ArcView[] = []
    for (let i = 4; i + 1 < packed.length; i += 2) arcs.push({ angle: packed[i]!, alpha: packed[i + 1]! })
    const progress = packed[0]!
    return { marker: progress >= 0 ? { progress, kill: packed[1] === 1, amount: packed[2]! } : null, vignette: packed[3]!, arcs }
  }
}
