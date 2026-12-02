import type { Road } from '@/world'
import { toneOf } from './shade'
import type { Sphere } from '@ragnarok/engine'

/*
 * What a tile drapes on its ground is ribboned in Rust (`crates/worldmesh/src/ribbons`, through the
 * WebAssembly module: `ribbonsOf` in `groundmesh.ts`, QUEST.md): roads and car parks, rails and ski
 * tracks. What is left here is what the ribbons are as plain arrays, and a plain `Layer` for the track
 * laid on bridges' decks (`deckRibbons`), which follows the holes blasts make in them on the main thread.
 */

/**
 * What `custom.w` of an asphalt vertex carries its road's paint in (`asphalt.wgsl`): the half width
 * plus this times `profile`, so one number is the same at every vertex of a road and passes whole.
 * Mirrors `PROFILE_SCALE` in `crates/worldmesh/src/ribbons/mod.rs`.
 */
export const PROFILE_SCALE = 32

/**
 * How a layer is drawn: whole, as a worn path whose edges break up into the ground (how raggedly, 0
 * to 1, `Material.worn`, and whether its width wanders as a trodden path's does), or as asphalt
 * (`Material.asphalt`).
 */
export type Look = { kind: 'plain' } | { kind: 'worn'; ragged: number; wanders: boolean } | { kind: 'asphalt' }

/** A road's paint packed in one small whole number for its asphalt (`asphalt.wgsl`): `marks` in seven bits, then `lanes` and `forward`, three bits each. Mirrors `paint_profile`. */
export function paintProfile(road: Road): number {
  return (road.marks & 127) | (Math.min(road.lanes, 7) << 7) | (Math.min(road.forward, 7) << 10)
}

/**
 * One layer's triangles: corners in metres, a normal and a grey tone a vertex, and indices. A worn or
 * asphalt layer also has `custom` and `uvs`, where each vertex is on its tile's cover map, so its edges
 * can fade into the ground's own colour (`Material.ground`).
 */
export interface RibbonBuffers {
  positions: Float32Array
  normals: Float32Array
  colors: Float32Array
  custom?: Float32Array
  uvs?: Float32Array
  indices: Uint32Array
  /** Its vertices in the renderer's layout and its bounds, once the tile worker has packed it (`pack`). */
  packed?: ArrayBuffer
  bounds?: Sphere
}

/**
 * One layer of ribbons and what it is drawn with: its `color`, its `look`, and `offset`, the depth
 * bias that keeps overlapping layers in a fixed order (`layerMaterial`).
 */
export interface Ribbon {
  buffers: RibbonBuffers
  color: number
  look: Look['kind']
  offset: number
}

/** What a layer lies on: a height, a normal and a ring mean anywhere. */
export interface Surface {
  height(x: number, z: number): number
  normal(x: number, z: number): [number, number, number]
  mean(x: number, z: number): number
}

/** Numbers appended three at a time to a typed array that doubles when full. */
class Triples<A extends Float32Array | Uint32Array> {
  length = 0

  constructor(public data: A) {}

  push(a: number, b: number, c: number) {
    if (this.length + 3 > this.data.length) {
      const grown = new (this.data.constructor as new (length: number) => A)(this.data.length * 2)
      grown.set(this.data)
      this.data = grown
    }
    this.data[this.length] = a
    this.data[this.length + 1] = b
    this.data[this.length + 2] = c
    this.length += 3
  }

  /** What was appended, in an array of its own size. */
  array(): A {
    return this.data.slice(0, this.length) as A
  }
}

/** One plain layer of triangles over a surface, toned like the terrain under them: the track on a deck. */
export class Layer {
  private readonly positions = new Triples(new Float32Array(3 * 1024))
  private readonly normals = new Triples(new Float32Array(3 * 1024))
  private readonly colors = new Triples(new Float32Array(3 * 1024))
  private readonly indices = new Triples(new Uint32Array(3 * 1024))

  constructor(
    private readonly lift: number,
    /** What the layer lies on. */
    private readonly shade: Surface,
  ) {}

  /** A vertex on the surface at `(x, z)`, raised by `lift` (the layer's own unless given). */
  vertex(x: number, z: number, lift = this.lift) {
    const normal = this.shade.normal(x, z)
    const y = this.shade.height(x, z)
    const tone = toneOf(normal, y, this.shade.mean(x, z))
    this.positions.push(x, y + lift, z)
    this.normals.push(normal[0], normal[1], normal[2])
    this.colors.push(tone, tone, tone)
    return this.positions.length / 3 - 1
  }

  /** A triangle, wound so it faces up whichever way round its corners were given. */
  triangle(a: number, b: number, c: number) {
    const p = this.positions.data
    const up = (p[b * 3 + 2]! - p[a * 3 + 2]!) * (p[c * 3]! - p[a * 3]!) - (p[b * 3]! - p[a * 3]!) * (p[c * 3 + 2]! - p[a * 3 + 2]!)
    if (up > 0) this.indices.push(a, b, c)
    else this.indices.push(a, c, b)
  }

  /** The layer as a ribbon drawn in `color` with depth bias `offset`, or null when it has no triangles. */
  ribbon(color: number, offset: number): Ribbon | null {
    if (this.indices.length === 0) return null
    return { buffers: { positions: this.positions.array(), normals: this.normals.array(), colors: this.colors.array(), indices: this.indices.array() }, color, look: 'plain', offset }
  }
}
