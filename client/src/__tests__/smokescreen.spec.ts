import { describe, expect, it } from 'vitest'
import { smokeCloud } from '@/render/smokescreen'
import { SMOKE_BLOOM_TICKS, SMOKE_RADIUS, SMOKE_RISE, SMOKE_THIN_TICKS, SMOKE_TICKS, TICK_RATE } from '@/sim/consts'

const seconds = (ticks: number) => ticks / TICK_RATE

describe('a smoke canister\'s cloud', () => {
  it('blooms from nothing, stands full, and thins away as the server\'s does', () => {
    expect(smokeCloud(0).radius).toBe(0)
    expect(smokeCloud(seconds(SMOKE_BLOOM_TICKS) / 4).radius).toBeCloseTo(SMOKE_RADIUS / 2)
    expect(smokeCloud(seconds(SMOKE_TICKS) / 2)).toEqual({ radius: SMOKE_RADIUS, rise: SMOKE_RISE })
    const thinning = smokeCloud(seconds(SMOKE_TICKS - SMOKE_THIN_TICKS / 2)).radius
    expect(thinning).toBeGreaterThan(0)
    expect(thinning).toBeLessThan(SMOKE_RADIUS)
    expect(smokeCloud(seconds(SMOKE_TICKS)).radius).toBe(0)
  })
})
