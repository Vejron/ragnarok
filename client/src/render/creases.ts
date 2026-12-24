import { Geometry, Mesh, Vector3, type Material, type Node } from '@ragnarok/engine'
import { weatherOf } from './looks'

/**
 * Where a model's creases are, for the engine's weathering (`Material.weathering`, weathered.wgsl) to
 * chip paint along its outward edges and gather dirt in its inward ones.
 */

/** A track part's name: not weathered, as its links are drawn moving (`tracks.ts`). */
const TRACK = /^(rear_)?track_[LR]$/
/** How far an edge on a flat face is put, metres: further than any wear band reaches. */
const FLAT = 100
/** The bend between two faces below which the edge between them is no crease, and at which it is a full one, radians. */
const GENTLE = (20 * Math.PI) / 180
const SHARP = (70 * Math.PI) / 180
/** How finely corners are matched to find the faces that share an edge, metres. */
const WELD = 1e-4
/** The face under an edge looks down more than this (as its normal's y): the edge is where the part sits on something, or an underside, and gathers dirt. */
const UNDERSIDE = -0.6

/**
 * `geometry`'s triangles, each corner its own vertex, with the custom attribute weathered.wgsl reads:
 * in x, y and z each corner's distance from the triangle's three edges (the edge opposite corner 0, 1
 * and 2), metres, divided by how sharp the crease there is, and `FLAT` metres further for an edge on a
 * flat face, unless the face across that edge has a crease of its own, when it is the distance from
 * that crease's line instead; in w, 16 × a bit for each of those that is an inward crease, plus the corner's height
 * `heightOf(vertex)` (0 to 16 m). The triangles come back indexed, each corner its own vertex. An edge that no other face shares (a plate's) is an outward crease, and
 * so is a face folded back on itself; an edge on a face that looks down gathers dirt as an inward one.
 * An edge the model shades smoothly across (both faces have the same normals at its two ends) is part
 * of a curved surface, and no crease however coarsely it is cut. Without `creased` no edge is one:
 * the part is only dusted and streaked.
 */
export function creaseData(geometry: Geometry, heightOf: (vertex: number) => number, creased = true): Geometry {
  const flat = geometry.toNonIndexed()
  const p = flat.positions
  const triangles = Math.floor(p.length / 9)
  const normals = new Float32Array(triangles * 3)
  const corner = (t: number, c: number, axis: number) => p[t * 9 + c * 3 + axis]!
  for (let t = 0; t < triangles; t++) {
    const ax = corner(t, 1, 0) - corner(t, 0, 0), ay = corner(t, 1, 1) - corner(t, 0, 1), az = corner(t, 1, 2) - corner(t, 0, 2)
    const bx = corner(t, 2, 0) - corner(t, 0, 0), by = corner(t, 2, 1) - corner(t, 0, 1), bz = corner(t, 2, 2) - corner(t, 0, 2)
    const nx = ay * bz - az * by, ny = az * bx - ax * bz, nz = ax * by - ay * bx
    const length = Math.hypot(nx, ny, nz) || 1
    normals[t * 3] = nx / length
    normals[t * 3 + 1] = ny / length
    normals[t * 3 + 2] = nz / length
  }

  // Every edge, by its two corners matched in either order, to the triangles and their edge number on it.
  const key = (t: number, c: number) => `${Math.round(corner(t, c, 0) / WELD)},${Math.round(corner(t, c, 1) / WELD)},${Math.round(corner(t, c, 2) / WELD)}`
  const edges = new Map<string, number[]>()
  const edgeKey = (t: number, j: number) => {
    const a = key(t, (j + 1) % 3), b = key(t, (j + 2) % 3)
    return a < b ? `${a}|${b}` : `${b}|${a}`
  }
  for (let t = 0; t < triangles; t++) {
    for (let j = 0; j < 3; j++) {
      const k = edgeKey(t, j)
      const list = edges.get(k)
      if (list) list.push(t * 3 + j)
      else edges.set(k, [t * 3 + j])
    }
  }

  // Whether the corners `a` and `b` of triangle `t` have the same normals in triangle `u`, which shares that edge.
  const shading = flat.normals
  const smoothAcross = (t: number, a: number, b: number, u: number) => {
    if (!shading) return false
    return [a, b].every((c) => {
      const there = [0, 1, 2].find((d) => key(u, d) === key(t, c))
      if (there === undefined) return false
      const i = (t * 3 + c) * 3, k = (u * 3 + there) * 3
      return shading[i]! * shading[k]! + shading[i + 1]! * shading[k + 1]! + shading[i + 2]! * shading[k + 2]! > 0.999
    })
  }

  // Each edge's crease: how sharp (0 for none), whether inward, and the neighbour across it (an entry
  // as `edges` holds them, or -1).
  const sharpOf = new Float32Array(triangles * 3)
  const inwardOf = new Uint8Array(triangles * 3)
  const across = new Int32Array(triangles * 3).fill(-1)
  for (let t = 0; t < triangles; t++) {
    const nx = normals[t * 3]!, ny = normals[t * 3 + 1]!, nz = normals[t * 3 + 2]!
    for (let j = 0; j < 3; j++) {
      const a = (j + 1) % 3, b = (j + 2) % 3
      // The other faces on this edge: of several, the one that bends least from this.
      let other = -1
      let best = -Infinity
      for (const entry of edges.get(edgeKey(t, j))!) {
        const u = Math.floor(entry / 3)
        if (u === t) continue
        const along = nx * normals[u * 3]! + ny * normals[u * 3 + 1]! + nz * normals[u * 3 + 2]!
        if (along > best) {
          best = along
          other = entry
        }
      }
      let sharpness = 1
      let inward = false
      if (!creased || (other >= 0 && smoothAcross(t, a, b, Math.floor(other / 3)))) {
        sharpness = 0
      } else if (other >= 0) {
        const u = Math.floor(other / 3)
        const bend = Math.acos(Math.min(Math.max(best, -1), 1))
        sharpness = smoothstep(GENTLE, SHARP, bend)
        // The other face's far corner behind this face's plane: the edge stands out.
        const far = other % 3
        const behind = nx * (corner(u, far, 0) - corner(t, a, 0)) + ny * (corner(u, far, 1) - corner(t, a, 1)) + nz * (corner(u, far, 2) - corner(t, a, 2))
        inward = behind > 1e-5 && bend < 0.95 * Math.PI
        if (ny < UNDERSIDE || normals[u * 3 + 1]! < UNDERSIDE) inward = true
      } else if (ny < UNDERSIDE) {
        inward = true
      }
      sharpOf[t * 3 + j] = sharpness < 0.05 ? 0 : sharpness
      inwardOf[t * 3 + j] = inward ? 1 : 0
      across[t * 3 + j] = other
    }
  }

  // Corner `c` of triangle `t`'s distance from the line through edge `k` of triangle `u`, measured in
  // `u`'s plane toward its inside, metres, and none behind it.
  const fromEdge = (t: number, c: number, u: number, k: number) => {
    const a = (k + 1) % 3, b = (k + 2) % 3
    const ex = corner(u, b, 0) - corner(u, a, 0), ey = corner(u, b, 1) - corner(u, a, 1), ez = corner(u, b, 2) - corner(u, a, 2)
    const el = Math.hypot(ex, ey, ez) || 1
    const ox = corner(u, k, 0) - corner(u, a, 0), oy = corner(u, k, 1) - corner(u, a, 1), oz = corner(u, k, 2) - corner(u, a, 2)
    const along = (ox * ex + oy * ey + oz * ez) / (el * el)
    const mx = ox - ex * along, my = oy - ey * along, mz = oz - ez * along
    const ml = Math.hypot(mx, my, mz) || 1
    const px = corner(t, c, 0) - corner(u, a, 0), py = corner(t, c, 1) - corner(u, a, 1), pz = corner(t, c, 2) - corner(u, a, 2)
    return Math.max(0, (px * mx + py * my + pz * mz) / ml)
  }

  // The custom attribute: each edge that is a crease measures the distance from itself. An edge that is
  // none (a smooth seam, or the diagonal across a flat quad) measures instead the distance from the
  // nearest crease of the face across it, so that a band along a quad's edge carries on across the
  // other triangle of the quad rather than stopping at the diagonal in a sawtooth.
  const custom = new Float32Array(triangles * 12)
  for (let t = 0; t < triangles; t++) {
    let mask = 0
    for (let j = 0; j < 3; j++) {
      const sharpness = sharpOf[t * 3 + j]!
      if (sharpness > 0) {
        for (let c = 0; c < 3; c++) custom[t * 12 + c * 4 + j] = fromEdge(t, c, t, j) / sharpness
        if (inwardOf[t * 3 + j]) mask |= 1 << j
        continue
      }
      // The neighbour's crease nearest this triangle, if it has one.
      const other = across[t * 3 + j]!
      let bestSum = Infinity
      if (other >= 0) {
        const u = Math.floor(other / 3)
        for (let k = 0; k < 3; k++) {
          const s = sharpOf[u * 3 + k]!
          if (k === other % 3 || s === 0) continue
          const d = [0, 1, 2].map((c) => fromEdge(t, c, u, k) / s)
          const sum = d[0]! + d[1]! + d[2]!
          if (sum >= bestSum) continue
          bestSum = sum
          for (let c = 0; c < 3; c++) custom[t * 12 + c * 4 + j] = d[c]!
          mask = inwardOf[u * 3 + k] ? mask | (1 << j) : mask & ~(1 << j)
        }
      }
      if (bestSum === Infinity) for (let c = 0; c < 3; c++) custom[t * 12 + c * 4 + j] = fromEdge(t, c, t, j) + FLAT
    }
    for (let c = 0; c < 3; c++) {
      const h = Math.min(Math.max(heightOf(t * 3 + c), 0), 15.99)
      custom[t * 12 + c * 4 + 3] = mask * 16 + h
    }
  }
  flat.custom = custom
  if (!flat.normals) flat.computeNormals()
  // Indexed, each corner its own vertex still, for what cuts a model up by its triangles (`CarWear`).
  flat.indices = Uint32Array.from({ length: triangles * 3 }, (_, i) => i)
  return flat
}

/**
 * Gives every lit mesh under `root` the crease data `creaseData` writes, with each corner's height
 * over the lowest point of the whole model as it stands at rest. A wheel's (a node named `wheel_*`
 * or under one) is the height of its hub at every corner, so its streaks do not turn with it, and it
 * has no creases: its rings are cut coarsely round, and a crease along a ring falls on only every other
 * triangle of the band beside it, which chips and dirties the wheel in a sawtooth.
 * Meshes that share a geometry share the result, as they did the geometry. A track (`track_L`,
 * `track_R`) is left as it is: it is drawn as moving links instead (`tracks.ts`).
 */
export function markCreases(root: Node) {
  root.updateMatrixWorld(true)
  const meshes: Mesh[] = []
  root.traverse((node) => {
    if (node instanceof Mesh && node.material.lit && node.geometry.positions.length >= 9 && !TRACK.test(node.name)) meshes.push(node)
  })
  const point = new Vector3()
  let lowest = Infinity
  for (const mesh of meshes) {
    const p = mesh.geometry.positions
    for (let i = 0; i < p.length; i += 3) lowest = Math.min(lowest, mesh.localToWorld(point.set(p[i]!, p[i + 1]!, p[i + 2]!)).y)
  }
  const done = new Map<Geometry, Geometry>()
  for (const mesh of meshes) {
    let geometry = done.get(mesh.geometry)
    if (!geometry) {
      const hub = wheelOf(mesh)
      const hubHeight = hub ? hub.localToWorld(point.set(0, 0, 0)).y - lowest : 0
      const source = mesh.geometry
      const flat = source.indices ? source.toNonIndexed() : source
      const p = flat.positions
      geometry = creaseData(flat, (vertex) => (hub ? hubHeight : mesh.localToWorld(point.set(p[vertex * 3]!, p[vertex * 3 + 1]!, p[vertex * 3 + 2]!)).y - lowest), !hub)
      done.set(source, geometry)
    }
    mesh.geometry = geometry
  }
}

/**
 * Weathers vehicle `id` of kind `kind` as its look says (`weatherOf`), if it is weathered at all: each
 * of the materials in `own` (its own paint) in place, and every other lit, opaque material under `root`
 * on a part whose creases are marked (`markCreases`) swapped for a copy of its own. Glass stays clean.
 * Returns the copies, which the vehicle owns and frees.
 */
export function weatherVehicle(root: Node, kind: number, id: number, own: readonly Material[]): Material[] {
  const weathering = weatherOf(kind, id)
  if (!weathering) return []
  for (const material of own) {
    material.weathering = { ...weathering }
    material.needsUpdate()
  }
  const copies = new Map<Material, Material>()
  root.traverse((node) => {
    if (!(node instanceof Mesh) || !node.geometry.custom || own.includes(node.material)) return
    const source = node.material
    if (!source.lit || source.transparent || source.name === 'glass') return
    let copy = copies.get(source)
    if (!copy) {
      copy = source.clone()
      copy.weathering = { ...weathering }
      copies.set(source, copy)
    }
    node.material = copy
  })
  return [...copies.values()]
}

/** The wheel `node` is or is part of, if any. */
function wheelOf(node: Node): Node | null {
  for (let at: Node | null = node; at; at = at.parent) if (/^(rear_)?wheel_/.test(at.name)) return at
  return null
}

function smoothstep(from: number, to: number, x: number) {
  const t = Math.min(Math.max((x - from) / (to - from), 0), 1)
  return t * t * (3 - 2 * t)
}
