import type { Node } from '@ragnarok/engine'
import { loadSurface, plainSurface } from './baked'
import { TankModel, parseTankAsset, type TankLayout } from './tank'
import { KIND_PBV, PBV_RIDE_HEIGHT, PBV_TRACK_HALF, PBV_WHEEL_RADIUS } from '@/sim/consts'
import { assetUrl } from '@/assets'

export const PBV_MODEL_URL = assetUrl('models/pbv.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_pbv.py). */
const WHEEL_RADIUS = 0.33
/** What its surface is baked into: plain until it has loaded. */
export const PBV_SURFACE = plainSurface()
/** Its coat and its gun's slide are its kind's look (`looks.ts`). */
const LAYOUT: TankLayout = { kind: KIND_PBV, wheelRadius: WHEEL_RADIUS, trackHalf: PBV_TRACK_HALF, surface: PBV_SURFACE, settled: PBV_WHEEL_RADIUS - PBV_RIDE_HEIGHT }

let asset: Node | null = null

/** Parses `pbv.glb` (built by `tools/vehicles/build_pbv.py`) for every `PbvModel` to share. */
export async function parsePbvModel(data: ArrayBuffer) {
  asset = await parseTankAsset(data, undefined, PBV_SURFACE)
}

export async function loadPbvModel(url = PBV_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parsePbvModel(await response.arrayBuffer())
  void loadSurface('pbv', PBV_SURFACE)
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
