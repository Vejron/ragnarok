import { InstancedMesh, Quaternion, Vector3, cylinderGeometry, mat4 } from '@ragnarok/engine'
import type { BasketChains } from '@/sim/chains'
import { DRAWN_BASKETS } from '@/sim/chains'
import { toonMaterial } from './toon'

/*
 * The chains of the disc golf baskets near the player, drawn: every chain is a run of straight links
 * between the points `BasketChains` gives, all the links of all the baskets one instanced mesh. The
 * instances are written again only in a frame where a chain moved or a basket came or went, so chains
 * hanging still cost a draw call and nothing else.
 */

const STEEL = 0xb4bbc0
/** A link's thickness, metres. */
const THICK = 0.011

export class ChainsView {
  readonly mesh: InstancedMesh
  private readonly matrix = mat4.create()
  private readonly up = new Vector3(0, 1, 0)
  private readonly along = new Vector3()
  private readonly turn = new Quaternion()

  constructor(private readonly chains: BasketChains) {
    // A link: a unit length along +Y from its foot at the origin, stretched to each span.
    const link = cylinderGeometry(THICK / 2, THICK / 2, 1, 5).translate(0, 0.5, 0)
    this.mesh = new InstancedMesh(link, toonMaterial({ color: STEEL }), DRAWN_BASKETS * chains.ropes * (chains.each - 1))
    this.mesh.count = 0
    this.mesh.frustumCulled = false
    this.mesh.castShadow = false
  }

  /** Brings the links up to where the chains are, if anything changed since the last frame. */
  update() {
    const chains = this.chains
    if (!chains.changed) return
    chains.changed = false
    const { ropes, each } = chains
    let count = 0
    for (const basket of chains.drawn) {
      const p = basket.points
      for (let rope = 0; rope < ropes; rope++) {
        for (let i = 0; i < each - 1; i++) {
          const a = (rope * each + i) * 3
          const b = a + 3
          this.along.set(p[b]! - p[a]!, p[b + 1]! - p[a + 1]!, p[b + 2]! - p[a + 2]!)
          const length = this.along.length()
          if (length < 1e-5) continue
          this.turn.setFromUnitVectors(this.up, this.along.multiplyScalar(1 / length))
          mat4.compose(this.matrix, p[a]!, p[a + 1]!, p[a + 2]!, this.turn.x, this.turn.y, this.turn.z, this.turn.w, 1, length, 1)
          this.mesh.setMatrixAt(count++, this.matrix)
        }
      }
    }
    this.mesh.count = count
    this.mesh.needsUpdate()
  }

  dispose() {
    this.mesh.removeFromParent()
  }
}
