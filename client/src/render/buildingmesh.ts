import { WALL_KINDS } from '@ragnarok/engine'
import type { Sphere } from '@ragnarok/engine'
import { BUILDING_PLAIN, type Bridge, type Building, type TileData } from '@/world'
import { winter } from './season'
import type { GlassBuffers } from './glass'
import type { Surfaces } from './hurtlook'
import { packableTransferables } from './packing'
import { building_meshes, building_styles } from '@/sim/wasm/sim'

/*
 * A tile's buildings and bridges as one flat-shaded triangle soup with a colour a vertex, and the glass
 * of their windows, as plain arrays, as part of preparing a tile (`tileprep.ts`): made in Rust
 * (`crates/worldmesh/src/buildings`, `buildingBuffers`), in the tile worker or on the main thread. What
 * draws a hurt building and its falling pieces asks for the same colours and style (`buildingColors`,
 * `buildingSurfaces`).
 */

/** What of a tile its buildings are drawn from: small enough to send to the worker. */
export interface BuildingTile {
  buildings: readonly (Pick<Building, 'first' | 'walls' | 'roof' | 'roofKind' | 'cells' | 'paint' | 'clad' | 'look'> & { kind?: number; footprint?: Building['footprint'] })[]
  bridges: readonly Bridge[]
  collision: TileData['collision']
  look?: TileData['look']
}

/**
 * Flat-shaded triangles: corners in metres, a normal and a colour a vertex, and the sphere round it.
 * A vertex is shared by the triangles of one building that have the same corner, normal, colour and
 * pattern (`weld`), which is most of two fifths of them: the two triangles of a wall's quad, the faces
 * side by side on a flat wall.
 */
export interface BuildingBuffers {
  positions: Float32Array
  normals: Float32Array
  colors: Float32Array
  /**
   * Four numbers a vertex. On a face with a pattern: the pattern (`Surface`), the building's seed,
   * the height of the foot of its walls and how high its plinth stands over that (`Style`). All 0 on a plain face.
   * A wall with boards over its corners has their colour added to its pattern (`cornered`).
   */
  custom: Float32Array
  /** Two numbers a vertex: on a wall with boards over its corners, how far along it its two ends are, metres (`corners.ts`). Else 0. */
  uvs: Float32Array
  /** Three vertices a triangle. */
  indices: Uint32Array
  bounds: Sphere
  /**
   * For a tile's buildings (`buildingBuffers`), each building's vertices: first, then count, two
   * numbers a building, a count of 0 for one left out. No triangle of another building uses them, so
   * a building that falls later is taken out of the drawn mesh in place (`rebuildBuildings`).
   */
  ranges?: Uint32Array
  /** The glass in the windows of the buildings drawn from their looks, drawn apart and translucent (`glass.ts`); absent when there is none. */
  glass?: GlassBuffers
  /** Its vertices in the renderer's layout, once the tile worker has packed it (`pack`). */
  packed?: ArrayBuffer
}

/** The arrays of `buffers`, so they move to the other thread instead of being copied. */
export function buildingTransferables(buffers: BuildingBuffers): ArrayBuffer[] {
  const glass = buffers.glass ? [buffers.glass.positions, buffers.glass.normals, buffers.glass.colors, buffers.glass.custom, buffers.glass.panes] : []
  const arrays = [...(buffers.ranges ? [buffers.ranges] : []), ...glass]
  return [...packableTransferables(buffers), ...arrays.map((array) => array.buffer as ArrayBuffer)]
}

/** Patterns drawn on a building's faces by the shader (walls.wgsl.ts in the engine), as a vertex's custom x (`surface` in `buildings/mod.rs`). */
export const Surface = { Plain: 0, Upright: 1, Lap: 2, Brick: 3, Render: 4, Tiles: 5, Sheet: 6, Felt: 7, Ashlar: 8, Shingles: 9, Asphalt: 10, Planks: 11, Ballast: 12 } as const
export type Surface = (typeof Surface)[keyof typeof Surface]

/** A wall's pattern with the colour of its corner boards added (`Style.corners`), as its vertices' custom x has it; and the pattern alone again. */
export function cornered(surface: Surface, corners: number): number {
  return surface + WALL_KINDS * corners
}
export function surfaceOf(custom: number): Surface {
  return (custom % WALL_KINDS) as Surface
}

/** How a building is drawn besides its two colours: the patterns on its walls and roof, its seed, the foot of its walls, its plinth, its corner boards and its trim. */
export type Style = Surfaces

/** The tile's buildings as the flat numbers the WebAssembly module takes them in (`building_meshes`, `building_styles`). */
function flatBuildings(tile: Pick<BuildingTile, 'buildings' | 'look'>): Float64Array {
  const flat: number[] = []
  for (const building of tile.buildings) {
    const footprint = building.footprint ?? []
    flat.push(building.first, building.walls, building.roof, building.roofKind, building.kind ?? BUILDING_PLAIN, building.paint[0] ?? -1, building.paint[1] ?? -1, building.clad[0], building.clad[1], footprint.length)
    for (const [x, z] of footprint) flat.push(x, z)
    const look = tile.look ? building.look : null
    if (!look) {
      flat.push(0)
      continue
    }
    const corners = look.footprint ?? new Int32Array()
    const yards = look.yards ?? new Int32Array()
    flat.push(1, look.first, look.walls, look.roof, look.kind ?? BUILDING_PLAIN, look.front?.[0] ?? 0, look.front?.[1] ?? 0, corners.length / 2, ...corners, yards.length, ...yards)
  }
  return Float64Array.from(flat)
}

/** Every building's colours and style, worked out once a tile, salt and season (`building_styles`): fourteen numbers a building. */
const styles = new WeakMap<object, { salt: number; winter: boolean; numbers: Float64Array }>()

function stylesOf(tile: Pick<BuildingTile, 'buildings' | 'look'>, salt: number): Float64Array {
  const known = styles.get(tile.buildings)
  if (known && known.salt === salt && known.winter === winter) return known.numbers
  const numbers = building_styles(tile.look?.vertices ?? new Float32Array(), tile.look?.triangles ?? new Uint32Array(), tile.look !== undefined, flatBuildings(tile), salt | 0, winter)
  styles.set(tile.buildings, { salt, winter, numbers })
  return numbers
}

/** The wall and roof colours of building `index` (`0xRRGGBB`), as its walls are drawn. */
export function buildingColors(tile: Pick<BuildingTile, 'buildings' | 'look'>, index: number, salt: number): { wall: number; roof: number } {
  const numbers = stylesOf(tile, salt)
  return { wall: numbers[index * 14]!, roof: numbers[index * 14 + 1]! }
}

/** The patterns on building `index`'s walls and roof, and the rest of its style, as its walls are drawn. */
export function buildingSurfaces(tile: Pick<BuildingTile, 'buildings' | 'look'>, index: number, salt: number): Style {
  const n = stylesOf(tile, salt).subarray(index * 14, index * 14 + 14)
  return { wall: n[2]!, roof: n[3]!, seed: n[4]!, foot: n[5]!, plinth: n[6]!, corners: n[7]!, frame: [n[8]!, n[9]!, n[10]!], door: [n[11]!, n[12]!, n[13]!] }
}

/**
 * The tile's buildings and bridges, leaving out those in `destroyed`, made in Rust
 * (`crates/worldmesh/src/buildings`, through the WebAssembly module), with the glass of their windows.
 * With `shell`, each is only its own walls and roof, as it is drawn from afar (`SHELL_RANGE`); its glass is the same.
 * Its buildings are flattened to numbers for it (`building_meshes`). Null when there is nothing to draw.
 */
export function buildingBuffers(tile: BuildingTile, salt: number, destroyed: ReadonlySet<number>, shell = false): BuildingBuffers | null {
  const bridges = new Uint32Array(tile.bridges.length * 2)
  tile.bridges.forEach((bridge, k) => bridges.set([bridge.first, bridge.steel], k * 2))
  const destroyedFlags = new Uint8Array(tile.buildings.length)
  for (const index of destroyed) if (index < destroyedFlags.length) destroyedFlags[index] = 1
  const none = new Float32Array()
  const made = building_meshes(tile.collision.vertices, tile.collision.triangles, tile.look?.vertices ?? none, tile.look?.triangles ?? new Uint32Array(), tile.look !== undefined, flatBuildings(tile), bridges, destroyedFlags, salt | 0, winter, shell)
  try {
    if (!made.some()) return null
    const sphere = (b: Float64Array): Sphere => ({ x: b[0]!, y: b[1]!, z: b[2]!, radius: b[3]! })
    const out: BuildingBuffers = { positions: made.takePositions(), normals: made.takeNormals(), colors: made.takeColors(), custom: made.takeCustom(), uvs: made.takeUvs(), indices: made.takeIndices(), bounds: sphere(made.bounds()), ranges: made.takeRanges() }
    if (made.hasGlass()) out.glass = { positions: made.takeGlassPositions(), normals: made.takeGlassNormals(), colors: made.takeGlassColors(), custom: made.takeGlassCustom(), panes: made.takeGlassPanes(), bounds: sphere(made.glassBounds()) }
    return out
  } finally {
    made.free()
  }
}
