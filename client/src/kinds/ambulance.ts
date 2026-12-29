/** The ambulance: a Transporter in white and yellow with a light bar, its seven seats and its flat four. */

import { KIND_AMBULANCE } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { AMBULANCE_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { AMBULANCE_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const AMBULANCE: VehicleKind = {
  kind: KIND_AMBULANCE,
  model: (id) => new CarModel('ambulance', id),
  load: () => loadCarModel('ambulance'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the ambulance', chase: true, gauges: ['boost'] }, ...Array.from({ length: AMBULANCE_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: AMBULANCE_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.1, 1.7] },
}
