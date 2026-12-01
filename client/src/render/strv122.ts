import type { Node } from '@ragnarok/engine'
import { TankModel, parseTankAsset, type TankLayout } from './tank'
import { STRV122_TRACK_HALF } from '@/sim/consts'
import { assetUrl } from '@/assets'

export const STRV122_MODEL_URL = assetUrl('models/strv122.glb')

/** Radius of the road wheels in the model (`WHEEL_RADIUS` in build_strv122.py). */
const WHEEL_RADIUS = 0.4
/**
 * Swedish splinter camo, base coat first: light green with NATO green and black in big angular patches,
 * then a darker green with the same two, and a winter-faded one.
 */
const PAINTS = [
  [0x6e8a4a, 0x4a5a30, 0x1f2220],
  [0x55683a, 0x7c8a58, 0x1f2220],
  [0x8a9070, 0x4a5a30, 0x2a2c28],
] as const
/**
 * The driver's head shows in the hatch at the front right of the hull's roof; the commander's gun is
 * worked by a soldier, so the gunner's head, in the turret's frame, is the loader's hatch on the left. The
 * 120 mm barrel kicks back a good way.
 */
const LAYOUT: TankLayout = { driverHead: [0.5, 0.82, -2.25], gunnerHead: [-0.55, 0.6, 0.1], wheelRadius: WHEEL_RADIUS, trackHalf: STRV122_TRACK_HALF, paints: PAINTS, recoilStroke: 0.4 }

let asset: Node | null = null

/** Parses `strv122.glb` (built by `tools/vehicles/build_strv122.py`) for every `Strv122Model` to share. */
export async function parseStrv122Model(data: ArrayBuffer) {
  asset = await parseTankAsset(data)
}

export async function loadStrv122Model(url = STRV122_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseStrv122Model(await response.arrayBuffer())
}

/**
 * The Strv 122: a Leopard 2 with the Swedish wedge of add-on armour on its turret, a `TankModel` with seven
 * road wheels a side, a long 120 mm smoothbore and a machine gun on the commander's hatch.
 */
export class Strv122Model extends TankModel {
  constructor(id: number) {
    super(id, asset, LAYOUT)
  }
}
