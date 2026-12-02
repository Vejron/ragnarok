import type { TileGround } from '@/sim/terrain'
import { SURFACE_CELL, type TileSurface } from '@/sim/surface'
import { forest_of, fray_moves, ground_maps } from '@/sim/wasm/sim'
import type { Building, Cover, Point2, TileData } from '@/world'
import type { GardenPlan } from './gardenplan'
import type { PackedGrassMask } from './grassmask'
import type { Shore } from './shore'
import type { Pixels } from './terrainmesh'

/*
 * The rasters of a tile's ground, made in Rust (`crates/worldmesh/src/ground`, through the WebAssembly
 * module): what lies under each cell, the gardens, where grass grows, how wet a marsh is, the shore and
 * the stony ground. The tile worker asks for them all at once (`prepareTile`); the main thread asks for
 * one where it was not handed it. The tile's lists go flattened, each worked out once a tile.
 */

/** Which rasters `groundRasters` makes. */
export const WANT_SURFACE = 1
export const WANT_GARDENS = 2
export const WANT_GRASS = 4
export const WANT_WET = 8
export const WANT_SHORE = 16
export const WANT_STONES = 32
/** The grass without the forest's stands or the gardens' beds. */
export const WANT_PLAIN_GRASS = 64

/** A building as the gardens and the grass see it: a plain house where its kind is left out. */
type Plot = Pick<Building, 'footprint'> & { kind?: number; front?: readonly [number, number]; holes?: Building['holes'] }

/** What of a tile the rasters read; a part left out is taken as none. */
export interface RasterTile {
  cover: readonly Cover[]
  roads?: TileData['roads']
  rails?: TileData['rails']
  streams?: TileData['streams']
  water?: Float32Array
  stones?: Uint8Array
  buildings?: readonly Plot[]
}

function pushRing(out: number[], ring: readonly Point2[]) {
  out.push(ring.length)
  for (const [x, z] of ring) out.push(x, z)
}

const flatCovers = new WeakMap<readonly Cover[], Float64Array>()

/** `covers` as the Rust takes them, `[kind, count, (n, x, z…)…]` each: worked out once a tile. */
export function coversOf(covers: readonly Cover[]): Float64Array {
  let flat = flatCovers.get(covers)
  if (!flat) {
    const out: number[] = []
    for (const { kind, rings } of covers) {
      out.push(kind, rings.length)
      for (const ring of rings) pushRing(out, ring)
    }
    flat = Float64Array.from(out)
    flatCovers.set(covers, flat)
  }
  return flat
}

function flatLists(tile: RasterTile) {
  const roads: number[] = []
  for (const road of tile.roads ?? []) {
    roads.push(road.width, road.kind)
    pushRing(roads, road.points)
  }
  const rails: number[] = []
  for (const rail of tile.rails ?? []) {
    rails.push(rail.gauge, rail.kind, rail.deck ? 1 : 0)
    pushRing(rails, rail.points)
    if (rail.deck) for (let i = 0; i < rail.points.length; i++) rails.push(rail.deck.tops[i]!)
  }
  const streams: number[] = []
  for (const stream of tile.streams ?? []) {
    streams.push(stream.width)
    pushRing(streams, stream.points)
  }
  const buildings: number[] = []
  for (const building of tile.buildings ?? []) {
    buildings.push(building.kind ?? 0, building.front?.[0] ?? 0, building.front?.[1] ?? 0)
    pushRing(buildings, building.footprint)
    buildings.push(building.holes?.length ?? 0)
    for (const hole of building.holes ?? []) pushRing(buildings, hole)
  }
  return { roads: Float64Array.from(roads), rails: Float64Array.from(rails), streams: Float64Array.from(streams), buildings: Float64Array.from(buildings) }
}

/** What `groundRasters` made; each part only where it was asked for and the tile has it. */
export interface GroundRasters {
  surface?: TileSurface
  gardens?: GardenPlan
  grass?: PackedGrassMask
  wet?: Uint8Array | null
  shore?: Shore | null
  stones?: Pixels | null
}

const NONE_F32 = new Float32Array(0)
const NONE_U8 = new Uint8Array(0)

/** Where and how fine the rasters are made: the tile's square, metres, for the surface, gardens and grass. */
export interface RasterOptions {
  place?: { x0: number; z0: number; size: number }
  /** The side of the wetness map, texels (its relief map's). */
  wetTexels?: number
  /** The side of a surface cell, metres (`SURFACE_CELL` unless a finer grid is wanted). */
  surfaceCell?: number
  /** The flower beds the grass keeps out of when the gardens are not asked for (`GardenPlan.beds`). */
  beds?: Float32Array
  /** The tile's trees (`woodsOf`), for its forest's stands and to keep the gardens clear of. */
  woods?: Float32Array
  /** Where its graves stand, x and z each (`gravesOf`): no garden is grown in a churchyard. */
  graves?: Float32Array
}

/**
 * The rasters `want` asks for of `tile`, standing on `ground` (null on a flat world, which has no
 * shore or stones). The wetness map covers the ground's square, or the `place` given where there is none.
 */
export function groundRasters(want: number, tile: RasterTile, ground: TileGround | null, options: RasterOptions = {}): GroundRasters {
  const place = options.place ?? { x0: 0, z0: 0, size: 0 }
  const lists = flatLists(tile)
  const made = ground_maps(want, coversOf(tile.cover), lists.roads, lists.rails, lists.streams, lists.buildings, options.woods ?? NONE_F32, options.graves ?? NONE_F32, ground?.heights ?? NONE_F32, ground?.side ?? 0, ground?.x0 ?? 0, ground?.z0 ?? 0, ground?.cell ?? 1, tile.water ?? NONE_F32, tile.stones ?? NONE_U8, place.x0, place.z0, place.size, options.wetTexels ?? 0, options.surfaceCell ?? SURFACE_CELL, options.beds ?? NONE_F32)
  try {
    const out: GroundRasters = {}
    if (want & WANT_SURFACE) out.surface = { x0: place.x0, z0: place.z0, side: made.surfaceSide(), cells: made.takeSurface()! }
    if (want & WANT_GARDENS) out.gardens = { items: made.takeGardenItems()!, beds: made.takeGardenBeds()! }
    if (want & (WANT_GRASS | WANT_PLAIN_GRASS)) out.grass = { x0: place.x0, z0: place.z0, side: made.grassSide(), cell: 0.5, rows: made.takeGrassRows()!, starts: made.takeGrassStarts()!, shades: made.takeGrassShades()! }
    if (want & WANT_WET) out.wet = made.takeWet() ?? null
    if (ground) {
      const { x0, z0, cell, side } = ground
      if (want & WANT_SHORE) {
        const levels = made.takeShore()
        out.shore = levels ? { x0, z0, size: cell * (side - 1), n: made.shoreSide(), levels } : null
      }
      if (want & WANT_STONES) {
        const data = made.takeStones()
        const n = made.stonesSide()
        out.stones = data ? { data, width: n, height: n } : null
      }
    }
    return out
  } finally {
    made.free()
  }
}

/** The texels of an `n`-texel square over a tile that take another's cover (`fray_moves`): `[to, from]` pairs. */
export function frayMoves(tile: Pick<TileData, 'cover'>, x0: number, z0: number, size: number, n: number): Int32Array {
  return fray_moves(coversOf(tile.cover), x0, z0, size, n)
}

/** The stands' shares of each cell of a tile's forest grid (`forest_of`), three a cell. */
export function forestShares(woods: Float32Array, x0: number, z0: number, size: number): Float32Array {
  return forest_of(woods, x0, z0, size)
}

/** Applies `moves` (`frayMoves`) to `data`, `stride` values a texel, each texel taking its source's values as they were. */
export function applyMoves(data: Uint8Array | Uint8ClampedArray, stride: number, moves: Int32Array) {
  const taken = new Uint8Array((moves.length / 2) * stride)
  for (let m = 0; m < moves.length; m += 2) {
    for (let s = 0; s < stride; s++) taken[(m / 2) * stride + s] = data[moves[m + 1]! * stride + s]!
  }
  for (let m = 0; m < moves.length; m += 2) {
    for (let s = 0; s < stride; s++) data[moves[m]! * stride + s] = taken[(m / 2) * stride + s]!
  }
}
