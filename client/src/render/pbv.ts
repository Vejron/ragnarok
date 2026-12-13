import type { Node } from '@ragnarok/engine'
import { TankModel, parseTankAsset, type TankLayout } from './tank'
import { KIND_PBV, PBV_TRACK_HALF } from '@/sim/consts'
import { assetUrl } from '@/assets'

export const PBV_MODEL_URL = assetUrl('models/pbv.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_pbv.py). */
const WHEEL_RADIUS = 0.33
/** Its camo, its gun's slide and its crew's heads are its kind's look (`looks.ts`). */
const LAYOUT: TankLayout = { kind: KIND_PBV, wheelRadius: WHEEL_RADIUS, trackHalf: PBV_TRACK_HALF }

let asset: Node | null = null

/** Parses `pbv.glb` (built by `tools/vehicles/build_pbv.py`) for every `PbvModel` to share. */
export async function parsePbvModel(data: ArrayBuffer) {
  asset = await parseTankAsset(data)
}

export async function loadPbvModel(url = PBV_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parsePbvModel(await response.arrayBuffer())
}

/**
 * The Pbv 302: an amphibious tracked troop carrier, a `TankModel` with a small turret at the front left
 * and a thin 20 mm gun. The troops in the back are sealed in and never shown.
 */
export class PbvModel extends TankModel {
  constructor(id: number) {
    super(id, asset, LAYOUT)
  }
}
