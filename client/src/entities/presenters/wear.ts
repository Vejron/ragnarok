import { Vector3, type Node } from '@ragnarok/engine'
import { DAMAGE_TURRET, FLAG_WRECKED, TURRET_GONE } from '@/net/codec'
import { GONE, PART_ENGINE, PART_LEG_LEFT, PART_LEG_RIGHT, PART_TAIL_ROTOR, PART_WING_LEFT, PART_WING_RIGHT, partState } from '@/sim/armor'
import { vehicleDef } from '@/sim/vehicles'
import { CarModel } from '@/render/car'
import { PlaneModel } from '@/render/plane'
import { RotorModel } from '@/render/rotor'
import { TankModel } from '@/render/tank'
import { WalkerModel } from '@/render/walker'
import type { Frame, Presenter } from '../presenter'
import type { Entity } from '../units'
import type { Sampled } from '../others'
import type { VehicleWorld, Vehicles } from './vehicles'

/** A vehicle with no motion on record. */
const STILL = new Vector3()

/**
 * The nodes that come off a kind's model when a part is gone, by the model it is drawn with: a plane's
 * wings (and its propeller with the engine), a walker's legs from the hip down, a helicopter's tail rotor
 * or an air ambulance's tail fan.
 */
function sheddable(model: unknown): readonly (readonly [slot: number, node: string])[] {
  if (model instanceof PlaneModel) return [[PART_WING_LEFT, 'wing_L'], [PART_WING_RIGHT, 'wing_R'], [PART_ENGINE, 'prop']]
  if (model instanceof WalkerModel) return [[PART_LEG_LEFT, 'hip_L'], [PART_LEG_RIGHT, 'hip_R']]
  if (model instanceof RotorModel) return [[PART_TAIL_ROTOR, 'tail_rotor']]
  return []
}

/**
 * What a vehicle's hurts look like (`damage`, and `flags` once it is a wreck): a car's dents, cracks, parts coming off and burnt paint,
 * a tank's turret thrown clear when it is shot off, and a plane's wing, a walker's leg or a helicopter's
 * tail rotor torn away when it is gone, each put back when it is repaired.
 */
export class Wear implements Presenter<Frame> {
  /** Tanks whose turret has already been sent flying, so it is thrown once. */
  private readonly shed = new Set<number>()
  /** The nodes each vehicle has lost (`sheddable`), so each is thrown once. */
  private readonly lost = new Map<number, Set<string>>()

  constructor(private readonly world: VehicleWorld, private readonly vehicles: Vehicles) {}

  wants(entity: Entity) {
    return entity.orientation !== undefined
  }

  update(id: number, sampled: Sampled, frame: Frame) {
    const model = this.vehicles.model(id)
    const placed = this.vehicles.placed.get(id)
    if (!model || !placed) return
    if (model instanceof CarModel) {
      const velocity = this.vehicles.fx(id)?.velocity ?? STILL
      // Charred only once it has gone up, not while it burns with its health gone (`FLAG_WRECKED`).
      const wrecked = ((sampled.entity.flags?.flags ?? 0) & FLAG_WRECKED) !== 0
      model.wear(placed.damage, wrecked, this.world.debris, velocity)
      model.swingDoors(placed.doors.left, placed.doors.right, placed.doors.gone, frame.dt, this.world.debris, velocity)
      // After its wear, so the lining is the body as it is now.
      model.showInside(this.world.fx().camera)
    }
    if (model instanceof TankModel && vehicleDef(placed.kind).shedsTurret) {
      if (placed.damage[DAMAGE_TURRET] === TURRET_GONE) this.shedTurret(id)
      else if (this.shed.delete(id)) model.setTurret(true)
    }
    for (const [slot, name] of sheddable(model)) {
      const node = model.root.getObjectByName(name)
      if (!node) continue
      const lost = this.lost.get(id)
      if (partState(placed.damage, slot) === GONE) {
        if (lost?.has(name)) continue
        this.lost.set(id, (lost ?? new Set()).add(name))
        this.throwOff(model.root, node, this.vehicles.fx(id)?.velocity ?? STILL)
      } else if (lost?.delete(name)) {
        node.visible = true
      }
    }
  }

  remove(id: number) {
    this.shed.delete(id)
    this.lost.delete(id)
  }

  /** Tears `node` off a model whose root is `root`: a copy where it was tumbles away with the vehicle's `velocity` and more, and the node is hidden. */
  private throwOff(root: Node, node: Node, velocity: Vector3) {
    root.updateMatrixWorld(true)
    const copy = node.clone()
    copy.setFromMatrix(node.matrixWorld)
    node.visible = false
    const spread = () => (Math.random() - 0.5) * 6
    const thrown = new Vector3(velocity.x + spread(), velocity.y + 3 + Math.random() * 3, velocity.z + spread())
    this.world.debris.throw(copy, thrown, new Vector3(spread(), spread(), spread()), 0.5, 20)
    this.world.sounds.turretOff([copy.position.x, copy.position.y, copy.position.z])
  }

  /** Sends tank `id`'s turret flying, once: a copy of it tumbles off as debris and the tank is left with the bare ring. */
  shedTurret(id: number) {
    const tank = this.vehicles.model(id)
    if (!(tank instanceof TankModel) || this.shed.has(id)) return
    this.shed.add(id)
    const copy = tank.turretCopy()
    tank.setTurret(false)
    if (!copy) return
    const spread = () => (Math.random() - 0.5) * 8
    this.world.debris.throw(copy, new Vector3(spread(), 9 + Math.random() * 3, spread()), new Vector3(spread() / 2, spread() / 3, spread() / 2), 0.5, 25)
  }
}
