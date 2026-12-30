import type { Node } from '@ragnarok/engine'
import { loadSurface, plainSurface } from './baked'
import { boxCustom } from './camo'
import { TankModel, boxPaint, parseTankAsset, type TankLayout } from './tank'
import { KIND_STRF, STRF_RIDE_HEIGHT, STRF_TRACK_HALF, STRF_WHEEL_RADIUS } from '@/sim/consts'
import { assetUrl } from '@/assets'

export const STRF_MODEL_URL = assetUrl('models/strf.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_strf.py). */
const WHEEL_RADIUS = 0.3
/** What its surface is baked into: plain until it has loaded. */
export const STRF_SURFACE = plainSurface()
/** Its camo and its gun's slide are its kind's look (`looks.ts`). */
const LAYOUT: TankLayout = { kind: KIND_STRF, wheelRadius: WHEEL_RADIUS, trackHalf: STRF_TRACK_HALF, surface: STRF_SURFACE, settled: STRF_WHEEL_RADIUS - STRF_RIDE_HEIGHT }

let asset: Node | null = null

/** Parses `strf.glb` (built by `tools/vehicles/build_strf.py`) for every `StrfModel` to share. */
export async function parseStrfModel(data: ArrayBuffer) {
  asset = await parseTankAsset(data, undefined, STRF_SURFACE)
  // Its uvs are the baked surface's, so the camo's go beside them.
  boxPaint(asset, boxCustom)
}

export async function loadStrfModel(url = STRF_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseStrfModel(await response.arrayBuffer())
  void loadSurface('strf', STRF_SURFACE)
}

/**
 * The Strf 90: a tracked infantry fighting vehicle, a `TankModel` with a smaller turret set forward
 * and a long thin autocannon. The troops in the back are sealed in and never shown.
 */
export class StrfModel extends TankModel {
  constructor(id: number) {
    super(id, asset, LAYOUT)
  }
}
