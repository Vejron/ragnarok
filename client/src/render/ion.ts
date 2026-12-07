import { Material, Mesh, cylinderGeometry, type Node } from '@ragnarok/engine'
import type { Arms, Turret } from '@/entities/units'
import { assetUrl } from '@/assets'
import { ION_GUN_CONVERGE, ION_GUN_PIVOTS, ION_HALF_EXTENTS } from '@/sim/consts'
import { parsePlaneAsset, PlaneModel } from './plane'

export const ION_MODEL_URL = assetUrl('models/ion.glb')

/** Paint handed out by vehicle id: greys from pale to slate, and one in dark blue-grey. */
const PAINTS = [0x8c9198, 0x6a727c, 0xaeb3b9, 0x4b5560] as const
/** Where the two engine ports glow at the back of the ball, in the hull frame, and how wide they are, metres. */
const PORTS: readonly (readonly [number, number, number])[] = [
  [-0.26, 0, ION_HALF_EXTENTS[2] - 0.02],
  [0.26, 0, ION_HALF_EXTENTS[2] - 0.02],
]
const PORT_RADIUS = 0.15
/** How quickly the glow comes up and dies away, per second. */
const GLOW_EASE = 4
let asset: Node | null = null

/** Parses `ion.glb` (built by `tools/vehicles/build_ion.py`) for every `IonModel` to share. */
export async function parseIonModel(data: ArrayBuffer) {
  asset = parsePlaneAsset(data)
}

export async function loadIonModel(url = ION_MODEL_URL) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`could not load ${url}: ${response.status}`)
  await parseIonModel(await response.arrayBuffer())
}

/**
 * The Ion: a ball cockpit between two dagger-shaped wings, a blaster at each of their four points. Its blasters
 * carry the triplane's gun names and it has nothing else of a plane's that moves, so it is drawn, armed and
 * flown from the cockpit as a `PlaneModel` is. Its two engine ports glow blue-white while someone flies it.
 */
export class IonModel extends PlaneModel {
  private readonly glowMaterial = new Material({ color: 0xbcd4ff, lit: false })
  private readonly ports: Mesh[]
  private glow = 0
  private last = performance.now()

  constructor(id: number) {
    // It has no bombs: the rack's place is at the first blaster, never used. Its blasters are toed in.
    super(id, { asset, paints: PAINTS, bombPivot: ION_GUN_PIVOTS[0], converge: ION_GUN_CONVERGE, blasters: true })
    const disc = cylinderGeometry(PORT_RADIUS, PORT_RADIUS, 0.02, 12)
    this.ports = PORTS.map((at) => {
      const port = new Mesh(disc, this.glowMaterial)
      port.position.set(...at)
      port.rotation.x = Math.PI / 2
      this.root.add(port)
      return port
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
    for (const port of this.ports) {
      port.visible = this.glow > 0.02
      port.scale.set(0.4 + 0.6 * this.glow, 1, 0.4 + 0.6 * this.glow)
    }
  }

  override dispose() {
    this.glowMaterial.dispose()
    super.dispose()
  }
}
