import type { TileGround } from '@/sim/terrain'
import { COVER_ASPHALT, type TileData } from '@/world'
import type { Ribbon } from './roads'
import type { WaterBuffers } from './watermesh'
import { packableTransferables } from './packing'
import { draped_ribbons, water_meshes } from '@/sim/wasm/sim'
import { groundsAround } from './terrainmesh'
import { winter } from './season'
import type { Terrain } from '@/sim/terrain'

export type { Ribbon, WaterBuffers }

/*
 * Everything a tile drapes on its ground, as plain arrays: its roads and rails (ribbons) and its
 * water. They need the tile's ground and, near its edge, its neighbours', which the tile worker
 * (`tile.worker.ts`) keeps, so they are built there, and on the main thread only without one.
 */

/** What of a tile is draped on its ground. */
export type DrapedTile = Pick<TileData, 'roads' | 'rails' | 'ski' | 'cover' | 'water' | 'reach' | 'flow' | 'foam' | 'stir' | 'lane' | 'streams'>

/** A tile's draped meshes: ribbons drawn in the tile's group, water drawn apart (`buildWater`). */
export interface Draped {
  ribbons: Ribbon[]
  water: WaterBuffers[]
}

/** The roads, rails and water of `tile`, on `ground` and, past its edge, `around`. */
export function drapedMeshes(tile: DrapedTile, ground: TileGround, around?: Terrain, step: number = RIBBON_STEPS[0]): Draped {
  return { ribbons: ribbonsOf(tile, ground, around, step), water: waterBuffers(tile, ground, around) }
}

/**
 * The lake and river surface and the streams of `tile`, made in Rust (`crates/worldmesh/src/water.rs`,
 * through the WebAssembly module). Its streams stand on `ground` and, past its edge, the grounds `around`
 * holds; they are flattened to `[width, n, x, z…]` each.
 */
export function waterBuffers(tile: Pick<DrapedTile, 'water' | 'reach' | 'flow' | 'foam' | 'stir' | 'lane' | 'streams'>, ground: TileGround, around?: Terrain): WaterBuffers[] {
  const streams: number[] = []
  for (const stream of tile.streams) {
    streams.push(stream.width, stream.points.length)
    for (const [x, z] of stream.points) streams.push(x, z)
  }
  if (tile.water.length === 0 && streams.length === 0) return []
  const grounds = streams.length > 0 ? groundsAround(ground, around) : groundsAround(ground)
  const made = water_meshes(ground.heights, ground.side, ground.x0, ground.z0, ground.cell, around !== undefined, around?.halfExtent ?? 0, around?.tileSize ?? 1, grounds.keys, grounds.origins, grounds.heights, tile.water, tile.reach ?? EMPTY_U8, tile.flow ?? EMPTY_I8, tile.foam ?? EMPTY_U8, tile.stir ?? EMPTY_I8, tile.lane ?? EMPTY_I16, Float64Array.from(streams))
  try {
    const out: WaterBuffers[] = []
    for (let i = 0; i < made.count(); i++) {
      const buffers: WaterBuffers = { positions: made.takePositions(i), custom: made.takeCustom(i), indices: made.takeIndices(i) }
      const uvs = made.takeUvs(i)
      const normals = made.takeNormals(i)
      const colors = made.takeColors(i)
      if (uvs) buffers.uvs = uvs
      if (normals) buffers.normals = normals
      if (colors) buffers.colors = colors
      if (made.surface(i)) buffers.surface = true
      out.push(buffers)
    }
    return out
  } finally {
    made.free()
  }
}

const EMPTY_U8 = new Uint8Array()
const EMPTY_I8 = new Int8Array()
const EMPTY_I16 = new Int16Array()

/** The arrays of `draped`, so they move to the other thread instead of being copied. */
export function drapedTransferables(draped: Draped): ArrayBuffer[] {
  const ribbons = draped.ribbons.flatMap(({ buffers }) => packableTransferables(buffers))
  const water = draped.water.flatMap((buffers) => packableTransferables(buffers))
  return [...ribbons, ...water]
}

const LOOKS = ['plain', 'worn', 'asphalt'] as const

/**
 * The largest gap between a ribbon's vertices along and across it, metres, by the tile's terrain level
 * of detail (`terrainLevel`): a metre near, as `FINE` in `crates/worldmesh/src/ribbons`, and four (the
 * Quest's) from the second level on, past `TERRAIN_LOD_RANGES[0]`, where the fog has begun.
 */
export const RIBBON_STEPS = [1, 4, 4, 4] as const

/** The step of a tile's ribbons at terrain level `level`. */
export function ribbonStep(level: number): number {
  return RIBBON_STEPS[Math.min(Math.max(level, 0), RIBBON_STEPS.length - 1)]!
}

/**
 * The roads', car parks', rails' and ski tracks' ribbons of `tile`, on `ground` and past its edge on
 * the grounds `around` holds, made in Rust (`crates/worldmesh/src/ribbons`, through the WebAssembly
 * module, QUEST.md). A road a bridge's deck carries is not on the ground under it, and the track on a
 * deck is laid with the deck (`deckRibbons`). The tiles are flattened to lists of numbers for it.
 * `step` is the largest gap between a ribbon's vertices, metres: `RIBBON_STEPS` by the tile's level of detail.
 */
export function ribbonsOf(tile: Pick<DrapedTile, 'roads' | 'rails' | 'ski' | 'cover'>, ground: TileGround, around?: Terrain, step: number = RIBBON_STEPS[0]): Ribbon[] {
  const roads: number[] = []
  for (const road of tile.roads) {
    if (road.carried) continue
    roads.push(road.width, road.kind, road.lanes, road.forward, road.marks, road.along, road.points.length)
    for (const [x, z] of road.points) roads.push(x, z)
  }
  const rails: number[] = []
  for (const rail of tile.rails) {
    if (rail.deck) continue
    rails.push(rail.gauge, rail.kind, rail.points.length)
    for (const [x, z] of rail.points) rails.push(x, z)
  }
  const ski: number[] = []
  for (const trail of tile.ski) {
    ski.push(trail.width, trail.points.length)
    for (const [x, z] of trail.points) ski.push(x, z)
  }
  const lots: number[] = []
  for (const cover of tile.cover) {
    if (cover.kind !== COVER_ASPHALT) continue
    lots.push(cover.rings.length)
    for (const ring of cover.rings) {
      lots.push(ring.length)
      for (const [x, z] of ring) lots.push(x, z)
    }
  }
  const grounds = groundsAround(ground, around)
  const made = draped_ribbons(ground.heights, ground.side, ground.x0, ground.z0, ground.cell, around !== undefined, around?.halfExtent ?? 0, around?.tileSize ?? 1, grounds.keys, grounds.origins, grounds.heights, Float64Array.from(roads), Float64Array.from(rails), Float64Array.from(ski), Float64Array.from(lots), winter, step)
  try {
    const out: Ribbon[] = []
    for (let i = 0; i < made.count(); i++) {
      const custom = made.takeCustom(i)
      const uvs = made.takeUvs(i)
      const buffers: Ribbon['buffers'] = { positions: made.takePositions(i), normals: made.takeNormals(i), colors: made.takeColors(i), indices: made.takeIndices(i) }
      if (custom) buffers.custom = custom
      if (uvs) buffers.uvs = uvs
      out.push({ buffers, color: made.color(i), look: LOOKS[made.look(i)]!, offset: made.offset(i) })
    }
    return out
  } finally {
    made.free()
  }
}
