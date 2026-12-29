/** The police van: a Transporter in police white and blue with a light bar, its seven seats and its flat four. */

import { KIND_POLICE_VAN } from '@/net/codec'
import { CarModel, loadCarModel } from '@/render/car'
import { DRIVING_DISTANCE } from '@/render/scene'
import { POLICE_VAN_SEATS, SHELL_COOLDOWN_TICKS } from '@/sim/consts'
import { POLICE_VAN_WHEELS } from '@/sim/slip'
import { DRIVE, RIDE_ALONG, type VehicleKind } from './kind'

export const POLICE_VAN: VehicleKind = {
  kind: KIND_POLICE_VAN,
  model: (id) => new CarModel('police_van', id),
  load: () => loadCarModel('police_van'),
  ride: {
    distance: DRIVING_DISTANCE,
    reload: SHELL_COOLDOWN_TICKS,
    seats: [{ rig: DRIVE, role: 'driver', board: 'E: drive the police van', chase: true, gauges: ['boost'] }, ...Array.from({ length: POLICE_VAN_SEATS - 1 }, () => RIDE_ALONG)],
  },
  fx: { wheels: POLICE_VAN_WHEELS, drivenFrom: 2, exhaust: 'pipe', bay: [0, 0.1, 1.7] },
}
