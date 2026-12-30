import type { Node } from '@ragnarok/engine'
import { loadSurface, plainSurface } from './baked'
import { boxCustom } from './camo'
import { TankModel, boxPaint, parseTankAsset, type TankLayout } from './tank'
import { KIND_STRV, STRV_RIDE_HEIGHT, STRV_TRACK_HALF, STRV_WHEEL_RADIUS } from '@/sim/consts'
import { assetUrl } from '@/assets'

export const STRV_MODEL_URL = assetUrl('models/strvs.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_strvs.py). */
const WHEEL_RADIUS = 0.4
/** What its surface is baked into: plain until it has loaded. */
export const STRV_SURFACE = plainSurface()
/** Its camo and its gun's slide are its kind's look (`looks.ts`). */
const LAYOUT: TankLayout = { kind: KIND_STRV, wheelRadius: WHEEL_RADIUS, trackHalf: STRV_TRACK_HALF, surface: STRV_SURFACE, settled: STRV_WHEEL_RADIUS - STRV_RIDE_HEIGHT }

let asset: Node | null = null

/** Parses `strvs.glb` (built by `tools/vehicles/build_strvs.py`) for every `StrvModel` to share. */
export async function parseStrvModel(data: ArrayBuffer) {
  asset = await parseTankAsset(data, undefined, STRV_SURFACE)
  // Its uvs are the baked surface's, so the camo's go beside them.
  boxPaint(asset, boxCustom)
}

export async function loadStrvModel(url = STRV_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseStrvModel(await response.arrayBuffer())
  void loadSurface('strvs', STRV_SURFACE)
}

/**
 * The Strv S: a turretless tank shaped as the Stridsvagn 103, with its gun fixed in the hull. It is a `TankModel` with
 * no turret node: the gun node nods, and the whole tank turns to aim sideways. The one head shown is
 * the driver's, who also fires.
 */
export class StrvModel extends TankModel {
  constructor(id: number) {
    super(id, asset, LAYOUT)
  }
}
