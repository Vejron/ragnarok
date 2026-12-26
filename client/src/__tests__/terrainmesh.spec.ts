import { describe, expect, it } from 'vitest'
import { Terrain, type TileGround } from '@/sim/terrain'
import { waterBuffers } from '@/render/groundmesh'
import { NO_WATER } from '@/world'
import { HOLLOW, SHELL, WHOLE } from '@/render/buildingmesh'
import { BUILDING_LEVELS_FROM, BUILDING_TILE_RANGES, finestLevel, reliefPixels, splitsAlongMainDiagonal, terrainBuffers, terrainLevel, TERRAIN_LOD_RANGES } from '@/render/terrainmesh'

/** A 65 × 65 grid 1 m apart: rolling ground with a ditch, a bank and a little noise, or flat. */
function ground(side = 65, shape: 'rolling' | 'flat' = 'rolling', x0 = 0): TileGround {
  const heights = new Float32Array(side * side)
  let seed = 7
  const noise = () => ((seed = (seed * 16807) % 2147483647) / 2147483647 - 0.5) * 0.02
  for (let row = 0; row < side; row++) {
    for (let column = 0; column < side; column++) {
      const [x, z] = [x0 + column, row]
      heights[row * side + column] =
        shape === 'flat' ? 3 : 2 * Math.sin(x / 9) + Math.cos(z / 13) - (Math.abs(x - 20) < 2 ? 1 : 0) + (z > 40 ? 0.8 : 0) + noise()
    }
  }
  return { x0, z0: 0, cell: 1, side, heights }
}

describe('terrain relief map', () => {
  it('reworking only the edges once a neighbour arrives gives the same map as starting over', () => {
    const terrain = new Terrain(64, 64)
    const here = ground(65, 'rolling', -64)
    here.z0 = -64
    const next = ground(65, 'rolling', 0)
    next.z0 = -64
    terrain.set({ col: 0, row: 0, hash: 0 }, here)
    const alone = reliefPixels(here, terrain)
    terrain.set({ col: 1, row: 0, hash: 0 }, next)
    const restitched = reliefPixels(here, terrain, undefined, alone)
    const fresh = reliefPixels(here, terrain)
    expect(restitched.data).toEqual(fresh.data)
    expect(restitched.data).not.toEqual(alone.data)
  })
})

describe('terrain level of detail', () => {
  it('goes coarser with distance, and only once well past a range', () => {
    expect(terrainLevel(0)).toBe(0)
    expect(terrainLevel(TERRAIN_LOD_RANGES[0] + 1)).toBe(1)
    expect(terrainLevel(TERRAIN_LOD_RANGES[1] + 1)).toBe(2)
    expect(terrainLevel(TERRAIN_LOD_RANGES[0] + 5, 0)).toBe(0)
    expect(terrainLevel(TERRAIN_LOD_RANGES[0] + 30, 0)).toBe(1)
    expect(terrainLevel(TERRAIN_LOD_RANGES[0] - 5, 1)).toBe(1)
    expect(terrainLevel(TERRAIN_LOD_RANGES[0] - 30, 1)).toBe(0)
    expect(terrainLevel(TERRAIN_LOD_RANGES[2] + 1)).toBe(3)
    expect(terrainLevel(1000, 0)).toBe(3)
  })
})

describe('the levels a tile\'s buildings are made at', () => {
  it('has each level there before a building is near enough to be drawn at it, and does not flicker at the line', () => {
    expect([0, BUILDING_TILE_RANGES[0] + 1, BUILDING_TILE_RANGES[1] + 1].map((d) => finestLevel(d))).toEqual([WHOLE, HOLLOW, SHELL])
    for (const finer of [WHOLE, HOLLOW]) {
      expect(finestLevel(BUILDING_LEVELS_FROM[finer + 1]!, finer + 1)).toBe(finer)
      const line = BUILDING_TILE_RANGES[finer]!
      expect([finestLevel(line + 5, finer), finestLevel(line - 5, finer + 1)]).toEqual([finer, finer + 1])
    }
  })
})

/** For every cell of a 1 m grid that `indices` covers with two triangles, whether they share its first-to-last corner diagonal. */
function diagonals(positions: Float32Array, indices: Uint32Array, x0: number, z0: number) {
  const cells = new Map<string, boolean>()
  for (let i = 0; i < indices.length; i += 3) {
    const xs = [0, 1, 2].map((k) => positions[indices[i + k]! * 3]! - x0)
    const zs = [0, 1, 2].map((k) => positions[indices[i + k]! * 3 + 2]! - z0)
    const [c, r] = [Math.min(...xs), Math.min(...zs)]
    if (Math.max(...xs) - c !== 1 || Math.max(...zs) - r !== 1) continue
    const has = (x: number, z: number) => xs.some((xx, k) => xx === x && zs[k] === z)
    cells.set(`${c},${r}`, has(c, r) && has(c + 1, r + 1))
  }
  return cells
}

describe('the water on the terrain', () => {
  it('splits each cell along the diagonal the full terrain splits it along', () => {
    const g = ground()
    const terrain = diagonals(terrainBuffers(g, 0).positions, terrainBuffers(g, 0).indices, g.x0, g.z0)
    for (const [cell, main] of terrain) {
      const [c, r] = cell.split(',').map(Number)
      expect(main, cell).toBe(splitsAlongMainDiagonal(c!, r!))
    }
    // A pond over the middle of the tile, a metre over the ground.
    const water = new Float32Array(g.side * g.side).fill(NO_WATER)
    for (let row = 20; row < 45; row++) for (let column = 18; column < 47; column++) water[row * g.side + column] = g.heights[row * g.side + column]! + 1
    const surface = waterBuffers({ water, streams: [] }, g)[0]!
    const wet = diagonals(surface.positions, surface.indices, g.x0, g.z0)
    expect(wet.size).toBeGreaterThan(500)
    for (const [cell, main] of wet) expect(main, cell).toBe(terrain.get(cell))
  })
})
