import type { Node } from '@ragnarok/engine'
import { SEAPLANE_BOMB_PIVOT, KIND_SEAPLANE } from '@/sim/consts'
import { parsePlaneAsset, PlaneModel } from './plane'
import { assetUrl } from '@/assets'

export const SEAPLANE_MODEL_URL = assetUrl('models/seaplane.glb')

let asset: Node | null = null

/** Parses `seaplane.glb` (built by `tools/vehicles/build_seaplane.py`) for every `SeaplaneModel` to share. */
export async function parseSeaplaneModel(data: ArrayBuffer) {
  asset = parsePlaneAsset(data)
}

export async function loadSeaplaneModel(url = SEAPLANE_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseSeaplaneModel(await response.arrayBuffer())
}

/**
 * The seaplane: a two-seat biplane on twin pontoons with small wheels beside them. Its moving parts carry
 * the names `PlaneModel` looks for (the propeller, the two cowling guns, the ring and its gun, the control
 * surfaces and the bombs), so it is drawn, armed and flown from the cockpit as one is.
 */
export class SeaplaneModel extends PlaneModel {
  constructor(id: number) {
    super(id, { asset, kind: KIND_SEAPLANE, bombPivot: SEAPLANE_BOMB_PIVOT })
  }
}
