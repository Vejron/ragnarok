import wasm from './basis.generated.wasm?url'
import { openBasis } from './basis'
import type { UnpackAsk, UnpackReply } from './baked'

/*
 * Fetches and unpacks a vehicle's baked surface off the main thread (`loadSurface`), and hands its
 * levels over without copying them.
 */

async function bytes(url: string): Promise<ArrayBuffer> {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  return response.arrayBuffer()
}

self.onmessage = async ({ data }: MessageEvent<UnpackAsk>) => {
  let reply: UnpackReply
  try {
    const [normal, surface, unpack] = await Promise.all([bytes(data.normal), bytes(data.surface), bytes(wasm).then(openBasis)])
    reply = { normal: unpack(new Uint8Array(normal), data.blocks), surface: unpack(new Uint8Array(surface), data.blocks) }
  } catch (error) {
    reply = { failed: String(error) }
  }
  const moved = 'failed' in reply ? [] : [...reply.normal.levels, ...reply.surface.levels].map((level) => level.buffer)
  ;(self as unknown as Worker).postMessage(reply, moved)
}
