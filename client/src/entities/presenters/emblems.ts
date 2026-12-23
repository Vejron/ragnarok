import { Mesh, Vector3, type Node } from '@ragnarok/engine'
import { FLAG_WRECKED } from '@/net/codec'
import { battleModel } from '@/render/battle'
import { emblemsOf } from '@/render/looks'
import type { Frame, Presenter } from '../presenter'
import type { Entity } from '../units'
import type { Sampled } from '../others'
import type { VehicleWorld, Vehicles } from './vehicles'

/** Emblems further than this from the eye are a pixel or two, and are not drawn, metres. */
const REACH = 300

/** Where `node` stands in the frame of `root`, which nothing between them turns at rest. */
function restOf(node: Node, root: Node): Vector3 {
  const at = new Vector3()
  for (let up: Node | null = node; up && up !== root; up = up.parent) at.add(up.position)
  return at
}

/**
 * The emblem of the army a vehicle belongs to (`side`, GAME-MODES.md#the-battle), on both its sides, where
 * `looks::emblems` lays it: on the hull, or on the turret or the wing it turns and comes off with. A wreck,
 * whose paint is burnt, has none.
 */
export class Emblems implements Presenter<Frame> {
  /** The discs on each vehicle, and whose they are. */
  private readonly worn = new Map<number, { team: number; discs: Mesh[] }>()

  constructor(private readonly world: Pick<VehicleWorld, 'fx'>, private readonly vehicles: Pick<Vehicles, 'model' | 'placed'>) {}

  wants(entity: Entity) {
    return entity.side !== undefined && ((entity.flags?.flags ?? 0) & FLAG_WRECKED) === 0
  }

  update(id: number, { entity }: Sampled) {
    const team = entity.side!.team
    let worn = this.worn.get(id)
    if (worn && worn.team !== team) {
      this.remove(id)
      worn = undefined
    }
    if (!worn) {
      const discs = this.paint(id, team)
      if (!discs) return
      worn = { team, discs }
      this.worn.set(id, worn)
    }
    const placed = this.vehicles.placed.get(id)
    const { camera } = this.world.fx()
    const near = placed !== undefined && Math.hypot(placed.x - camera.x, placed.y - camera.y, placed.z - camera.z) < REACH
    for (const disc of worn.discs) disc.visible = near
  }

  /** Lays the emblem of side `team` on vehicle `id`; null while it has no model to lay it on. */
  private paint(id: number, team: number): Mesh[] | null {
    const root = this.vehicles.model(id)?.root
    const kind = this.vehicles.placed.get(id)?.kind
    const battle = battleModel()
    const colours = battle?.sides.get(team)
    if (!root || kind === undefined || !battle || !colours) return null
    return emblemsOf(kind).flatMap(({ node, at, turn, size }) => {
      const on = node === null ? root : root.getObjectByName(node)
      if (!on) return []
      const disc = new Mesh(colours.emblem, battle.emblem)
      const rest = restOf(on, root)
      disc.position.set(at[0] - rest.x, at[1] - rest.y, at[2] - rest.z)
      disc.quaternion.set(...turn)
      disc.scale.setScalar(size)
      on.add(disc)
      return [disc]
    })
  }

  remove(id: number) {
    for (const disc of this.worn.get(id)?.discs ?? []) disc.removeFromParent()
    this.worn.delete(id)
  }
}
