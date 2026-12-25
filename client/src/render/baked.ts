import { readsBlocks, Texture, type LevelData } from '@ragnarok/engine'
import { assetUrl } from '@/assets'
import type { Surface } from './models'

/** What the worker (`basis.worker.ts`) is asked for: a surface's two files, as BC5 `blocks` or plain texels. */
export interface UnpackAsk {
  /** Whole addresses: the worker's own is not the page's. */
  normal: string
  surface: string
  blocks: boolean
}

export type UnpackReply = { normal: LevelData; surface: LevelData } | { failed: string }

/** One texel of a two-channel picture. */
const texel = (red: number, green: number): LevelData => ({ format: 'rg8unorm', levels: [Uint8Array.of(red, green)], width: 1, height: 1 })

/** A surface with nothing baked into it: flat, open to the sky and satin, until its pictures are here (`loadSurface`). */
export function plainSurface(): Surface {
  const params = { srgb: false, anisotropy: 4 }
  return { normal: new Texture(texel(128, 128), params), surface: new Texture(texel(255, 150), params) }
}

/** Gives a surface its pictures: everything drawn with it shows them from its next frame. */
export function adoptSurface(to: Surface, normal: LevelData, surface: LevelData) {
  to.normal.source = normal
  to.surface.source = surface
  to.normal.needsUpdate()
  to.surface.needsUpdate()
}

/**
 * Fetches the surface baked for `models/<name>.glb` (`tools/vehicles/surface.py`) and gives it to `to`.
 * It is unpacked in a worker of its own, so nothing waits for it: a vehicle is drawn plain until then,
 * and stays so if it cannot be read or there are no workers (tests).
 */
export async function loadSurface(name: string, to: Surface): Promise<void> {
  if (typeof Worker === 'undefined') return
  const whole = (path: string) => new URL(assetUrl(path), location.href).href
  const ask: UnpackAsk = { normal: whole(`models/${name}.normal.ktx2`), surface: whole(`models/${name}.surface.ktx2`), blocks: await readsBlocks() }
  const worker = new Worker(new URL('./basis.worker.ts', import.meta.url), { type: 'module', name: 'surfaces' })
  const reply = await new Promise<UnpackReply>((resolve) => {
    worker.onmessage = (event: MessageEvent<UnpackReply>) => resolve(event.data)
    worker.onerror = (event) => resolve({ failed: event.message })
    worker.postMessage(ask)
  })
  worker.terminate()
  if ('failed' in reply) console.warn(`${name}'s surface did not load: ${reply.failed}`)
  else adoptSurface(to, reply.normal, reply.surface)
}
