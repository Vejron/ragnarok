/** The golf cart: two seats side by side, and an electric motor's quiet whine between the holes. */

import { KIND_GOLF_CART } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { GOLF_CART_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const GOLF_CART: VehicleKind = {
  kind: KIND_GOLF_CART,
  model: (id) => new CarModel('golf_cart', id),
  load: () => loadCarModel('golf_cart'),
  ride: { distance: DRIVING_DISTANCE, reload: SHELL_COOLDOWN_TICKS, seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the golf cart', chase: true, gauges: ['boost'] }, RIDE_ALONG] },
  fx: { wheels: GOLF_CART_WHEELS, drivenFrom: 2, exhaust: null, bay: [0, -0.1, 0.85] },
}
