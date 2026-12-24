/**
 * The key hint for what E (or G) does where the local player stands, judged as the server will judge
 * it: a ski lift's chair first, then the parachute while falling, then an item within reach, then the nearest vehicle with a
 * free seat, which the server boards into its lowest free seat; and last, by a dealer's carport, the
 * phone's dealer app.
 */

import type { Lying } from '@/entities/presenters/pickups'
import type { Placed } from '@/entities/presenters/vehicles'
import { seatView } from '@/seats'
import { ENTER_RADIUS, WALKER_LEG_LENGTH } from '@/sim/consts'
import { itemDef, PICKUP_RADIUS } from '@/sim/items'
import { isLegged, vehicleDef } from '@/sim/vehicles'
import { Quaternion, Vector3 } from '@ragnarok/engine'

/** Falling this high (metres) over the ground, a hint offers the parachute. */
const CHUTE_PROMPT_HEIGHT = 4

export interface Where {
  /** The local player's position, metres: their capsule centre. */
  position: readonly number[]
  /** The ground's height under them. */
  ground: number
  alive: boolean
  grounded: boolean
  /** Hanging under an open parachute. */
  chute: boolean
  /** The seat they are in, if any. */
  seat: { kind: number; index: number } | null
  /** Riding a ski lift's chair (`off`), or beside one they can sit on (`ride`), as the server judges it. */
  lift?: 'ride' | 'off' | null
  /** Standing within reach of a vehicle dealer's carport (GAME-MODES.md#vehicle-dealers). */
  dealer?: boolean
}

/** The hint by a dealer's carport, when nothing else is to hand: E then brings the phone up on its app. */
export const DEALER_PROMPT = 'E: buy a vehicle'

/** The nearest item on the ground within reach of `position`, as the server will judge it. */
export function itemInReach(lying: readonly Lying[], position: readonly number[]): Lying | null {
  let best: Lying | null = null
  let bestDistance = PICKUP_RADIUS
  for (const pickup of lying) {
    if (Math.abs(pickup.y - position[1]!) > 2.5) continue
    const distance = Math.hypot(pickup.x - position[0]!, pickup.z - position[2]!)
    if (distance <= bestDistance) {
      best = pickup
      bestDistance = distance
    }
  }
  return best
}

/** What E or G does here, or null when nothing. */
export function prompt(where: Where, lying: readonly Lying[], cars: ReadonlyMap<number, Placed>): string | null {
  const { position, seat } = where
  // A drone is flown from afar: there is no getting out of it.
  if (seat) return seatView(seat.kind, seat.index).board ? 'E: get out' : null
  // On a lift's chair only a jump does anything; beside one, E sits on it before it takes an item.
  if (where.lift === 'off') return 'Space: jump off'
  if (where.lift === 'ride') return 'E: ride the lift'
  if (where.alive && !where.grounded && position[1]! - where.ground > CHUTE_PROMPT_HEIGHT) return where.chute ? 'G: cut the parachute' : 'G: open the parachute'
  // The server hands over an item before it boards a car, so the hint follows the same order.
  const item = itemInReach(lying, position)
  if (item) return `E: take ${itemDef(item.item)?.name ?? 'item'}`
  let best: { distance: number; board: string } | null = null
  for (const car of cars.values()) {
    const [x, y, z] = boardingPoint(car)
    let distance = Math.hypot(x - position[0]!, y - position[1]!, z - position[2]!)
    let free = car.seats.indexOf(0)
    // One built of two is boarded from either car, and by the rear one into a seat there if one is free.
    const rear = vehicleDef(car.kind).rear
    const behind = car.rear ? Math.hypot(car.rear.x - position[0]!, car.rear.y - position[1]!, car.rear.z - position[2]!) : Infinity
    if (rear && behind < distance) {
      distance = behind
      const inside = car.seats.indexOf(0, rear.firstSeat)
      if (inside >= 0) free = inside
    }
    // A drone's seat is boarded by nobody: it is flown by whoever launched it.
    // The server takes a car of the traffic's driver's seat as free: whoever boards it has the wheel.
    const board = car.manned ? 'E: drag the driver out' : free < 0 ? undefined : seatView(car.kind, free).board
    if (board && distance <= ENTER_RADIUS && (!best || distance < best.distance)) best = { distance, board }
  }
  if (best) return best.board
  return where.dealer && where.alive && where.grounded ? DEALER_PROMPT : null
}

const spot = new Vector3()
const turn = new Quaternion()

/**
 * Where a vehicle is boarded from, as the server judges it (`boarding_point`): its middle, a walker's or
 * a hen's from between its feet, and a gun's behind its breech.
 */
export function boardingPoint(car: Pick<Placed, 'kind' | 'x' | 'y' | 'z' | 'rotation'>): [number, number, number] {
  const board = vehicleDef(car.kind).board
  if (board) {
    spot.set(...board).applyQuaternion(turn.set(...car.rotation))
    return [car.x + spot.x, car.y + spot.y, car.z + spot.z]
  }
  return [car.x, isLegged(car.kind) ? car.y - WALKER_LEG_LENGTH : car.y, car.z]
}
