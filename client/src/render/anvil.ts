import { Material, Mesh, cylinderGeometry, type Node } from '@ragnarok/engine'
import type { Arms, Turret } from '@/entities/units'
import { assetUrl } from '@/assets'
import { ANVIL_GUN_CONVERGE, ANVIL_POD_AT, ANVIL_POD_HALF, ANVIL_TORPEDO_PIVOTS, ANVIL_TURRET_LENGTH } from '@/sim/consts'
import { parsePlaneAsset, PlaneModel } from './plane'

export const ANVIL_MODEL_URL = assetUrl('models/anvil.glb')

/** Paint handed out by vehicle id: the Ion's greys, darker and warmer, and one in olive. */
const PAINTS = [0x7d8086, 0x5c636b, 0x9a9890, 0x5f6650] as const
/** Where the two engine nacelles glow at their backs, in the hull frame, and how wide the glow is, metres. */
const EXHAUSTS: readonly (readonly [number, number, number])[] = [
  [-ANVIL_POD_AT[0], ANVIL_POD_AT[1], ANVIL_POD_AT[2] + ANVIL_POD_HALF[2] + 0.02],
  [ANVIL_POD_AT[0], ANVIL_POD_AT[1], ANVIL_POD_AT[2] + ANVIL_POD_HALF[2] + 0.02],
]
const EXHAUST_RADIUS = 0.5
/** How quickly the glow comes up and dies away, per second. */
const GLOW_EASE = 3
let asset: Node | null = null

/** Parses `anvil.glb` (built by `tools/vehicles/build_anvil.py`) for every `AnvilModel` to share. */
export async function parseAnvilModel(data: ArrayBuffer) {
  asset = parsePlaneAsset(data)
}

export async function loadAnvilModel(url = ANVIL_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseAnvilModel(await response.arrayBuffer())
}

/**
 * The Anvil: a long armoured head and spine between two engine nacelles on a crossbar, two blasters in its
 * nose and twin blasters in a dome behind the canopy. Its nose blasters carry the triplane's gun names
 * and its dome its ring gun's (`turret`, `gun`), so it is drawn, armed and flown from the cockpit as a
 * `PlaneModel` is; every gun fires green bolts. Its torpedoes leave from under its nose and are drawn in
 * flight on their own. The backs of its nacelles glow blue-white while someone flies it.
 */
export class AnvilModel extends PlaneModel {
  private readonly glowMaterial = new Material({ color: 0xbcd4ff, lit: false })
  private readonly exhausts: Mesh[]
  private glow = 0
  private last = performance.now()

  constructor(id: number) {
    // Its rack is its torpedo tubes. Its nose blasters are toed in, and its dome's barrels are its ring gun.
    super(id, { asset, paints: PAINTS, bombPivot: ANVIL_TORPEDO_PIVOTS[0], converge: ANVIL_GUN_CONVERGE, ringLength: ANVIL_TURRET_LENGTH, blasters: true })
    const disc = cylinderGeometry(EXHAUST_RADIUS, EXHAUST_RADIUS, 0.02, 16)
    this.exhausts = EXHAUSTS.map((at) => {
      const exhaust = new Mesh(disc, this.glowMaterial)
      exhaust.position.set(...at)
      exhaust.rotation.x = Math.PI / 2
      this.root.add(exhaust)
      return exhaust
    })
  }

  override update(
    position: readonly [number, number, number],
    rotation: readonly [number, number, number, number],
    steer: number,
    seats: readonly number[],
    turret?: Turret | null,
    arms?: Arms | null,
  ) {
    super.update(position, rotation, steer, seats, turret, arms)
    const now = performance.now()
    const dt = Math.min(0.1, (now - this.last) / 1000)
    this.last = now
    const running = (seats[0] ?? 0) !== 0 ? 1 : 0
    this.glow += (running - this.glow) * Math.min(1, GLOW_EASE * dt)
    for (const exhaust of this.exhausts) {
      exhaust.visible = this.glow > 0.02
      exhaust.scale.set(0.4 + 0.6 * this.glow, 1, 0.4 + 0.6 * this.glow)
    }
  }

  override dispose() {
    this.glowMaterial.dispose()
    super.dispose()
  }
}
