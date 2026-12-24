import { describe, expect, it } from 'vitest'
import './blanktrees'
import { InstancedMesh } from '@ragnarok/engine'
import { BARK_PINE, LEAF_CARD, TREE_FADE, TREE_LEVELS, TREE_LEVELS_FROM, buildTrees, treeGeometries } from '@/render/trees'
import { SPRAY_PINE, SPRAY_SPRUCE } from '@/render/leafspray'
import { TREE_BIRCH, TREE_BROADLEAF, TREE_BUSH, TREE_COLUMNAR, TREE_FLAG, TREE_LOWWIDE, TREE_ORNAMENTAL, TREE_PINE, TREE_SPRUCE, type Tree } from '@/world'

const KINDS = [TREE_BIRCH, TREE_PINE, TREE_SPRUCE, TREE_ORNAMENTAL, TREE_BROADLEAF, TREE_COLUMNAR, TREE_LOWWIDE, TREE_BUSH, TREE_FLAG]

describe('tree levels of detail', () => {
  it('draws a far tree as one quad, marked as an impostor and turned by the shader', () => {
    const tiles = new Set<number>()
    for (const kind of KINDS) {
      const { impostor } = treeGeometries(kind)
      expect(impostor.indexCount, `kind ${kind}`).toBe(6)
      expect(impostor.uvs, `kind ${kind}`).toBeDefined()
      const { full } = treeGeometries(kind)
      for (let i = 0; i < impostor.vertexCount; i++) {
        // The scale of its pictures' depth, and the upright cylinder it and they are fitted to, which says it is an impostor.
        const [extent, , radius, half] = Array.from(impostor.custom!.subarray(i * 4, i * 4 + 4))
        expect(half, `kind ${kind}`).toBeGreaterThan(0)
        expect(radius, `kind ${kind}`).toBeGreaterThan(0)
        // The cylinder holds the solid, and fits in the sphere round it.
        for (let v = 0; v < full.vertexCount; v++) {
          const p = full.positions
          expect(Math.hypot(p[v * 3]! - full.bounds.x, p[v * 3 + 2]! - full.bounds.z), `kind ${kind}`).toBeLessThanOrEqual(radius! + 1e-6)
          expect(Math.abs(p[v * 3 + 1]! - full.bounds.y), `kind ${kind}`).toBeLessThanOrEqual(half! + 1e-6)
        }
        expect(Math.max(radius!, half!), `kind ${kind}`).toBeLessThanOrEqual(extent!)
      }
      tiles.add(impostor.custom![1]!)
    }
    // Each kind has its own pictures in the atlas.
    expect(tiles.size).toBe(KINDS.length)
  })

  it('tells the shader where the middle of a solid is, the same middle it is culled and faded by', () => {
    for (const kind of KINDS) {
      const { full } = treeGeometries(kind)
      for (let i = 0; i < full.vertexCount; i++) {
        // 0, or below it for bark and leaf cards: never an impostor's.
        expect(full.custom![i * 4 + 3], `kind ${kind}`).toBeLessThanOrEqual(0)
        expect(full.custom![i * 4], `kind ${kind}`).toBeCloseTo(full.bounds.x)
        expect(full.custom![i * 4 + 1], `kind ${kind}`).toBeCloseTo(full.bounds.y)
        expect(full.custom![i * 4 + 2], `kind ${kind}`).toBeCloseTo(full.bounds.z)
      }
    }
  })

  it('hangs a birch with leaf cards seen from both sides, each inside the leaves\' picture, a pine and a spruce with cards of their boughs', () => {
    const { full } = treeGeometries(TREE_BIRCH)
    const cards: number[] = []
    for (let i = 0; i < full.vertexCount; i++) if (full.custom![i * 4 + 3] === LEAF_CARD) cards.push(i)
    // Four corners a card, and well over a hundred cards.
    expect(cards.length % 4).toBe(0)
    expect(cards.length / 4).toBeGreaterThan(100)
    for (const i of cards) {
      const [u, v] = [full.uvs![i * 2]!, full.uvs![i * 2 + 1]!]
      expect(u >= 0 && u <= 1 && (v === 0 || v === 1), `corner ${i}`).toBe(true)
    }
    // Every triangle of a card has its mirror, wound the other way.
    const wound = new Set<string>()
    const marked = new Set(cards)
    const indices = full.indices!
    for (let t = 0; t < indices.length; t += 3) {
      const [a, b, c] = [indices[t]!, indices[t + 1]!, indices[t + 2]!]
      if (marked.has(a)) wound.add([a, b, c].join())
    }
    expect(wound.size).toBe(cards.length)
    for (const key of wound) {
      const [a, b, c] = key.split(',').map(Number) as [number, number, number]
      expect(wound.has([a, c, b].join()) || wound.has([c, b, a].join()) || wound.has([b, a, c].join()), key).toBe(true)
    }
    // Leaves are in the picture's first half, and the pine's bough is the square after them.
    for (const i of cards) expect(full.uvs![i * 2]!, `corner ${i}`).toBeLessThanOrEqual(SPRAY_PINE.u)
    for (const [kind, regions] of [[TREE_PINE, [SPRAY_PINE]], [TREE_SPRUCE, SPRAY_SPRUCE]] as const) {
      const solid = treeGeometries(kind).full
      let boughs = 0
      for (let i = 0; i < solid.vertexCount; i++) {
        if (solid.custom![i * 4 + 3] !== LEAF_CARD) continue
        boughs++
        // At one of its regions' sides, or on the limb down the middle that a spruce's bough is folded along.
        const [u, v] = [solid.uvs![i * 2]!, solid.uvs![i * 2 + 1]!]
        const off = Math.min(...regions.flatMap((region) => [0, 0.5, 1].map((across) => Math.abs(u - region.u - region.width * across))))
        expect(off, `kind ${kind}, corner ${i}`).toBeLessThan(1e-6)
        expect(v >= 0 && v <= 1, `kind ${kind}, corner ${i}`).toBe(true)
      }
      expect(boughs / 4, `kind ${kind}`).toBeGreaterThan(50)
    }
  })

  it('ends a pine\'s trunk thin and among its needles, never as a sawn-off top', () => {
    const { full } = treeGeometries(TREE_PINE)
    const at = (i: number): [number, number, number] => [full.positions[i * 3]!, full.positions[i * 3 + 1]!, full.positions[i * 3 + 2]!]
    const of = (what: number) => Array.from({ length: full.vertexCount }, (_, i) => i).filter((i) => full.custom![i * 4 + 3] === what).map(at)
    const wood = of(BARK_PINE), needles = of(LEAF_CARD)
    const top = Math.max(...wood.map(([, y]) => y))
    const across = (points: [number, number, number][]) => Math.max(...points.flatMap(([x, , z]) => points.map(([u, , w]) => Math.hypot(x - u, z - w))))
    const end = across(wood.filter(([, y]) => y > top - 1e-4)), foot = across(wood.filter(([, y]) => y < 1e-4))
    expect(end).toBeLessThan(foot * 0.25)
    // Needles stand over it, and on every side of it.
    const [x, , z] = wood.find(([, y]) => y > top - 1e-4)!
    const over = needles.filter(([, y]) => y > top)
    for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]] as const) {
      expect(over.some(([u, , w]) => (u - x) * dx + (w - z) * dz > end), `${dx}, ${dz}`).toBe(true)
    }
  })

  it('casts shadows from ever fewer triangles, and keeps every shape inside the bounds it is culled by', () => {
    for (const kind of KINDS) {
      const { full, coarse, shadow } = treeGeometries(kind)
      expect(coarse.indexCount, `kind ${kind}`).toBeLessThan(full.indexCount)
      expect(shadow.indexCount, `kind ${kind}`).toBeLessThan(coarse.indexCount)
      for (const shape of [coarse, shadow]) {
        const apart = Math.hypot(shape.bounds.x - full.bounds.x, shape.bounds.y - full.bounds.y, shape.bounds.z - full.bounds.z)
        expect(apart + shape.bounds.radius, `kind ${kind}`).toBeLessThanOrEqual(full.bounds.radius + 1e-6)
        expect(shape.bounds.radius, `kind ${kind}`).toBeGreaterThan(full.bounds.radius * 0.6)
      }
    }
  })

  it('hands a tile\'s trees their impostor with a fade into it, and casts shadows from solids', () => {
    const tree: Tree = { x: 0, z: 0, base: 0, height: 10, crown: 3, kind: TREE_PINE, solid: true, trunkRadius: 0.2, trunkHeight: 8 }
    const [mesh] = buildTrees([tree])
    expect(mesh).toBeInstanceOf(InstancedMesh)
    const levels = mesh!.levels!
    expect(levels).toHaveLength(TREE_LEVELS - 1)
    expect(levels.map((level) => level.from)).toEqual(TREE_LEVELS_FROM)
    expect(levels[0]!.fade).toBe(TREE_FADE)
    // The view does not change at the second level: only the shadow does.
    expect(levels[1]!.geometry).toBe(levels[0]!.geometry)
    expect(levels[1]!.fade).toBeUndefined()
    expect(mesh!.shadowLevel).toBeGreaterThan(0)
    for (const level of levels) expect(level.shadow).toBeDefined()
  })
})
