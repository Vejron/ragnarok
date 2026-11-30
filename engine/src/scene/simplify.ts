/**
 * Coarser copies of a mesh for drawing it far off (`InstancedMesh.levels`): its triangles made fewer by
 * collapsing one end of an edge onto the other, the edge that changes the surface least first (each
 * vertex's error measured against the planes of the triangles about it, Garland and Heckbert's
 * quadrics). A vertex is only ever removed, never moved, so the copy is a new list of indices into the
 * mesh's own vertices and everything they carry (a skinned mesh's joints and weights, colours) stays
 * as it is.
 *
 * Vertices at the same place are taken as one (a mesh split at its hard edges for its normals), and a
 * vertex on an open edge is never removed, so a surface does not come open. A model in several parts,
 * one for each material, is made coarser as one surface (`simplifyParts`), so the parts stay joined. A collapse that would turn a triangle
 * over, or leave it a sliver, is not made.
 */

import { Geometry } from './geometry'

/** The cosine below which a triangle has turned too far for a collapse to be made. */
const MOST_TURN = 0.3

export interface SimplifyOptions {
  /** The share of the triangles to keep, at most: it stops there. */
  ratio: number
  /** The furthest the surface may move, in the mesh's units: it stops before a collapse would go past it. */
  error: number
}

/**
 * The triangles of `indices` (or of the vertices in order, without indices) over `positions` (three
 * numbers a vertex) made fewer, as indices into the same vertices.
 */
export function simplifyIndices(positions: Float32Array, indices: ArrayLike<number> | undefined, options: SimplifyOptions): Uint32Array {
  return simplify(positions, indices, [options])[0]!.indices
}

/**
 * Coarser copies of a model's parts (one mesh for each of its materials) made fewer together, as one
 * surface: where two parts meet is no edge of either, so it can be made coarser too and still not
 * open. Each part's copy keeps its own triangles, over vertices of its own copied from the parts' (with
 * their normals, colours, joints and weights). A part left with no triangles comes back null.
 *
 * One copy of every part for each of `levels`, coarser and coarser (each keeping no more of the
 * triangles, and moving the surface no less, than the one before), made in one pass: each is where
 * the collapses had got to when it was reached.
 */
export function simplifyParts(parts: readonly Geometry[], levels: readonly SimplifyOptions[]): (Geometry | null)[][] {
  const offsets: number[] = []
  let total = 0
  for (const part of parts) {
    offsets.push(total)
    total += part.positions.length / 3
  }
  const positions = new Float32Array(total * 3)
  const indices: number[] = []
  const owner: number[] = []
  parts.forEach((part, p) => {
    positions.set(part.positions, offsets[p]! * 3)
    const own = part.indices ?? Array.from({ length: part.positions.length / 3 }, (_, i) => i)
    for (let i = 0; i < own.length; i++) indices.push(own[i]! + offsets[p]!)
    for (let t = 0; t < own.length / 3; t++) owner.push(p)
  })
  // Which part a vertex of the whole is in, and its index there.
  const partOf = (v: number) => {
    let p = parts.length - 1
    while (offsets[p]! > v) p--
    return p
  }
  return simplify(positions, indices, levels).map(({ indices: kept, from }) => parts.map((part, p) => {
    const picked: number[] = []
    for (let t = 0; t < from.length; t++) if (owner[from[t]!] === p) picked.push(kept[t * 3]!, kept[t * 3 + 1]!, kept[t * 3 + 2]!)
    if (!picked.length) return null
    const index = new Map<number, number>()
    const order: number[] = []
    const local = new Uint32Array(picked.map((v) => {
      let i = index.get(v)
      if (i === undefined) index.set(v, (i = order.push(v) - 1))
      return i
    }))
    // Each vertex's numbers, copied from whichever part it came from.
    const copy = <T extends Float32Array | Uint8Array | Uint16Array>(of: (g: Geometry) => T | undefined, size: number, make: (n: number) => T): T | undefined => {
      if (!of(part)) return undefined
      const out = make(order.length * size)
      order.forEach((v, i) => {
        const q = partOf(v)
        const from = of(parts[q]!)
        const at = (v - offsets[q]!) * size
        if (from) for (let k = 0; k < size; k++) out[i * size + k] = from[at + k]!
      })
      return out
    }
    const colourSize = part.colors ? part.colors.length / (part.positions.length / 3) : 3
    return new Geometry({
      positions: copy((g) => g.positions, 3, (n) => new Float32Array(n)),
      normals: copy((g) => g.normals, 3, (n) => new Float32Array(n)),
      uvs: copy((g) => g.uvs, 2, (n) => new Float32Array(n)),
      colors: copy((g) => g.colors, colourSize, (n) => new Float32Array(n)),
      joints: copy((g) => g.joints, 4, (n) => (part.joints instanceof Uint8Array ? new Uint8Array(n) : new Uint16Array(n))),
      weights: copy((g) => g.weights, 4, (n) => new Float32Array(n)),
      indices: local,
    })
  }))
}

/** The work of both: for each level, the triangles kept, and which of the source's triangles each was. */
function simplify(positions: Float32Array, indices: ArrayLike<number> | undefined, levels: readonly SimplifyOptions[]): { indices: Uint32Array; from: number[] }[] {
  const count = positions.length / 3
  const source = indices ?? Array.from({ length: count }, (_, i) => i)
  // One vertex for each place: the first of those there.
  const places = new Map<string, number>()
  const same = new Int32Array(count)
  for (let v = 0; v < count; v++) {
    const key = `${positions[v * 3]!.toFixed(5)},${positions[v * 3 + 1]!.toFixed(5)},${positions[v * 3 + 2]!.toFixed(5)}`
    let first = places.get(key)
    if (first === undefined) places.set(key, (first = v))
    same[v] = first
  }
  const tris: number[] = []
  const origin: number[] = []
  for (let i = 0; i + 2 < source.length; i += 3) {
    const a = same[source[i]!]!, b = same[source[i + 1]!]!, c = same[source[i + 2]!]!
    if (a !== b && b !== c && a !== c) {
      tris.push(a, b, c)
      origin.push(i / 3)
    }
  }
  const triCount = tris.length / 3

  // The triangles about each vertex, and which of them are gone.
  const around: number[][] = Array.from({ length: count }, () => [])
  for (let t = 0; t < triCount; t++) for (let k = 0; k < 3; k++) around[tris[t * 3 + k]!]!.push(t)
  const gone = new Uint8Array(triCount)
  let alive = triCount

  // A vertex on an open edge: one only a single triangle has.
  const edges = new Map<string, number>()
  const edgeKey = (a: number, b: number) => (a < b ? `${a},${b}` : `${b},${a}`)
  for (let t = 0; t < triCount; t++) {
    for (let k = 0; k < 3; k++) {
      const key = edgeKey(tris[t * 3 + k]!, tris[t * 3 + ((k + 1) % 3)]!)
      edges.set(key, (edges.get(key) ?? 0) + 1)
    }
  }
  const fixed = new Uint8Array(count)
  for (const [key, uses] of edges) {
    if (uses !== 1) continue
    const [a, b] = key.split(',').map(Number) as [number, number]
    fixed[a] = fixed[b] = 1
  }

  // Each vertex's quadric: the sum over its triangles of the squared distance to each one's plane,
  // weighted by the triangle's area, as the ten numbers of a symmetric 4×4 matrix.
  const quadrics = new Float64Array(count * 10)
  for (let t = 0; t < triCount; t++) {
    const [a, b, c] = [tris[t * 3]!, tris[t * 3 + 1]!, tris[t * 3 + 2]!]
    const plane = planeOf(positions, a, b, c)
    if (!plane) continue
    const [nx, ny, nz, d, area] = plane
    const q = [nx * nx, nx * ny, nx * nz, nx * d, ny * ny, ny * nz, ny * d, nz * nz, nz * d, d * d]
    for (const v of [a, b, c]) for (let k = 0; k < 10; k++) quadrics[v * 10 + k] = quadrics[v * 10 + k]! + q[k]! * area
  }
  // The area each vertex's quadric is weighted by in all, so its error is a distance squared.
  const areas = new Float64Array(count)
  for (let t = 0; t < triCount; t++) {
    const plane = planeOf(positions, tris[t * 3]!, tris[t * 3 + 1]!, tris[t * 3 + 2]!)
    if (plane) for (let k = 0; k < 3; k++) areas[tris[t * 3 + k]!] = areas[tris[t * 3 + k]!]! + plane[4]
  }

  /** The error of removing `u` onto `v`: how far `v` is from the planes about both, squared, on average. */
  const cost = (u: number, v: number) => {
    const x = positions[v * 3]!, y = positions[v * 3 + 1]!, z = positions[v * 3 + 2]!
    let sum = 0
    for (const w of [u, v]) {
      const q = quadrics.subarray(w * 10, w * 10 + 10)
      sum +=
        q[0]! * x * x + 2 * q[1]! * x * y + 2 * q[2]! * x * z + 2 * q[3]! * x +
        q[4]! * y * y + 2 * q[5]! * y * z + 2 * q[6]! * y +
        q[7]! * z * z + 2 * q[8]! * z + q[9]!
    }
    const weight = areas[u]! + areas[v]!
    return weight > 0 ? Math.max(0, sum) / weight : 0
  }

  // Each vertex's cheapest way out, onto one of its neighbours, cheapest first; a way out is stale once
  // either end has changed since it was costed (`stamp`), and one that cannot be taken is dropped for
  // the next cheapest when its vertex changes again.
  const stamp = new Int32Array(count)
  const heap = new Heap()
  const offer = (u: number) => {
    if (fixed[u]) return
    let best = Infinity
    let onto = -1
    for (const t of around[u]!) {
      if (gone[t]) continue
      for (let k = 0; k < 3; k++) {
        const v = tris[t * 3 + k]!
        if (v === u) continue
        const c = cost(u, v)
        if (c < best && collapsible(u, v)) {
          best = c
          onto = v
        }
      }
    }
    if (onto >= 0) heap.push(best, u, onto, stamp[u]!, stamp[onto]!)
  }
  for (let v = 0; v < count; v++) if (same[v] === v) offer(v)

  const results: { indices: Uint32Array; from: number[] }[] = []
  for (const { ratio, error } of levels) {
    const target = Math.max(1, Math.floor(triCount * ratio))
    const limit = error * error
    while (alive > target && heap.size > 0 && heap.least <= limit) collapseNext()
    results.push(kept())
  }
  return results

  /** Takes the cheapest way out on the heap, if it is still as it was costed. */
  function collapseNext() {
    const [, u, v, su, sv] = heap.pop()
    if (stamp[u] !== su || stamp[v] !== sv || fixed[u]) return
    for (const t of around[u]!) {
      if (gone[t]) continue
      const o = t * 3
      if (tris[o] === v || tris[o + 1] === v || tris[o + 2] === v) {
        gone[t] = 1
        alive--
        continue
      }
      for (let k = 0; k < 3; k++) if (tris[o + k] === u) tris[o + k] = v
      around[v]!.push(t)
    }
    around[u] = []
    for (let k = 0; k < 10; k++) quadrics[v * 10 + k] = quadrics[v * 10 + k]! + quadrics[u * 10 + k]!
    areas[v] = areas[v]! + areas[u]!
    stamp[u]!++
    stamp[v]!++
    around[v] = around[v]!.filter((t) => !gone[t])
    // Its neighbours' ways out changed with it.
    const near = new Set<number>()
    for (const t of around[v]!) for (let k = 0; k < 3; k++) near.add(tris[t * 3 + k]!)
    for (const w of near) {
      stamp[w]!++
    }
    for (const w of near) offer(w)
  }

  /** The triangles left now, and which of the source's each was. */
  function kept() {
    const out: number[] = []
    const from: number[] = []
    for (let t = 0; t < triCount; t++) {
      if (gone[t]) continue
      out.push(tris[t * 3]!, tris[t * 3 + 1]!, tris[t * 3 + 2]!)
      from.push(origin[t]!)
    }
    return { indices: new Uint32Array(out), from }
  }

  /** Whether moving `u` onto `v` leaves every other triangle about `u` facing as it did, and not a sliver. */
  function collapsible(u: number, v: number) {
    for (const t of around[u]!) {
      if (gone[t]) continue
      const o = t * 3
      const a = tris[o]!, b = tris[o + 1]!, c = tris[o + 2]!
      if (a === v || b === v || c === v) continue
      if (!normalInto(positions, a, b, c, BEFORE)) return false
      if (!normalInto(positions, a === u ? v : a, b === u ? v : b, c === u ? v : c, AFTER)) return false
      if (BEFORE[0]! * AFTER[0]! + BEFORE[1]! * AFTER[1]! + BEFORE[2]! * AFTER[2]! < MOST_TURN) return false
    }
    return true
  }
}

/** Scratch normals for `collapsible`. */
const BEFORE = new Float64Array(3)
const AFTER = new Float64Array(3)

/** The unit normal of triangle `a`, `b`, `c` into `out`; false for one with no area. */
function normalInto(p: Float32Array, a: number, b: number, c: number, out: Float64Array): boolean {
  const ax = p[a * 3]!, ay = p[a * 3 + 1]!, az = p[a * 3 + 2]!
  const ux = p[b * 3]! - ax, uy = p[b * 3 + 1]! - ay, uz = p[b * 3 + 2]! - az
  const vx = p[c * 3]! - ax, vy = p[c * 3 + 1]! - ay, vz = p[c * 3 + 2]! - az
  const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx
  const len = Math.hypot(nx, ny, nz)
  if (len < 1e-12) return false
  out[0] = nx / len
  out[1] = ny / len
  out[2] = nz / len
  return true
}

/** The unit normal, the plane's offset and the area of triangle `a`, `b`, `c`; null for one with no area. */
function planeOf(p: Float32Array, a: number, b: number, c: number): [number, number, number, number, number] | null {
  const ax = p[a * 3]!, ay = p[a * 3 + 1]!, az = p[a * 3 + 2]!
  const ux = p[b * 3]! - ax, uy = p[b * 3 + 1]! - ay, uz = p[b * 3 + 2]! - az
  const vx = p[c * 3]! - ax, vy = p[c * 3 + 1]! - ay, vz = p[c * 3 + 2]! - az
  let nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx
  const len = Math.hypot(nx, ny, nz)
  if (len < 1e-12) return null
  nx /= len
  ny /= len
  nz /= len
  return [nx, ny, nz, -(nx * ax + ny * ay + nz * az), len / 2]
}

/** A binary heap of collapses, cheapest on top: cost, the vertex removed, the one it goes onto, and the two stamps. */
class Heap {
  private costs: number[] = []
  private items: [number, number, number, number][] = []

  get size() {
    return this.costs.length
  }

  /** The cost on top. */
  get least() {
    return this.costs[0] ?? Infinity
  }

  push(cost: number, u: number, v: number, su: number, sv: number) {
    this.costs.push(cost)
    this.items.push([u, v, su, sv])
    let i = this.costs.length - 1
    while (i > 0) {
      const parent = (i - 1) >> 1
      if (this.costs[parent]! <= this.costs[i]!) break
      this.swap(i, parent)
      i = parent
    }
  }

  pop(): [number, number, number, number, number] {
    const top: [number, number, number, number, number] = [this.costs[0]!, ...this.items[0]!]
    const last = this.costs.length - 1
    this.swap(0, last)
    this.costs.pop()
    this.items.pop()
    let i = 0
    for (;;) {
      const l = i * 2 + 1, r = l + 1
      let least = i
      if (l < this.costs.length && this.costs[l]! < this.costs[least]!) least = l
      if (r < this.costs.length && this.costs[r]! < this.costs[least]!) least = r
      if (least === i) break
      this.swap(i, least)
      i = least
    }
    return top
  }

  private swap(a: number, b: number) {
    ;[this.costs[a], this.costs[b]] = [this.costs[b]!, this.costs[a]!]
    ;[this.items[a], this.items[b]] = [this.items[b]!, this.items[a]!]
  }
}
