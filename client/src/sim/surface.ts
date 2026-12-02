import { COVER_ASPHALT, COVER_FARM, COVER_GOLF_BUNKER, COVER_INDUSTRIAL, COVER_MARSH, COVER_MARSH_DEEP, COVER_MARSH_FAINT, COVER_ROCK, COVER_SAND, COVER_WATER, type TileRef } from '@/world'
import { groundRasters, WANT_SURFACE, type RasterTile } from '@/render/groundrasters'
import type { TileGround } from './terrain'

/**
 * What the ground is made of, for the dust, smoke and marks a tyre leaves. Nothing simulates it:
 * a jeep grips the same on grass as on tarmac.
 */
export const SURFACE_GRASS = 0
export const SURFACE_ASPHALT = 1
export const SURFACE_DIRT = 2
export const SURFACE_SAND = 3
export const SURFACE_WATER = 4
/** A marsh's wet ground, by its grade: damp, marsh, and the bog that cannot be crossed. */
export const SURFACE_MUD_FAINT = 5
export const SURFACE_MUD = 6
export const SURFACE_MUD_DEEP = 7

/** How wet a surface is, 0 to 1, as `marshWetness` has its cover: 0 for anything but marsh. */
export function surfaceWetness(surface: number): number {
  switch (surface) {
    case SURFACE_MUD_DEEP: return 1
    case SURFACE_MUD: return 0.65
    case SURFACE_MUD_FAINT: return 0.35
    default: return 0
  }
}

/** Side of a surface cell, metres (`SURFACE_CELL` in `crates/worldmesh/src/ground/surface.rs`). */
export const SURFACE_CELL = 2

/** The surface a cover kind makes, or null where the ground stays grass (`cover_surface` in `surface.rs`, which rasterises with it). */
export function coverSurface(kind: number): number | null {
  switch (kind) {
    case COVER_WATER: return SURFACE_WATER
    case COVER_FARM: return SURFACE_DIRT
    case COVER_INDUSTRIAL: return SURFACE_DIRT
    case COVER_MARSH: return SURFACE_MUD
    case COVER_MARSH_DEEP: return SURFACE_MUD_DEEP
    case COVER_MARSH_FAINT: return SURFACE_MUD_FAINT
    case COVER_ROCK: return SURFACE_DIRT
    case COVER_SAND: return SURFACE_SAND
    case COVER_GOLF_BUNKER: return SURFACE_SAND
    // A car park is a road's surface: tyres mark it and boots ring on it.
    case COVER_ASPHALT: return SURFACE_ASPHALT
    // Woods, parks and built-up land stay grass: the cover's own colour is what the terrain shows.
    default: return null
  }
}

/** One tile's surface grid: `side` cells a side, `SURFACE_CELL` metres each, the first at `(x0, z0)`. */
export interface TileSurface {
  x0: number
  z0: number
  side: number
  cells: Uint8Array
}

/**
 * Rasterises `tile`'s ground cover, tracks, roads and water into a grid of surfaces, `cell` metres a
 * cell (`SURFACE_CELL` for the physics; the grass's mask asks for a finer one): covers in their order,
 * then the ballast of railway tracks, then roads over them, as the terrain is drawn; water deep enough
 * wins. Made in Rust (`crates/worldmesh/src/ground/surface.rs`).
 */
export function rasterSurface(tile: RasterTile, x0: number, z0: number, size: number, ground: TileGround | null = null, cell = SURFACE_CELL): TileSurface {
  return groundRasters(WANT_SURFACE, tile, ground, { place: { x0, z0, size }, surfaceCell: cell }).surface!
}

/** The streamed-in tiles' surfaces, looked up by position. */
export class Surfaces {
  private readonly tiles = new Map<number, TileSurface>()

  constructor(
    private readonly halfExtent: number,
    private readonly tileSize: number,
  ) {}

  private key(col: number, row: number) {
    return row * 65536 + col
  }

  /** Keeps `tile`'s surface: `surface` when it was rasterised already (`prepareTile`). */
  add(ref: TileRef, tile: RasterTile, ground: TileGround | null, surface?: TileSurface | null) {
    const x0 = -this.halfExtent + ref.col * this.tileSize
    const z0 = -this.halfExtent + ref.row * this.tileSize
    this.tiles.set(this.key(ref.col, ref.row), surface ?? rasterSurface(tile, x0, z0, this.tileSize, ground))
  }

  delete(ref: TileRef) {
    this.tiles.delete(this.key(ref.col, ref.row))
  }

  /** The surface under `(x, z)`: grass where nothing else is, or where the tile is not loaded. */
  at(x: number, z: number): number {
    const grid = Math.max(1, Math.ceil((2 * this.halfExtent) / this.tileSize))
    const cell = (v: number) => Math.min(Math.max(Math.floor((v + this.halfExtent) / this.tileSize), 0), grid - 1)
    const surface = this.tiles.get(this.key(cell(x), cell(z)))
    if (!surface) return SURFACE_GRASS
    const column = Math.floor((x - surface.x0) / SURFACE_CELL)
    const row = Math.floor((z - surface.z0) / SURFACE_CELL)
    if (column < 0 || row < 0 || column >= surface.side || row >= surface.side) return SURFACE_GRASS
    return surface.cells[row * surface.side + column]!
  }
}
