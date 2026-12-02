import type { CollisionMesh } from '@/world'
import type { Shell, ShellFlags } from '@/sim/carve'
import { insideFor } from '@/sim/interior'
import { HurtBuilding, type LookSoup as RustSoup } from '@/sim/wasm/sim'
import type { LookRange, Opening } from './windows'
import type { RGB } from './geom'

type P = [number, number, number]

/*
 * A hurt building drawn from its own walls and roof, made in Rust (`crates/worldmesh/src/buildings/
 * fracture.rs`, through the WebAssembly module): the holes the cells leave sliced into it, ragged,
 * sooted and with their depth, and the sections that fell cut out whole. In the look worker
 * (`look.worker.ts`), or on the main thread when there is none.
 */

/** A building's own triangles of the look, numbered from 0, and what it is drawn from: all the look worker needs of a tile. */
export interface LookSlice {
  look: CollisionMesh
  range: Required<Pick<LookRange, 'walls' | 'roof' | 'kind' | 'front'>> & { first: 0; footprint: Int32Array; yards: Int32Array; inside: Int32Array }
}

/** A hurt building's soup: corners, a colour a corner, its patterns and its corner boards' ends, as the whole building's (`BuildingBuffers`). */
export interface LookSoup {
  positions: Float32Array
  colors: Float32Array
  custom: Float32Array
  uvs: Float32Array
}

/** How a building is drawn besides its two colours (`Style` in `buildingmesh.ts`), as the Rust takes it. */
export interface Surfaces {
  wall: number
  roof: number
  seed: number
  foot: number
  plinth: number
  corners: number
  frame: RGB
  door: RGB
}

/** The patterns `wall` and `roof` alone: no seed, no plinth, and the trim's own white and brown. */
export function patterned(wall: number, roof: number): Surfaces {
  return { wall, roof, seed: 0, foot: 0, plinth: 0, corners: 0, frame: [0.86, 0.84, 0.78], door: [0.11, 0.06, 0.035] }
}

const PLAIN = patterned(0, 0)

/** `surfaces` as the twelve numbers the Rust takes. */
function styleNumbers(s: Surfaces): Float64Array {
  return Float64Array.from([s.wall, s.roof, s.seed, s.foot, s.plinth, s.corners, ...s.frame, ...s.door])
}

/**
 * Building `range`'s own triangles of `look`, numbered from 0, with what stands in its rooms worked out
 * (the look worker has no tile to work it out from), its footprint and its yards.
 */
export function lookSlice(look: CollisionMesh, range: LookRange): LookSlice {
  // Worked out here and kept on `range` (`range.inside`), for the worker to be told it.
  insideFor(look, range)
  const count = range.walls + range.roof
  const triangles = new Uint32Array(count * 3)
  const renumbered = new Map<number, number>()
  const vertices: number[] = []
  for (let k = 0; k < count * 3; k++) {
    const v = look.triangles[range.first * 3 + k]!
    let at = renumbered.get(v)
    if (at === undefined) {
      at = renumbered.size
      renumbered.set(v, at)
      vertices.push(look.vertices[v * 3]!, look.vertices[v * 3 + 1]!, look.vertices[v * 3 + 2]!)
    }
    triangles[k] = at
  }
  return {
    look: { vertices: Float32Array.from(vertices), triangles },
    range: { first: 0, walls: range.walls, roof: range.roof, kind: range.kind ?? 0, front: range.front ?? [0, 0], footprint: range.footprint ?? new Int32Array(0), yards: range.yards ?? new Int32Array(0), inside: range.inside ?? new Int32Array(0) },
  }
}

/** The Rust's hurt building for `slice`, cut into the cells `shell`: kept while the building is redrawn, and freed when done with. */
export function hurtBuilding(slice: LookSlice, shell: ShellFlags): HurtBuilding {
  const { look, range } = slice
  return new HurtBuilding(look.vertices, look.triangles, range.walls, range.roof, range.kind, range.front[0], range.front[1], range.footprint, range.yards, range.inside, Int32Array.from(shell.origin), Uint32Array.from(shell.dims), shell.solid, shell.roof)
}

function taken(soup: RustSoup): LookSoup {
  try {
    return { positions: soup.takePositions(), colors: soup.takeColors(), custom: soup.takeCustom(), uvs: soup.takeUvs() }
  } finally {
    soup.free()
  }
}

/** `building` with the cells `removed` gone and those in `dents` worn (cell, damage), in `wall` and `roof` (linear colours). */
export function fractured(building: HurtBuilding, removed: Iterable<number>, dents: ReadonlyMap<number, number>, wall: RGB, roof: RGB, surfaces: Surfaces = PLAIN): LookSoup {
  const worn = new Float64Array(dents.size * 2)
  let at = 0
  for (const [cell, damage] of dents) {
    worn[at++] = cell
    worn[at++] = damage
  }
  return taken(building.fracture(Uint32Array.from(removed), worn, Float64Array.from(wall), Float64Array.from(roof), styleNumbers(surfaces)))
}

/** A hurt building's soup packed in the renderer's vertex layout with flat normals, and the sphere round it, as the Rust packs it. */
export interface PackedLook {
  packed: ArrayBuffer
  bounds: { x: number; y: number; z: number; radius: number }
}

/** `fractured`, written by the Rust straight into the layout `piece` and `pack` would pack it in (`worldmesh::packed`): what the look worker hands over. */
export function fracturedPacked(building: HurtBuilding, removed: Uint32Array, dents: ReadonlyMap<number, number>, wall: RGB, roof: RGB, surfaces: Surfaces = PLAIN): PackedLook {
  const worn = new Float64Array(dents.size * 2)
  let at = 0
  for (const [cell, damage] of dents) {
    worn[at++] = cell
    worn[at++] = damage
  }
  const look = building.fracturePacked(removed, worn, Float64Array.from(wall), Float64Array.from(roof), styleNumbers(surfaces))
  try {
    const packed = look.takeVertices()
    const [x, y, z, radius] = look.bounds()
    return { packed: packed.buffer as ArrayBuffer, bounds: { x: x!, y: y!, z: z!, radius: radius! } }
  } finally {
    look.free()
  }
}

/** The part of `building` in `cells`, cut out to fall whole about `pivot` (metres). */
export function chunked(building: HurtBuilding, cells: Iterable<number>, pivot: readonly [number, number, number], wall: RGB, roof: RGB, surfaces: Surfaces = PLAIN): LookSoup {
  return taken(building.chunk(Uint32Array.from(cells), Float64Array.from(pivot), Float64Array.from(wall), Float64Array.from(roof), styleNumbers(surfaces)))
}

/** Building `range` of `look` as it stands with the cells `removed` gone and those in `dents` worn: once, on the main thread. */
export function lookFracture(look: CollisionMesh, range: LookRange, shell: { flags: ShellFlags }, removed: ReadonlySet<number>, dents: ReadonlyMap<number, number>, wall: RGB, roof: RGB, surfaces: Surfaces = PLAIN): LookSoup {
  const building = hurtBuilding(lookSlice(look, range), shell.flags)
  try {
    return fractured(building, removed, dents, wall, roof, surfaces)
  } finally {
    building.free()
  }
}

/** The part of building `range` in `cells`, cut out to fall whole about `pivot`: once, on the main thread. */
export function lookChunk(look: CollisionMesh, range: LookRange, shell: { flags: ShellFlags }, cells: ReadonlySet<number>, pivot: readonly [number, number, number], wall: RGB, roof: RGB, surfaces: Surfaces = PLAIN): LookSoup {
  const building = hurtBuilding(lookSlice(look, range), shell.flags)
  try {
    return chunked(building, cells, pivot, wall, roof, surfaces)
  } finally {
    building.free()
  }
}

/**
 * Whether the wall in cell `(x, y, z)` of `shell` is left with nothing to hang from: the cell is not the
 * building's own, and every cell of the building round it is gone (`cut`). Mirrors `orphan` in
 * `fracture.rs`, as `openingStands` mirrors `stands`.
 */
function orphan(shell: Shell, x: number, y: number, z: number, cut: (id: number) => boolean): boolean {
  const has = (x: number, y: number, z: number) => x >= 0 && y >= 0 && z >= 0 && x < shell.dims[0] && y < shell.dims[1] && z < shell.dims[2]
  if (has(x, y, z) && shell.isSolid(shell.index(x, y, z))) return false
  let lost = false
  for (let dy = -1; dy <= 1; dy++) for (let dz = -1; dz <= 1; dz++) for (let dx = -1; dx <= 1; dx++) {
    const [ax, ay, az] = [x + dx, y + dy, z + dz]
    if (!has(ax, ay, az)) continue
    const id = shell.index(ax, ay, az)
    if (!shell.isSolid(id)) continue
    if (!cut(id)) return false
    lost = true
  }
  return lost
}

/**
 * Whether opening `o` still stands with the cells in `removed` gone: the wall just outside each of its
 * four sides stands, and no cell of its own is gone; otherwise its frame would hang in the air, and its
 * glass is gone with the wall. The main thread asks it of every pane and gate after a hit, so it is
 * here, beside the building's own cells, rather than in the WebAssembly module; `stands` in
 * `fracture.rs` is the same rule, and `hurtlook.spec.ts` holds the two to each other.
 */
export function openingStands(shell: Shell, removed: ReadonlySet<number>, o: Opening): boolean {
  const cell = shell.cell / 100
  const origin = shell.origin.map((v) => v / 100)
  const of = (v: number, axis: number) => Math.floor((v - origin[axis]!) / cell)
  const cut = (id: number) => removed.has(id)
  const [a, b, c, d] = o.corners
  const n = o.normal
  const length = Math.hypot(b[0] - a[0], 0, b[2] - a[2]) || 1
  const along: P = [(b[0] - a[0]) / length, 0, (b[2] - a[2]) / length]
  const mid = (p: P, q: P): P => [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2, (p[2] + q[2]) / 2]
  const add = (p: P, q: P, k: number): P => [p[0] + q[0] * k, p[1] + q[1] * k, p[2] + q[2] * k]
  const beside: P[] = [add(mid(a, b), [0, -1, 0], 0.05), add(mid(b, c), along, 0.05), add(mid(c, d), [0, 1, 0], 0.05), add(mid(d, a), along, -0.05)]
  // And the opening itself: a cell blasted out of it takes it along, frame and all.
  const centre = mid(mid(a, b), mid(c, d))
  const within: P[] = [centre, ...[a, b, c, d].map((p) => mid(mid(p, centre), p))]
  for (const p of [...beside, ...within]) {
    // A hair inside the wall, as the wall's own pieces are judged.
    const q = add(p, n, -0.01)
    const [x, y, z] = [of(q[0], 0), of(q[1], 1), of(q[2], 2)]
    const inGrid = x >= 0 && y >= 0 && z >= 0 && x < shell.dims[0] && y < shell.dims[1] && z < shell.dims[2]
    if (inGrid && cut(shell.index(x, y, z))) return false
    if (orphan(shell, x, y, z, cut)) return false
  }
  return true
}
