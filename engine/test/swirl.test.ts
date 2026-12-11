import { describe, expect, it } from 'vitest'
import { swirlTexels } from '../src/fx/flipbook.wgsl'

describe('the swirls that bend a flipbook', () => {
  const size = 32
  const texels = swirlTexels(size)
  const at = (x: number, y: number, channel: number) => texels[(((y + size) % size) * size + ((x + size) % size)) * 4 + channel]! / 127

  it('fills both flows, the strongest push at full strength', () => {
    expect(texels.length).toBe(size * size * 4)
    let most = 0
    for (let i = 0; i < texels.length; i += 2) most = Math.max(most, Math.hypot(texels[i]!, texels[i + 1]!))
    expect(most).toBeGreaterThan(120)
    expect(most).toBeLessThanOrEqual(127.5)
  })

  it('squeezes nothing: as much flows into a texel as out of it, across the seam too', () => {
    for (const flow of [0, 2]) {
      let squeezed = 0
      for (let y = 0; y < size; y++) {
        for (let x = 0; x < size; x++) {
          squeezed += Math.abs(at(x + 1, y, flow) - at(x - 1, y, flow) + at(x, y + 1, flow + 1) - at(x, y - 1, flow + 1))
        }
      }
      // Against a mean push of a few tenths, the mean of what does not cancel is small.
      expect(squeezed / (size * size)).toBeLessThan(0.08)
    }
  })

  it('has two flows that are not the same', () => {
    let apart = 0
    for (let i = 0; i < texels.length; i += 4) apart += Math.abs(texels[i]! - texels[i + 2]!)
    expect(apart / (texels.length / 4)).toBeGreaterThan(10)
  })
})
