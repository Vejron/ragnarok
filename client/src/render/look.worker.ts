/// <reference lib="webworker" />
import { Shell } from '@/sim/carve'
import init, { grain_pixels, wall_pixels, type HurtBuilding } from '@/sim/wasm/sim'
import type { RubbleMemo } from './shards'
import { hurtBuilding } from './hurtlook'
import { drawLook, heapRubble } from './lookjobs'
import { transferablesOf, type LookReply, type LookRequest, type LookSource } from './lookworker'
import { pack } from './packing'
import type { Pixels } from './terrainmesh'

/*
 * Draws hurt buildings with a look off the main thread (`LookWorker`). Each building is told once
 * and kept: its own walls and roof and its cells, and the mounds of its rubble heap. A request is
 * what is gone from it now; the answer is its redraw and the sections that fell with it
 * (`drawLook`), or its heap (`heapRubble`), handed back without a copy.
 */

declare const self: DedicatedWorkerGlobalScope

const buildings = new Map<string, { hurt: HurtBuilding; shell: Shell; mounds: RubbleMemo }>()
/** The WebAssembly module the buildings are redrawn with, loaded once; every request waits for it. */
const ready = init()

void ready.then(() => {
  const picture = (turf: boolean): Pixels => {
    const data = grain_pixels(turf)
    const side = Math.sqrt(data.length / 4)
    return { data, width: side, height: side }
  }
  const [turf, soil] = [picture(true), picture(false)]
  self.postMessage({ kind: 'grain', turf, soil } satisfies LookReply, [turf.data.buffer, soil.data.buffer])
  const data = wall_pixels()
  const layers = data.length / (turf.width * turf.height * 4)
  self.postMessage({ kind: 'walls', pictures: { data, width: turf.width, height: turf.height, layers } } satisfies LookReply, [data.buffer])
})

/** Building `name` as the worker keeps it, told it once: the Rust's hurt building, kept until the worker goes, and its cells. */
function tell(name: string, source: LookSource) {
  buildings.get(name)?.hurt.free()
  buildings.set(name, { hurt: hurtBuilding(source.slice, source.shell), shell: Shell.ofFlags(source.shell), mounds: new Map() })
}

self.onmessage = async (event: MessageEvent<LookRequest>) => {
  const request = event.data
  try {
    await ready
    if (request.source) tell(request.building, request.source)
    const building = buildings.get(request.building)
    if (!building) throw new Error(`look worker: building ${request.building} was never told`)
    if (request.kind === 'heap') {
      // Packed here, so the main thread only copies it to the GPU.
      const heap = pack(heapRubble(building.shell, request.ask, building.mounds))
      const reply: LookReply = { kind: 'heaped', id: request.id, ...heap }
      self.postMessage(reply, transferablesOf(heap))
      return
    }
    const drawn = drawLook(building.hurt, request.ask)
    pack(drawn)
    for (const section of drawn.sections) pack(section)
    const reply: LookReply = { kind: 'drawn', id: request.id, ...drawn }
    self.postMessage(reply, transferablesOf(drawn))
  } catch (error) {
    const reply: LookReply = { kind: 'failed', id: request.id, message: error instanceof Error ? error.message : String(error) }
    self.postMessage(reply)
  }
}
