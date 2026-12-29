import type { Node } from '@ragnarok/engine'
import { assetUrl } from '@/assets'
import { KIND_CARGO_PLANE } from '@/sim/consts'
import { loadSurface, plainSurface } from './baked'
import { parsePictured, PlaneModel } from './plane'

export const CARGO_PLANE_MODEL_URL = assetUrl('models/cargo_plane.glb')

/** What its surface is baked into: plain until it has loaded. */
export const CARGO_PLANE_SURFACE = plainSurface()
let asset: Node | null = null

/** Parses `cargo_plane.glb` (built by `tools/vehicles/build_cargo_plane.py`) for every `CargoPlaneModel` to share. */
export async function parseCargoPlaneModel(data: ArrayBuffer) {
  asset = await parsePictured(data, CARGO_PLANE_SURFACE)
}

export async function loadCargoPlaneModel(url = CARGO_PLANE_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseCargoPlaneModel(await response.arrayBuffer())
  void loadSurface('cargo_plane', CARGO_PLANE_SURFACE)
}

/**
 * The transport plane: its moving parts carry the Pe-2's names, so it is drawn and flown from the cockpit as a
 * `PlaneModel` is. It has no guns and no bombs, but a ramp in its tail in two parts, which is as far open as the server says.
 */
export class CargoPlaneModel extends PlaneModel {
  constructor(id: number) {
    super(id, { asset, kind: KIND_CARGO_PLANE, bombPivot: [0, 0, 0], bombs: 0 })
  }
}
