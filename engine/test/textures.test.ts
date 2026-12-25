import { describe, expect, it } from 'vitest'
import { levelWrites } from '../src/gpu/textures'
import type { LevelData } from '../src/scene/texture'

/** A chain of levels down to a single texel, each of the size the GPU copies. */
function chain(format: LevelData['format'], width: number, height: number, bytes: (w: number, h: number) => number): LevelData {
  const levels: Uint8Array[] = []
  for (let level = 0; Math.max(width, height) >> level > 0; level++) levels.push(new Uint8Array(bytes(Math.max(1, width >> level), Math.max(1, height >> level))))
  return { format, levels, width, height }
}

describe('levelWrites', () => {
  it('copies whole blocks, so that a level smaller than one takes all of it', () => {
    const blocks = chain('bc5-rg-unorm', 16, 8, (w, h) => Math.ceil(w / 4) * Math.ceil(h / 4) * 16)
    const writes = levelWrites(blocks)
    expect(writes.map(({ size }) => size)).toEqual([[16, 8], [8, 4], [4, 4], [4, 4], [4, 4]])
    for (const { bytesPerRow, size, data } of writes) expect(bytesPerRow * (size[1] / 4)).toBe(data.length)
  })

  it('copies plain texels a row at a time, two bytes each', () => {
    const plain = chain('rg8unorm', 16, 8, (w, h) => w * h * 2)
    const writes = levelWrites(plain)
    expect(writes.map(({ size }) => size)).toEqual([[16, 8], [8, 4], [4, 2], [2, 1], [1, 1]])
    for (const { bytesPerRow, size, data } of writes) expect(bytesPerRow * size[1]).toBe(data.length)
  })
})
