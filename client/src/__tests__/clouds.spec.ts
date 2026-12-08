import { describe, expect, it } from 'vitest'
import { CLOUD_CYCLE } from '@ragnarok/engine'
import { CIRRUS_SPEED, CLOUD_SPEED, CLOUD_VEER, CLOUD_WIND, carriedBy, cloudDrift, cloudTime } from '@/render/daynight'
import { TICK_RATE } from '@/sim/consts'
import { WIND_LOOP_TICKS, wind } from '@/sim/wind'

const LOOP = WIND_LOOP_TICKS / TICK_RATE

/** How far a 1 m/s wind aloft carries the clouds from second `from` to second `to`, summed in small steps. */
function bruteForce(from: number, to: number): [number, number] {
  const steps = Math.ceil((to - from) * 40)
  const dt = (to - from) / steps
  let x = 0, z = 0
  for (let i = 0; i < steps; i++) {
    const [wx, wz] = wind((from + (i + 0.5) * dt) * TICK_RATE)
    x += (wx * Math.cos(CLOUD_VEER) - wz * Math.sin(CLOUD_VEER)) * dt
    z += (wx * Math.sin(CLOUD_VEER) + wz * Math.cos(CLOUD_VEER)) * dt
  }
  return [x, z]
}

describe('the clouds in the wind', () => {
  it('are carried as far as the shared wind aloft blows them', () => {
    for (const seconds of [0.5, 37.25, 200, LOOP - 0.3, LOOP * 2 + 91.7]) {
      const [x, z] = carriedBy(seconds, [0, 0])
      const [bx, bz] = bruteForce(0, seconds)
      expect(x).toBeCloseTo(bx, 1)
      expect(z).toBeCloseTo(bz, 1)
    }
  })

  it('move the way the wind aloft blows at that moment, turned off the wind on the ground', () => {
    for (const seconds of [10, 128, 300, 450]) {
      const a = carriedBy(seconds, [0, 0])
      const b = carriedBy(seconds + 0.5, [0, 0])
      const along = Math.atan2(b[1] - a[1], b[0] - a[0])
      const [wx, wz] = wind((seconds + 0.25) * TICK_RATE)
      expect(along).toBeCloseTo(Math.atan2(wz, wx) + CLOUD_VEER, 2)
    }
  })

  it('never jump, across the wind loop or the wrap of the offsets', () => {
    const drift: [number, number] = [0, 0], cirrus: [number, number] = [0, 0]
    const before: [number, number] = [0, 0], cirrusBefore: [number, number] = [0, 0]
    // A step of a sixtieth of a second over a few loops: no offset moves by more than its speed allows,
    // short of a whole wrap.
    const dt = 1 / 60
    cloudDrift(LOOP - 30, before, cirrusBefore)
    for (let t = LOOP - 30 + dt; t < LOOP * 12; t += 7.3) {
      cloudDrift(t, drift, cirrus)
      cloudDrift(t - dt, before, cirrusBefore)
      for (let i = 0; i < 2; i++) {
        const step = Math.abs(drift[i]! - before[i]!)
        expect(Math.min(step, 60000 - step)).toBeLessThan(CLOUD_SPEED * dt * 1.01)
        const cirrusStep = Math.abs(cirrus[i]! - cirrusBefore[i]!)
        expect(Math.min(cirrusStep, 60000 - cirrusStep)).toBeLessThan(CIRRUS_SPEED * dt * 1.01)
      }
    }
  })

  it('run against the wind, the cirrus along and across the wind aloft', () => {
    const drift: [number, number] = [0, 0], cirrus: [number, number] = [0, 0]
    cloudDrift(5, drift, cirrus)
    const [x, z] = carriedBy(5, [0, 0])
    expect(drift[0]).toBeCloseTo(60000 - x * CLOUD_SPEED, 3)
    expect(drift[1]).toBeCloseTo(60000 - z * CLOUD_SPEED, 3)
    // Carried mostly along the wind aloft, little across it.
    const along = x * CLOUD_WIND[0] + z * CLOUD_WIND[1]
    expect(cirrus[0]).toBeCloseTo(60000 - along * CIRRUS_SPEED, 3)
    expect(Math.min(cirrus[1], 60000 - cirrus[1])).toBeLessThan(0.2 * along * CIRRUS_SPEED)
  })

  it('keep their shapes on a clock that wraps whole', () => {
    expect(cloudTime(12.5)).toBeCloseTo(12.5)
    expect(cloudTime(CLOUD_CYCLE * 3 + 7)).toBeCloseTo(7)
  })
})
