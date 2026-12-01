import { BUILDING_BRIDGE, COVER_ASPHALT, COVER_GARDEN, COVER_GOLF_BUNKER, COVER_GOLF_FAIRWAY, COVER_GOLF_GREEN, COVER_GOLF_TEE, COVER_INDUSTRIAL, COVER_PARK, COVER_ROCK, COVER_THICKET_FIGHT, COVER_THICKET_SLOW, COVER_THICKET_WALK, COVER_URBAN, COVER_WOOD, type Building, type Point2, type TileData } from '@/world'
import { rasterSurface, SURFACE_CELL, SURFACE_GRASS, SURFACE_MUD, SURFACE_MUD_DEEP, SURFACE_MUD_FAINT } from '@/sim/surface'
import type { TileGround } from '@/sim/terrain'
import { FLOOR_HEATH, FLOOR_LEAF, FLOOR_MIXED, FLOOR_MOSS, floorAt, type Forest } from './forest'
import { applyMoves, frayMoves } from './fray'
import { APRON_WIDTH } from './terrainmesh'

/*
 * Where a tile's grass grows, as a grid: worked out with the rest of the tile (`tileprep.ts`), off
 * the main thread, and read by `Grass` (`grass.ts`). Nothing here touches the scene.
 */

/** The `PALETTE` entry of a garden's lawn, which `grass.ts` grows short. */
export const GARDEN_SHADE = 7

/**
 * The `PALETTE` entries of a forest's floor by the stand over it (`FLOOR_*`): what grows there is not
 * a meadow's grass (`grass.ts`), and `forestfloor.ts` stands its shrubs and ferns by the same cells.
 */
export const FLOOR_SHADES: Record<number, number> = { [FLOOR_MIXED]: 3, [FLOOR_HEATH]: 8, [FLOOR_MOSS]: 9, [FLOOR_LEAF]: 10 }
/** The floor (`FLOOR_*`) of a `PALETTE` entry, or undefined for ground that is no forest's. */
export const SHADE_FLOORS: Record<number, number> = Object.fromEntries(Object.entries(FLOOR_SHADES).map(([floor, shade]) => [shade, Number(floor)]))

/** The draw, 0 to 1, of the surface cell (`SURFACE_CELL`) holding `(x, z)`, for which of a mixed stand's floors it has. */
function cellPick(x: number, z: number): number {
  let h = Math.imul(Math.floor(x / SURFACE_CELL), 0x27d4eb2d) ^ Math.imul(Math.floor(z / SURFACE_CELL), 0x165667b1)
  h = Math.imul(h ^ (h >>> 15), 0x85ebca77)
  return ((h ^ (h >>> 13)) >>> 0) / 4294967296
}

/** The `PALETTE` entry (`grass.ts`) for each cover's grass; 0 for none. A golf course's mown surfaces have no tall blades. */
const COVER_SHADE: Record<number, number> = {
  [COVER_PARK]: 2,
  [COVER_WOOD]: 3,
  [COVER_THICKET_SLOW]: 3,
  [COVER_THICKET_WALK]: 3,
  [COVER_THICKET_FIGHT]: 3,
  [COVER_ROCK]: 0,
  [COVER_URBAN]: 0,
  [COVER_ASPHALT]: 0,
  [COVER_GARDEN]: GARDEN_SHADE,
  [COVER_INDUSTRIAL]: 0,
  [COVER_GOLF_FAIRWAY]: 0,
  [COVER_GOLF_TEE]: 0,
  [COVER_GOLF_GREEN]: 0,
  [COVER_GOLF_BUNKER]: 0,
}

/** The `PALETTE` entries of a marsh's sedge, by the surface's grade, which the surface grid already has. */
export const MARSH_SHADES: Record<number, number> = { [SURFACE_MUD_FAINT]: 4, [SURFACE_MUD]: 5, [SURFACE_MUD_DEEP]: 6 }

/**
 * Side of a cell of the grass's mask, metres: fine enough that the turf's edge follows a path's or a
 * wall's to within a quarter of a metre, as the painted ground does. The surface grid the physics
 * reads (`SURFACE_CELL`) is coarser.
 */
export const GRASS_CELL = 0.5

/** Where one tile has grass: `side` cells a side, `cell` metres each, the first at `(x0, z0)`. */
export interface GrassMask {
  x0: number
  z0: number
  side: number
  cell: number
  cells: Uint8Array
}

/**
 * A `GrassMask` kept small: each row as runs of one shade. Row `r`'s runs are `starts[rows[r]]` to
 * `starts[rows[r + 1]] - 1`, each the column it starts at and its shade in `shades`. Grass grows in
 * wide even stretches, so a tile's fine mask is a few kilobytes this way, not a quarter of a megabyte.
 */
export interface PackedGrassMask {
  x0: number
  z0: number
  side: number
  cell: number
  rows: Uint32Array
  starts: Uint16Array
  shades: Uint8Array
}

/** `mask` as runs (`PackedGrassMask`). */
export function packMask(mask: GrassMask): PackedGrassMask {
  const { side, cells } = mask
  const rows = new Uint32Array(side + 1)
  let runs = 0
  for (let row = 0; row < side; row++) {
    rows[row] = runs
    for (let column = 0; column < side; column++) if (column === 0 || cells[row * side + column] !== cells[row * side + column - 1]) runs++
  }
  rows[side] = runs
  const starts = new Uint16Array(runs)
  const shades = new Uint8Array(runs)
  let k = 0
  for (let row = 0; row < side; row++) {
    for (let column = 0; column < side; column++) {
      const shade = cells[row * side + column]!
      if (column > 0 && shade === cells[row * side + column - 1]) continue
      starts[k] = column
      shades[k++] = shade
    }
  }
  return { x0: mask.x0, z0: mask.z0, side, cell: mask.cell, rows, starts, shades }
}

/** The shade a packed mask has at `(x, z)`, metres; 0 outside it. */
export function packedShadeAt(mask: PackedGrassMask, x: number, z: number): number {
  const column = Math.floor((x - mask.x0) / mask.cell)
  const row = Math.floor((z - mask.z0) / mask.cell)
  if (column < 0 || row < 0 || column >= mask.side || row >= mask.side) return 0
  // The last run of the row that starts at or before the column.
  let lo = mask.rows[row]!, hi = mask.rows[row + 1]! - 1
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1
    if (mask.starts[mid]! <= column) lo = mid
    else hi = mid - 1
  }
  return mask.shades[lo]!
}

/** The shade a mask has at `(x, z)`, metres; 0 outside it. */
export function maskShadeAt(mask: GrassMask, x: number, z: number): number {
  const column = Math.floor((x - mask.x0) / mask.cell)
  const row = Math.floor((z - mask.z0) / mask.cell)
  if (column < 0 || row < 0 || column >= mask.side || row >= mask.side) return 0
  return mask.cells[row * mask.side + column]!
}

/** Calls `paint(row, column)` for every cell of the grid (`cell` metres) whose centre is inside `rings` (even-odd). */
function fillRings(rings: readonly Point2[][], x0: number, z0: number, side: number, cell: number, paint: (row: number, column: number) => void) {
  for (let row = 0; row < side; row++) {
    const z = z0 + (row + 0.5) * cell
    const crossings: number[] = []
    for (const ring of rings) {
      for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
        const [ax, az] = ring[i]!
        const [bx, bz] = ring[j]!
        if (az > z !== bz > z) crossings.push(ax + ((z - az) / (bz - az)) * (bx - ax))
      }
    }
    crossings.sort((a, b) => a - b)
    for (let k = 0; k + 1 < crossings.length; k += 2) {
      const from = Math.max(0, Math.ceil((crossings[k]! - x0) / cell - 0.5))
      const to = Math.min(side - 1, Math.floor((crossings[k + 1]! - x0) / cell - 0.5))
      for (let column = from; column <= to; column++) paint(row, column)
    }
  }
}

/** Calls `paint(index)` for every cell of the grid (`cell` metres) whose centre is within `half` metres of the segment from `a` to `b`. */
function nearSegment([ax, az]: Point2, [bx, bz]: Point2, half: number, x0: number, z0: number, side: number, cell: number, paint: (index: number) => void) {
  const dx = bx - ax, dz = bz - az
  const length2 = dx * dx + dz * dz
  const c0 = Math.max(0, Math.floor((Math.min(ax, bx) - half - x0) / cell))
  const c1 = Math.min(side - 1, Math.floor((Math.max(ax, bx) + half - x0) / cell))
  const r0 = Math.max(0, Math.floor((Math.min(az, bz) - half - z0) / cell))
  const r1 = Math.min(side - 1, Math.floor((Math.max(az, bz) + half - z0) / cell))
  for (let row = r0; row <= r1; row++) {
    for (let column = c0; column <= c1; column++) {
      const px = x0 + (column + 0.5) * cell - ax
      const pz = z0 + (row + 0.5) * cell - az
      const t = length2 > 0 ? Math.min(1, Math.max(0, (px * dx + pz * dz) / length2)) : 0
      if ((px - t * dx) ** 2 + (pz - t * dz) ** 2 <= half * half) paint(row * side + column)
    }
  }
}

/**
 * Where grass grows on a tile: ground the terrain paints green (plain grass, parks and woods), and
 * sedge in a marsh, that is not a road, track, water or sand, and not under a building. Paved land is left bare, and a
 * garden is lawn up to the gravel round its houses, and none in its flower `beds`. A wood's cells are those of the stand over them
 * (`FLOOR_SHADES`), where the tile's `forest` is given. On a grid of `cell` metres (`GRASS_CELL`).
 */
export function grassMask(tile: Pick<TileData, 'cover' | 'roads' | 'water' | 'streams'> & Partial<Pick<TileData, 'rails'>> & { buildings: readonly (Pick<Building, 'footprint'> & { kind?: number; holes?: Building['holes'] })[] }, x0: number, z0: number, size: number, ground: TileGround | null = null, forest: Forest | null = null, beds?: Float32Array, cell = GRASS_CELL): GrassMask {
  const surface = rasterSurface(tile, x0, z0, size, ground, cell)
  const { side } = surface
  const cells = new Uint8Array(side * side).fill(1)
  for (const cover of tile.cover) {
    const shade = COVER_SHADE[cover.kind]
    if (shade === undefined) continue
    const stands = cover.kind === COVER_WOOD ? forest : null
    fillRings(cover.rings, x0, z0, side, cell, (row, column) => {
      if (!stands) {
        cells[row * side + column] = shade
        return
      }
      const x = x0 + (column + 0.5) * cell, z = z0 + (row + 0.5) * cell
      cells[row * side + column] = FLOOR_SHADES[floorAt(stands, x, z, cellPick(x, z))]!
    })
  }
  // Frayed where natural ground meets natural ground, as the painted ground is.
  applyMoves(cells, 1, frayMoves(tile, x0, z0, side * cell, side))
  for (let i = 0; i < cells.length; i++) {
    const under = surface.cells[i]!
    if (under !== SURFACE_GRASS) cells[i] = MARSH_SHADES[under] ?? 0
  }
  // No grass inside a house; a bridge's deck is up over the ground, which keeps its grass.
  for (const building of tile.buildings) {
    if (building.kind === BUILDING_BRIDGE) continue
    // Nor on the gravel round a house in a garden (`APRON_WIDTH`).
    // Grass grows in a yard inside one: the fill is even-odd.
    const rings = [building.footprint, ...(building.holes ?? [])]
    for (const ring of rings) {
      for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
        nearSegment(ring[j]!, ring[i]!, APRON_WIDTH, x0, z0, side, cell, (at) => {
          if (cells[at] === GARDEN_SHADE) cells[at] = 0
        })
      }
    }
    fillRings(rings, x0, z0, side, cell, (row, column) => (cells[row * side + column] = 0))
  }
  // Nor in a garden's flower beds (`gardenPlan`): four corners each, the first two along the wall.
  for (let i = 0; beds && i + 8 <= beds.length; i += 8) {
    const along: [Point2, Point2] = [[(beds[i]! + beds[i + 6]!) / 2, (beds[i + 1]! + beds[i + 7]!) / 2], [(beds[i + 2]! + beds[i + 4]!) / 2, (beds[i + 3]! + beds[i + 5]!) / 2]]
    const half = Math.hypot(beds[i + 6]! - beds[i]!, beds[i + 7]! - beds[i + 1]!) / 2 + 0.6
    nearSegment(along[0], along[1], half, x0, z0, side, cell, (at) => (cells[at] = 0))
  }
  // Streams are drawn as ribbons on the ground: keep the blades out of the water.
  for (const stream of tile.streams) {
    const half = stream.width / 2 + cell / 2
    for (let i = 1; i < stream.points.length; i++) nearSegment(stream.points[i - 1]!, stream.points[i]!, half, x0, z0, side, cell, (at) => (cells[at] = 0))
  }
  return { x0, z0, side, cell, cells }
}
