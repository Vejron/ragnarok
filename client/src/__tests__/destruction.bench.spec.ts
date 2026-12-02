// What shelling one big house costs the client's main thread, cut by cut. The cuts come from the
// server's `demolition_cost` bench, which writes them out; skipped unless asked for:
//
//   DEMOLITION_OUT=/tmp/cuts.json RAGNAROK_WORLD=$PWD/worlds/home/world.msgpack cargo test --release -p server -- --ignored --nocapture demolition_cost
//   BENCH=1 BENCH_WORLD=../worlds/home BENCH_CUTS=/tmp/cuts.json npx vitest run destruction.bench --silent=false
//
// `BENCH_DUMP=/tmp/looks.json` also writes what the look worker was told and asked, for the Rust's own
// bench of the redraw (`fracture_cost` in `crates/worldmesh/src/buildings/fracture_bench.rs`).
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { it } from 'vitest'
import { Geometry, Vector3 } from '@ragnarok/engine'
import { decodeManifest, decodeTile } from '@/world'
import { ClientSim } from '@/sim/wasm/sim'
import { BuildingDamage } from '@/render/damage'
import { Glazing } from '@/render/glazing'
import { Debris } from '@/render/debris'
import { buildTile } from '@/render/world'
import { fractured, hurtBuilding, lookFracture } from '@/render/hurtlook'
import { pack, type Packable } from '@/render/packing'
import type { HurtBuilding } from '@/sim/wasm/sim'
import { shellOf } from '@/sim/carve'
import { buildingColors, buildingSurfaces } from '@/render/buildingmesh'
import { Color } from '@ragnarok/engine'
import type { LookAsk, LookSource, LookWorker } from '@/render/lookworker'
import { drawLook } from '@/render/lookjobs'

const root = resolve(process.cwd(), process.env.BENCH_WORLD ?? 'public/dev')
const cutsFile = process.env.BENCH_CUTS ?? ''

interface Cut {
  col: number
  row: number
  index: number
  point: [number, number, number]
  blasted: number[]
  fell: number[]
}

it.skipIf(!process.env.BENCH || !existsSync(cutsFile) || !existsSync(resolve(root, 'world.msgpack')))('what shelling a big house costs the main thread', { timeout: 300_000 }, async () => {
  const cuts = JSON.parse(readFileSync(cutsFile, 'utf8')) as Cut[]
  const { col, row, index } = cuts[0]!
  const manifest = new Uint8Array(readFileSync(resolve(root, 'world.msgpack')))
  const world = decodeManifest(manifest)
  const bytes = new Uint8Array(readFileSync(resolve(root, 'tiles', `${col}_${row}.msgpack`)))
  const tile = decodeTile(bytes)
  const sim = new ClientSim(manifest)
  sim.addTile(col, row, bytes)
  sim.buildPending(0, 0, Infinity, 0)
  sim.refresh()
  const key = row * 65536 + col
  const group = buildTile(tile, 0)
  const damage = new BuildingDamage()
  const stages: Record<string, number[]> = {}
  const time = <T,>(stage: string, run: () => T): T => {
    const start = performance.now()
    const out = run()
    ;(stages[stage] ??= []).push(performance.now() - start)
    return out
  }
  // The look worker is off the main thread: a stand-in that does its work at once, timed apart from the main
  // thread's share (a redraw, and the sections cut out with it), and answers when the main thread next yields.
  let source: LookSource | null = null
  let built: HurtBuilding | null = null
  const asked: LookAsk[] = []
  let checked = 0
  damage.looks = {
    draw: (_: string, from: () => LookSource, ask: LookAsk) => {
      source ??= from()
      built ??= hurtBuilding(source.slice, source.shell)
      asked.push(structuredClone(ask))
      const label = ask.sections.length ? 'look worker: redraw and sections' : 'look worker: redraw alone'
      // As the worker does: redrawn and packed, then its sections packed before they are handed over.
      const drawn = time(label, () => {
        const drawn = drawLook(built!, ask)
        pack(drawn)
        for (const section of drawn.sections) pack(section)
        return drawn
      })
      if (process.env.CHECK_PACKED) {
        const dents = new Map<number, number>()
        for (let i = 0; i < ask.dents.length; i += 2) dents.set(ask.dents[i]!, ask.dents[i + 1]!)
        const soup = fractured(built!, ask.removed, dents, ask.wall, ask.roof, ask.surfaces)
        const geometry = new Geometry({ positions: soup.positions })
        geometry.computeNormals()
        const engine: Packable = pack({ positions: soup.positions, colors: soup.colors, normals: geometry.normals!, custom: soup.custom, uvs: soup.uvs })
        const [a, b] = [new Uint8Array(drawn.packed!), new Uint8Array(engine.packed!)]
        if (a.length !== b.length || a.some((v, i) => v !== b[i]) || JSON.stringify(drawn.bounds) !== JSON.stringify(geometry.bounds)) throw new Error('packed in Rust differs')
        checked++
      }
      return Promise.resolve(drawn)
    },
    heap: () => new Promise(() => {}),
    dispose: () => {},
  } as unknown as LookWorker
  damage.attach(key, tile)
  const glazing = new Glazing(new Debris())
  glazing.attach(key, tile, group, new Map())
  console.log(`world ${world.halfExtent * 2} m, building ${index} of tile ${col},${row}: ${tile.buildings[index]?.look ? 'with a look' : 'no look'}`)

  const removed = new Set<number>()
  const smoke = { spawn: () => {} }
  const effects = { dust: () => {} } as never
  const near = new Vector3(0, 0, 0)
  for (const cut of cuts) {
    const point = cut.point.map((v) => v / 100) as [number, number, number]
    time('BuildingDamage.carve', () => damage.carve(key, index, cut.blasted, cut.fell, point, true))
    for (const cell of [...cut.blasted, ...cut.fell]) removed.add(cell)
    time('Glazing.holed', () => glazing.holed(key, index, removed, true))
    time('collider (WASM carveBuilding)', () => {
      sim.carveBuilding(col, row, index, Uint32Array.from(removed))
      sim.refresh()
    })
    // A frame's worth of falling, and the heap once it is due.
    time('BuildingDamage.update (frame)', () => damage.update(1 / 60, effects, near, smoke))
    time('BuildingDamage.update (heap due)', () => damage.update(1.2, effects, near, smoke))
    // The worker's answer comes back, and the next frame sends what changed meanwhile.
    await new Promise((r) => setTimeout(r, 0))
    time('BuildingDamage.update (frame)', () => damage.update(1 / 60, effects, near, smoke))
    await new Promise((r) => setTimeout(r, 0))
  }
  // What the look worker spends on one redraw, at the end.
  const shell = shellOf(tile, index)!
  const range = tile.buildings[index]!.look!
  const rgb = (hex: number) => {
    const c = Color.hex(hex)
    return [c.r, c.g, c.b] as const
  }
  const { wall, roof } = buildingColors(tile, index, 0)
  for (let i = 0; i < 3; i++) time('lookFracture (worker)', () => lookFracture(tile.look!, range, shell, removed, new Map(), rgb(wall), rgb(roof), buildingSurfaces(tile, index, 0)))

  if (process.env.BENCH_DUMP && source) {
    const { slice, shell } = source as LookSource
    const list = (a: ArrayLike<number>) => Array.from(a)
    const dump = {
      vertices: list(slice.look.vertices),
      triangles: list(slice.look.triangles),
      range: { walls: slice.range.walls, roof: slice.range.roof, kind: slice.range.kind, front: slice.range.front, footprint: list(slice.range.footprint), yards: list(slice.range.yards), inside: list(slice.range.inside) },
      shell: { origin: list(shell.origin), dims: list(shell.dims), solid: list(shell.solid), roof: list(shell.roof) },
      asks: (asked as LookAsk[]).map((a) => ({ removed: list(a.removed), dents: list(a.dents), wall: a.wall, roof: a.roof, surfaces: a.surfaces, sections: a.sections.map((s) => ({ cells: list(s.cells), pivot: s.pivot })) })),
    }
    writeFileSync(process.env.BENCH_DUMP, JSON.stringify(dump))
    console.log(`wrote ${asked.length} asks to ${process.env.BENCH_DUMP}`)
  }
  if (checked) console.log(`packed in Rust as in the engine, to the byte: ${checked} redraws`)
  const summary = (values: number[]) => {
    const sorted = [...values].sort((a, b) => a - b)
    const total = values.reduce((a, b) => a + b, 0)
    return `avg ${(total / values.length).toFixed(2)} ms, median ${sorted[sorted.length >> 1]!.toFixed(2)}, worst ${sorted[sorted.length - 1]!.toFixed(2)} (${values.length} calls)`
  }
  for (const [stage, values] of Object.entries(stages)) console.log(`${stage.padEnd(36)} ${summary(values)}`)
})
