import { describe, expect, it } from 'vitest'
import { RttEstimator, ServerClock } from '@/sim/wasm/sim'
import { SNAPSHOT_EVERY, TICK_MS } from '@/sim/consts'

describe('ServerClock', () => {
  it('tracks a steady stream and keeps the minimum delay', () => {
    const clock = new ServerClock()
    for (let tick = 100; tick < 400; tick += SNAPSHOT_EVERY) clock.observe(tick, 5000 + (tick - 100) * TICK_MS)
    expect(clock.tickAt(5000 + 300 * TICK_MS)).toBeCloseTo(400, 0)
    expect(clock.interpDelay).toBeCloseTo(SNAPSHOT_EVERY * 2, 0)
  })
})

describe('RttEstimator', () => {
  it('is the delay of the pong in milliseconds, each pong taken once', () => {
    const rtt = new RttEstimator()
    expect(rtt.rtt).toBeUndefined()
    const nonce = rtt.next(2000)
    rtt.pong(nonce, 2050)
    expect(rtt.rtt).toBeCloseTo(50, 6)
    rtt.pong(nonce, 3000)
    expect(rtt.rtt).toBeCloseTo(50, 6)
  })
})
