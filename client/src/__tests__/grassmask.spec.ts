import { describe, expect, it } from 'vitest'
import { GRASS_CELL, grassMask, packedShadeAt } from '@/render/grassmask'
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
    expect(packedShadeAt(mask, 20, 30.3)).toBe(0)
    expect(packedShadeAt(mask, 20, 29.5 + 0.3)).toBe(0)
    expect(packedShadeAt(mask, 20, 29.5 - 0.3)).toBe(1)
    expect(packedShadeAt(mask, 20, 31.1 + 0.3)).toBe(1)
    // The house's wall at x = 17.2.
    expect(packedShadeAt(mask, 17.2 - 0.3, 12)).toBe(0)
    expect(packedShadeAt(mask, 17.2 + 0.3, 12)).toBe(1)
  })

  it('keeps the mask as runs, much smaller than a byte a cell', () => {
    const mask = grassMask(tile, 0, 0, 64)
    expect(packedShadeAt(mask, -1, 5)).toBe(0)
    expect(packedShadeAt(mask, 5, 64.5)).toBe(0)
    expect(mask.rows.byteLength + mask.starts.byteLength + mask.shades.byteLength).toBeLessThan((mask.side * mask.side) / 10)
  })
})
