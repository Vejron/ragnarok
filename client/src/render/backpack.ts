import { Group, Mesh, ringGeometry, Material, type Node } from '@ragnarok/engine'
import { ModelFile } from './models'
import { lyingOf, type Lying } from './looks'
import { KIND_BACKPACK } from '@/net/codec'

/** The Intinor Compact Backpack (GAME-MODES.md#the-backpack): a dark grey pack with an orange stripe and six modem antennas on top. */

/** The pack's stripe, which the ring under it lying about wears too. */
const STRIPE = 0xff8c00

/**
 * `backpack.glb` (built by `tools/vehicles/build_prizes.py`): the pack as worn, 0.36 m wide, 0.46 m tall
 * and 0.18 m deep, its straps' side towards -Z (against the back of a soldier facing -Z), with its bottom
 * at the origin.
 */
export const BACKPACK_MODEL = new ModelFile('backpack')

export const buildBackpack = (): Node => BACKPACK_MODEL.clone()

/** Bob and spin of the backpack lying about, so it catches the eye, metres and radians a second. */
const BOB = 0.08
const SPIN = 1.2

/**
 * The backpack lying on the ground, raised and larger than worn as its kind's `Lying` says, with a pulsing
 * ring under it; or, given another `build`, ring colour and `Lying`, any prize that lies about the same way
 * (a delivery's parcel, `render/parcel.ts`).
 */
export class LyingBackpacks {
  readonly root = new Group()
  private readonly placed = new Map<number, { group: Group; ring: Mesh }>()
  private readonly ring = ringGeometry(0.55, 0.75, 28)
  private readonly ringMaterial: Material

  constructor(private readonly build: () => Node = buildBackpack, ring = STRIPE, private readonly lying: Lying = lyingOf(KIND_BACKPACK)) {
    this.ringMaterial = new Material({ color: ring, lit: false, blend: 'alpha', opacity: 0.6, side: 'double' })
  }

  /** Makes the drawn set exactly `lying`: where each lies, its feet. */
  set(lying: readonly { id: number; x: number; y: number; z: number }[], seconds: number) {
    const listed = new Set<number>()
    for (const { id, x, y, z } of lying) {
      listed.add(id)
      let p = this.placed.get(id)
      if (!p) {
        const group = new Group()
        const model = this.build()
        model.scale.setScalar(this.lying.scale)
        group.add(model)
        const ring = new Mesh(this.ring, this.ringMaterial)
        ring.rotation.x = -Math.PI / 2
        this.root.add(ring)
        this.root.add(group)
        p = { group, ring }
        this.placed.set(id, p)
      }
      p.group.position.set(x, y + this.lying.lift + Math.sin(seconds * 2) * BOB, z)
      p.group.rotation.y = seconds * SPIN
      p.ring.position.set(x, y + 0.04, z)
      p.ring.scale.setScalar(1 + 0.15 * Math.sin(seconds * 4))
    }
    for (const [id, p] of this.placed) {
      if (listed.has(id)) continue
      p.group.removeFromParent()
      p.ring.removeFromParent()
      this.placed.delete(id)
    }
  }

  clear() {
    this.set([], 0)
  }
}
