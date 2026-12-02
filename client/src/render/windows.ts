import type { CollisionMesh } from '@/world'
import { look_openings } from '@/sim/wasm/sim'

/*
 * Windows and doors on a building's walls, worked out from its look (`Tile.look`) by the same Rust as
 * the server places them with (`shared::windows`), through the WebAssembly module: what breaks a pane
 * and hangs a gate asks for them here. They are drawn with the building in Rust
 * (`crates/worldmesh/src/buildings`).
 */

/** A building's triangles in the look: `walls` from `first`, then `roof`. */
export interface LookRange {
  first: number
  walls: number
  roof: number
  /** What it is (`BUILDING_*`); a house when left out. */
  kind?: number
  /** Which way the road it stands by lies (`Building.front`); none when left out. */
  front?: readonly [number, number]
  /** Its footprint (`x, z` pairs, centimetres) and, once worked out, what stands inside it (`insideFor`). */
  footprint?: Int32Array
  /** The yards inside it (`yardsOf`): their walls have windows, never a door. None when left out. */
  yards?: Int32Array
  inside?: Int32Array
}

type P = [number, number, number]

/** One window or door: its four corners on the wall (counter-clockwise seen from outside), and the wall's outward normal. */
export interface Opening {
  corners: [P, P, P, P]
  normal: P
  door: boolean
  /** `HEAD_*`: how its top is drawn. */
  head: number
}

/** How an opening is drawn at its top: square; with a round arch over its width; or as a circle. Mirror `HEAD_*` in `windows.rs`. */
export const HEAD_SQUARE = 0
export const HEAD_ARCH = 1
export const HEAD_ROUND = 2
/** How far a window's pane stands out from the wall, metres (`PANE_OUT` in `openings.rs`). */
export const PANE_OUT = 0.04
/**
 * A door at least this wide, metres, is a gate: mirrors `GATE_WIDTH` in `windows.rs`. On a building
 * with a floor it is opened and shut, and its leaf is drawn apart, where it stands (`gates.ts`).
 */
const GATE_WIDTH = 2.2

/** The windows and door of building `range` of `look` (`look_openings`). */
export function openingsOf(look: CollisionMesh, range: LookRange): Opening[] {
  const flat = look_openings(look.vertices, look.triangles, range.first, range.walls, range.roof, range.kind ?? 0, range.front?.[0] ?? 0, range.front?.[1] ?? 0, range.yards ?? new Int32Array(0))
  const out: Opening[] = []
  for (let i = 0; i < flat.length; i += 17) {
    const corner = (k: number): P => [flat[i + k * 3]!, flat[i + k * 3 + 1]!, flat[i + k * 3 + 2]!]
    out.push({ corners: [corner(0), corner(1), corner(2), corner(3)], normal: [flat[i + 12]!, flat[i + 13]!, flat[i + 14]!], door: flat[i + 15] === 1, head: flat[i + 16]! })
  }
  return out
}

const memo = new WeakMap<CollisionMesh, Map<number, readonly Opening[]>>()

/** `openingsOf`, remembered for the look and the building: windows are looked up by their index in it. */
export function openingsFor(look: CollisionMesh, range: LookRange): readonly Opening[] {
  let byBuilding = memo.get(look)
  if (!byBuilding) {
    byBuilding = new Map()
    memo.set(look, byBuilding)
  }
  let openings = byBuilding.get(range.first)
  if (!openings) {
    openings = openingsOf(look, range)
    byBuilding.set(range.first, openings)
  }
  return openings
}

/** Whether opening `o` is a gate. */
export function isGate(o: Opening): boolean {
  return o.door && Math.hypot(o.corners[1][0] - o.corners[0][0], o.corners[1][2] - o.corners[0][2]) >= GATE_WIDTH
}

/** `corners` ordered so a fan of triangles from the first, `(c - b) × (a - b)`, faces along `normal`. */
export function facing(corners: [P, P, P, P], normal: readonly number[]): [P, P, P, P] {
  const [a, b, c] = corners
  const e = [c[0] - b[0], c[1] - b[1], c[2] - b[2]]
  const f = [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
  const n = [e[1]! * f[2]! - e[2]! * f[1]!, e[2]! * f[0]! - e[0]! * f[2]!, e[0]! * f[1]! - e[1]! * f[0]!]
  return n[0]! * normal[0]! + n[1]! * normal[1]! + n[2]! * normal[2]! >= 0 ? corners : [corners[3], corners[2], corners[1], corners[0]]
}
