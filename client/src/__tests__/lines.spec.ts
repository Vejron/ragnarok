import { describe, expect, it } from 'vitest'
import { buildLines, lineMaterials } from '@/render/lines'
import { LINE_FENCE, LINE_FENCE_HIGH, LINE_POWER, LINE_WALL, linePieceIndex, type Line } from '@/world'

// How each kind is drawn is tested in Rust (`crates/worldmesh/src/lines/tests.rs`); here, what the meshes are made of.
describe('fences, walls and power lines', () => {
  it('draws posts, then wires, then netting, each in its own material', () => {
    const { solid, wire, net } = lineMaterials()
    const game = buildLines([{ kind: LINE_FENCE_HIGH, points: [[0, 0], [8, 0]], base: [0, 0], end: true }], null)
    expect(game.map((mesh) => mesh.material)).toEqual([solid, wire, net])
    expect(game.every((mesh) => mesh.userData.lines === true)).toBe(true)
    expect(game[0]!.castShadow).toBe(true)
    const fence = buildLines([{ kind: LINE_FENCE, points: [[0, 0], [9, 0]], base: [0, 0], end: true }], null)
    expect(fence.map((mesh) => mesh.material)).toEqual([solid, wire])
    expect(buildLines(undefined, null)).toEqual([])
  })

  it('reaches a wire past its centre line, where the shader pushes it out', () => {
    const power: Line = { kind: LINE_POWER, points: [[0, 0], [50, 0]], base: [0, 0], end: true }
    const [, wires] = buildLines([power], null)
    expect(wires!.geometry.bounds.radius).toBeGreaterThan(25 + 3)
  })

  it('draws nothing of a wall whose every piece is broken', () => {
    const wall: Line = { kind: LINE_WALL, points: [[0, 0], [3, 0], [6, 0]], base: [0, 0, 0], end: true }
    expect(buildLines([wall], null, new Set([linePieceIndex(0, 0), linePieceIndex(0, 1)]))).toEqual([])
  })
})
