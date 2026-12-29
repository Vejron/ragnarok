/*
 * The trees' baked pictures, kept in the browser between loads (`impostor.worker.ts`): baking them takes
 * seconds, and they come out the same until the trees change.
 */

/** The browser's cache they are in, apart from the service worker's. */
const CACHE = 'trees'

/** FNV-1a over `parts`, as eight hex digits: what the pictures are made from, so any change of it is another name. */
export function nameOf(parts: Iterable<ArrayLike<number> | string | undefined>): string {
  let hash = 0x811c9dc5
  const mix = (word: number) => (hash = Math.imul(hash ^ word, 0x01000193))
  const float = new Float32Array(1)
  const bits = new Int32Array(float.buffer)
  for (const part of parts) {
    // What ends one part and begins the next is told apart too.
    mix(part?.length ?? -1)
    if (typeof part === 'string') for (let i = 0; i < part.length; i++) mix(part.charCodeAt(i))
    else if (part) {
      for (let i = 0; i < part.length; i++) {
        float[0] = part[i]!
        mix(bits[0]!)
      }
    }
  }
  return (hash >>> 0).toString(16).padStart(8, '0')
}

const addressOf = (name: string, picture: string) => `/kept/trees/${name}/${picture}`

/**
 * The bytes kept as `picture` of the bake `name`, or null if there are none, or not `length` of them. Every
 * failure of the browser's is a null: they are then baked.
 */
export async function keptPicture(name: string, picture: string, length: number): Promise<Uint8Array | null> {
  try {
    const found = await (await caches.open(CACHE)).match(addressOf(name, picture))
    if (!found?.body) return null
    const bytes = new Uint8Array(await new Response(found.body.pipeThrough(new DecompressionStream('gzip'))).arrayBuffer())
    return bytes.length === length ? bytes : null
  } catch {
    return null
  }
}

/** Keeps `pictures` of the bake `name`, compressed, and lets go of every other bake's. */
export async function keepPictures(name: string, pictures: Record<string, Blob>): Promise<void> {
  try {
    const cache = await caches.open(CACHE)
    for (const old of await cache.keys()) if (!old.url.includes(`/kept/trees/${name}/`)) await cache.delete(old)
    for (const [picture, blob] of Object.entries(pictures)) {
      await cache.put(addressOf(name, picture), new Response(blob.stream().pipeThrough(new CompressionStream('gzip'))))
    }
  } catch (error) {
    // No room, or no storage for this page: the next load bakes them again.
    console.warn('could not keep the trees\' pictures', error)
  }
}
