import hashes from 'virtual:assets'

const BASE: string = import.meta.env?.BASE_URL ?? '/'

/**
 * Where a model, sound or song under `public/` is fetched from, e.g. `assetUrl('models/tank.glb')`: its
 * address with its content's hash in the query, so the address names the content and the server and
 * the service worker keep it for good (PERFORMANCE.md#cold-start-load-benchmjs). A file the build did not find is asked for bare.
 */
export function assetUrl(path: string): string {
  const hash = hashes[path]
  return hash ? `${BASE}${path}?h=${hash}` : `${BASE}${path}`
}
