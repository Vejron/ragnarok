import wasm from './basis.generated.wasm?url'
import { openBasis } from './basis'
import type { UnpackAsk, UnpackReply } from './baked'

/*
 * Fetches and unpacks vehicles' baked surfaces off the main thread (`loadSurface`), and hands their
 * levels over without copying them.
 */

/** Fetched behind everything else: a vehicle is drawn without its surface until it is here. */
async function bytes(url: string): Promise<ArrayBuffer> {
  const response = await fetch(url, { priority: 'low' })
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  return response.arrayBuffer()
}

/** The transcoder, opened for the first surface. */
let basis: ReturnType<typeof openBasis> | null = null

self.onmessage = async ({ data }: MessageEvent<UnpackAsk>) => {
  let reply: UnpackReply
  try {
    const [normal, surface, unpack] = await Promise.all([bytes(data.normal), bytes(data.surface), (basis ??= bytes(wasm).then(openBasis))])
    reply = { normal: unpack(new Uint8Array(normal), data.blocks), surface: unpack(new Uint8Array(surface), data.blocks) }
  } catch (error) {
    // Should it be the transcoder that did not come, the next surface asks for it again.
    basis = null
    reply = { failed: String(error) }
  }
  const moved = 'failed' in reply ? [] : [...reply.normal.levels, ...reply.surface.levels].map((level) => level.buffer)
  ;(self as unknown as Worker).postMessage(reply, moved)
}
