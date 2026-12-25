import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { Geometry, Mesh, boxGeometry } from '@ragnarok/engine'
import { creaseData } from '@/render/creases'
import { parseStrv122Model, Strv122Model } from '@/render/strv122'
import { CarModel, parseCarModel } from '@/render/car'
import { HeliModel, parseHeliModel } from '@/render/heli'

const glb = (file: string) => {
  const bytes = readFileSync(resolve(process.cwd(), `public/models/${file}.glb`))
  const copy = new Uint8Array(bytes.length)
  copy.set(bytes)
  return copy.buffer
}

/** The wears of the weathered materials under `root`. */
const wearsOf = (root: { traverse: (f: (node: unknown) => void) => void }) => {
  const worn = new Set<number>()
  root.traverse((node) => {
    if (node instanceof Mesh && node.material.weathering) worn.add(node.material.weathering.wear)
  })
  return [...worn]
}

/**
 * Of each triangle of `g`, its three edges as the shader reads them: distance at the opposite corner,
 * whether the edge is a crease of its own (both its corners on it), whether inward.
 */
function edgesOf(g: Geometry) {
  const c = g.custom!
  const out: { far: number; crease: boolean; inward: boolean }[][] = []
  for (let t = 0; t < c.length / 12; t++) {
    const mask = Math.floor(c[t * 12 + 3]! / 16)
    out.push([0, 1, 2].map((j) => {
      const far = c[t * 12 + j * 4 + j]!
      const ends = [(j + 1) % 3, (j + 2) % 3].map((k) => c[t * 12 + k * 4 + j]!)
      return { far, crease: ends.every((d) => d < 1e-5), inward: (mask & (1 << j)) !== 0 }
    }))
  }
  return out
}

/** How far the shader reads `point` (in triangle `t` of `g`) from the nearest crease, metres scaled by sharpness. */
function nearestCrease(g: Geometry, t: number, point: readonly [number, number, number]) {
  const p = g.positions, c = g.custom!
  const at = (k: number) => [p[t * 9 + k * 3]!, p[t * 9 + k * 3 + 1]!, p[t * 9 + k * 3 + 2]!]
  const [a, b, d] = [at(0), at(1), at(2)]
  const sub = (u: number[], v: readonly number[]) => u.map((x, i) => x - v[i]!)
  const dot = (u: number[], v: number[]) => u.reduce((s, x, i) => s + x * v[i]!, 0)
  const v0 = sub(b!, a!), v1 = sub(d!, a!), v2 = sub([...point], a!)
  const d00 = dot(v0, v0), d01 = dot(v0, v1), d11 = dot(v1, v1), d20 = dot(v2, v0), d21 = dot(v2, v1)
  const den = d00 * d11 - d01 * d01
  const wb = (d11 * d20 - d01 * d21) / den, wd = (d00 * d21 - d01 * d20) / den
  const w = [1 - wb - wd, wb, wd]
  return Math.min(...[0, 1, 2].map((j) => w.reduce((s, x, k) => s + x * c[t * 12 + k * 4 + j]!, 0)))
}

/** A tube of `sides` sides, 1 m round and 1 m long, each side two triangles, its normals round or each side's own. */
function tube(sides: number, round: boolean) {
  const positions: number[] = [], normals: number[] = []
  for (let k = 0; k < sides; k++) {
    const a = (2 * Math.PI * k) / sides, b = (2 * Math.PI * (k + 1)) / sides, mid = (a + b) / 2
    const corner = (angle: number, y: number) => {
      positions.push(Math.cos(angle), y, Math.sin(angle))
      const n = round ? angle : mid
      normals.push(Math.cos(n), 0, Math.sin(n))
    }
    for (const [angle, y] of [[a, 0], [b, 1], [b, 0], [a, 0], [a, 1], [b, 1]] as const) corner(angle, y)
  }
  return creaseData(new Geometry({ positions: new Float32Array(positions), normals: new Float32Array(normals) }), () => 1)
}

describe('the creases a weathered model wears', () => {
  it('a box has its edges creases, the diagonals of its faces none, at true distances, and the ones round its underside gather dirt', () => {
    const box = creaseData(boxGeometry(2, 2, 2), () => 1)
    const p = box.positions
    const edges = edgesOf(box)
    expect(edges).toHaveLength(12)
    edges.forEach((triangle, t) => {
      // Two sides of each right-angled triangle on a 2 m face are the box's edges, 2 m from the far corner; its long side is the diagonal.
      expect(triangle.filter((e) => e.crease)).toHaveLength(2)
      triangle.forEach((e, j) => {
        if (!e.crease) return
        expect(e.far).toBeCloseTo(2)
        const low = [(j + 1) % 3, (j + 2) % 3].every((c) => p[t * 9 + c * 3 + 1]! < -0.99)
        expect(e.inward).toBe(low)
      })
    })
  })

  it('a step has its inward corner marked for dirt and the heights it is given', () => {
    // An L in section: a floor at y = 0 meeting a wall at x = 0, both 1 m.
    const positions = new Float32Array([
      0, 0, 0, 1, 0, 1, 1, 0, 0,
      0, 0, 0, 0, 0, 1, 1, 0, 1,
      0, 0, 0, 0, 1, 0, 0, 1, 1,
      0, 0, 0, 0, 1, 1, 0, 0, 1,
    ])
    const step = creaseData(new Geometry({ positions }), (vertex) => positions[vertex * 3 + 1]!)
    const inward = edgesOf(step).flat().filter((e) => e.inward)
    expect(inward).toHaveLength(2)
    const w = step.custom!
    const heights = Array.from({ length: 12 }, (_, v) => w[v * 4 + 3]! % 16)
    expect(heights.map((h, v) => h - positions[v * 3 + 1]!).every((d) => Math.abs(d) < 1e-6)).toBe(true)
  })

  it('a coarse cylinder shaded round has no creases along its sides, and one shaded flat has them all', () => {
    const sides = 12
    // Every side's two triangles meet on a diagonal, which is no crease either way; the open ends are.
    const ends = 2 * sides
    expect(edgesOf(tube(sides, true)).flat().filter((e) => e.crease)).toHaveLength(ends)
    expect(edgesOf(tube(sides, false)).flat().filter((e) => e.crease)).toHaveLength(ends + 2 * sides)
  })

  it('a band along a tube’s end runs on across the diagonal of each side, not stopping at it in a sawtooth', () => {
    const sides = 12
    const g = tube(sides, true)
    // A point on the first side's diagonal, a quarter of the way up from its bottom corner: 0.25 m from
    // the bottom end however it is reached, though only the first triangle has that end for an edge.
    const a = 0, b = (2 * Math.PI) / sides
    const point = [Math.cos(b) * 0.75 + Math.cos(a) * 0.25, 0.25, Math.sin(b) * 0.75 + Math.sin(a) * 0.25] as const
    expect(nearestCrease(g, 0, point)).toBeCloseTo(0.25, 3)
    expect(nearestCrease(g, 1, point)).toBeCloseTo(0.25, 3)
  })

  it('every part of a weathered tank is marked, and each tank is worn as its own id says', async () => {
    await parseStrv122Model(glb('strv122'))
    const one = new Strv122Model(1), two = new Strv122Model(2)
    expect(wearsOf(one.root)).toHaveLength(1)
    expect(wearsOf(one.root)[0]).not.toBe(wearsOf(two.root)[0])
    let marked = 0
    one.root.traverse((node) => {
      if (node instanceof Mesh && node.material.weathering) {
        expect(node.geometry.custom).toBeDefined()
        marked++
      }
    })
    expect(marked).toBeGreaterThan(3)
  })

  it('a tank’s wheels are weathered without creases, so their coarse rings chip in no sawtooth', async () => {
    await parseStrv122Model(glb('strv122'))
    const tank = new Strv122Model(1)
    let wheels = 0
    tank.root.traverse((node) => {
      if (!(node instanceof Mesh) || !node.geometry.custom) return
      let at: typeof node.parent = node
      while (at && !at.name.startsWith('wheel_')) at = at.parent
      if (!at) return
      wheels++
      expect(edgesOf(node.geometry).flat().some((e) => e.crease || e.inward)).toBe(false)
    })
    expect(wheels).toBeGreaterThan(10)
  })

  it('the AMV is weathered and a jeep and the gunship, worn in its own picture, are not, and the weathered parts of the AMV stay indexed for its damage to cut', async () => {
    parseCarModel('amv', glb('amv'))
    parseCarModel('jeep', glb('jeep'))
    await parseHeliModel(glb('heli'))
    expect(wearsOf(new CarModel('amv', 4).root)).toHaveLength(1)
    expect(wearsOf(new HeliModel().root)).toHaveLength(0)
    expect(wearsOf(new CarModel('jeep', 4).root)).toHaveLength(0)
    const amv = new CarModel('amv', 4)
    amv.root.traverse((node) => {
      if (node instanceof Mesh && node.material.weathering) expect(node.geometry.indices?.length).toBe(node.geometry.vertexCount)
    })
  })
})
