import { TICK_DT, WHY_CORRECTED, WHY_SILENT, WHY_SNAPPED, WHY_UNACKED, WHY_UNREBUILT } from '@/sim/consts'

/** No `welcome` this long after the session opened means the server never took us in, ms. */
const WELCOME_WITHIN_MS = 10_000
/** Nothing at all from the server for this long (snapshots come 30 times a second, pongs once) means the session is dead, ms. */
const SILENCE_MS = 5_000
/** A check that comes this much later than the last means the page was not running (a blocked main thread, a tab put away): what was queued meanwhile is read before anything is judged, ms. */
const LATE_CHECK_MS = 2_000
/** How far back corrections and acknowledgements are judged, ms. */
const WINDOW_MS = 4_000
/** Time after the welcome before anything is judged: the catch-up and the first snapshots settle the soldier where the server has them, ms. */
const SETTLE_MS = 3_000
/** A correction bigger than this, metres, is not the few centimetres of an ordinary misprediction. */
const BIG_CORRECTION = 0.5
/** A correction bigger than this, metres, is a snap (`SNAP_DISTANCE` in `predict.ts`). */
const SNAP = 3
/**
 * Ticks of travel a correction of something moving may be before it is big, and before it is a snap.
 * A late input makes the server repeat the last one (`jitter.rs`), which puts it a tick ahead of the
 * page: at an Ion's 70 m/s that is 1.2 m, and nothing out of step.
 */
const BIG_TICKS = 2
const SNAP_TICKS = 6
/** Reconciles in the window before their corrections are judged: about a second and a half of snapshots. */
const MIN_CORRECTIONS = 40
/** The share of the window's reconciles that must be big for the soldier to be out of step with the server. */
const BIG_SHARE = 0.6
/** Snaps in the window that are not a respawn or a knock but the server and the page disagreeing. */
const MOST_SNAPS = 4
/** An input sent this long ago and still not acknowledged, while snapshots arrive, has not reached the server, ms. */
const ACK_STALL_MS = 3_000
/** Snapshots arriving but none of them rebuilt for this long (their baselines are not held) is a replica that cannot catch up, ms. */
const UNREBUILT_MS = 3_000
/** A resync waits this long after the last one, ms. */
const RESYNC_GAP_MS = 30_000
/** Resyncs within `RESYNC_SPAN_MS` that mean rejoining does not help, and the page should reload. */
const MOST_RESYNCS = 3
const RESYNC_SPAN_MS = 180_000
/** Unacknowledged inputs remembered at most: ten seconds of ticks. */
const MOST_UNACKED = 600

/**
 * Something wrong with the session that rejoining fixes. `silent`: the server has stopped talking, so
 * the session is closed and reconnected. `reseed`: the soldier or their vehicle is corrected all the
 * time, and the page first starts its prediction afresh from the next snapshot, keeping the session.
 * `resync`: it talks, but the page and the server no longer agree (the corrections go on after a
 * reseed, inputs go unacknowledged, snapshots cannot be rebuilt), so the page rejoins afresh, which is
 * what reloading it did. `give-up`: rejoining has not helped the replica, and only reloading the page
 * might. Corrections alone never give up: a reload predicts no better.
 */
export interface Trouble {
  kind: 'silent' | 'reseed' | 'resync' | 'give-up'
  reason: string
  /** What was wrong, `WHY_*`, for the server's log (`Bye::why`). */
  why: number
}

/**
 * The size past which a correction of something moving at `speed`, m/s, is big, and past which it is
 * a snap, metres: the fixed sizes, or a few ticks of its travel when that is more.
 */
export function correctionLimits(speed: number): { big: number; snap: number } {
  return { big: Math.max(BIG_CORRECTION, speed * BIG_TICKS * TICK_DT), snap: Math.max(SNAP, speed * SNAP_TICKS * TICK_DT) }
}

/** The page's and the server's predictions disagree, which reseeding or rejoining may fix but reloading will not. */
function corrective(why: number): boolean {
  return why === WHY_CORRECTED || why === WHY_SNAPPED
}

/**
 * Watches a session for being dead or out of step with the server (NETWORKING.md, "Healing"). The game
 * tells it what happens, with the time in ms, and asks `check` once a second.
 */
export class ConnectionHealth {
  private connectedAt: number | null = null
  private welcomedAt: number | null = null
  private lastHeard = 0
  private lastCheck: number | null = null
  private lastSnapshot = 0
  private lastRebuilt = 0
  /** The window's corrections: when, and whether each was big and whether a snap for how fast it went. */
  private corrections: { at: number; metres: number; big: boolean; snap: boolean }[] = []
  /** When this session's prediction was last reseeded, or null. Corrections before it are not judged. */
  private reseededAt: number | null = null
  private unacked: { seq: number; at: number }[] = []
  /** When the page last rejoined to resync, kept across sessions. */
  private resyncs: number[] = []
  /** Set after giving up: no more resyncs until the page is reloaded. */
  private gaveUp = false
  /** What the last check made of it, for the HUD. */
  state = 'offline'

  /** The session opened. */
  connected(now: number) {
    this.forget()
    this.connectedAt = now
    this.lastHeard = now
    this.state = 'joining'
  }

  /** The session closed. */
  disconnected() {
    this.forget()
    this.state = 'offline'
  }

  welcomed(now: number) {
    this.welcomedAt = now
    this.lastRebuilt = now
    this.state = 'ok'
  }

  /** Any message from the server. */
  heard(now: number) {
    this.lastHeard = now
  }

  /** An input frame went out. */
  sent(seq: number, now: number) {
    this.unacked.push({ seq, at: now })
    if (this.unacked.length > MOST_UNACKED) this.unacked.shift()
  }

  /** A snapshot arrived; `rebuilt` when its baseline was held, with the newest input it acknowledges. */
  snapshot(now: number, rebuilt: boolean, ack: number) {
    this.lastSnapshot = now
    if (!rebuilt) return
    this.lastRebuilt = now
    let acknowledged = 0
    while (acknowledged < this.unacked.length && this.unacked[acknowledged]!.seq <= ack) acknowledged++
    if (acknowledged > 0) this.unacked.splice(0, acknowledged)
  }

  /** The predicted soldier, or the vehicle they drive, was put right by `metres` while going at `speed`, m/s. */
  corrected(metres: number, now: number, speed = 0) {
    const { big, snap } = correctionLimits(speed)
    this.corrections.push({ at: now, metres, big: metres > big, snap: metres > snap })
    while (this.corrections.length > 0 && this.corrections[0]!.at < now - WINDOW_MS) this.corrections.shift()
  }

  /** What, if anything, should be done about the session now. */
  check(now: number): Trouble | null {
    const late = this.lastCheck !== null && now - this.lastCheck > LATE_CHECK_MS
    this.lastCheck = now
    if (this.connectedAt === null) return null
    if (late) {
      // The page was not running: give what came meanwhile its chance to be read.
      this.lastHeard = Math.max(this.lastHeard, now - SILENCE_MS / 2)
      return null
    }
    if (this.welcomedAt === null) {
      if (now - this.connectedAt <= WELCOME_WITHIN_MS) return null
      this.state = 'no welcome'
      return { kind: 'silent', reason: 'the server never welcomed us', why: WHY_SILENT }
    }
    if (now - this.lastHeard > SILENCE_MS) {
      this.state = 'silent'
      return { kind: 'silent', reason: `nothing from the server for ${Math.round((now - this.lastHeard) / 1000)} s`, why: WHY_SILENT }
    }
    const found = now - this.welcomedAt < SETTLE_MS ? null : this.outOfStep(now)
    if (!found) {
      this.state = 'ok'
      return null
    }
    const { reason, why } = found
    this.state = reason
    // The prediction is started afresh first, which keeps the session; the corrections are judged
    // again only on a full window after it.
    if (corrective(why) && this.reseededAt === null) {
      this.reseededAt = now
      return { kind: 'reseed', reason, why }
    }
    if (this.gaveUp) return null
    this.resyncs = this.resyncs.filter((at) => at > now - RESYNC_SPAN_MS)
    const last = this.resyncs[this.resyncs.length - 1]
    if (last !== undefined && now - last < RESYNC_GAP_MS) return null
    if (this.resyncs.length >= MOST_RESYNCS) {
      // Rejoining does not keep the prediction in step, and a reload would predict no better: play on
      // with the corrections, and rejoin again once the old rejoins are out of the span.
      if (corrective(why)) return null
      this.gaveUp = true
      return { kind: 'give-up', reason, why }
    }
    this.resyncs.push(now)
    return { kind: 'resync', reason, why }
  }

  /** What the window's corrections came to, for the console when the session is in trouble. */
  summary(now: number): { corrections: number; big: number; snaps: number; largest: number } {
    const recent = this.judged(now)
    return { corrections: recent.length, big: recent.filter(({ big }) => big).length, snaps: recent.filter(({ snap }) => snap).length, largest: Math.max(0, ...recent.map(({ metres }) => metres)) }
  }

  /** The corrections judged now: the window's, and none from before the prediction was reseeded. */
  private judged(now: number) {
    const from = Math.max(now - WINDOW_MS, this.reseededAt ?? -Infinity)
    return this.corrections.filter(({ at }) => at >= from)
  }

  /** Why the page and the server no longer agree, or null while they do. */
  private outOfStep(now: number): { reason: string; why: number } | null {
    // After a reseed the corrections are judged only on a full window of new ones.
    const settled = this.reseededAt === null || now - this.reseededAt >= WINDOW_MS
    const recent = settled ? this.judged(now) : []
    if (recent.length >= MIN_CORRECTIONS && recent.filter(({ big }) => big).length >= recent.length * BIG_SHARE) return { reason: 'corrected all the time', why: WHY_CORRECTED }
    if (recent.filter(({ snap }) => snap).length >= MOST_SNAPS) return { reason: 'snapped back again and again', why: WHY_SNAPPED }
    const oldest = this.unacked[0]
    if (oldest && oldest.at < now - ACK_STALL_MS && now - this.lastRebuilt < 1000) return { reason: 'inputs not acknowledged', why: WHY_UNACKED }
    if (now - this.lastSnapshot < 1000 && now - this.lastRebuilt > UNREBUILT_MS) return { reason: 'snapshots not rebuilt', why: WHY_UNREBUILT }
    return null
  }

  private forget() {
    this.connectedAt = null
    this.welcomedAt = null
    this.lastCheck = null
    this.corrections = []
    this.reseededAt = null
    this.unacked = []
  }
}
