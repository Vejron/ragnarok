// What streaming a tile in costs, stage by stage, over the 1 m dev world (TILE-STREAMING.md, the
// baseline). Skipped unless asked for, and where the dev world has not been generated
// (`scripts/world-dev.sh`):
//
//   BENCH=1 npx vitest run tiles.bench --silent=false
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { it } from 'vitest'
import { decodeManifest, decodeTile, worldHash, type TileData } from '@/world'
import { ClientSim } from '@/sim/wasm/sim'
import { groundOf, Terrain, type TileGround } from '@/sim/terrain'
import { rasterSurface } from '@/sim/surface'
import { buildingBuffers } from '@/render/buildingmesh'
import { buildTile, rebuildBuildings } from '@/render/world'
import { packPrepared, prepareTile } from '@/render/tileprep'
import { grassMask } from '@/render/grass'
import { ribbonsOf, waterBuffers } from '@/render/groundmesh'
import { terrainBuffers, TERRAIN_LOD_ERRORS } from '@/render/terrainmesh'
import { buildTrees } from '@/render/trees'

const root = resolve(process.cwd(), process.env.BENCH_WORLD ?? 'public/dev')

it.skipIf(!process.env.BENCH || !existsSync(resolve(root, 'world.msgpack')))('what a tile costs, stage by stage', { timeout: 300_000 }, () => {
  const manifest = new Uint8Array(readFileSync(resolve(root, 'world.msgpack')))
  const world = decodeManifest(manifest)
  const sim = new ClientSim(manifest)
  const tiles = readdirSync(resolve(root, 'tiles'))
    .filter((name) => name.endsWith('.msgpack'))
    .map((name) => {
      const [col, row] = name.replace('.msgpack', '').split('_').map(Number) as [number, number]
      return { col, row, bytes: new Uint8Array(readFileSync(resolve(root, 'tiles', name))) }
    })
  // Every tile's ground loaded first, so roads near an edge sample their neighbours as in the game.
  const terrain = new Terrain(world.halfExtent, world.tileSize)
  const decoded = new Map<number, { tile: TileData; ground: TileGround | null }>()
  for (const { col, row, bytes } of tiles) {
    const tile = decodeTile(bytes)
    const ref = world.tiles.find((t) => t.col === col && t.row === row)!
    const ground = groundOf(world, ref, tile)
    terrain.set(ref, ground)
    decoded.set(row * 65536 + col, { tile, ground })
  }

  const stages: Record<string, number[]> = {}
  const time = <T,>(stage: string, run: () => T): T => {
    const start = performance.now()
    const out = run()
    ;(stages[stage] ??= []).push(performance.now() - start)
    return out
  }
  const ribbonVertices: number[] = []
  const packedBytes: number[] = []

  for (const { col, row, bytes } of tiles) {
    time('hash', () => worldHash(bytes))
    time('decode', () => decodeTile(bytes))
    const { tile, ground } = decoded.get(row * 65536 + col)!
    time('ClientSim.addTile', () => sim.addTile(col, row, bytes))
    // Its buildings are made solid a few a frame after it arrives (`SimMotor.buildBuildings`): all of them, timed apart.
    if (tile.buildings.length > 0) {
      const built = sim.buildingsPending()
      time('ClientSim buildings (all of a tile)', () => {
        sim.buildPending(0, 0, Infinity, 0)
        sim.refresh()
      })
      ;(stages['ClientSim one building'] ??= []).push(stages['ClientSim buildings (all of a tile)']!.slice(-1)[0]! / Math.max(1, built))
    }
    time('buildings', () => buildingBuffers(tile, 0, new Set()))
    if (tile.buildings.length > 0) {
      const group = buildTile(tile, 0)
      time('one building falls', () => rebuildBuildings(group, tile, 0, new Set([tile.buildings.length >> 1])))
    }
    const x0 = -world.halfExtent + col * world.tileSize
    const z0 = -world.halfExtent + row * world.tileSize
    // All of the above but the colliders, as the tile worker does it.
    const prepared = time('prepareTile (worker)', () => prepareTile({ tile, ground, salt: 0, level: 0, shell: false, undrawn: [], place: { x0, z0, size: world.tileSize } }, terrain))
    // What the worker does next: packs the big meshes in the renderer's layout.
    time('packPrepared (worker)', () => packPrepared(prepared))
    time('surface raster', () => rasterSurface(tile, x0, z0, world.tileSize, ground))
    const packed = time('grass mask', () => grassMask(tile, x0, z0, world.tileSize, ground))
    packedBytes.push(packed.rows.byteLength + packed.starts.byteLength + packed.shades.byteLength)
    time('trees', () => buildTrees(tile.trees))
    if (!ground) continue
    time('terrain mesh (finest)', () => terrainBuffers(ground, TERRAIN_LOD_ERRORS[0]!))
    // Built in the tile worker; timed here as the main thread builds them without one.
    const ribbons = time('roads + rails', () => ribbonsOf(tile, ground, terrain))
    ribbonVertices.push(ribbons.reduce((sum, { buffers }) => sum + buffers.positions.length / 3, 0))
    time('water', () => waterBuffers(tile, ground, terrain))
  }

  const summary = (values: number[]) => {
    const sorted = [...values].sort((a, b) => a - b)
    const at = (q: number) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * q))]!
    return { median: at(0.5), p95: at(0.95), max: sorted[sorted.length - 1]! }
  }
  const lines = [`${tiles.length} tiles, ground every ${world.groundCell} m. ms a tile:`, `${'stage'.padEnd(24)}${'median'.padStart(9)}${'p95'.padStart(9)}${'max'.padStart(9)}`]
  for (const [stage, values] of Object.entries(stages)) {
    const { median, p95, max } = summary(values)
    lines.push(`${stage.padEnd(24)}${median.toFixed(2).padStart(9)}${p95.toFixed(2).padStart(9)}${max.toFixed(2).padStart(9)}`)
  }
  const { median, p95, max } = summary(ribbonVertices)
  lines.push(`road + rail vertices a tile: median ${median}, p95 ${p95}, max ${max}`)
  const bytes = summary(packedBytes)
  lines.push(`grass mask packed, bytes a tile: median ${bytes.median}, p95 ${bytes.p95}, max ${bytes.max}`)
  console.log(lines.join('\n'))
})
