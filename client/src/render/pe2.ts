import type { Node } from '@ragnarok/engine'
import { assetUrl } from '@/assets'
import { KIND_PE2, PE2_BOMB_PIVOT, PE2_BOMBS, PE2_REAR_LENGTH } from '@/sim/consts'
import { loadSurface, plainSurface } from './baked'
import { MATTE, litMaterial } from './lit'
import { parsePaintedModel } from './models'
import { planeGlass, PlaneModel } from './plane'

export const PE2_MODEL_URL = assetUrl('models/pe2.glb')

/** What its surface is baked into: plain until it has loaded. */
export const PE2_SURFACE = plainSurface()
let asset: Node | null = null

/**
 * Parses `pe2.glb` (built by `tools/vehicles/build_pe2.py`) for every `Pe2Model` to share. Its `airframe` is painted
 * from the model's picture, matt, over its baked surface: they all wear the one camouflage.
 */
export async function parsePe2Model(data: ArrayBuffer) {
  asset = await parsePaintedModel(
    data,
    (source) => planeGlass(source) ?? (source.map ? litMaterial({ color: source.color, name: source.name, map: source.map, ...MATTE }) : null),
    { merge: true, surface: PE2_SURFACE },
  )
}

export async function loadPe2Model(url = PE2_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parsePe2Model(await response.arrayBuffer())
  void loadSurface('pe2', PE2_SURFACE)
}

/**
 * The Pe-2: its moving parts carry the triplane's names, with a propeller, a rudder and a leg on each side, so it is
 * drawn, armed and flown from the cockpit as a `PlaneModel` is. Its gunner's machine gun rests pointing astern, and
 * its wheels fold away into the engines' nacelles in flight, behind doors.
 */
export class Pe2Model extends PlaneModel {
  constructor(id: number) {
    super(id, { asset, kind: KIND_PE2, bombPivot: PE2_BOMB_PIVOT, bombs: PE2_BOMBS, ringLength: PE2_REAR_LENGTH, ringRest: Math.PI })
  }
}
