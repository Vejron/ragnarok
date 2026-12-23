import type { Node } from '@ragnarok/engine'
import { assetUrl } from '@/assets'
import { KIND_SPITFIRE, SPITFIRE_BOMB_PIVOT, SPITFIRE_GUN_CONVERGE } from '@/sim/consts'
import { parsePaintedModel } from './models'
import { planeGlass, PlaneModel } from './plane'

export const SPITFIRE_MODEL_URL = assetUrl('models/spitfire.glb')

let asset: Node | null = null

/** Parses `spitfire.glb` (built by `tools/vehicles/build_spitfire.py`) for every `SpitfireModel` to share, painted by its picture. */
export async function parseSpitfireModel(data: ArrayBuffer) {
  asset = await parsePaintedModel(data, planeGlass, { merge: true })
}

export async function loadSpitfireModel(url = SPITFIRE_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseSpitfireModel(await response.arrayBuffer())
}

/**
 * The Spitfire: its moving parts carry the triplane's names, but for a ring gun, which it has not, so it is
 * drawn, armed and flown from the cockpit as a `PlaneModel` is. Its cannon are in its wings and toed in, and
 * its wheels fold away into them in flight.
 */
export class SpitfireModel extends PlaneModel {
  constructor(id: number) {
    super(id, { asset, kind: KIND_SPITFIRE, bombPivot: SPITFIRE_BOMB_PIVOT, converge: SPITFIRE_GUN_CONVERGE })
  }
}
