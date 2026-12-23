import { describe, expect, it } from 'vitest'
import { Backoff } from '@/sim/wasm/sim'

// The waits themselves are `client_core::backoff`'s, tested there; this is the browser's handle on them.
describe('Backoff', () => {
  it('waits in milliseconds, doubling to the cap within a quarter either way', () => {
    const backoff = new Backoff(1000, 8000, 0.5)
    for (const nominal of [1000, 2000, 4000, 8000, 8000]) {
      const delay = backoff.next()
      expect(Number.isInteger(delay)).toBe(true)
      expect(delay).toBeGreaterThanOrEqual(nominal * 0.75)
      expect(delay).toBeLessThanOrEqual(nominal * 1.25)
    }
  })
})
