import { describe, expect, it } from 'vitest'
import { GRASS_CELL, grassMask, maskShadeAt, packMask, packedShadeAt } from '@/render/grassmask'
import { SURFACE_CELL } from '@/sim/surface'
import { ROAD_PATH, type Point2 } from '@/world'

/** A tile of plain grass with a 1.6 m footpath across it at z = 30.3, and a 7 by 5 m house. */
const tile = {
  cover: [],
  roads: [{ kind: ROAD_PATH, width: 1.6, carried: false, lanes: 0, forward: 0, marks: 0, along: 0, oneWay: false, points: [[0, 30.3], [64, 30.3]] as Point2[] }],
  water: new Float32Array(),
  streams: [],
  buildings: [{ footprint: [[10.2, 10.2], [17.2, 10.2], [17.2, 15.2], [10.2, 15.2]] as Point2[] }],
}

describe('grass mask', () => {
  it('ends the grass within a quarter of a metre of a path\'s and a house\'s real edges', () => {
    const mask = grassMask(tile, 0, 0, 64)
    expect(mask.cell).toBe(GRASS_CELL)
    // The path runs from 29.5 to 31.1.
    expect(maskShadeAt(mask, 20, 30.3)).toBe(0)
    expect(maskShadeAt(mask, 20, 29.5 + 0.3)).toBe(0)
    expect(maskShadeAt(mask, 20, 29.5 - 0.3)).toBe(1)
    expect(maskShadeAt(mask, 20, 31.1 + 0.3)).toBe(1)
    // The house's wall at x = 17.2.
    expect(maskShadeAt(mask, 17.2 - 0.3, 12)).toBe(0)
    expect(maskShadeAt(mask, 17.2 + 0.3, 12)).toBe(1)
    // On the physics' grid the same path takes the whole 2 m cell its line is in, grass and all.
    const coarse = grassMask(tile, 0, 0, 64, null, null, undefined, SURFACE_CELL)
    expect(maskShadeAt(coarse, 20, 31.1 + 0.3)).toBe(0)
  })

  it('packs a mask into runs that read back the same everywhere, and much smaller', () => {
    const mask = grassMask(tile, 0, 0, 64)
    const packed = packMask(mask)
    for (let z = 0.1; z < 64; z += 0.37) {
      for (let x = 0.1; x < 64; x += 0.41) expect(packedShadeAt(packed, x, z)).toBe(maskShadeAt(mask, x, z))
    }
    expect(packedShadeAt(packed, -1, 5)).toBe(0)
    expect(packedShadeAt(packed, 5, 64.5)).toBe(0)
    expect(packed.rows.byteLength + packed.starts.byteLength + packed.shades.byteLength).toBeLessThan(mask.cells.byteLength / 10)
  })
})
