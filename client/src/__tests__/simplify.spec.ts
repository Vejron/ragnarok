import { describe, expect, it } from 'vitest'
import { Geometry, simplifyIndices, simplifyParts } from '@ragnarok/engine'

/** A square of `n` × `n` cells in the XZ plane, 1 m across, its middle lifted a little by `bump` metres. */
function sheet(n: number, bump = 0) {
  const positions: number[] = []
  const indices: number[] = []
  for (let j = 0; j <= n; j++) {
    for (let i = 0; i <= n; i++) {
      const [x, z] = [i / n - 0.5, j / n - 0.5]
      positions.push(x, bump * Math.cos(x * Math.PI) * Math.cos(z * Math.PI), z)
    }
  }
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const a = j * (n + 1) + i
      indices.push(a, a + n + 1, a + 1, a + 1, a + n + 1, a + n + 2)
    }
  }
  return { positions: new Float32Array(positions), indices: new Uint32Array(indices) }
}

/** A closed box of `n` × `n` cells a face, 1 m across, each face its own vertices: six parts, or one. */
function box(n: number) {
  const faces: { positions: Float32Array; indices: Uint32Array }[] = []
  const axes = [[0, 1, 2], [0, 2, 1], [1, 2, 0]] as const
  for (const [u, v, w] of axes) {
    for (const side of [-0.5, 0.5]) {
      const { positions, indices } = sheet(n)
      const out = new Float32Array(positions.length)
      for (let k = 0; k < positions.length / 3; k++) {
        const p = [0, 0, 0]
        p[u] = positions[k * 3]!
        p[v] = positions[k * 3 + 2]!
        p[w] = side
        out.set(p, k * 3)
      }
      // Outward: flip the winding on one side so every face looks out.
      const wound = new Uint32Array(indices)
      if ((side > 0) !== (w === 1)) for (let t = 0; t < wound.length; t += 3) [wound[t + 1], wound[t + 2]] = [wound[t + 2]!, wound[t + 1]!]
      faces.push({ positions: out, indices: wound })
    }
  }
  return faces
}

/** The edges that only one triangle has, found by where their ends are. */
function openEdges(geometries: { positions: Float32Array; indices: ArrayLike<number> }[]) {
  const key = (g: { positions: Float32Array }, v: number) => [0, 1, 2].map((k) => g.positions[v * 3 + k]!.toFixed(4)).join(',')
  const uses = new Map<string, number>()
  for (const g of geometries) {
    for (let t = 0; t < g.indices.length; t += 3) {
      for (let k = 0; k < 3; k++) {
        const [a, b] = [key(g, g.indices[t + k]!), key(g, g.indices[t + ((k + 1) % 3)]!)].sort()
        uses.set(`${a}|${b}`, (uses.get(`${a}|${b}`) ?? 0) + 1)
      }
    }
  }
  return [...uses.values()].filter((n) => n === 1).length
}

describe('simplifying a mesh', () => {
  it('keeps no more than its share of a flat sheet, over the sheet’s own vertices', () => {
    const { positions, indices } = sheet(20)
    const out = simplifyIndices(positions, indices, { ratio: 0.2, error: 0.01 })
    expect(out.length / 3).toBeLessThanOrEqual(800 * 0.2)
    expect(out.length / 3).toBeGreaterThan(0)
    for (const v of out) expect(v).toBeLessThan(positions.length / 3)
  })

  it('never takes a vertex off the rim, nor turns a triangle over', () => {
    const { positions, indices } = sheet(20, 0.05)
    const out = simplifyIndices(positions, indices, { ratio: 0.1, error: 0.05 })
    const used = new Set(out)
    // Every vertex on the rim of the sheet is still there.
    for (let j = 0; j <= 20; j++) for (let i = 0; i <= 20; i++) if (i === 0 || j === 0 || i === 20 || j === 20) expect(used.has(j * 21 + i)).toBe(true)
    // Every triangle still faces up, as the sheet does.
    for (let t = 0; t < out.length; t += 3) {
      const [a, b, c] = [out[t]!, out[t + 1]!, out[t + 2]!].map((v) => [positions[v * 3]!, positions[v * 3 + 1]!, positions[v * 3 + 2]!])
      // The normal's y: the sheet's triangles are wound to face up.
      const [ux, uz] = [b![0]! - a![0]!, b![2]! - a![2]!]
      const [vx, vz] = [c![0]! - a![0]!, c![2]! - a![2]!]
      expect(uz * vx - ux * vz).toBeGreaterThan(0)
    }
  })

  it('stops where the surface would move further than it may', () => {
    // A sheet with a bump in it, 10 cm high: with a millimetre's leave, the bump stays.
    const { positions, indices } = sheet(20, 0.1)
    const out = simplifyIndices(positions, indices, { ratio: 0.01, error: 0.001 })
    const flat = simplifyIndices(sheet(20).positions, indices, { ratio: 0.01, error: 0.001 })
    expect(out.length).toBeGreaterThan(flat.length * 4)
  })

  it('makes a model in parts coarser as one surface, and it stays closed', () => {
    const parts = box(6).map((face) => new Geometry({ positions: face.positions, indices: face.indices }))
    expect(openEdges(parts.map((g) => ({ positions: g.positions, indices: g.indices! })))).toBe(0)
    const [coarse] = simplifyParts(parts, [{ ratio: 0.1, error: 0.01 }])
    const kept = coarse!.filter((g): g is Geometry => g !== null)
    const triangles = kept.reduce((sum, g) => sum + g.indices!.length / 3, 0)
    expect(triangles).toBeLessThanOrEqual(6 * 72 * 0.1)
    expect(openEdges(kept.map((g) => ({ positions: g.positions, indices: g.indices! })))).toBe(0)
  })

  it('makes every level in one pass, each coarser than the one before', () => {
    const parts = box(6).map((face) => new Geometry({ positions: face.positions, indices: face.indices }))
    const levels = simplifyParts(parts, [{ ratio: 0.5, error: 0.01 }, { ratio: 0.2, error: 0.01 }, { ratio: 0.05, error: 0.01 }])
    const counts = levels.map((level) => level.reduce((sum, g) => sum + (g ? g.indices!.length / 3 : 0), 0))
    expect(counts[0]!).toBeGreaterThan(counts[1]!)
    expect(counts[1]!).toBeGreaterThan(counts[2]!)
  })
})
