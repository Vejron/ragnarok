import type { ShellFlags } from '@/sim/carve'
import type { RGB } from './geom'
import { type Layers, setGrain, setWalls } from './grain'
import type { LookSlice, Surfaces } from './hurtlook'
import type { Pixels } from './terrainmesh'

/*
 * The main thread's side of the look worker (`look.worker.ts`), which redraws hurt buildings with a
 * look (`fractured` in `hurtlook.ts`) off the main thread: on a slow machine a big house took a tenth of a second
 * to redraw, and it is redrawn every time a round or a blast takes something out of it. The worker
 * is told each building once (its own walls and roof, and its cells), then only what is gone from it.
 */

/** One building, as the worker is told it: its own triangles of the look and what it is drawn from (`lookSlice`), and its cells. */
export interface LookSource {
  slice: LookSlice
  shell: ShellFlags
}

/** A section of wall or roof that lost its hold, to be cut out whole (`lookChunk`): its cells, and where it turns about (metres). */
export interface SectionAsk {
  cells: Uint32Array
  pivot: [number, number, number]
}

/**
 * What a redraw is asked for: what is gone from the building, and its colours and surfaces; and the
 * sections that fell with the cells just gone, cut out to fall in the frame the redraw shows their hole.
 */
export interface LookAsk {
  removed: Uint32Array
  /** Cell and damage taken, in pairs. */
  dents: Float64Array
  wall: RGB
  roof: RGB
  surfaces: Surfaces
  sections: SectionAsk[]
}

/** Heights of the ground round a building, metres: `nx` by `nz` samples `step` metres apart from `(x0, z0)`, row by row along x. */
export interface GroundGrid {
  x0: number
  z0: number
  step: number
  nx: number
  nz: number
  heights: Float32Array
}

/** What a heap of rubble is asked for: the cells gone from the building, the ground round it, and its colours. */
export interface HeapAsk {
  removed: Uint32Array
  ground: GroundGrid
  wall: RGB
  roof: RGB
}

/**
 * A mesh made in the worker, ready to be a `Geometry`: three numbers a corner, with its bounds; or, as
 * the worker hands it over, its vertices packed in the renderer's layout (`pack`) and the arrays empty.
 */
export interface PieceBuffers {
  positions: Float32Array
  colors: Float32Array
  normals: Float32Array
  bounds: { x: number; y: number; z: number; radius: number }
  packed?: ArrayBuffer
}

/** A section cut out to fall, about its pivot, with what its fall is measured by (`reach.ts`). */
export interface SectionBuffers extends PieceBuffers {
  corners: Float32Array
  thin: [number, number, number]
}

/** A redrawn building, ready to be a `Geometry`: three numbers a corner, four of `custom`; and the sections asked for, in order. */
export interface LookBuffers extends PieceBuffers {
  custom: Float32Array
  /** Two numbers a corner: a wall's two ends, for the boards over its corners (`LookSoup.uvs`). */
  uvs: Float32Array
  sections: SectionBuffers[]
}

export type LookRequest = { kind: 'draw'; id: number; building: string; source: LookSource | null; ask: LookAsk } | { kind: 'heap'; id: number; building: string; source: LookSource | null; ask: HeapAsk }

/** What the worker answers, and the ground's grain and the walls' patterns, which it makes unasked as it starts: it has nothing else to do while the world loads. */
export type LookReply = ({ kind: 'drawn'; id: number } & LookBuffers) | ({ kind: 'heaped'; id: number } & PieceBuffers) | { kind: 'failed'; id: number; message: string } | { kind: 'grain'; turf: Pixels; soil: Pixels } | { kind: 'walls'; pictures: Layers }

interface Waiting {
  resolve: (buffers: LookBuffers | PieceBuffers) => void
  reject: (error: Error) => void
}

/** The buffers of `buffers` that can be handed over without a copy. */
export function transferablesOf(buffers: PieceBuffers & { custom?: Float32Array; uvs?: Float32Array; sections?: SectionBuffers[] }): ArrayBuffer[] {
  const out = [buffers.positions.buffer, buffers.colors.buffer, buffers.normals.buffer] as ArrayBuffer[]
  if (buffers.custom) out.push(buffers.custom.buffer as ArrayBuffer)
  if (buffers.uvs) out.push(buffers.uvs.buffer as ArrayBuffer)
  if (buffers.packed) out.push(buffers.packed)
  for (const section of buffers.sections ?? []) out.push(...(transferablesOf(section) as ArrayBuffer[]), section.corners.buffer as ArrayBuffer)
  return out
}

export class LookWorker {
  private readonly worker: Worker
  private readonly pending = new Map<number, Waiting>()
  /** The buildings the worker has been told about. */
  private readonly known = new Set<string>()
  private nextId = 1

  /** Null where there are no workers (tests), and hurt buildings are redrawn on the main thread instead. */
  static create(): LookWorker | null {
    if (typeof Worker === 'undefined') return null
    return new LookWorker()
  }

  private constructor() {
    this.worker = new Worker(new URL('./look.worker.ts', import.meta.url), { type: 'module', name: 'looks' })
    this.worker.onmessage = (event: MessageEvent<LookReply>) => this.receive(event.data)
    this.worker.onerror = (event) => this.fail(new Error(`look worker: ${event.message}`))
  }

  /**
   * Building `building` (any name that stays its own) redrawn as `ask` has it. `source` is asked for
   * only the first time the worker hears of the building.
   */
  draw(building: string, source: () => LookSource, ask: LookAsk): Promise<LookBuffers> {
    const id = this.nextId++
    const told = this.known.has(building)
    this.known.add(building)
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as Waiting['resolve'], reject })
      const request: LookRequest = { kind: 'draw', id, building, source: told ? null : source(), ask }
      this.worker.postMessage(request, [ask.removed.buffer, ask.dents.buffer, ...ask.sections.map((s) => s.cells.buffer)])
    })
  }

  /** The rubble heaped round building `building` as `ask` has it (`rubbleSoup`); `source` as for `draw`. */
  heap(building: string, source: () => LookSource, ask: HeapAsk): Promise<PieceBuffers> {
    const id = this.nextId++
    const told = this.known.has(building)
    this.known.add(building)
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as Waiting['resolve'], reject })
      const request: LookRequest = { kind: 'heap', id, building, source: told ? null : source(), ask }
      this.worker.postMessage(request, [ask.removed.buffer, ask.ground.heights.buffer])
    })
  }

  dispose() {
    this.worker.terminate()
    this.fail(new Error('look worker disposed'))
  }

  private receive(reply: LookReply) {
    if (reply.kind === 'grain') {
      setGrain(reply.turf, reply.soil)
      return
    }
    if (reply.kind === 'walls') {
      setWalls(reply.pictures)
      return
    }
    const waiting = this.pending.get(reply.id)
    this.pending.delete(reply.id)
    if (reply.kind === 'failed') waiting?.reject(new Error(reply.message))
    else waiting?.resolve(reply)
  }

  private fail(error: Error) {
    for (const waiting of this.pending.values()) waiting.reject(error)
    this.pending.clear()
    // Whatever it knew is gone with it.
    this.known.clear()
  }
}
