import { describe, expect, it } from 'vitest'
import { ConnectionHealth, correctionLimits } from '@/net/health'
import { WHY_CORRECTED } from '@/sim/consts'

/** A session joined at 0 ms, with snapshots and inputs flowing normally up to `until`, each reconcile putting right `correction` metres at `speed`, m/s; returns the health and the next input's seq. */
function playing(until: number, correction = 0.02, speed = 0) {
  const health = new ConnectionHealth()
  health.connected(0)
  health.welcomed(100)
  let seq = 0
  for (let t = 100; t <= until; t += 1000 / 60) {
    health.sent(++seq, t)
    health.heard(t)
    // The server acknowledges what it has had for about 100 ms.
    if (Math.round(t / (1000 / 30)) % 2 === 0) {
      health.snapshot(t, true, Math.max(0, seq - 6))
      health.corrected(correction, t, speed)
    }
  }
  return { health, seq }
}

/** Checks once a second from `from` to `to`, ms, and returns the first trouble found. */
function checks(health: ConnectionHealth, from: number, to: number) {
  for (let t = from; t <= to; t += 1000) {
    const trouble = health.check(t)
    if (trouble) return { at: t, ...trouble }
  }
  return null
}

describe('connection health', () => {
  it('a session that plays normally is left alone', () => {
    const { health } = playing(20_000)
    expect(checks(health, 1000, 20_000)).toBeNull()
    expect(health.state).toBe('ok')
  })

  it('a server that falls silent is reconnected to', () => {
    const { health } = playing(10_000)
    const trouble = checks(health, 11_000, 20_000)
    expect(trouble?.kind).toBe('silent')
    expect(trouble!.at).toBeLessThanOrEqual(16_000)
  })

  it('a session never welcomed is given up on', () => {
    const health = new ConnectionHealth()
    health.connected(0)
    const trouble = checks(health, 1000, 15_000)
    expect(trouble?.kind).toBe('silent')
    expect(trouble!.at).toBeGreaterThan(10_000)
  })

  it('a page that was not running is not judged on its first check back', () => {
    const { health } = playing(10_000)
    health.check(10_000)
    // The main thread was blocked for 8 s: the check comes late, and what was queued is read after it.
    expect(health.check(18_000)).toBeNull()
    health.heard(18_100)
    expect(health.check(19_000)).toBeNull()
  })

  it('a soldier corrected all the time has their prediction reseeded, and is resynced if that does not help', () => {
    const { health } = playing(15_000, 1.2)
    const first = checks(health, 1000, 15_000)
    expect(first).toMatchObject({ kind: 'reseed', why: WHY_CORRECTED })
    // The corrections are judged again only on a full window after the reseed.
    const second = checks(health, first!.at + 1000, 15_000)
    expect(second).toMatchObject({ kind: 'resync', why: WHY_CORRECTED })
    expect(second!.at - first!.at).toBeGreaterThanOrEqual(4000)
  })

  it('a fighter at 70 m/s put right by a tick of its travel at every snapshot is in step', () => {
    // A late input repeated on the server (`jitter.rs`) puts it 1.2 m ahead of the page.
    const { health } = playing(20_000, 1.2, 70)
    expect(checks(health, 1000, 20_000)).toBeNull()
    expect(health.state).toBe('ok')
  })

  it('a fighter at 70 m/s put right by far more than its travel is not', () => {
    const { health } = playing(10_000, 4, 70)
    expect(checks(health, 1000, 10_000)?.kind).toBe('reseed')
  })

  it('the sizes that count grow with speed', () => {
    expect(correctionLimits(0)).toEqual({ big: 0.5, snap: 3 })
    expect(correctionLimits(70).big).toBeCloseTo((70 * 2) / 60)
    expect(correctionLimits(70).snap).toBeCloseTo(7)
  })

  it('a single knock or a respawn is not', () => {
    const { health } = playing(10_000)
    health.corrected(5, 9000)
    health.corrected(2, 9100)
    expect(checks(health, 1000, 10_000)).toBeNull()
  })

  it('inputs the server does not acknowledge are resynced', () => {
    const health = new ConnectionHealth()
    health.connected(0)
    health.welcomed(100)
    let seq = 0
    for (let t = 100; t <= 10_000; t += 1000 / 60) {
      health.sent(++seq, t)
      health.heard(t)
      health.snapshot(t, true, 0)
    }
    expect(checks(health, 1000, 10_000)?.reason).toBe('inputs not acknowledged')
  })

  it('a tab put away, sending nothing, is not taken for unacknowledged inputs', () => {
    const health = new ConnectionHealth()
    health.connected(0)
    health.welcomed(100)
    for (let t = 100; t <= 10_000; t += 1000 / 30) {
      health.heard(t)
      health.snapshot(t, true, 0)
    }
    expect(checks(health, 1000, 10_000)).toBeNull()
  })

  it('snapshots that cannot be rebuilt are resynced', () => {
    const health = new ConnectionHealth()
    health.connected(0)
    health.welcomed(100)
    for (let t = 100; t <= 10_000; t += 1000 / 30) {
      health.heard(t)
      health.snapshot(t, false, 0)
    }
    expect(checks(health, 1000, 10_000)?.reason).toBe('snapshots not rebuilt')
  })

  it('resyncs are spaced out, and after three it gives up', () => {
    const health = new ConnectionHealth()
    const kinds: string[] = []
    for (let start = 0; start < 200_000; start += 10_000) {
      // Every session's snapshots cannot be rebuilt from the start.
      health.connected(start)
      health.welcomed(start)
      for (let t = start; t < start + 10_000; t += 1000 / 30) {
        health.heard(t)
        health.snapshot(t, false, 0)
      }
      const trouble = checks(health, start + 1000, start + 9000)
      if (trouble) kinds.push(`${trouble.kind}@${start / 1000}`)
      health.disconnected()
    }
    expect(kinds).toEqual(['resync@0', 'resync@30', 'resync@60', 'give-up@90'])
  })

  it('corrections alone reseed, then rejoin now and then, and never reload', () => {
    const health = new ConnectionHealth()
    const kinds = new Set<string>()
    const resyncs: number[] = []
    for (let start = 0; start < 400_000; start += 10_000) {
      // Every session is corrected all the time from the start.
      health.connected(start)
      health.welcomed(start)
      for (let t = start; t < start + 10_000; t += 1000 / 30) {
        health.heard(t)
        health.snapshot(t, true, 0)
        health.corrected(1.5, t)
      }
      for (let t = start + 1000; t <= start + 9000; t += 1000) {
        const trouble = health.check(t)
        if (!trouble) continue
        kinds.add(trouble.kind)
        if (trouble.kind === 'resync') resyncs.push(t)
      }
      health.disconnected()
    }
    expect([...kinds].sort()).toEqual(['reseed', 'resync'])
    // It does rejoin now and then, but never more than three times in any three minutes.
    expect(resyncs.length).toBeGreaterThan(3)
    for (let i = 0; i + 3 < resyncs.length; i++) expect(resyncs[i + 3]! - resyncs[i]!).toBeGreaterThanOrEqual(180_000)
  })
})
