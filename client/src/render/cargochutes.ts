import { Mesh, type Node } from '@ragnarok/engine'
import { HEAP, PART, SLING } from '@/sim/layout/cluster.generated'
import { Clusters } from '@/sim/wasm/sim'
import { ModelFile, parseModel, plainMaterial } from './models'

/** The model of one canopy (`tools/vehicles/build_cargo_chute.py`): a node for each stage it fills through, each stage's lines, the heap on the ground, and the straps they all hang the vehicle by. */
export const CARGO_CHUTE_MODEL = new ModelFile('cargo_chute', (data) => parseModel(data, plainMaterial, { merge: true }))

/** The lines are a pixel or less beyond this, and not drawn, metres. */
const LINES_RANGE = 220

/** One part of a vehicle's canopies, drawn as any of the parts of the model. */
interface Drawn {
  root: Node
  parts: Node[]
  lines: (Node | null)[]
}

/**
 * The canopies vehicles dropped from an aeroplane come down under (VEHICLES.md#dropped-by-parachute), which the WASM
 * moves (`client_core::cluster`): told each frame which vehicles hang from theirs, it says what is drawn of them all,
 * those left behind on the ground among them.
 */
export class CargoChutes {
  /** Made when the first is seen, the WASM being up by then. */
  private clusters: Clusters | null = null
  /** As many models as have been needed at once; those not needed this frame are hidden. */
  private readonly drawn: Drawn[] = []

  /** Drawn under `parent`, which is not moved. `at` is the ground's height, NaN where it is not loaded. */
  constructor(private readonly parent: Node, private readonly ground: { at(x: number, z: number): number }) {}

  /** Vehicle `id` hangs this frame from canopies filled so far, 0 to 1, with its middle at `position`. */
  hang(id: number, [x, y, z]: readonly [number, number, number], [qx, qy, qz, qw]: readonly [number, number, number, number], fill: number) {
    this.clusters ??= new Clusters()
    this.clusters.hang(id, new Float64Array([x, y, z, qx, qy, qz, qw]), fill)
  }

  /** Draws them all, `dt` seconds on, as seen from `eye`. */
  frame(dt: number, eye: { x: number; y: number; z: number }) {
    if (!this.clusters) return
    const parts = this.clusters.frame(dt, this.ground)
    const count = CARGO_CHUTE_MODEL.loaded ? parts.length / PART : 0
    while (this.drawn.length < count) this.drawn.push(this.made())
    this.drawn.forEach(({ root, parts: nodes, lines }, n) => {
      root.visible = n < count
      if (n >= count) return
      const [part, x, y, z, qx, qy, qz, qw, scale] = parts.subarray(n * PART, (n + 1) * PART) as unknown as [number, number, number, number, number, number, number, number, number]
      root.position.set(x, y, z)
      root.quaternion.set(qx, qy, qz, qw)
      root.scale.setScalar(scale)
      const near = Math.hypot(x - eye.x, y - eye.y, z - eye.z) < LINES_RANGE
      nodes.forEach((node, index) => { node.visible = index === part })
      lines.forEach((node, index) => { if (node) node.visible = near && index === part })
    })
  }

  private made(): Drawn {
    const root = CARGO_CHUTE_MODEL.clone()
    const named = (name: string) => root.getObjectByName(name)!
    const stages = Array.from({ length: HEAP }, (_, stage) => stage)
    const parts = [...stages.map((stage) => named(`stage_${stage}`)), named('heap'), named('sling')]
    const lines = stages.map((stage) => named(`lines_${stage}`))
    // A line's shadow is thinner than the shadows are drawn.
    for (const thin of [...lines, parts[SLING]!]) thin.traverse((node) => { if (node instanceof Mesh) node.castShadow = false })
    this.parent.add(root)
    return { root, parts, lines }
  }

  dispose() {
    for (const { root } of this.drawn) root.removeFromParent()
    this.drawn.length = 0
    this.clusters?.free()
    this.clusters = null
  }
}
