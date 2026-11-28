import { describe, expect, it } from 'vitest'
import { basketGeometry, buildBaskets, teesOf } from '@/render/baskets'
import { buildTrees } from '@/render/trees'
import { BASKET_HEIGHT, BASKET_RADIUS } from '@/sim/consts'
import { TREE_BASKET, TREE_PINE, treeKindDef, type Tree } from '@/world'

const basket: Tree = { x: 10, z: -5, base: 2, height: BASKET_HEIGHT, crown: BASKET_RADIUS, kind: TREE_BASKET, solid: true, trunkRadius: BASKET_RADIUS, trunkHeight: BASKET_HEIGHT / 2 }
const pine: Tree = { x: 0, z: 0, base: 0, height: 10, crown: 3, kind: TREE_PINE, solid: true, trunkRadius: 0.2, trunkHeight: 8 }

describe('a disc golf basket', () => {
  it('is as high and as wide as the server catches discs by, standing on its foot', () => {
    const { positions } = basketGeometry()
    let [top, bottom, out] = [-Infinity, Infinity, 0]
    for (let i = 0; i < positions.length; i += 3) {
      top = Math.max(top, positions[i + 1]!)
      bottom = Math.min(bottom, positions[i + 1]!)
      out = Math.max(out, Math.hypot(positions[i]!, positions[i + 2]!))
    }
    expect(top).toBeCloseTo(BASKET_HEIGHT, 3)
    expect(bottom).toBeCloseTo(0, 3)
    expect(out).toBeGreaterThan(BASKET_RADIUS)
    expect(out).toBeLessThan(BASKET_RADIUS + 0.05)
  })

  it('is drawn where the tile stands it, and never as a tree', () => {
    const meshes = buildBaskets([pine, basket])
    expect(meshes).toHaveLength(1)
    expect(meshes[0]!.count).toBe(1)
    expect(Array.from(meshes[0]!.matrices.slice(12, 15))).toEqual([10, 2, -5])
    expect(buildBaskets([pine])).toEqual([])
    // Among the trees it is left out: one mesh for the pine, none for it (and not a birch, as an unknown kind is).
    const trees = buildTrees([pine, basket])
    expect(trees.reduce((sum, mesh) => sum + mesh.count, 0)).toBe(1)
  })

  it('is solid and cannot be felled', () => {
    expect(treeKindDef(TREE_BASKET)).toMatchObject({ kind: TREE_BASKET, destructible: false })
  })
})

describe('disc golf tees', () => {
  it('are every tee of every hole, turned towards the hole\'s basket', () => {
    const tees = teesOf([
      { number: 1, par: 3, tees: [[0, 0], [5, 10]], baskets: [[0, -80]] },
      { number: 2, par: 3, tees: [[100, 0]], baskets: [[180, 0]] },
    ])
    expect(tees).toHaveLength(3)
    // The pad's -Z is the way of the throw: straight on for a basket up -Z, a quarter turn for one along +X.
    expect(tees[0]!.yaw).toBeCloseTo(0)
    expect(tees[2]!).toMatchObject({ x: 100, z: 0 })
    expect(Math.sin(tees[2]!.yaw)).toBeCloseTo(-1)
  })
})
