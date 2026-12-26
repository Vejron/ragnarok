import { describe, expect, it } from 'vitest'
import { Frustum } from '../src/math/frustum'
import { MeshParts, Stretches } from '../src/scene/parts'

/** Three parts of 10 m side by side along x, at two levels: the second takes over at 50 m. */
const row = () =>
  new MeshParts(
    new Float32Array([0, 0, 0, 10, 5, 10, 10, 0, 0, 20, 5, 10, 200, 0, 0, 210, 5, 10]),
    new Uint32Array([0, 30, 0, 12, 90, 6, 90, 6, 30, 30, 30, 12, 96, 6, 96, 6, 60, 30, 60, 12, 102, 6, 102, 6]),
    [0, 50],
  )

describe('a mesh in parts', () => {
  it('has each at the level of how near its box comes to the eye, further off through a narrower view', () => {
    const parts = row()
    const level = (x: number, zoom = 1) => [0, 1, 2].map((part) => parts.levelAt(parts.distance2(part, x, 1, 5), zoom))
    expect(level(5)).toEqual([0, 0, 1])
    expect(level(-45)).toEqual([0, 1, 1])
    expect(level(-45, 6)).toEqual([0, 0, 0])
  })

  it('draws parts side by side at one level as one, and no index twice', () => {
    const drawn: number[][] = []
    const stretches = new Stretches(2, (lane, first, count) => drawn.push([lane, first, count]))
    for (const [lane, first, count] of [[0, 0, 30], [0, 30, 30], [1, 102, 6], [0, 120, 30], [0, 150, 0]] as const) stretches.add(lane, first, count)
    stretches.end()
    expect(drawn).toEqual([[0, 0, 60], [0, 120, 30], [1, 102, 6]])
    stretches.end()
    expect(drawn).toHaveLength(3)
  })
})

describe('a frustum', () => {
  it('leaves out a long box only when all of it is outside', () => {
    // The unit clip box: x and y from -1 to 1, z from 0 to 1.
    const frustum = new Frustum().setFromMatrix(new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]))
    expect(frustum.intersectsBox(-50, -0.1, 0.4, 50, 0.1, 0.6)).toBe(true)
    expect(frustum.intersectsBox(1.1, -0.1, 0.4, 50, 0.1, 0.6)).toBe(false)
    expect(frustum.intersectsBox(-0.1, 1.5, 0.4, 0.1, 9, 0.6)).toBe(false)
  })
})
