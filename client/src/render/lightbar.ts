import { Color, Material, Mesh, type Node, Vector3 } from '@ragnarok/engine'

/** A lens of a light bar while it flashes: bright blue and unlit, so it shows lit by night and by day. */
const BEACON_LIT = new Material({ color: Color.hex(0x5a9cff), name: 'beacon_lit', lit: false })

/** A lens of a model as drawn: its meshes with what each is drawn with when dark, and its middle in the model's frame. */
export interface Lens {
  meshes: { mesh: Mesh; dark: Material }[]
  at: Vector3
}

/** The meshes under `lens` and where it is, for swapping its look while it is lit. */
export function lensOf(lens: Node): Lens {
  const meshes: Lens['meshes'] = []
  lens.traverse((node) => {
    if (node instanceof Mesh) meshes.push({ mesh: node, dark: node.material })
  })
  return { meshes, at: new Vector3(lens.position.x, lens.position.y, lens.position.z) }
}

/** A model whose beacons flash while its siren sounds (`Beacons`): a police car's, an ambulance's or the police helicopter's. */
export interface Flasher {
  readonly root: Node
  /** Whether it has two lenses to flash. */
  readonly hasBeacons: boolean
  /**
   * Shows lens `lit` alight (0 the left, 1 the right) and the other dark, or both dark for null.
   * Returns where the lit lens is in the world, where the model was last placed: null with none lit.
   */
  flash(lit: 0 | 1 | null): Vector3 | null
}

/**
 * A model's pair of beacons, the left (`beacon_L`) then the right (`beacon_R`), found by name in its
 * model; empty for a model without them.
 */
export class LightBar {
  private readonly lenses: Lens[] = []
  private readonly at = new Vector3()

  constructor(model: Node) {
    for (const name of ['beacon_L', 'beacon_R']) {
      const lens = model.getObjectByName(name)
      if (lens) this.lenses.push(lensOf(lens))
    }
  }

  /** Whether it has both lenses. */
  get complete(): boolean {
    return this.lenses.length === 2
  }

  /** As `Flasher.flash`, for a model placed at `root`. The vector is reused by the next call. */
  flash(lit: 0 | 1 | null, root: Node): Vector3 | null {
    this.lenses.forEach((lens, side) => {
      for (const { mesh, dark } of lens.meshes) mesh.material = side === lit ? BEACON_LIT : dark
    })
    const lens = lit === null ? undefined : this.lenses[lit]
    if (!lens) return null
    return this.at.copy(lens.at).applyQuaternion(root.quaternion).add(root.position)
  }
}
