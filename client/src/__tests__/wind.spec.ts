import { describe, expect, it } from 'vitest'
import init, { ClientSim } from '@/sim/wasm/sim'
import { wind } from '@/sim/wind'

// The client blows rain, smoke, trees and clouds along its own copy of `crates/shared/src/wind.rs`; the
// sim (here built to WASM) flies helicopters in the Rust one. They must be the same wind.
describe('wind', () => {
  it('matches the sim’s', async () => {
    await init()
    for (const tick of [0, 12_345, 30_000, 61_439]) {
      const [x, z] = ClientSim.windAt(tick)
      const blowing = wind(tick)
      expect(blowing[0]).toBeCloseTo(x!, 4)
      expect(blowing[1]).toBeCloseTo(z!, 4)
    }
  })
})
