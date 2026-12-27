import { Quaternion, Vector3 } from '@ragnarok/engine'
import type { VehicleModel } from '@/render/car'
import { Bv206Model } from '@/render/bv206'
import { TowedGun } from '@/render/towedgun'
import { KIND_APE, KIND_MEDIC, KIND_OFFICER } from '@/net/codec'
import { colorFor, knownPlayer, setPlayer } from '@/profile'
import { seatView } from '@/seats'
import { ITEM_NONE } from '@/sim/items'
import { doorOf, seatHead, vehicleDef } from '@/sim/vehicles'
import { lookOf, type DoorStep } from '@/render/character'
import type { Apes } from '../apes'
import type { Avatars } from '../avatars'
import type { Frame, Presenter } from '../presenter'
import type { Sampled } from '../others'
import type { Entity } from '../units'
import type { Nearby } from './people'
import type { Vehicles } from './vehicles'

/** The team the emergency services are on (`TEAM_SERVICES` on the server): nobody's enemy. */
const SERVICES_TEAM = 254

/** Turned right round: a seat that faces the tail (`SeatView.astern`). */
const ASTERN = new Quaternion(0, 1, 0, 0)

/** What carries `local`, a point of a `kind` in the hull frame: the model, or its rear car for one behind the joint of a vehicle built of two. */
function carrier(model: VehicleModel, kind: number, local: readonly [number, number, number]) {
  const joint = vehicleDef(kind).rear?.joint
  return joint && local[2] > joint[2] && model instanceof Bv206Model ? model.ward : model.root
}

/**
 * Where the rider of seat `index` of vehicle `model` (a `kind`) sits: their head point in the world
 * into `head` and the vehicle's turn (a towed gun's mount's) into `rotation`. False for a crew that
 * does not show, who are not drawn.
 */
export function seatFrame(model: VehicleModel, kind: number, index: number, head: Vector3, rotation: Quaternion, gunYaw = 0): boolean {
  // A gun's crew are on its turning mount: a mortar's or a Pak's.
  if (model instanceof TowedGun) {
    if (index !== 0) return false
    model.seatFrame(head, rotation)
    return true
  }
  const local = seatHead(kind, index, gunYaw)
  if (!local) return false
  const { position, quaternion } = carrier(model, kind, local)
  rotation.set(quaternion.x, quaternion.y, quaternion.z, quaternion.w)
  head.set(...local).applyQuaternion(rotation)
  head.x += position.x
  head.y += position.y
  head.z += position.z
  if (seatView(kind, index).astern) rotation.multiply(ASTERN)
  return true
}

/**
 * Whoever sits in seat `index` of vehicle `model` (a `kind`) and is `step` of the way through getting
 * in or out by its door (`Seated.step`): which way the door opens and where they stand once out, in
 * the world, into `into`. Null for someone sitting still, or a seat with no door.
 */
export function doorStep(model: VehicleModel, kind: number, index: number, step: number, into: DoorStep): DoorStep | null {
  const door = doorOf(kind, index)
  if (!door || step <= 0) return null
  const { position, quaternion } = carrier(model, kind, door.spot)
  into.spot.set(...door.spot).applyQuaternion(quaternion).add(position)
  into.step = step
  into.side = door.hinge[0] < 0 ? -1 : 1
  return into
}

/**
 * Everyone else sitting in a vehicle whose crew show (`seated`, with no place of their own): their
 * soldier in the seat, turned where they look (`heading`, `look`), holding what they hold (`flags`).
 * The local player is drawn from their own camera. Runs after the vehicles are placed, since a rider
 * sits where the model is drawn.
 */
export class Riders implements Presenter<Frame> {
  /** Who sits where they can be heard this frame. */
  readonly seated: Nearby[] = []
  private readonly head = new Vector3()
  private readonly turn = new Quaternion()
  private readonly door: DoorStep = { step: 0, side: 0, spot: new Vector3() }

  constructor(private readonly avatars: Avatars, private readonly vehicles: Vehicles, private readonly apes: Apes) {}

  wants(entity: Entity, id: number, frame: Frame) {
    return id !== frame.localId && entity.seated !== undefined && entity.place === undefined
  }

  begin() {
    this.seated.length = 0
  }

  update(id: number, { entity }: Sampled, frame: Frame) {
    const { vehicle, seat, step } = entity.seated!
    const model = this.vehicles.model(vehicle)
    const car = this.vehicles.placed.get(vehicle)
    if (!model || !car || !seatFrame(model, car.kind, seat, this.head, this.turn, car.turret?.yaw)) return
    this.seated.push({ id, x: this.head.x, y: this.head.y, z: this.head.z })
    // An ape (APE.md) sits as an ape.
    if (entity.kind?.kind === KIND_APE) {
      const ape = this.apes.draw(id)
      if (!ape) return
      ape.dead = false
      ape.held = entity.flags?.held ?? 0
      ape.seat(this.head, this.turn, entity.heading?.yaw ?? car.yaw, entity.look?.pitch ?? 0, frame.dt)
      return
    }
    const avatar = this.avatars.draw(id)
    // The crew of a police car or an ambulance at the wheel has no profile until they get out, when
    // the server gives them the services' colour, 0: they wear it in the car too, the same people.
    const kind = entity.kind?.kind
    if ((kind === KIND_OFFICER || kind === KIND_MEDIC) && !knownPlayer(id)) {
      setPlayer(id, kind === KIND_OFFICER ? 'Police' : 'Medic', 0, SERVICES_TEAM, true)
      avatar.setColor(colorFor(id))
    }
    // In their uniform at the wheel too: a police car's crew as police, an ambulance's as medics.
    avatar.look = lookOf(kind)
    avatar.dead = false
    avatar.held = seatView(car.kind, seat).astern ? ITEM_NONE : (entity.flags?.held ?? ITEM_NONE)
    avatar.seat(this.head, this.turn, entity.heading?.yaw ?? car.yaw, entity.look?.pitch ?? 0, frame.dt, seatView(car.kind, seat).stand === true, doorStep(model, car.kind, seat, step, this.door))
  }

  // Their soldier is let go by `Avatars.sweep` once nobody draws it.
  remove() {}
}
