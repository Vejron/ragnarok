import { describe, expect, it } from 'vitest'
import { BOOKS, FIRE_BOOKS, FLIPBOOK_BAKE_BYTES, FLIPBOOK_LAYERS, recipeRow } from '../src/fx/flipbook.wgsl'
import { packAxis } from '../src/fx/particles'

describe('the books of frames', () => {
  it('lie one after another in arrays no deeper than any device allows', () => {
    let next = 0
    for (const book of BOOKS) {
      expect(book.first, book.name).toBe(next)
      next += book.frames
    }
    expect(FLIPBOOK_LAYERS).toBe(next)
    expect(FLIPBOOK_LAYERS).toBeLessThanOrEqual(256)
    // A particle's flags have three bits for the book's number.
    expect(BOOKS.length).toBeLessThanOrEqual(8)
    // The smoke from above is written with the smoke from the side, as many layers after it as that has frames.
    const [smoke, above] = [BOOKS.find((b) => b.name === 'smoke')!, BOOKS.find((b) => b.name === 'smokeAbove')!]
    expect(above.first - smoke.first).toBe(smoke.frames)
  })

  it('have recipes that fill the bake\'s uniform', () => {
    for (const { recipe } of Object.values(FIRE_BOOKS)) expect(32 + recipeRow(recipe).length * 4).toBe(FLIPBOOK_BAKE_BYTES)
  })
})

describe('the way a book\'s top points', () => {
  /** What the shader's `axisOf` makes of a particle's flags. */
  const unpack = (flags: number) => {
    const u = ((flags >>> 16) & 255) / 127.5 - 1, v = (flags >>> 24) / 127.5 - 1
    const y = 1 - Math.abs(u) - Math.abs(v)
    const [x, z] = y >= 0 ? [u, v] : [(1 - Math.abs(v)) * (u >= 0 ? 1 : -1), (1 - Math.abs(u)) * (v >= 0 ? 1 : -1)]
    const length = Math.hypot(x, y, z)
    return [x / length, y / length, z / length]
  }

  it('is kept to within two degrees in a particle\'s flags, and leaves the rest of them alone', () => {
    for (const axis of [[0, 1, 0], [1, 0, 0], [0, 0, -1], [0, -1, 0], [0.48, 0.6, -0.64], [-0.6, -0.48, 0.64]] as const) {
      const flags = packAxis(axis)
      expect(flags & 0xffff).toBe(0)
      const [x, y, z] = unpack(flags)
      expect(x! * axis[0] + y! * axis[1] + z! * axis[2]).toBeGreaterThan(Math.cos(0.035))
    }
  })
})
