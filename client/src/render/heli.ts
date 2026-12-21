import { type Node, Vector3 } from '@ragnarok/engine'
import { parsePaintedModel } from './models'
import { GLASSY, litMaterial } from './lit'
import { KIND_HELI } from '@/sim/consts'
import { RotorModel } from './rotor'
import { assetUrl } from '@/assets'
import { rotorOf, searchlightOf } from './looks'

export const HELI_MODEL_URL = assetUrl('models/heli.glb')

const GLASS_OPACITY = 0.45
/** Where the searchlight fixed under the nose is, how far ahead of it its beam starts, and how far it is dipped (`looks`). */
const LAMP = (() => {
  const searchlight = searchlightOf(KIND_HELI)
  if (!('nose' in searchlight)) throw new Error('the gunship has its searchlight fixed under its nose')
  return searchlight
})()
let asset: Node | null = null

/**
 * Parses `heli.glb` (built by `tools/vehicles/build_heli.py`) for every `HeliModel` to share. Its
 * materials become lit ones to match the rest of the scene; `camo`, the airframe, and `cabin`, its inside,
 * keep the pictures they are painted by, worn as they are, so every gunship looks the same.
 */
export async function parseHeliModel(data: ArrayBuffer) {
  asset = await parsePaintedModel(data, (source) => {
    if (source.name !== 'glass') return null
    return litMaterial({ color: source.color, name: source.name, blend: 'alpha', opacity: GLASS_OPACITY, depthWrite: false, ...GLASSY })
  }, { merge: true })
}

export async function loadHeliModel(url = HELI_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseHeliModel(await response.arrayBuffer())
}

/**
 * An MD 500 Defender: a glazed cabin for two side by side, skids, a rocket pod on each side, a five-blade
 * main rotor that spins up while someone sits in the pilot's seat, and a searchlight fixed under the nose.
 * The cabin's box is the physics hull; the boom, the pods and the rotor are bigger than it.
 */
export class HeliModel extends RotorModel {
  private readonly beam = { at: new Vector3(), direction: new Vector3() }

  constructor() {
    if (!asset) throw new Error('loadHeliModel() must finish before helicopters are created')
    super(asset.clone(), rotorOf(KIND_HELI))
  }

  /** From just ahead of the lamp under the nose, along it and dipped towards the ground ahead. */
  searchlight() {
    const { position, quaternion } = this.root
    const [x, y, z] = LAMP.nose
    this.beam.at.set(x, y, z - LAMP.ahead).applyQuaternion(quaternion)
    this.beam.at.x += position.x
    this.beam.at.y += position.y
    this.beam.at.z += position.z
    this.beam.direction.set(0, -LAMP.dip, -1).normalize().applyQuaternion(quaternion)
    return this.beam
  }
}
