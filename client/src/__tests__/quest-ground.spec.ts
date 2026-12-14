import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { Terrain, type TileGround } from '@/sim/terrain'

// The Quest stands a soldier's feet on the ground as the browser does (`client_core::figure::ik`), and
// reads its height with its own copy of `Terrain.sample` and `heightIn` (`client_core::World::ground_at`).
// This spec writes what the browser's make of a small made-up world at awkward places (on the grid's
// lines and nodes, on a cell's diagonal and just off it, on a tile's seams, off the world's edges, over
// tiles not loaded) into `ground.checks.generated.json`, which the Rust's `world.rs` test holds its copy
// to bit for bit. It fails when the file no longer says what the browser's sampling does;
// `UPDATE_QUEST_GROUND=1 npx vitest run src/__tests__/quest-ground.spec.ts` writes it again.

/** What the Quest's ground sampling is held to (`client_core::world`'s tests read it). */
const CHECKS = resolve(process.cwd(), '../crates/client-core/src/ground.checks.generated.json')

/** The made-up world, centimetres as a manifest has them: 3 × 3 tiles of 8 m, a ground sample every 2 m. */
const HALF_EXTENT = 1200
const TILE_SIZE = 800
const GROUND_CELL = 200
const SIDE = TILE_SIZE / GROUND_CELL + 1
/** The tiles loaded, by column and row; the rest are not. */
const LOADED: [number, number][] = [
  [0, 0],
  [1, 0],
  [1, 1],
  [2, 1],
  [0, 2],
]

/** A seeded spread between 0 and 1. */
function spread(seed: number): () => number {
  return () => {
    seed = (seed * 1103515245 + 12345) % 2147483648
    return seed / 2147483648
  }
}

/** Each loaded tile's ground heights, whole centimetres, steep and uneven. */
function heightsOf(col: number, row: number): number[] {
  const next = spread(1 + col * 7 + row * 31)
  return Array.from({ length: SIDE * SIDE }, (_, k) => (k === 7 ? 123456 : Math.round((next() - 0.5) * 6000)))
}

/** A number's bits as a double, hex, so the Rust reads back exactly what was sampled. */
function bits(v: number): string {
  const view = new DataView(new ArrayBuffer(8))
  view.setFloat64(0, v)
  return view.getBigUint64(0).toString(16).padStart(16, '0')
}

/** The places sampled, metres. */
function places(): [number, number][] {
  const half = HALF_EXTENT / 100
  const size = TILE_SIZE / 100
  const cell = GROUND_CELL / 100
  const out: [number, number][] = []
  // On every node and line of the grid, a cell's middle (on its diagonal), and just either side of each.
  const along: number[] = []
  for (let k = 0; k <= (2 * half) / cell; k++) {
    const at = -half + k * cell
    along.push(at, at + 1e-9, at - 1e-9, at + cell / 2, at + cell / 2 + 1e-12, at + 0.3 * cell)
  }
  for (let a = 0; a < along.length; a += 3) {
    for (let b = 1; b < along.length; b += 5) out.push([along[a]!, along[b]!])
  }
  // On a cell's diagonal, where its two triangles meet, and just off it.
  for (let k = 0; k < 40; k++) {
    const fx = k / 40
    out.push([-half + 3 * cell + fx * cell, -half + 5 * cell + (1 - fx) * cell])
    out.push([-half + 4 * cell + fx * cell + 1e-10, -half + 4 * cell + (1 - fx) * cell])
  }
  // Anywhere, and off the world's edges, where the edge tile's edge is stretched out.
  const next = spread(99)
  for (let k = 0; k < 120; k++) out.push([(next() - 0.5) * (2 * half + 6), (next() - 0.5) * (2 * half + 6)])
  for (const far of [size * 0.5, 100, 1e6]) {
    out.push([-half - far, 0.3], [half + far, -3.7], [1.1, -half - far], [-2.9, half + far], [half + far, half + far])
  }
  return out
}

/** The made-up world and what the browser's `Terrain.sample` makes of each place in it, as the Rust's test reads it. */
function groundChecks(): string {
  const terrain = new Terrain(HALF_EXTENT / 100, TILE_SIZE / 100)
  const tiles = LOADED.map(([col, row]) => ({ col, row, cm: heightsOf(col, row) }))
  for (const { col, row, cm } of tiles) {
    const ground: TileGround = {
      x0: -HALF_EXTENT / 100 + col * (TILE_SIZE / 100),
      z0: -HALF_EXTENT / 100 + row * (TILE_SIZE / 100),
      cell: GROUND_CELL / 100,
      side: SIDE,
      heights: Float32Array.from(cm, (h) => h / 100),
    }
    terrain.set({ col, row, hash: 0 }, ground)
  }
  const rows = places().map(([x, z]) => {
    const h = terrain.sample(x, z)
    return `    ["${bits(x)}", "${bits(z)}", ${h === null ? 'null' : `"${bits(h)}"`}]`
  })
  return `{
  "halfExtent": ${HALF_EXTENT},
  "tileSize": ${TILE_SIZE},
  "groundCell": ${GROUND_CELL},
  "tiles": [
${tiles.map(({ col, row, cm }) => `    [${col}, ${row}, [${cm.join(', ')}]]`).join(',\n')}
  ],
  "places": [
${rows.join(',\n')}
  ]
}
`
}

describe("the Quest's ground", () => {
  const checks = groundChecks()
  if (process.env.UPDATE_QUEST_GROUND) writeFileSync(CHECKS, checks)

  it("is held to the browser's Terrain.sample", () => {
    expect(existsSync(CHECKS)).toBe(true)
    expect(readFileSync(CHECKS, 'utf8')).toBe(checks)
  })
})
