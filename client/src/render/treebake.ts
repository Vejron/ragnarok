import { adoptLeafSpray } from './leafspray'
import type { ImpostorAtlas } from './impostors'
import { winter } from './season'
import { adoptTreeAtlas, bakeTreesHere, expectTreeAtlas } from './trees'

/** What the worker (`impostor.worker.ts`) is asked for: the trees' pictures of this season, kept under `sources` if that says anything. */
export interface BakeAsk {
  winter: boolean
  /** The hash of what the bake is written in (`__TREE_BAKE__`), empty where nothing is to be kept. */
  sources: string
}

/** What it answers: the leaves' picture as soon as it has it, and then the impostors' atlas. */
export type BakeReply = { kind: 'leaves'; spray: Uint8Array } | { kind: 'atlas'; atlas: ImpostorAtlas } | { kind: 'failed'; message: string }

/** The trees' pictures on their way from the worker. */
export interface TreeBake {
  /** Settles once trees can be built: the near ones are whole, and the far ones' impostors blank until `done`. */
  leaves: Promise<void>
  /** Settles once the impostors have their pictures. */
  done: Promise<void>
}

let running: TreeBake | null = null

/**
 * Has a worker of its own make the trees' pictures: the leaves', which every tree needs, and the impostors'
 * atlas, whose bake is seconds of work and which only trees further off are drawn by, so nothing waits for
 * it (PERFORMANCE.md#cold-start-load-benchmjs). The worker keeps both for the next load (`treekeep.ts`).
 * Where there are no workers (tests), or the worker fails, the trees are baked on this thread. Call it once
 * the season is known.
 */
export function bakeTreesAhead(): TreeBake {
  if (typeof Worker === 'undefined') return { leaves: Promise.resolve(), done: Promise.resolve() }
  if (running) return running
  expectTreeAtlas()
  let leavesHere = () => {}
  const leaves = new Promise<void>((resolve) => (leavesHere = resolve))
  const done = new Promise<void>((resolve) => {
    const worker = new Worker(new URL('./impostor.worker.ts', import.meta.url), { type: 'module', name: 'impostors' })
    const over = () => {
      running = null
      leavesHere()
      resolve()
    }
    const failed = (why: string) => {
      console.warn(`the trees' worker failed, baking them here: ${why}`)
      worker.terminate()
      bakeTreesHere()
      over()
    }
    worker.onmessage = ({ data }: MessageEvent<BakeReply>) => {
      if (data.kind === 'leaves') {
        adoptLeafSpray(data.spray)
        leavesHere()
      } else if (data.kind === 'atlas') {
        // The worker puts it away for the next load, and then ends by itself.
        adoptTreeAtlas(data.atlas)
        over()
      } else failed(data.message)
    }
    worker.onerror = (event) => failed(event.message)
    worker.postMessage({ winter, sources: __TREE_BAKE__ } satisfies BakeAsk)
  })
  running = { leaves, done }
  return running
}

/** Gets the impostors' atlas again, for a new graphics device: its pixels were let go once the old one had them. */
export function bakeTreesAgain() {
  if (typeof Worker === 'undefined') bakeTreesHere()
  else void bakeTreesAhead()
}
