import { describe, expect, it } from 'vitest'
import { LEAF_SPRAY_PX, LEAF_SPRAY_WIDTH, SPRAY_CLUSTER, SPRAY_PINE, SPRAY_SPRUCE, SPRAY_STRANDS, bakeLeafSpray } from '@/render/leafspray'

describe('the leaves\' picture', () => {
  const pixels = bakeLeafSpray()
  const alpha = (x: number, y: number) => pixels[(y * LEAF_SPRAY_WIDTH + x) * 4 + 3]!

  it('is the same every time', () => {
    expect(bakeLeafSpray()).toEqual(pixels)
  })

  it('has leaves or needles over a good share of each spray, and open air between them', () => {
    for (const region of [SPRAY_CLUSTER, ...SPRAY_STRANDS, SPRAY_PINE, SPRAY_SPRUCE]) {
      const [from, wide] = [region.u * LEAF_SPRAY_WIDTH, region.width * LEAF_SPRAY_WIDTH]
      let inside = 0
      for (let y = 0; y < LEAF_SPRAY_PX; y++) for (let x = from; x < from + wide; x++) if (alpha(x, y) >= 128) inside++
      const share = inside / (wide * LEAF_SPRAY_PX)
      expect(share, `region at ${region.u}`).toBeGreaterThan(0.2)
      expect(share, `region at ${region.u}`).toBeLessThan(0.6)
    }
  })

  it('keeps every leaf and needle off the edges of its spray, so one card shows nothing of the next spray', () => {
    for (const region of [SPRAY_CLUSTER, ...SPRAY_STRANDS, SPRAY_PINE, SPRAY_SPRUCE]) {
      const [from, wide] = [region.u * LEAF_SPRAY_WIDTH, region.width * LEAF_SPRAY_WIDTH]
      for (let y = 0; y < LEAF_SPRAY_PX; y++) for (const x of [from, from + wide - 1]) expect(alpha(x, y), `${x}, ${y}`).toBeLessThan(128)
      for (let x = from; x < from + wide; x++) expect(alpha(x, LEAF_SPRAY_PX - 1), `${x}`).toBeLessThan(128)
    }
  })

  it('runs its alpha through a half across an outline, over a few texels', () => {
    // Along a row through the cluster: wherever it goes from outside to inside it is a slope, never a
    // step from none to whole.
    const y = LEAF_SPRAY_PX / 2
    let crossings = 0
    for (let x = 1; x < LEAF_SPRAY_PX; x++) {
      const [a, b] = [alpha(x - 1, y), alpha(x, y)]
      if (a < 128 !== b < 128) {
        crossings++
        expect(Math.abs(a - b)).toBeLessThan(128)
      }
    }
    expect(crossings).toBeGreaterThan(1)
  })

  it('averages the crown\'s own colour over its leaves, and over each bough\'s needles', () => {
    const [pine, spruce] = [SPRAY_PINE.u * LEAF_SPRAY_WIDTH, SPRAY_SPRUCE.u * LEAF_SPRAY_WIDTH]
    for (const [from, to] of [[0, pine], [pine, spruce], [spruce, LEAF_SPRAY_WIDTH]] as const) {
      let sum = 0, count = 0
      for (let y = 0; y < LEAF_SPRAY_PX; y++) {
        for (let x = from; x < to; x++) {
          const o = (y * LEAF_SPRAY_WIDTH + x) * 4
          if (pixels[o + 3]! < 128) continue
          sum += (pixels[o]! + pixels[o + 1]! + pixels[o + 2]!) / 3
          count++
        }
      }
      // A half in the picture is the crown's colour unchanged.
      expect(sum / count / 255, `from ${from}`).toBeCloseTo(0.5, 2)
    }
  })
})
