import type { Node } from '@ragnarok/engine'
import { loadSurface, plainSurface } from './baked'
import { boxCustom } from './camo'
import { TankModel, boxPaint, parseTankAsset, type TankLayout } from './tank'
import { KIND_STRV122, STRV122_RIDE_HEIGHT, STRV122_TRACK_HALF, STRV122_WHEEL_RADIUS } from '@/sim/consts'
import { assetUrl } from '@/assets'

export const STRV122_MODEL_URL = assetUrl('models/strv122.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_strv122.py). */
const WHEEL_RADIUS = 0.36
/** What its surface is baked into: plain until it has loaded. */
export const STRV122_SURFACE = plainSurface()
/** Its camo and its gun's slide are its kind's look (`looks.ts`). */
const LAYOUT: TankLayout = { kind: KIND_STRV122, wheelRadius: WHEEL_RADIUS, trackHalf: STRV122_TRACK_HALF, surface: STRV122_SURFACE, settled: STRV122_WHEEL_RADIUS - STRV122_RIDE_HEIGHT }

let asset: Node | null = null

/** Parses `strv122.glb` (built by `tools/vehicles/build_strv122.py`) for every `Strv122Model` to share. */
export async function parseStrv122Model(data: ArrayBuffer) {
  asset = await parseTankAsset(data, undefined, STRV122_SURFACE)
  // Its uvs are the baked surface's, so the camo's go beside them.
  boxPaint(asset, boxCustom)
}

export async function loadStrv122Model(url = STRV122_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseStrv122Model(await response.arrayBuffer())
  void loadSurface('strv122', STRV122_SURFACE)
}

/**
 * The Strv 122: a Leopard 2 with the Swedish wedge of add-on armour on its turret, a `TankModel` with seven
 * road wheels a side, a long 120 mm smoothbore and the Strv 104's machine gun on the loader's hatch.
 */
export class Strv122Model extends TankModel {
  constructor(id: number) {
    super(id, asset, LAYOUT)
  }
}
