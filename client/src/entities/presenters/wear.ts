import { Vector3, type Node } from '@ragnarok/engine'
import { DAMAGE_TURRET, FLAG_WRECKED, TURRET_GONE } from '@/net/codec'
import { GONE, PART_ENGINE, PART_LEG_LEFT, PART_LEG_RIGHT, PART_TAIL_ROTOR, PART_WING_LEFT, PART_WING_RIGHT, partState } from '@/sim/armor'
import { vehicleDef } from '@/sim/vehicles'
import { WEAR } from '@/render/looks'
import { Bv206Model } from '@/render/bv206'
import { CarModel, type VehicleModel } from '@/render/car'
import { PlaneModel } from '@/render/plane'
import { RotorModel } from '@/render/rotor'
import { SkuaModel } from '@/render/skua'
import { TankModel } from '@/render/tank'
import { WalkerModel } from '@/render/walker'
import type { Frame, Presenter } from '../presenter'
import type { Entity } from '../units'
import type { Sampled } from '../others'
import type { VehicleWorld, Vehicles } from './vehicles'

/** A vehicle with no motion on record. */
const STILL = new Vector3()

/** What comes off a vehicle when it goes up, and how hard (`looks::wear::WRECK_*`). */
const { wreckPieces: WRECK_PIECES, wreckOut: WRECK_OUT, wreckUp: WRECK_UP, wreckSpin: WRECK_SPIN } = WEAR
/** The doors and a car's wheels, which its own wear throws when it goes up (`HungDoors`, `CarModel.wear`). */
const CAR_PIECES = new Set(['door_FL', 'door_FR', 'door_B', 'wheel_FL', 'wheel_FR', 'wheel_RL', 'wheel_RR'])

/**
 * The nodes that come off a kind's model when a part is gone, by the model it is drawn with: a plane's
 * wings (and its propellers with the engine), a walker's legs from the hip down, a helicopter's tail rotor
 * or an air ambulance's tail fan.
 */
function sheddable(model: unknown): readonly (readonly [slot: number, node: string])[] {
  if (model instanceof PlaneModel) return [[PART_WING_LEFT, 'wing_L'], [PART_WING_RIGHT, 'wing_R'], [PART_ENGINE, 'prop'], [PART_ENGINE, 'prop_L'], [PART_ENGINE, 'prop_R']]
  if (model instanceof WalkerModel) return [[PART_LEG_LEFT, 'hip_L'], [PART_LEG_RIGHT, 'hip_R']]
  if (model instanceof RotorModel) return [[PART_TAIL_ROTOR, 'tail_rotor']]
  return []
}

/**
 * The nodes of `model` that are blown clear when it goes up: every part of a folding machine (the
 * Skua), or else those of `WRECK_PIECES` it has. Doors and a car's wheels are thrown by their own model's wear, and a
 * tank's turret `shedTurret`'s.
 */
function wreckPieces(model: VehicleModel): Node[] {
  if (model instanceof SkuaModel) return [...model.parts]
  return WRECK_PIECES.filter((name) => !((model instanceof CarModel || model instanceof Bv206Model) && CAR_PIECES.has(name)) && !(model instanceof TankModel && name === 'turret')).flatMap((name) => model.root.getObjectByName(name) ?? [])
}

/**
 * What a vehicle's hurts look like (`damage`, and `flags` once it is a wreck): a car's dents, cracks, parts coming off and burnt paint,
 * a tank's turret thrown clear when it is shot off, and a plane's wing, a walker's leg or a helicopter's
 * tail rotor torn away when it is gone, each put back when it is repaired. When it goes up, every piece
 * still on it (`WRECK_PIECES`: turrets, wings, propellers, rotors, legs, doors and wheels; every part of a
 * Skua) is blown clear at once, and put back when it is renewed.
 */
export class Wear implements Presenter<Frame> {
  /** Tanks whose turret has already been sent flying, so it is thrown once. */
  private readonly shed = new Set<number>()
  /** The nodes each vehicle has lost (`sheddable`), so each is thrown once. */
  private readonly lost = new Map<number, Set<string>>()
  /** The nodes each wrecked vehicle had blown off when it went up, to put back when it is renewed. */
  private readonly blown = new Map<number, Set<string>>()

  constructor(private readonly world: VehicleWorld, private readonly vehicles: Vehicles) {}

  wants(entity: Entity) {
    return entity.orientation !== undefined
  }

  update(id: number, sampled: Sampled, frame: Frame) {
    const model = this.vehicles.model(id)
    const placed = this.vehicles.placed.get(id)
    if (!model || !placed) return
    // Charred and blown apart only once it has gone up, not while it burns with its health gone.
    const wrecked = ((sampled.entity.flags?.flags ?? 0) & FLAG_WRECKED) !== 0
    if (model instanceof CarModel) {
      const velocity = this.vehicles.fx(id)?.velocity ?? STILL
      model.wear(placed.damage, wrecked, this.world.debris, velocity)
      model.doors.swing(placed.doors, frame.dt, this.world.debris, velocity)
      // After its wear, so the lining is the body as it is now.
      model.showInside(this.world.fx().camera)
    }
    if (model instanceof Bv206Model) {
      const velocity = this.vehicles.fx(id)?.velocity ?? STILL
      model.doors.blow(wrecked, this.world.debris, velocity)
      model.doors.swing(placed.doors, frame.dt, this.world.debris, velocity)
    }
    if (model instanceof TankModel) {
      if (wrecked || (vehicleDef(placed.kind).shedsTurret && placed.damage[DAMAGE_TURRET] === TURRET_GONE)) this.shedTurret(id)
      else if (this.shed.delete(id)) model.setTurret(true)
    }
    if (wrecked) this.blowApart(id, model)
    else this.putBack(id, model)
    const blown = this.blown.get(id)
    for (const [slot, name] of sheddable(model)) {
      const node = model.root.getObjectByName(name)
      if (!node || blown?.has(name)) continue
      const lost = this.lost.get(id)
      if (partState(placed.damage, slot) === GONE) {
        if (lost?.has(name)) continue
        this.lost.set(id, (lost ?? new Set()).add(name))
        this.torn(model.root, node, this.vehicles.fx(id)?.velocity ?? STILL)
      } else if (lost?.delete(name)) {
        node.visible = true
      }
    }
  }

  remove(id: number) {
    this.shed.delete(id)
    this.lost.delete(id)
    this.blown.delete(id)
  }

  /** Blows vehicle `id` apart as it goes up, once: each of its `wreckPieces` still on it is thrown clear, out from its middle and up. */
  private blowApart(id: number, model: VehicleModel) {
    if (this.blown.has(id)) return
    const blown = new Set<string>()
    this.blown.set(id, blown)
    const velocity = this.vehicles.fx(id)?.velocity ?? STILL
    model.root.updateMatrixWorld(true)
    const middle = model.root.getWorldPosition(new Vector3())
    for (const node of wreckPieces(model)) {
      if (!node.visible) continue
      blown.add(node.name)
      const out = node.getWorldPosition(new Vector3()).sub(middle).setY(0)
      if (out.lengthSq() < 0.25) out.set(Math.random() - 0.5, 0, Math.random() - 0.5)
      out.normalize().multiplyScalar(between(WRECK_OUT))
      // Heard in the blast itself, not one by one.
      this.throwOff(model.root, node, velocity.clone().add(out).setY(velocity.y + between(WRECK_UP)), WRECK_SPIN, false)
    }
  }

  /** Puts back what vehicle `id` had blown off when it went up, now that it is renewed. */
  private putBack(id: number, model: VehicleModel) {
    const blown = this.blown.get(id)
    if (!blown) return
    this.blown.delete(id)
    for (const name of blown) {
      const node = model.root.getObjectByName(name)
      if (node) node.visible = true
    }
  }

  /** Tears `node` off a model whose root is `root`: a copy where it was tumbles away with the vehicle's `velocity` and more, and the node is hidden. */
  private torn(root: Node, node: Node, velocity: Vector3) {
    const spread = () => (Math.random() - 0.5) * 6
    this.throwOff(root, node, new Vector3(velocity.x + spread(), velocity.y + 3 + Math.random() * 3, velocity.z + spread()), 3, true)
  }

  /**
   * Hides `node` of a model whose root is `root` and throws a copy of it from where it was at `thrown`
   * m/s, tumbling up to `spin` rad/s; `heard`, it clangs as it goes.
   */
  private throwOff(root: Node, node: Node, thrown: Vector3, spin: number, heard: boolean) {
    root.updateMatrixWorld(true)
    const copy = node.clone()
    copy.setFromMatrix(node.matrixWorld)
    node.visible = false
    const turn = () => (Math.random() * 2 - 1) * spin
    this.world.debris.throw(copy, thrown, new Vector3(turn(), turn(), turn()), 0.5, 20)
    if (heard) this.world.sounds.turretOff([copy.position.x, copy.position.y, copy.position.z])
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

/** A number chosen at random between the two of `range`. */
function between([least, most]: readonly number[]): number {
  return least! + Math.random() * (most! - least!)
}
