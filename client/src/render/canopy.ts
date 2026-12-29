import { Color, Mesh, type Node } from '@ragnarok/engine'
import { FIGURE, litMaterial } from './lit'
import { ModelFile, parseModel, plainMaterial } from './models'
import { NEWS_CANOPY, NEWS_CANOPY_AT, NEWS_CANOPY_SCALE, NEWS_CANOPY_TURN } from './people'
import { animationFocus } from './character'

/** The parachute's model (`tools/vehicles/build_parachute.py`), a node for each stage it fills through, each stage's lines, and the heap on the ground. */
export const CANOPY_MODEL = new ModelFile('parachute', (data) => parseModel(data, plainMaterial, { merge: true }))

/** The lines are a pixel or less beyond this, and not drawn, metres. */
const LINES_RANGE = 120
/** The cloth in its owner's colour, one material for them all: each mesh is tinted. */
const PAINTED = litMaterial({ color: 0xffffff, name: 'paint', ...FIGURE })

/**
 * The parachute over a soldier or an ape (SOLDIER.md#falling-and-the-parachute), which the WASM moves
 * (`client_core::figure::canopy`): the part of it that is drawn, where it says. It is a thing of the world and
 * not of the body, since it is left behind when it is cut away or landed under.
 */
export class Canopy {
  private root: Node | null = null
  /** The stages in order, and after them the heap; and the lines of each stage. */
  private readonly parts: Node[] = []
  private readonly lines: Node[] = []
  private readonly painted: Mesh[] = []
  private readonly color = new Color()

  /** Drawn under `parent`, which is not moved, in the owner's colour `hex`. */
  constructor(private readonly parent: Node, hex: number) {
    this.color.setHex(hex)
  }

  setColor(hex: number) {
    this.color.setHex(hex)
    this.dye()
  }

  private dye() {
    for (const { tint } of this.painted) tint.set([this.color.r, this.color.g, this.color.b])
  }

  /** The model, made the first time it is drawn. */
  private made(): Node {
    if (this.root) return this.root
    const root = CANOPY_MODEL.clone()
    const named = (name: string) => root.getObjectByName(name)!
    for (let stage = 0; root.getObjectByName(`stage_${stage}`); stage++) {
      this.parts.push(named(`stage_${stage}`))
      this.lines.push(named(`lines_${stage}`))
    }
    this.parts.push(named('heap'))
    root.traverse((node) => {
      if (!(node instanceof Mesh)) return
      if (node.material.name === 'paint') {
        node.material = PAINTED
        this.painted.push(node)
      }
    })
    // A line's shadow is thinner than the shadows are drawn.
    for (const lines of this.lines) lines.traverse((node) => { if (node instanceof Mesh) node.castShadow = false })
    this.dye()
    this.parent.add(root)
    return (this.root = root)
  }

  /** Draws it as the WASM's `news` of its owner has it now. */
  show(news: ArrayLike<number>) {
    const part = news[NEWS_CANOPY]!
    if (part < 0 || (!this.root && !CANOPY_MODEL.loaded)) {
      if (this.root) this.root.visible = false
      return
    }
    const root = this.made()
    root.visible = true
    root.position.set(news[NEWS_CANOPY_AT]!, news[NEWS_CANOPY_AT + 1]!, news[NEWS_CANOPY_AT + 2]!)
    root.quaternion.set(news[NEWS_CANOPY_TURN]!, news[NEWS_CANOPY_TURN + 1]!, news[NEWS_CANOPY_TURN + 2]!, news[NEWS_CANOPY_TURN + 3]!)
    root.scale.setScalar(news[NEWS_CANOPY_SCALE]!)
    const p = root.position
    const near = Math.hypot(p.x - animationFocus.x, p.y - animationFocus.y, p.z - animationFocus.z) / animationFocus.zoom < LINES_RANGE
    this.parts.forEach((node, index) => { node.visible = index === part })
    this.lines.forEach((node, index) => { node.visible = near && index === part })
  }

  dispose() {
    this.root?.removeFromParent()
    this.root = null
  }
}
